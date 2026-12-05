# Spec 07: Enterprise Data, API-Enrichment & Event Pipeline Repository & MCP Tools

**Status:** `complete`
**Derived From:**
* [Enterprise Data & Event Dependency Graph PRD](../prds/enterprise-data-flow-dependency-graph-prd.md)
* [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Implement the enterprise data, API-enrichment, and event-driven pipeline repository (`src/graph/dataflow.rs`), typed domain error extensions (`src/graph/error.rs`), and atomic + composite transactional MCP tools in `src/mcp/server.rs` so operators and AI chat clients can model batch exports, SFTP/object-store drops, ingest/split pipelines, streams, API-driven enrichments, transforms, aggregations, joins, schedules, events, and triggered actions—and bridge them seamlessly to software deployments and infrastructure for end-to-end lineage and common-mode failure analysis.

---

## Detailed Requirements & Contracts

### 1. Domain Types & Error Extensions (`src/graph/`)
- `src/graph/error.rs` additions to `GraphError` (`thiserror::Error`):
  - `InvalidLayer(String)`
  - `InvalidCriticality(String)`
  - `InvalidTriggerCondition(String)`
  - `InvalidDeliveryMode(String)`
  - `UnknownPipelineAlias(String)`
  - `DuplicatePipelineAlias(String)`
- Strongly-typed domain enums (`src/graph/dataflow.rs`, deriving `Serialize`, `Deserialize`, `JsonSchema`, parsed at the boundary — never raw strings inside business logic):
  - `DataflowLayer`: `Data`, `Processing`, `Event`
  - `DataNodeKind`: `Table`, `Dataset`, `Report`, `FileDrop`, `ObjectPrefix`, `RecordStream`, `Topic`, `Queue`, `Database`, `Warehouse`, `ObjectStore`, `SftpServer`, `FileShare`, `MessageBroker`, `StreamingPlatform`, `ApiEndpoint`, `ExternalService`, `Custom`
  - `ProcessingNodeKind`: `BatchExport`, `Ingest`, `Split`, `Enrich`, `Transform`, `Aggregate`, `Join`, `StreamProcessor`, `Action`, `Webhook`, `Notification`, `Custom`
  - `EventNodeKind`: `Schedule`, `Timer`, `FileArrival`, `JobCompletion`, `RecordEvent`, `DomainEvent`, `FailureEvent`, `Scheduler`, `EventBus`, `Custom`
  - `DeliveryMode`: `Batch`, `Streaming`, `MicroBatch`, `EventDriven`
  - `Criticality`: `Required` (default), `Optional`, `Redundant`
  - `TriggerCondition`: `Scheduled`, `OnSuccess`, `OnArrival`, `OnRecord`, `OnCompletion`, `OnFailure`
  - `DataflowRelation`: `Reads`, `Writes`, `Calls`, `Triggers`, `Emits`, `StoredIn`, `StreamedVia`, `HostedOn`, `ExecutedBy`, plus cross-layer infra bridge relations (`RunsOn`, `RoutesThrough`, `ResolvedBy`, `ProtectedBy`, `ExposedVia`, `Uses`)

### 2. Repository Operations (`src/graph/dataflow.rs`)
- `upsert_dataflow_node(pool, input: DataflowNodeInput) -> Result<DataflowNodeRecord, GraphError>`:
  - Validates non-empty `name`, valid `(layer, node_kind)` pairing, and normalizes optional `domain` and `environment`.
  - Computes deterministic fixed-position canonical key via `keys::dataflow_key(layer, node_kind, domain, environment, name)`.
  - Merges structured optional attributes (`operations: Option<Vec<String>>` for compound steps like `["ingest", "split"]` or `["ingest", "enrich"]`, `delivery_mode`, plus caller `metadata` such as cron cadence, schema/format, or endpoint path) into `graph_nodes.metadata`.
  - Executes idempotent `INSERT ... ON CONFLICT (canonical_key) DO UPDATE`.
- `link_dataflow_nodes(pool, input: DataflowLinkInput) -> Result<GraphEdgeRecord, GraphError>`:
  - Verifies both `source_key` and `target_key` exist (returning `GraphError::NodeNotFound` if missing) and rejects self-loops.
  - Validates relation and optional `criticality` (defaults to `Required`, or `Redundant` if `redundancy` is `active-active` / `active-passive` and `criticality` is omitted) and `trigger_condition` (allowed on `TRIGGERS` / `EMITS`, rejected on non-event relations).
  - Upserts `(source_id, target_id, relation)` idempotently in `graph_edges`.
- `register_pipeline(pool, input: PipelineRegisterRequest) -> Result<PipelineRegisterResult, GraphError>`:
  - Executes inside a single `sqlx::Transaction` so multi-step enterprise flows (nodes + reads/writes/calls/triggers/emits/hosting/cross-layer bridges) succeed or roll back atomically.
  - Each `PipelineNodeSpec` may declare an optional local `alias: Option<String>` (unique within the request) for concise referencing in `links`.
  - Each `PipelineLinkSpec` resolves `source` and `target` by matching either a local `alias` in the request OR an existing persisted `canonical_key` (enabling direct bridging to `deployment:...`, `app_version:...`, `infra:...`, or previously registered data nodes).
  - Returns `{ nodes_upserted, edges_upserted, resolved_keys: HashMap<String, String> }` mapping every alias/node name to its canonical key.
- `browse_dataflow_nodes(pool, filter: DataflowBrowseFilter) -> Result<Vec<DataflowNodeRecord>, GraphError>`:
  - Filters across `data`, `processing`, and `event` layers by `layer`, `node_kind`, `domain`, `environment`, `delivery_mode`, and substring query `q`, with `limit` and `offset`.
- `delete_dataflow_node(pool, canonical_key: &str, force: bool) -> Result<DeleteResult, GraphError>`:
  - Computes active dependent count using canonical `EdgePolarity` (not raw incoming edges alone — e.g., for `WRITES`/`EMITS`/`TRIGGERS`, targets depend on the deleted source; for `READS`/`CALLS`/`STORED_IN`/`STREAMED_VIA`/`HOSTED_ON`/`EXECUTED_BY`, sources depend on the deleted target).
  - Rejects with `GraphError::HasDependents { canonical_key, dependent_count }` when `dependent_count > 0 && !force`; deletes node and cascading edges when `force == true` or `dependent_count == 0`.

### 3. MCP Tools (`src/mcp/server.rs`)

| Tool Name | Request Struct | Required Fields | Optional Fields | Outcome |
| :--- | :--- | :--- | :--- | :--- |
| `dataflow_upsert_node` | `DataflowUpsertNodeRequest` | `layer: DataflowLayer`, `node_kind: String`, `name: String` | `domain: Option<String>`, `environment: Option<String>`, `operations: Option<Vec<String>>`, `delivery_mode: Option<DeliveryMode>`, `metadata: Option<Value>` | Idempotently creates or updates a data asset, hosting platform, callable API/external service, processing/enrichment/action step, schedule, event, or orchestrator node. |
| `dataflow_link` | `DataflowLinkRequest` | `source_key: String`, `relation: DataflowRelation`, `target_key: String` | `criticality: Option<Criticality>`, `redundancy: Option<String>`, `trigger_condition: Option<TriggerCondition>`, `metadata: Option<Value>` | Creates or updates a directed data-flow, API-enrichment (`CALLS`), trigger/event, hosting, or cross-layer bridge edge between two existing nodes. |
| `dataflow_register_pipeline` | `DataflowRegisterPipelineRequest` | `nodes: Vec<PipelineNodeSpec>`, `links: Vec<PipelineLinkSpec>` | `default_domain: Option<String>`, `default_environment: Option<String>` | Transactionally upserts a complete multi-step enterprise data, API-enrichment, and event pipeline (plus bridges to existing app/deployment/infra keys) in one idempotent call. |
| `dataflow_browse` | `DataflowBrowseRequest` | — | `layer: Option<DataflowLayer>`, `node_kind: Option<String>`, `domain: Option<String>`, `environment: Option<String>`, `delivery_mode: Option<DeliveryMode>`, `q: Option<String>`, `limit: Option<usize>`, `offset: Option<usize>` | Lists enterprise data assets, platforms, callable APIs, processing/action steps, schedules, and events matching filters. |
| `dataflow_delete_node` | `DataflowDeleteNodeRequest` | `canonical_key: String` | `force: Option<bool>` | Deletes a data/processing/event node, blocking with `HasDependents` if polarity-normalized dependents exist unless `force: true`. |

*(Lineage, cross-layer commonality, blast-radius, and SPOF queries over these nodes use `analyze_lineage`, `analyze_common_mode_failures`, `analyze_blast_radius`, and `analyze_spof_risks` defined in [Spec 05](./05-deployment-topology-and-risk-analysis-spec.md).)*

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests
1. **Reference Enterprise Pipeline Fixture (Billing + Sales + Enrichment + Events + Infra Bridge)**:
   - Uses `dataflow_register_pipeline` in one transactional call to register:
     - `nightly-close` (`schedule`, `HOSTED_ON` `airflow-prod` -> `RUNS_ON` `infra:cluster:ops-eu`) `TRIGGERS (scheduled)` `billing-export-job` and `sales-export-job`.
     - `billing-export-job` `READS` `billing/invoices` -> `WRITES` `billing/daily_invoices.csv` (`STORED_IN` `sftp-partner-eu` -> `ROUTES_THROUGH` `infra:firewall:egress-fw-1`) -> `EMITS (on_arrival)` `billing-file-arrived` -> `TRIGGERS (on_arrival)` `invoice-ingest-split` (`operations: ["ingest", "split"]`) -> `WRITES` `invoice-records-topic` (`STREAMED_VIA` `kafka-prod-eu`).
     - `invoice-enrichment-step` (`enrich`) `READS (required)` `invoice-records-topic`, `CALLS (required)` `crm/customer-master-api` (`EXECUTED_BY` `deployment:customer-api-prod` -> `app_version:customer-api@1.0.0` -> `dep:crates.io:openssl@3.0.12`), `CALLS (optional)` `external/fx-rates-api` (`ROUTES_THROUGH` `infra:firewall:egress-fw-1`), `WRITES` `enriched-invoices-topic`.
     - `sales-export-job` `READS` `sales/orders` -> `WRITES` `sales/daily_orders.parquet` (`STORED_IN` `s3-enterprise-lake`).
     - `revenue-reconciliation-join` (`join`, `operations: ["transform", "aggregate", "join"]`) `READS (required)` `enriched-invoices-topic` AND `READS (required)` `sales/daily_orders.parquet` -> `WRITES` `finance/daily_revenue_summary`, `EMITS (on_success)` `reconciliation-completed` -> `TRIGGERS (on_success)` `post-gl-journal-action`, and `EMITS (on_failure)` `reconciliation-failed` -> `TRIGGERS (on_failure)` `pagerduty-alert-action`.
   - Re-running `dataflow_register_pipeline` is 100% idempotent (0 duplicate nodes/edges).
2. **End-to-End Provenance & Lineage**:
   - `analyze_lineage(post-gl-journal-action, direction=dependencies)` traces back through `reconciliation-completed`, `revenue-reconciliation-join`, `enriched-invoices-topic`, `invoice-enrichment-step`, `crm/customer-master-api`, `openssl@3.0.12`, `external/fx-rates-api`, `sftp-partner-eu`, `billing/invoices`, `sales/orders`, `nightly-close`, and `airflow-prod`.
3. **API Enrichment, AND-Join & Failure-Trigger Blast-Radius Scenarios**:
   - Failing `external/fx-rates-api` (`optional` `CALLS`) classifies `invoice-enrichment-step`, `finance/daily_revenue_summary`, and `post-gl-journal-action` as **`degraded`**.
   - Failing `crm/customer-master-api` (`required` `CALLS`) OR `dep:crates.io:openssl@3.0.12` (via `DEPLOYED_AS` -> `EXECUTED_BY` -> `CALLS`) classifies `invoice-enrichment-step`, `finance/daily_revenue_summary`, and `post-gl-journal-action` as **`total_outage`**.
   - Failing `sales/daily_orders.parquet` (1 of 2 `required` AND-join inputs) classifies `revenue-reconciliation-join`, `finance/daily_revenue_summary`, and `post-gl-journal-action` as **`total_outage`**, excludes `pagerduty-alert-action` from `impacted_nodes`, and includes `pagerduty-alert-action` in `activated_failure_handlers`.
   - Failing `infra:firewall:egress-fw-1` propagates through both `sftp-partner-eu` (`total_outage`) and `external/fx-rates-api` (`degraded`), classifying downstream report/action as `total_outage` with both provenance paths.
4. **Shared Scheduler Commonality & SPOF**:
   - `analyze_common_mode_failures` comparing `billing/daily_invoices.csv` and `sales/daily_orders.parquet` surfaces `nightly-close` and `airflow-prod`.
5. **Namespace Disambiguation, Delete Guard & Feedback-Loop Flagging**:
   - Registering `billing/daily_summary` and `sales/daily_summary` creates two distinct nodes with distinct canonical keys.
   - `dataflow_delete_node` on `sftp-partner-eu` without `force: true` fails with `HasDependents`; succeeds with `force: true`.
   - Registering a mutually triggering action cycle (`action-a -> evt-a -> action-b -> evt-b -> action-a`) terminates cleanly during `analyze_lineage` and `analyze_blast_radius` and populates `feedback_loops`.
6. **Transactional Rollback**:
   - Passing an invalid alias or invalid `trigger_condition` inside `dataflow_register_pipeline` rolls back the entire transaction (0 partial nodes persisted).

### Verification Gate
- `make test` passes cleanly.
