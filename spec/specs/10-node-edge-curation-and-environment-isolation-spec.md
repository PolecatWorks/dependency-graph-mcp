# Spec 10: Node/Edge Inspection, Single-Edge Deletion & Independent Environment Isolation / Coupling Analysis

**Status:** `complete`
**Derived From:**
* [Deployment & Infrastructure Topology Graph PRD](../prds/deployment-topology-graph-prd.md)
* [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)
* [Enterprise Data & Event Dependency Graph PRD](../prds/enterprise-data-flow-dependency-graph-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Close the primary curation and multi-environment modeling gaps in the unified 6-layer dependency graph:
1. **Single-Node & Single-Edge Inspection (`node_get`, `edge_get`)**: Inspect any node's metadata and immediate incoming/outgoing edges with full stored relationship attributes (`relation`, `dependency_polarity`, `criticality`, `redundancy`, `redundancy_group`, `trigger_condition`, `dependency_scope`, `metadata`, timestamps), or inspect a single directed edge `(source_key, relation, target_key)`.
2. **Single-Edge Deletion (`edge_delete`)**: Delete a specific directed edge `(source_key, relation, target_key)` cleanly without deleting either endpoint node, failing fast with `GraphError::EdgeNotFound` if the edge does not exist.
3. **Environment-Scoped Infrastructure Canonical Keys**: Scope environment-dedicated infrastructure keys as `infra:<node_kind>:<environment>:<name>` while preserving global/shared infrastructure keys as `infra:<node_kind>:<name>` (when `environment` is omitted / `shared: true`), preventing silent `dev`/`prod` collisions on shared logical names like `egress-fw` or `k8s-main`.
4. **First-Class `redundancy_group` Parameter**: Expose optional `redundancy_group` on `InfraLinkInput`, `TopologyLinkRequest`, `DataflowLinkRequest`, and `PipelineLinkSpec` so independent failover pairs of the same `(relation, node_kind)` never accidentally collapse into one OR group.
5. **Environment-Independent `DEPLOYED_AS` Redundancy & Blast-Radius Isolation**: Group `DEPLOYED_AS` sibling deployments per `(app_version_id, environment)` so a healthy `dev` or `staging` deployment never masks a `prod` outage as `degraded`, scope `DEPLOYED_AS` availability rollups when an `environment` filter is passed, and surface `impacted_environments` on blast-radius results.
6. **Cross-Environment Coupling & Boundary-Crossing Analysis (`analyze_environment_coupling`)**: Compare two or more environments (or auto-discover all modeled environments) to report both **shared cross-environment dependencies** (runtime infrastructure, storage/streaming platforms, callable APIs, schedulers, and optionally software libraries) and **direct/transitive environment boundary crossings** (e.g., `prod` depending on a `dev`/`staging` node) with concrete provenance paths.

---

## Architecture & Data Flow

```mermaid
flowchart TD
    subgraph Environments["Independent Environments"]
        ProdDep["deployment:billing-prod\n(env: prod)"]
        DevDep["deployment:billing-dev\n(env: dev)"]
        ProdFW["infra:firewall:prod:egress-fw\n(env: prod)"]
        DevFW["infra:firewall:dev:egress-fw\n(env: dev)"]
    end

    subgraph Shared["Shared / Global Dependencies"]
        SharedWAF["infra:waf:cloudflare-global\n(env: null / shared)"]
        SharedSFTP["data:sftp_server:default:default:partner-sftp\n(shared platform)"]
    end

    AppVer["app_version:billing@1.0.0"]
    AppVer -->|"DEPLOYED_AS\n(group: deployed_as:prod)"| ProdDep
    AppVer -->|"DEPLOYED_AS\n(group: deployed_as:dev)"| DevDep

    ProdDep -->|ROUTES_THROUGH| ProdFW
    DevDep -->|ROUTES_THROUGH| DevFW
    ProdDep -->|PROTECTED_BY| SharedWAF
    DevDep -->|PROTECTED_BY| SharedWAF
    ProdDep -.->|"Boundary Crossing\n(accidental leak)"| DevFW
    ProdDep -->|STORED_IN| SharedSFTP
    DevDep -->|STORED_IN| SharedSFTP
```

---

## Detailed Engineering Specification

### 1. Canonical Key Scoping (`src/graph/keys.rs`, `src/graph/topology.rs`)
- Update `infra_key`:
  ```rust
  pub fn infra_key(
      node_kind: &str,
      environment: Option<&str>,
      name: &str,
  ) -> Result<String, GraphError>
  ```
  - When `environment` is `None`: returns `infra:<kind>:<name>` (global / shared across environments, e.g., `infra:waf:cloudflare-global`, `infra:cloud_provider:aws`).
  - When `environment` is `Some(env)`: normalizes `env` and returns `infra:<kind>:<env>:<name>` (environment-dedicated, e.g., `infra:firewall:prod:egress-fw`, `infra:firewall:dev:egress-fw`).
- Update `InfraLinkInput` (`src/graph/topology.rs`) used inside `deployment_register`:
  - Add optional `environment: Option<String>`, `shared: Option<bool>`, and `redundancy_group: Option<String>`.
  - Target environment resolution for each inline `InfraLinkInput`:
    - If `link.shared == Some(true)` → target environment is `None` → global key `infra:<kind>:<name>`.
    - Else if `link.environment.is_some()` → target environment is `link.environment` → `infra:<kind>:<link_env>:<name>`.
    - Else → inherits the deployment's `environment` (`env_norm`), producing `infra:<kind>:<dep_env>:<name>` (or `infra:<kind>:<name>` if the deployment has no environment).
- Update `TopologyLinkRequest`, `DataflowLinkRequest`, and `PipelineLinkSpec` to accept optional `redundancy_group: Option<String>`:
  - If provided and non-blank after trimming, persisted into `graph_edges.metadata["redundancy_group"]` (alongside any user-provided metadata) so `GraphSnapshot::load` and `EdgeDetailRecord` read it consistently without requiring a destructive SQL schema migration.
- Update `GraphError` (`src/graph/error.rs`):
  - Add `EdgeNotFound { source_key: String, relation: String, target_key: String }`.

### 2. Node & Edge Curation Repository (`src/graph/curation.rs`, exported from `src/graph/mod.rs`)
- **Types (all deriving `Serialize`/`Deserialize` + `schemars::JsonSchema`)**:
  - `EdgeDirectionFilter`: `#[serde(rename_all = "snake_case")] enum { All, Incoming, Outgoing }` (default `All`).
  - `NodeDetailRecord`:
    ```rust
    pub struct NodeDetailRecord {
        pub canonical_key: String,
        pub layer: String,
        pub node_kind: String,
        pub name: String,
        pub domain: Option<String>,
        pub version: Option<String>,
        pub ecosystem: Option<String>,
        pub environment: Option<String>,
        pub metadata: Value,
        pub created_at: DateTime<Utc>,
        pub updated_at: DateTime<Utc>,
    }
    ```
  - `EdgeDetailRecord`:
    ```rust
    pub struct EdgeDetailRecord {
        pub source_key: String,
        pub target_key: String,
        pub relation: String,
        pub dependency_polarity: String,
        pub criticality: String,
        pub redundancy: Option<String>,
        pub redundancy_group: Option<String>,
        pub trigger_condition: Option<String>,
        pub dependency_scope: Option<String>,
        pub metadata: Value,
        pub created_at: DateTime<Utc>,
        pub updated_at: DateTime<Utc>,
    }
    ```
  - `NodeGetRequest { canonical_key: String, direction: Option<EdgeDirectionFilter>, relation: Option<String> }`
  - `NodeGetResult { node: NodeDetailRecord, outgoing_edges: Vec<EdgeDetailRecord>, incoming_edges: Vec<EdgeDetailRecord> }`
  - `EdgeGetRequest { source_key: String, relation: String, target_key: String }`
  - `EdgeDeleteRequest { source_key: String, relation: String, target_key: String }`
  - `EdgeDeleteResult { deleted: bool, source_key: String, relation: String, target_key: String }`
- **Functions**:
  - `get_node_with_edges(pool: &PgPool, req: NodeGetRequest) -> Result<NodeGetResult, GraphError>`:
    - Trims & validates `canonical_key`; validates optional `relation` via `polarity_for_relation`.
    - Loads node row (`NodeNotFound` if missing).
    - Queries outgoing (`e.source_id = $1`) and/or incoming (`e.target_id = $1`) edges joined to `graph_nodes` for canonical keys, ordered deterministically by `(relation, peer_key)`.
  - `get_edge(pool: &PgPool, req: EdgeGetRequest) -> Result<EdgeDetailRecord, GraphError>`:
    - Validates `source_key`, `target_key`, and canonical `relation`.
    - Returns `NodeNotFound` if either endpoint node does not exist; returns `EdgeNotFound` if no matching edge row exists.
  - `delete_edge(pool: &PgPool, req: EdgeDeleteRequest) -> Result<EdgeDeleteResult, GraphError>`:
    - Validates `source_key`, `target_key`, and canonical `relation`.
    - Verifies both endpoint nodes exist (`NodeNotFound` if missing).
    - Executes `DELETE FROM graph_edges WHERE source_id = $1 AND target_id = $2 AND relation = $3`.
    - If `rows_affected() == 0`, returns `Err(GraphError::EdgeNotFound { ... })`. Never deletes either endpoint node.

### 3. Environment-Independent Redundancy & Blast-Radius Semantics (`src/analysis/graph_view.rs`, `src/analysis/blast_radius.rs`, `src/analysis/spof.rs`)
- **Environment-Grouped `DEPLOYED_AS` Redundancy (`GraphSnapshot::load`)**:
  - Replace global `deployments_per_app_version: HashMap<Uuid, usize>` with per-environment counts `deployments_per_app_version_env: HashMap<(Uuid, String), usize>` where the environment bucket is `deployment_node.environment.as_deref().unwrap_or("default")`.
  - Add `deployment_env: Option<String>` on `NormalizedGraphEdge` (populated on `DEPLOYED_AS` availability-rollup edges).
  - For each availability-rollup `DEPLOYED_AS` edge (`app_version` depends on `deployment`):
    - `group = format!("deployed_as:{env_bucket}")`.
    - If `deployments_per_app_version_env[&(app_version_id, env_bucket)] > 1` → `(EdgeCriticality::Redundant, group)`.
    - Else (`== 1`) → `(EdgeCriticality::Required, group)`.
  - **Result**:
    - 2 `prod` deployments + 1 `dev` deployment of `app@1.0.0`:
      - Losing 1 `prod` deployment → `degraded` (`1/2` in `deployed_as:prod`).
      - Losing both `prod` deployments → `total_outage` (`2/2` in `deployed_as:prod`), regardless of healthy `dev`.
      - Losing the sole `dev` deployment → `total_outage` in `dev` (`1/1` in `deployed_as:dev`), leaving `prod` deployments untouched.
- **Environment-Filtered Blast-Radius Rollup (`evaluate_blast_radius`)**:
  - When `environment: Some(env_filter)` is supplied to `evaluate_blast_radius`:
    - Availability rollup across `DEPLOYED_AS` edges ignores deployments whose `deployment_env` does not match `env_filter`. Thus a `dev`-only failure does not claim a `prod` outage on `app:<name>`, and `analyze_spof_risks(environment: "prod")` does not misattribute `dev`-only infrastructure failures to `prod`.
  - Add `impacted_environments: Vec<String>` (sorted, deduplicated non-null environments across failed + impacted nodes) to `AnalyzeBlastRadiusResult`.

### 4. Cross-Environment Coupling & Boundary-Crossing Analysis (`src/analysis/env_coupling.rs`)
- **Request (`AnalyzeEnvironmentCouplingRequest`)**:
  - `environments: Option<Vec<String>>`: Environments to compare (normalized lowercase). When omitted/empty, auto-discovers all distinct non-null `environment` values across `graph_nodes` (sorted).
  - `layers: Option<Vec<String>>`: Optional explicit layer filter on reported shared dependencies.
  - `include_software: Option<bool>`: Defaults to `false`. When `layers` is `None` and `include_software` is `false`, defaults shared-dependency reporting to runtime/operational layers (`deployment`, `infrastructure`, `data`, `processing`, `event`); when `include_software == Some(true)`, includes `software` as well.
  - `domains: Option<Vec<String>>`: Optional domain filter on environment workload roots.
  - `max_depth: Option<u8>`: Traversal depth cap (default `15`).
- **Response (`AnalyzeEnvironmentCouplingResult`)**:
  - `environments_evaluated: Vec<String>`
  - `shared_dependencies: Vec<CrossEnvironmentSharedDependency>`:
    - `canonical_key`, `layer`, `node_kind`, `name`, `domain`, `environment`
    - `shared_by_environments: Vec<String>` (≥ 2 distinct evaluated environments)
    - `environment_provenance: Vec<EnvironmentProvenance>` (`environment`, `root_key`, `hop_depth`, `path`)
  - `boundary_crossings: Vec<EnvironmentBoundaryCrossing>`:
    - `source_environment`, `source_key`, `target_environment`, `target_key`, `target_layer`, `target_node_kind`, `crossing_type` (`"direct"` | `"transitive"`), `hop_depth`, `path`
  - `isolated: bool` (`shared_dependencies.is_empty() && boundary_crossings.is_empty()`)
  - `truncated: bool`
- **Algorithm**:
  1. Load `GraphSnapshot`. Resolve `environments_evaluated` (if fewer than 2 environments exist, return empty `shared_dependencies` and `boundary_crossings` with `isolated: true`).
  2. For each evaluated environment `E`, collect all environment-scoped workload nodes (`node.environment == Some(E)` matching optional `domains` filter).
  3. From each workload root `R` in environment `E`, traverse dependencies (`traverse_from(snapshot, R.id, true, false, max_depth)`):
     - **Shared dependencies**: Record every reached dependency `D` (matching layer filter) with shortest path from `E`. Any `D` reached by ≥ 2 distinct evaluated environments is emitted in `shared_dependencies` (sorted by descending `shared_by_environments.len()`, then `canonical_key`).
     - **Boundary crossings**: Whenever a reached dependency `D` has `D.environment == Some(E2)` where `E2 != E`, emit an `EnvironmentBoundaryCrossing` (`crossing_type = "direct"` if `hop_depth == 1`, else `"transitive"`), deduplicated by `(E, R, E2, D)` keeping the shortest path.

### 5. MCP Tools, Prompts & Resources Updates (`src/mcp/`)
- Register 4 new strongly-typed `rmcp` tools on `DependencyGraphMcpServer` (21 existing + 4 new = **25 MCP tools**):
  1. `node_get` (`read_only_hint = true`, `idempotent_hint = true`) → `Result<Json<NodeGetResult>, McpToolError>`
  2. `edge_get` (`read_only_hint = true`, `idempotent_hint = true`) → `Result<Json<EdgeDetailRecord>, McpToolError>`
  3. `edge_delete` (`destructive_hint = true`, `read_only_hint = false`) → `Result<Json<EdgeDeleteResult>, McpToolError>`
  4. `analyze_environment_coupling` (`read_only_hint = true`, `idempotent_hint = true`) → `Result<Json<AnalyzeEnvironmentCouplingResult>, McpToolError>`
- Add a 5th guided prompt in `src/mcp/prompts.rs`:
  - `audit_environment_isolation` (optional args: `environments`, `include_software`, `domain`) — guides assistants to run `analyze_environment_coupling`, inspect shared runtime/data/API/scheduler dependencies and boundary crossings with `node_get`/`edge_get`, verify blast-radius isolation with `analyze_blast_radius`, and recommend decoupling steps (or clean up accidental links with `edge_delete`).
- Update `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy` in `src/mcp/resources.rs` to reflect `infra:<node_kind>:<env>:<name>` (dedicated) vs. `infra:<node_kind>:<name>` (shared/global), `redundancy_group`, `node_get`/`edge_get`/`edge_delete`, and `analyze_environment_coupling`.

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests
1. **`src/graph/keys.rs`**:
   - `infra_key("firewall", Some("prod"), "egress-fw")` → `"infra:firewall:prod:egress-fw"`.
   - `infra_key("firewall", Some("dev"), "egress-fw")` → `"infra:firewall:dev:egress-fw"` (distinct from `prod`!).
   - `infra_key("waf", None, "cloudflare-global")` → `"infra:waf:cloudflare-global"` (global/shared).
2. **`src/graph/curation.rs`**:
   - `node_get` returns full node metadata + incoming/outgoing edges with `criticality`, `redundancy`, `redundancy_group`, `trigger_condition`, `dependency_scope`, `dependency_polarity`, and honors `direction` and `relation` filters.
   - `edge_get` returns exact `EdgeDetailRecord` and fails with `EdgeNotFound` / `NodeNotFound` when missing.
   - `edge_delete` removes only the targeted edge (both endpoint nodes remain intact and `node_get` confirms edge removal), and a second `edge_delete` returns `EdgeNotFound`.
3. **`src/analysis/` (`blast_radius`, `spof`, `env_coupling`)**:
   - **Cross-env `DEPLOYED_AS` independence**: `app@1.0.0` deployed once in `prod` and once in `dev` — failing the sole `prod` deployment yields `total_outage` (NOT `degraded`!), and failing the `dev` deployment with `environment: Some("prod")` does NOT report `prod` impact on `app`.
   - **Same-env redundancy + independent `redundancy_group`**: 2 `prod` deployments degrade on 1 failure and total-outage on both (even while `dev` stays healthy); two separate `redundancy_group` API failover pairs on an enrichment step evaluate independently.
   - **Cross-environment coupling**:
     - `dev` and `prod` deployments/pipelines sharing `infra:waf:cloudflare-global` and a shared SFTP server → `analyze_environment_coupling` reports both under `shared_dependencies` with per-env provenance paths and excludes shared Rust crates by default (`include_software: false`), including them when `include_software: true`.
     - A `prod` job or deployment linked to a `dev`-scoped firewall/API → reported under `boundary_crossings` with `crossing_type` (`direct` / `transitive`) and provenance path, setting `isolated: false`.
     - After calling `edge_delete` on the accidental boundary link and decoupling shared infra, `analyze_environment_coupling` returns `isolated: true`.
4. **`src/mcp/` & `src/routes.rs`**:
   - Tool count asserts `25` tools (all with valid `inputSchema`, `outputSchema` on object tools, and `annotations`); prompt count asserts `5` prompts.
   - HTTP tests verify `node_get`, `edge_get`, `edge_delete`, and `analyze_environment_coupling` end-to-end over `StreamableHttpService`.

### Robot Framework Integration Tests (`make test-robot`)
- Update Suite `02` (`tools/list` count `25`), Suite `03` (updated `infra:<kind>:<env>:<name>` keys), and Suite `05` (`prompts/list` count `5`).
- Add **Suite `06` (`integration-tests/tests/06_edge_curation_and_env_isolation.robot`)**:
  - Registers `dev` and `prod` topologies & pipelines sharing a global WAF + SFTP server, plus an accidental `prod -> dev` link.
  - Verifies `node_get` and `edge_get` inspect exact edge attributes.
  - Verifies `analyze_blast_radius` treats `prod` and `dev` as independent (losing sole `prod` deployment → `total_outage` despite healthy `dev`).
  - Verifies `analyze_environment_coupling` detects both shared dependencies and the `prod -> dev` boundary crossing (`isolated == False`).
  - Calls `edge_delete` to sever the accidental `prod -> dev` link without deleting nodes, confirms `edge_get` returns error and `boundary_crossings` becomes empty, and cleans up all fixtures in `[Teardown]`.

### Verification Gate
- `cargo clippy --manifest-path dependency-graph-container/Cargo.toml --all-targets -- -D warnings` — 0 warnings, 0 errors.
- `make test` — 100% pass.
- `make test-robot` — 100% pass across all 6 suites against live binary (`:8080` + `:8079` + PostgreSQL).
- `helm lint` — 0 failures.
