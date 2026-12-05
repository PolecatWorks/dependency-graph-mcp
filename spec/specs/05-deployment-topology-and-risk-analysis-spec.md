# Spec 05: Deployment Topology Graph & Common-Mode Failure Risk Analysis

**Status:** `complete`
**Derived From:**
* [Deployment & Infrastructure Topology Graph PRD](../prds/deployment-topology-graph-prd.md)
* [Enterprise Data & Event Dependency Graph PRD](../prds/enterprise-data-flow-dependency-graph-prd.md)
* [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Implement deployment & infrastructure topology modeling (`src/graph/topology.rs`), the unified cross-layer lineage, commonality, blast-radius, and common-mode failure / SPOF analysis engine (`src/analysis/`), and their corresponding MCP tools in `src/mcp/server.rs`.

---

## Detailed Requirements & Contracts

### 1. Deployment & Infrastructure Taxonomy (`src/graph/topology.rs`)
- **First-Class Infrastructure Node Kinds** (plus `custom` with user label):
  - Compute / Orchestration: `pod`, `host`, `cluster`
  - Location / Cloud: `zone`, `region`, `cloud_provider`
  - Network / Edge / Security: `network`, `waf`, `filter`, `firewall`, `load_balancer`, `dns`
  - Extensible: `custom`
- **Canonical Topology Relations**:
  - `DEPLOYED_AS` (`app_version -> deployment`)
  - `RUNS_ON` (`deployment | data_platform | processing | event -> pod | host | cluster`)
  - `SCHEDULED_ON` (`pod -> host`)
  - `MEMBER_OF` (`host -> cluster`)
  - `LOCATED_IN` (`cluster | network | host -> zone | region`)
  - `PART_OF` (`zone -> region`)
  - `PROVIDED_BY` (`region | dns | waf | load_balancer -> cloud_provider`)
  - `EXPOSED_VIA` (`deployment | api_endpoint -> load_balancer | waf | dns`)
  - `PROTECTED_BY` (`deployment | load_balancer | api_endpoint -> waf | filter | firewall`)
  - `ROUTES_THROUGH` (`deployment | pod | network | external_service | data_platform -> firewall | filter | load_balancer | network`)
  - `ATTACHED_TO` (`pod | host | firewall | load_balancer -> network`)
  - `RESOLVED_BY` (`deployment | waf | load_balancer | external_service | data_platform -> dns`)
  - `USES` (generic fallback dependency)
- **Criticality & Redundancy Attributes on Edges**:
  - `criticality`: `required` (default, AND) | `optional` (degraded) | `redundant` (OR).
  - `redundancy`: optional `single` | `active-active` | `active-passive`. If `redundancy` is `active-active` or `active-passive` and `criticality` is omitted, `criticality` defaults to `redundant`.
- **Delete Safety**: Deleting an infrastructure node with active dependents (computed via canonical dependency polarity) returns `GraphError::HasDependents { canonical_key, dependent_count }` unless `force: true` is passed.

### 2. Unified Cross-Layer Lineage, Blast-Radius & CMF Analysis Engine (`src/analysis/`)
All traversals normalize edges using `EdgePolarity` (`src/graph/polarity.rs`) so natural data/event relations (`READS`, `WRITES`, `CALLS`, `TRIGGERS`, `EMITS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, `EXECUTED_BY`) and software/infrastructure relations participate in one deterministic dependency graph.

- `src/analysis/error.rs`: `AnalysisError` (`thiserror::Error`) wrapping `GraphError` and `sqlx::Error`, plus `UnknownTargets(Vec<String>)` and `InvalidDirection(String)`.
- `src/analysis/lineage.rs`:
  - `trace_lineage(node_key, direction: LineageDirection, layers, domains, environment, include_failure_triggers: bool, max_depth: u8)`:
    - `LineageDirection`: `Dependencies` (provenance sources / what `node_key` relies on), `Dependents` (downstream impact / what relies on `node_key`), or `Both`.
    - Traverses normalized dependency edges with cycle prevention (`visited_ids`) and `depth <= max_depth` (default `15`), returning nodes grouped by direction with hop depth, shortest provenance path, `truncated: bool`, and `feedback_loops: Vec<FeedbackLoop>` whenever a non-structural cycle is encountered (excluding the `DEPLOYED_AS` `app_version <-> deployment` bridge).
- `src/analysis/commonality.rs`:
  - `analyze_common_dependencies(app_names: Option<Vec<String>>, target_keys: Option<Vec<String>>, layers, domains, environment, min_shared_count, max_depth)`:
    - Accepts either `app_names` (resolving to `app:<name>`) and/or arbitrary `target_keys` (applications, deployments, reports, streams, jobs, or triggered actions) across any combination of the 6 layers (`software`, `deployment`, `infrastructure`, `data`, `processing`, `event`).
    - Intersects reachable dependency / provenance nodes shared by `>= min_shared_count` (default `2`) targets, returning `shared_by_targets`, `layer`, `node_kind`, `domain`, and concrete shortest provenance paths per target.
- `src/analysis/blast_radius.rs`:
  - `simulate_failure_blast_radius(failed_node_keys: Vec<String>, layers, domains, environment, max_depth)`:
    - Propagates failure forward along normalized `dependency -> dependent` edges starting from `failed_node_keys` (which may include crates, infra nodes, SFTP servers, brokers, schedulers, tables, callable APIs, or jobs).
    - **Failure-Trigger Isolation**: Edges with `trigger_condition == Some("on_failure")` do NOT propagate outage status; instead, their target nodes are collected in `activated_failure_handlers` with path evidence so operators see which alert/remediation actions trigger.
    - **AND vs. OR / Optional Evaluation**: Evaluates dependent node impact iteratively to fixed point (bounded by `max_depth`, cycle-safe with `feedback_loops` reporting):
      - `total_outage`: at least one `required` (AND) dependency is in `total_outage`, OR all members of a `redundant` (OR) dependency group (grouped by `metadata.redundancy_group`, or by relation+target kind / active `DEPLOYED_AS` siblings) are in `total_outage`.
      - `degraded`: no `required` dependency is in `total_outage`, and either an `optional` dependency is impacted, a `required` dependency is `degraded`, or a strict subset of a `redundant` (OR) group is impacted.
    - Handles `DEPLOYED_AS` dual bridge: software/crate failure on `app_version` marks its `deployment`(s) `total_outage` (propagating into bridged data jobs & APIs), while losing 1 of N active-active deployments marks `app_version` `degraded` and losing all marks it `total_outage`.
    - Returns impacted entities across all requested layers (`impacted_nodes`, `impacted_applications`, `activated_failure_handlers`, `feedback_loops`, `truncated`) with provenance paths.
- `src/analysis/spof.rs`:
  - `rank_common_mode_risks(environment, layers, domains, limit)`:
    - Computes dependent fan-in across all target entities (applications, reports, streams, triggered actions) in scope for every shared node (crates, infra, storage/streaming platforms, callable APIs, schedulers).
    - Flags high-concentration SPOFs where dependents converge via `required` (non-redundant) paths, ranking by `(total_outage_dependent_count, lack_of_redundancy, layer_weight)`.
    - Reports explicit coverage metadata: `total_apps_evaluated`, `apps_without_deployments`, `total_data_platforms_and_jobs_evaluated`, `data_nodes_without_runtime_or_infra_bridge`.

### 3. MCP Tools (`src/mcp/server.rs`)

| Tool Name | Request Struct | Required Fields | Optional Fields | Outcome |
| :--- | :--- | :--- | :--- | :--- |
| `deployment_register` | `DeploymentRegisterRequest` | `app_name: String`, `app_version: String`, `deployment_name: String` | `environment: Option<String>`, `metadata: Option<Value>`, `infrastructure_links: Option<Vec<InfraLinkInput>>` | Registers a deployment of an app version and (optionally) links it to infrastructure nodes in one ergonomic call. |
| `infra_upsert_node` | `InfraUpsertNodeRequest` | `node_kind: String`, `name: String` | `environment: Option<String>`, `metadata: Option<Value>` | Idempotently creates/updates an infrastructure node (`pod`, `host`, `cluster`, `zone`, `region`, `cloud_provider`, `network`, `waf`, `filter`, `firewall`, `load_balancer`, `dns`, `custom`). |
| `topology_link` | `TopologyLinkRequest` | `source_key: String`, `relation: String`, `target_key: String` | `criticality: Option<String>`, `redundancy: Option<String>`, `metadata: Option<Value>` | Creates/updates a directed topology edge between two existing nodes. |
| `infra_delete_node` | `InfraDeleteNodeRequest` | `canonical_key: String` | `force: Option<bool>` | Deletes an infrastructure node (rejects if dependents exist unless `force: true`). |
| `topology_browse` | `TopologyBrowseRequest` | — | `layer: Option<String>`, `node_kind: Option<String>`, `environment: Option<String>`, `q: Option<String>`, `limit: Option<usize>` | Lists deployment and infrastructure nodes matching filters. |
| `analyze_lineage` | `AnalyzeLineageRequest` | `node_key: String` | `direction: Option<String>` (`dependencies` \| `dependents` \| `both`, default `both`), `layers: Option<Vec<String>>`, `domains: Option<Vec<String>>`, `environment: Option<String>`, `include_failure_triggers: Option<bool>`, `max_depth: Option<u8>` | Traces polarity-normalized provenance sources and/or dependent impact across all layers, flagging any detected feedback loops. |
| `analyze_common_mode_failures` | `AnalyzeCommonModeRequest` | — | `app_names: Option<Vec<String>>`, `target_keys: Option<Vec<String>>`, `layers: Option<Vec<String>>`, `domains: Option<Vec<String>>`, `environment: Option<String>`, `min_shared_count: Option<usize>`, `max_depth: Option<u8>` | Finds shared software, infrastructure, data-platform, API, and scheduler dependencies across apps or data/action targets with provenance paths. |
| `analyze_blast_radius` | `AnalyzeBlastRadiusRequest` | `failed_node_keys: Vec<String>` | `layers: Option<Vec<String>>`, `domains: Option<Vec<String>>`, `environment: Option<String>`, `max_depth: Option<u8>` | Simulates failure of one or more nodes across any layer and classifies impacted entities (`total_outage` vs `degraded`), listing `activated_failure_handlers` and `feedback_loops`. |
| `analyze_spof_risks` | `AnalyzeSpofRisksRequest` | — | `environment: Option<String>`, `layers: Option<Vec<String>>`, `domains: Option<Vec<String>>`, `limit: Option<usize>` | Ranks top common-mode failure / SPOF risks across software, infrastructure, and enterprise data/event layers with coverage indicators. |

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests
1. **Multi-App Deployment Topology Fixture**:
   - Models `dependency-graph-mcp@0.1.0` and `graphrag@0.1.0` deployed across pods -> hosts -> clusters -> availability zones (`eu-west-1a`, `eu-west-1b`) -> region (`eu-west-1`) -> cloud provider (`aws`), plus shared `waf:cloudflare-prod`, `dns:route53`, `firewall:egress-fw-1`, and `load_balancer:prod-alb`.
   - One app is deployed in both `eu-west-1a` and `eu-west-1b` (`active-active`); the second app is only in `eu-west-1a` (`single`).
2. **Blast-Radius, AND/OR & Redundancy Tests**:
   - Failing `infra:zone:eu-west-1a` reports `degraded` for the multi-AZ app and `total_outage` for the single-AZ app.
   - Failing `infra:waf:cloudflare-prod` reports `total_outage` for both apps with exact provenance paths.
   - Unit tests for the AND/OR/optional/`on_failure` evaluator verify:
     - Losing 1 of 2 `required` inputs on a `join` node → `total_outage`.
     - Losing an `optional` `CALLS` API edge on an `enrich` node → `degraded`.
     - Losing 1 of 2 `redundant` failover providers → `degraded`; losing both → `total_outage`.
     - `on_failure` trigger target is excluded from `impacted_nodes` and reported in `activated_failure_handlers`.
     - `DEPLOYED_AS` dual propagation: failing a crate on `app_version` marks its `deployment` `total_outage`.
3. **Lineage & Feedback-Loop Tests**:
   - `analyze_lineage` traverses both `dependencies` and `dependents` across `READS`/`WRITES`/`CALLS`/`TRIGGERS`/`EMITS` with correct polarity.
   - Mutually triggering cycle terminates cleanly and populates `feedback_loops`.
4. **Cross-Layer Commonality & SPOF Ranking Tests**:
   - `analyze_common_mode_failures` surfaces both shared Rust crates (`axum`, `sqlx`) and shared infrastructure (`cloudflare-prod`, `route53`, `eu-west-1`, `aws`).
   - `analyze_spof_risks` ranks shared non-redundant bottlenecks above redundant nodes and reports both `apps_without_deployments` and `data_nodes_without_runtime_or_infra_bridge`.
5. **Delete Guard Test**:
   - `infra_delete_node` without `force: true` fails with `HasDependents` when deployments or bridged data platforms still reference the node; succeeds with `force: true`.

### Verification Gate
- `make test` passes cleanly.
