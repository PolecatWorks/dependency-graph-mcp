# PRD: Enterprise Data & Event Dependency Graph

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-05`
- **Related Specs**: [02-database-and-graph-schema-spec.md](../specs/02-database-and-graph-schema-spec.md), [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md), [07-enterprise-data-and-event-pipeline-spec.md](../specs/07-enterprise-data-and-event-pipeline-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It must **not** contain Rust structs, SQL DDL, TypeScript interfaces, CLI flags, CI/CD YAML, or unit-test checklists — those belong in [`spec/specs/`](../specs/README.md) or [`spec/architecture/`](../architecture/README.md).

---

## 1. Problem Statement & Why Now

Large enterprises move and transform critical business data across sprawling chains of systems, domains, and execution modes: Billing and Sales run timed batch jobs that export tables and reports to object stores or SFTP drops; downstream jobs ingest those files directly or split them into record streams; enrichment steps triggered by files, tables, or events make API calls to internal or external systems to gather additional data needed to complete processing; streaming and batch processors transform, aggregate, and join multiple feeds; and completed runs or arriving events trigger further downstream workflows and business actions.

Because these data assets, storage/transport locations, called APIs, jobs, schedules, and event triggers are scattered across teams and orchestration tools, engineers and architects lack a single deterministic graph of how data and control flow through the enterprise. When a source table stalls, an SFTP server goes offline, a called enrichment API or external vendor service fails, a shared scheduler stops, or an underlying library/cluster degrades, teams cannot quickly trace end-to-end provenance or predict which downstream reports, streams, and triggered business actions will break.

Capturing enterprise data flows, API-driven enrichments, and event triggers in the same unified graph as software dependencies and infrastructure topologies enables both end-to-end data lineage and true cross-layer common-mode failure analysis.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Data / Integration Engineer** | Model batch exports, SFTP/object-store drops, ingest/split pipelines, API-driven enrichment steps, streams, transforms, aggregations, joins, schedules, and triggered actions across enterprise domains. | Read & write data assets, platforms, API targets, processing steps, events, and flow links. |
| **Enterprise / Solution Architect** | Trace end-to-end data lineage across Billing, Sales, Finance, and external partners, and identify shared platforms, enrichment APIs, schedulers, and tight cross-domain couplings. | Read, traverse, and analyze enterprise data and cross-layer graphs. |
| **SRE / Incident Commander** | Determine immediately which downstream datasets, reports, streams, and business actions break if a source system, SFTP server, called API, broker, scheduler, deployment, or infrastructure component fails. | Read & run cross-layer blast-radius and commonality analyses. |
| **AI Chat Assistant (via MCP)** | Translate conversational descriptions of multi-step enterprise data, enrichment, and event pipelines into bulk or atomic graph updates and answer lineage and impact questions. | Delegated caller permissions via MCP interface. |

---

## 3. Core Capabilities & User Journeys

```mermaid
flowchart TD
    Sched["Schedule / Timer\n(e.g., nightly-close 02:00 UTC)"]
    Airflow["Scheduler Platform\n(e.g., airflow-prod)"]

    subgraph BillingDomain["Billing Domain"]
        BillTbl["Data Asset: Table\n(billing/invoices)"]
        BillExp["Processing: Batch Export\n(billing-export-job)"]
        SftpDrop["Data Asset: File Drop\n(billing/daily_invoices.csv)"]
    end

    subgraph SalesDomain["Sales Domain"]
        SalesTbl["Data Asset: Table\n(sales/orders)"]
        SalesExp["Processing: Batch Export\n(sales-export-job)"]
        ObjReport["Data Asset: Report\n(sales/daily_orders.parquet)"]
    end

    SftpSrv["Storage Platform: SFTP\n(sftp-partner-eu)"]
    ObjStore["Storage Platform: Object Store\n(s3-enterprise-lake)"]
    ArriveEvt["Event: File Arrival\n(billing-file-arrived)"]

    subgraph EnrichmentSystems["Called Enrichment APIs / Systems"]
        CustApi["API / Service\n(crm/customer-master-api)"]
        FxApi["External Service / API\n(external/fx-rates-api)"]
    end

    subgraph Downstream["Ingest, Enrich, Stream, Join & Action"]
        IngestSplit["Processing: Ingest + Split\n(invoice-ingest-split)"]
        Stream["Data Asset: Record Stream\n(invoice-records-topic)"]
        Broker["Transport Platform: Broker\n(kafka-prod-eu)"]
        EnrichStep["Processing: Enrich\n(invoice-enrichment-step)"]
        EnrichedStream["Data Asset: Record Stream\n(enriched-invoices-topic)"]
        JoinJob["Processing: Transform + Aggregate + Join\n(revenue-reconciliation-join)"]
        FinRep["Data Asset: Report\n(finance/daily_revenue_summary)"]
        DoneEvt["Event: Job Completed\n(reconciliation-completed)"]
        NotifyAct["Action: Triggered Action\n(post-gl-journal-action)"]
    end

    InfraBridge["Deployment & Infrastructure Layer\n(Apps, Crates, Clusters, Firewalls, DNS, Regions)"]

    Sched -->|HOSTED_ON| Airflow
    Sched -->|TRIGGERS| BillExp
    Sched -->|TRIGGERS| SalesExp

    BillExp -->|READS| BillTbl
    BillExp -->|WRITES| SftpDrop
    SftpDrop -->|STORED_IN| SftpSrv
    SftpDrop -->|EMITS| ArriveEvt
    ArriveEvt -->|TRIGGERS| IngestSplit

    IngestSplit -->|READS| SftpDrop
    IngestSplit -->|WRITES| Stream
    Stream -->|STREAMED_VIA| Broker

    EnrichStep -->|"READS (required / AND)"| Stream
    EnrichStep -->|"CALLS (required / AND)"| CustApi
    EnrichStep -->|"CALLS (optional)"| FxApi
    EnrichStep -->|WRITES| EnrichedStream
    EnrichedStream -->|STREAMED_VIA| Broker

    SalesExp -->|READS| SalesTbl
    SalesExp -->|WRITES| ObjReport
    ObjReport -->|STORED_IN| ObjStore

    JoinJob -->|"READS (required / AND)"| EnrichedStream
    JoinJob -->|"READS (required / AND)"| ObjReport
    JoinJob -->|WRITES| FinRep
    JoinJob -->|EMITS| DoneEvt
    DoneEvt -->|TRIGGERS| NotifyAct

    SftpSrv -.->|HOSTED_ON / RUNS_ON| InfraBridge
    Broker -.->|HOSTED_ON / RUNS_ON| InfraBridge
    Airflow -.->|EXECUTED_BY / RUNS_ON| InfraBridge
    CustApi -.->|EXECUTED_BY / RUNS_ON| InfraBridge
    FxApi -.->|ROUTES_THROUGH| InfraBridge
    JoinJob -.->|EXECUTED_BY| InfraBridge
```

### Key Capabilities
- **Logical Data Assets & Hosting Platforms (Progressive Detail)**: Model logical data assets (`table`, `dataset`, `report`, `file_drop`, `object_prefix`, `record_stream`, `topic`, `queue`, `custom`) separately from the storage and transport platforms that host them (`database`, `warehouse`, `object_store`, `sftp_server`, `file_share`, `message_broker`, `streaming_platform`, `custom`) via `STORED_IN` and `STREAMED_VIA`. Operators can model logical data assets standalone first and attach hosting platforms progressively so shared SFTP servers, object stores, databases, or brokers surface as common-mode failure points.
- **Unified Processing, Enrichment & Triggered Action Modeling**: Represent batch exports, ingests, record splitters, API-driven enrichments, transformations, aggregations, joins, stream processors, and side-effecting downstream actions (`batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `stream_processor`, `action`, `webhook`, `notification`, `custom`) as a unified processing/action family. Nodes support optional multi-operation tags for compound jobs (e.g., an `ingest` + `split` or `ingest` + `enrich` step) and delivery-mode attributes (`batch`, `streaming`, `micro_batch`, `event_driven`), allowing modeling at job granularity or decomposed step-by-step.
- **API-Driven Enrichment & Callable Service Dependencies**: Model enrichment steps triggered by a file, table, or event that invoke one or more internal or external APIs (`CALLS`) to gather supplementary data needed to complete the step. Callable targets can be first-class `api_endpoint` / `external_service` nodes (e.g., a third-party FX or credit bureau API) or direct links to existing `application`, `app_version`, or `deployment` nodes. Each `CALLS` dependency supports `required` (AND — step cannot complete without the API), `optional` (step completes with degraded/partial data), or `redundant` (OR — failover API provider), plus optional bridging of external APIs to egress firewalls, DNS, or networks so shared connectivity SPOFs are exposed.
- **Timed Events, Action-Triggered Events & Orchestration Platforms**: Model timed schedules (`schedule` / `timer` carrying declarative cadence, cron, or business-calendar metadata) and named events (`file_arrival`, `job_completion`, `record_event`, `domain_event`, `failure_event`) as first-class nodes with `EMITS` and `TRIGGERS` links. Schedules and events may optionally link to a shared scheduler or event-bus platform (`scheduler`, `event_bus` — e.g., Airflow, Control-M, EventBridge) to uncover orchestration SPOFs, while direct `Action -> TRIGGERS -> Action` shorthand remains supported when no intermediate event node is needed.
- **Natural Flow Relations with Explicit Dependency Polarity**: Express data, enrichment, and control edges in natural domain language (`READS`, `WRITES`, `CALLS`, `TRIGGERS`, `EMITS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, `EXECUTED_BY`) while the graph engine maps each relation's deterministic dependency polarity. All traversal queries use unambiguous directional concepts (**dependency / provenance sources** vs. **dependents / blast-radius impact**) rather than ambiguous "upstream/downstream" labels.
- **Criticality, Redundancy & Trigger-Condition Semantics**: Data inputs, enrichment API calls, and triggers carry explicit dependency criticality — defaulting to `required` (**AND**, so a multi-input `join`/`aggregate`, an enrichment step with required API lookups, or a triggered job breaks if *any* required dependency fails), while supporting `optional` (enrichment input or API lookup whose loss causes degradation) and `redundant` (**OR** failover source/API/path). Trigger links distinguish normal execution triggers (`on_success`, `on_arrival`, `scheduled`, `on_record`) from error-handling triggers (`on_failure`) so alerting or recovery handlers are not falsely classified as suffering an outage.
- **Standalone Authoring & Flexible Cross-Layer Bridging**: Data pipelines, platforms, callable APIs, and events can be captured independently without first modeling applications or infrastructure, and progressively bridged to `application`, `app_version`, `deployment`, or `infrastructure` nodes (`EXECUTED_BY`, `HOSTED_ON`, `RUNS_ON`, `ROUTES_THROUGH`, `RESOLVED_BY`) so runtime, library, and infrastructure outages propagate seamlessly into enterprise data flows and triggered actions.
- **Enterprise Domain & Independent Environment Scoping**: Support optional `domain` / system namespaces (e.g., `billing`, `sales`, `finance`, `crm`, `external`) and independent `environment` attributes (`dev`, `staging`, `uat`, `prod`) so identically named assets (e.g., `billing/daily_summary` in `dev` vs. `prod`, or `billing` vs. `sales`) never collide, environments remain independent failure domains, and shared cross-environment platforms (such as an external partner SFTP server, external API, or shared scheduler) can be explicitly analyzed for coupling.
- **Logical Current-State Identity**: Treat data assets, callable APIs, pipelines, and events as logical current-state entities carrying optional schema, format, or contract-version metadata; create separate nodes only when two contract versions genuinely coexist in production.
- **End-to-End Lineage & Feedback-Loop Visibility**: Traverse provenance sources and blast-radius impact deterministically across batch, streaming, API-enrichment, and event-triggered chains, safely terminating on cycles while explicitly flagging detected event/data feedback loops.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Unambiguous Dependency Polarity**: Every canonical relation has a single deterministic dependency direction (for `WRITES`, `EMITS`, and `TRIGGERS`, the target depends on the source; for `READS`, `CALLS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, and `EXECUTED_BY`, the source depends on the target), guaranteeing consistent provenance and blast-radius computation across all layers.
- **AND-by-Default Fan-In & Enrichment Semantics**: Multi-input processing steps (such as joins and aggregations), API-driven enrichment steps (`CALLS`), and triggered jobs default to `required` (**AND**) criticality on incoming data, API lookup, and trigger dependencies so losing any required source, called API, or trigger is classified as a break rather than redundant failover.
- **Failure-Trigger Isolation**: Edges marked `on_failure` represent error-handling or remediation activation and are excluded from normal outage propagation while remaining inspectable during lineage/control-flow review.
- **Namespace-Safe Idempotent Upsert**: Re-registering an existing data asset, platform, API endpoint, processing step, or event within the same `(domain/namespace, environment, kind, name)` updates metadata cleanly without creating duplicates that would fragment lineage or hide shared SPOFs.
- **Cycle-Safe Traversal with Feedback-Loop Reporting**: Mutually triggering actions or circular data/API feedback loops terminate deterministically within bounded traversal depth and explicitly report the detected cycle path(s) to the caller.
- **No Silent Orphan Deletion & Granular Edge Curation**: Deleting a data asset, hosting platform, callable API, processing step, or event that still has active dependents either requires explicit force/cascade confirmation or returns a clear conflict listing the impacted entities; operators can inspect exact edge attributes on any node and delete individual directed edges cleanly without removing endpoint nodes.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Empty / First-Run State** | Browse and lineage queries return empty structured collections with guidance rather than errors. |
| **Namespace Collision Across Domains** | Distinct domains (e.g., `billing` vs. `sales`) with identically named reports or APIs remain separate entities when qualified by domain; omitted domain uses the default namespace deterministically. |
| **Invalid Relation or Missing Endpoint** | Reject unknown relation types, invalid criticality/trigger-condition values, or links referencing non-existent nodes (unless registered atomically in a composite pipeline call) with actionable validation errors. |
| **Unbridged Data Nodes in Cross-Layer Queries** | Data nodes and external APIs without links to deployments or infrastructure still participate fully in data-layer lineage and impact queries, and cross-layer risk reports explicitly surface unbridged coverage gaps rather than reporting zero infrastructure risk. |
| **Cyclic Event or Data Feedback Loop** | Traversal terminates cleanly without hanging and includes an explicit `feedback_loops_detected` indicator with the cycle path(s). |
| **Database Unavailable** | Fail fast with a structured service-unavailable error; never silently drop pipeline writes or fabricate partial lineage. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **End-to-End Multi-Hop Lineage Accuracy** | 100% recall and precision across reference enterprise chains (timer -> batch export -> SFTP/object store -> ingest/split -> stream -> API-driven enrichment -> transform/aggregate/join -> report -> triggered action) | Automated integration & Robot Framework test suite |
| **AND vs. OR, Enrichment & Trigger-Condition Classification** | 100% accuracy distinguishing join breaks and required enrichment API failures (`total_outage`), optional enrichment API/data losses (`degraded`), failover source/API losses (`degraded`), and `on_failure` trigger exclusion | Automated unit & integration test suite |
| **Cross-Layer Outage Propagation** | 100% accurate propagation from a failed SFTP server, called internal/external API, scheduler, cluster, firewall, or shared crate through to every impacted report, stream, and triggered action | Automated end-to-end integration test suite |
| **Feedback-Loop Detection & Cycle Resilience** | 100% bounded termination with explicit cycle flagging on mutually triggering event or API loops | Unit & integration test suite |
| **Traversal Latency** | p95 < 500 ms for provenance and blast-radius queries on enterprise graphs up to 10,000 nodes / 50,000 edges | Performance / integration telemetry |

---

## 6. Explicit Non-Goals / Out of Scope

- Column-level or individual record-field lineage as first-class graph nodes in the initial release (schema/field notes may be stored in optional metadata).
- Real-time wall-clock schedule simulation, expected job-duration modeling, or automated SLA/cutoff breach time arithmetic in the initial release (schedule cadences and SLA windows are captured declaratively as metadata).
- Automated governance policy enforcement or PII/PCI/SOX data-classification compliance auditing workflows in the initial release.
- Live automated scraping/discovery agents against orchestrators (Airflow, Control-M), catalogs, Kafka clusters, or SFTP servers (operators, external adapters, and AI chat clients populate the graph via MCP).
- Temporal time-travel queries ("show enterprise lineage as of 6 months ago").

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**:
  - *Entity fragmentation*: Teams describing the same SFTP server, S3 bucket, or Kafka topic with inconsistent names can hide common-mode failure points. Mitigation: normalize canonical names, separate logical assets from shared hosting platforms, and provide search/browse tools before registration.
  - *Granularity bloat*: Modeling every transient temp file or micro-transform can overwhelm chat interactions. Mitigation: support compound processing nodes (multi-operation tags) and progressive refinement from coarse flows to detailed steps.
- **Key Trade-offs**:
  - *Natural relation directions vs. single raw edge direction*: Allowing natural sentences (`Job READS Table`, `Job WRITES Report`, `Schedule TRIGGERS Job`) adds a polarity mapping inside the traversal engine, but sharply reduces reversed-edge mistakes by humans and LLM chat clients.
  - *Logical current-state identity vs. versioned dataset nodes*: Avoiding mandatory dataset versioning prevents fractured lineage across schema tweaks while still allowing explicit separate nodes when two contract versions coexist in production.
- **Open Questions**:
  - None currently blocking specification derivation (all core modeling, polarity, criticality, bridging, scoping, versioning, and authoring decisions resolved during design review).

---

## 8. Cross-Repo & Sibling Domain Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Application & Version Dependency Graph** | Sibling domain (runtime/software bridge) | [Application Dependency Graph PRD](./application-dependency-graph-prd.md) |
| **Deployment & Infrastructure Topology Graph** | Sibling domain (compute/network/storage hosting bridge) | [Deployment Topology Graph PRD](./deployment-topology-graph-prd.md) |
| **Commonality & Common-Mode Failure Analysis** | Downstream analytical consumer | [Common-Mode Failure Analysis PRD](./common-mode-failure-analysis-prd.md) |
| **MCP HTTP Interface** | Upstream conversational transport | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
