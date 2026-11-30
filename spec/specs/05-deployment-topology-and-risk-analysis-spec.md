# Spec 05: Deployment Topology Graph & Common-Mode Failure Risk Analysis

**Status:** `draft`
**Derived From:**
* [Deployment & Infrastructure Topology Graph PRD](../prds/deployment-topology-graph-prd.md)
* [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Implement deployment & infrastructure topology modeling (`src/graph/topology.rs`), the cross-layer commonality, blast-radius, and common-mode failure / SPOF analysis engine (`src/analysis/`), and their corresponding MCP tools in `src/mcp/server.rs`.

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
  - `RUNS_ON` (`deployment -> pod | host | cluster`)
  - `SCHEDULED_ON` (`pod -> host`)
  - `MEMBER_OF` (`host -> cluster`)
  - `LOCATED_IN` (`cluster | network | host -> zone | region`)
  - `PART_OF` (`zone -> region`)
  - `PROVIDED_BY` (`region | dns | waf | load_balancer -> cloud_provider`)
  - `EXPOSED_VIA` (`deployment -> load_balancer | waf | dns`)
  - `PROTECTED_BY` (`deployment | load_balancer -> waf | filter | firewall`)
  - `ROUTES_THROUGH` (`deployment | pod | network -> firewall | filter | load_balancer | network`)
  - `ATTACHED_TO` (`pod | host | firewall | load_balancer -> network`)
  - `RESOLVED_BY` (`deployment | waf | load_balancer -> dns`)
  - `USES` (generic fallback dependency)
- **Redundancy Attribute on Edges**: Optional `redundancy` (`single` | `active-active` | `active-passive`).
- **Delete Safety**: Deleting an infrastructure node with incoming dependent edges returns `GraphError::HasDependents { canonical_key, dependent_count }` unless `force: true` is passed.

### 2. Common-Mode Failure & Blast-Radius Analysis Engine (`src/analysis/`)
- `src/analysis/error.rs`: `AnalysisError` (`thiserror::Error`) wrapping `GraphError` and `sqlx::Error`, plus `UnknownTargets(Vec<String>)`.
- `src/analysis/commonality.rs`:
  - `analyze_common_dependencies(app_names, layers, environment, max_depth)`:
    - Traverses downstream from each requested application (across `software`, `deployment`, and/or `infrastructure` layers) via cycle-safe PostgreSQL recursive CTE.
    - Intersects reachable nodes shared by `>= min_shared_count` (default `2`) applications.
    - Returns each shared node with `shared_by_apps`, `layer`, `node_kind`, and concrete shortest provenance paths per application.
- `src/analysis/blast_radius.rs`:
  - `simulate_failure_blast_radius(failed_node_keys: Vec<String>, max_depth)`:
    - Reverse-traverses upstream from the failed node(s) (e.g., `infra:waf:cloudflare-prod`, `infra:dns:route53`, `infra:zone:eu-west-1a`, or `dep:crates.io:openssl@3.0.12`).
    - Identifies every impacted `deployment` and `application` (`app_version`), classifies impact as:
      - `total_outage`: all paths for that application/deployment pass through the failed node(s) (or non-redundant single path).
      - `degraded`: the application has at least one surviving alternate/redundant deployment or path not touching the failed node(s).
    - Returns full provenance paths explaining *why* each application is affected.
- `src/analysis/spof.rs`:
  - `rank_common_mode_risks(environment: Option<String>, layers: Option<Vec<String>>, limit: usize)`:
    - Computes fan-in across all applications in scope for every non-application node.
    - Flags high-concentration single points of failure (multiple apps converging on one node without redundancy) and ranks them by `(impacted_app_count, lack_of_redundancy, layer_weight)`.
    - Reports coverage metadata (`total_apps_evaluated`, `apps_without_deployments`) so missing data is never mistaken for zero risk.

### 3. MCP Tools (`src/mcp/server.rs`)

| Tool Name | Request Struct | Required Fields | Optional Fields | Outcome |
| :--- | :--- | :--- | :--- | :--- |
| `deployment_register` | `DeploymentRegisterRequest` | `app_name: String`, `app_version: String`, `deployment_name: String` | `environment: Option<String>`, `metadata: Option<Value>`, `infrastructure_links: Option<Vec<InfraLinkInput>>` | Registers a deployment of an app version and (optionally) links it to infrastructure nodes in one ergonomic call. |
| `infra_upsert_node` | `InfraUpsertNodeRequest` | `node_kind: String`, `name: String` | `environment: Option<String>`, `metadata: Option<Value>` | Idempotently creates/updates an infrastructure node (pod, host, cluster, zone, region, cloud_provider, network, waf, filter, firewall, load_balancer, dns, custom). |
| `topology_link` | `TopologyLinkRequest` | `source_key: String`, `relation: String`, `target_key: String` | `redundancy: Option<String>`, `metadata: Option<Value>` | Creates/updates a directed topology edge between two existing nodes. |
| `infra_delete_node` | `InfraDeleteNodeRequest` | `canonical_key: String` | `force: Option<bool>` | Deletes an infrastructure node (rejects if dependents exist unless `force: true`). |
| `topology_browse` | `TopologyBrowseRequest` | — | `layer: Option<String>`, `node_kind: Option<String>`, `environment: Option<String>`, `q: Option<String>`, `limit: Option<usize>` | Lists deployment and infrastructure nodes matching filters. |
| `analyze_common_mode_failures` | `AnalyzeCommonModeRequest` | — | `app_names: Option<Vec<String>>`, `layers: Option<Vec<String>>`, `environment: Option<String>`, `min_shared_count: Option<usize>`, `max_depth: Option<u8>` | Finds shared software & infrastructure dependencies across apps with provenance paths. |
| `analyze_blast_radius` | `AnalyzeBlastRadiusRequest` | `failed_node_keys: Vec<String>` | `max_depth: Option<u8>` | Simulates failure of one or more components/crates/infra nodes and returns impacted apps (`total_outage` vs `degraded`) with paths. |
| `analyze_spof_risks` | `AnalyzeSpofRisksRequest` | — | `environment: Option<String>`, `layers: Option<Vec<String>>`, `limit: Option<usize>` | Ranks top common-mode failure / SPOF risks across the portfolio with coverage indicators. |

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests
1. **Multi-App Deployment Topology Fixture**:
   - Models `dependency-graph-mcp@0.1.0` and `graphrag@0.1.0` deployed across pods -> hosts -> clusters -> availability zones (`eu-west-1a`, `eu-west-1b`) -> region (`eu-west-1`) -> cloud provider (`aws`), plus shared `waf:cloudflare-prod`, `dns:route53`, `firewall:egress-fw-1`, and `load_balancer:prod-alb`.
   - One app is deployed in both `eu-west-1a` and `eu-west-1b` (`active-active`); the second app is only in `eu-west-1a` (`single`).
2. **Blast-Radius & Redundancy Tests**:
   - Failing `infra:zone:eu-west-1a` reports `degraded` for the multi-AZ app and `total_outage` for the single-AZ app.
   - Failing `infra:waf:cloudflare-prod` reports `total_outage` for both apps with exact provenance paths.
3. **Cross-Layer Commonality & SPOF Ranking Tests**:
   - `analyze_common_mode_failures` surfaces both shared Rust crates (`axum`, `sqlx`) and shared infrastructure (`cloudflare-prod`, `route53`, `eu-west-1`, `aws`).
   - `analyze_spof_risks` ranks shared non-redundant bottlenecks above redundant nodes and reports coverage metadata for apps lacking deployment links.
4. **Delete Guard Test**:
   - `infra_delete_node` without `force: true` fails with `HasDependents` when deployments still reference the node; succeeds with `force: true`.

### Verification Gate
- `make test` passes cleanly.
