# Spec 08: MCP Prompts & Reference/Summary Resources

**Status:** `complete`
**Derived From:**
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)
* [Enterprise Data & Event Dependency Graph PRD](../prds/enterprise-data-flow-dependency-graph-prd.md)
* [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)

## Objective
Extend the stateless MCP HTTP JSON-RPC 2.0 server (`src/mcp/`) to advertise and serve **MCP Prompts** (`prompts/list`, `prompts/get`) and **MCP Resources** (`resources/list`, `resources/read`) alongside the existing 21 MCP tools (keeping all read, browse, and analysis operations as model-controlled MCP tools). Provide guided multi-step workflow prompts, static single-source-of-truth reference resources, and a live read-only graph inventory summary resource.

---

## Detailed Requirements & Contracts

### 1. JSON-RPC 2.0 Capabilities & Dispatch (`src/mcp/rpc.rs`)
- `initialize` returns capabilities advertising all three MCP primitives:
  ```json
  "capabilities": {
    "tools": {},
    "prompts": {},
    "resources": {}
  }
  ```
- New JSON-RPC 2.0 methods:
  - `prompts/list`: Returns `{ "prompts": [...] }` with `name`, `description`, and `arguments` (`name`, `description`, `required`).
  - `prompts/get`:
    - Missing `params.name` → JSON-RPC error `-32602` (`Invalid params: missing 'params.name'`).
    - Unknown prompt name or missing required argument → JSON-RPC error `-32602` with actionable message.
    - Success → `{ "description": "...", "messages": [{ "role": "user", "content": { "type": "text", "text": "..." } }] }`.
  - `resources/list`: Returns `{ "resources": [...] }` with `uri`, `name`, `description`, and `mimeType`.
  - `resources/read`:
    - Missing `params.uri` → JSON-RPC error `-32602` (`Invalid params: missing 'params.uri'`).
    - Unknown resource URI → JSON-RPC error `-32002` (`Resource not found: '...'`).
    - Database failure on live summary resource → JSON-RPC error `-32603` (`Internal error: ...`); static reference resources remain readable regardless of DB health.
    - Success → `{ "contents": [{ "uri": "...", "mimeType": "...", "text": "..." }] }`.
- Sync `mcp.instructions` across `dependency-graph-container/config.yaml`, `charts/dependency-graph-mcp/configs/config.yaml`, and `McpConfig::default()` to reference the available prompts and modeling resources.

### 2. Typed Error Extensions (`src/mcp/mod.rs`)
Add to `McpError` (`thiserror::Error`):
- `PromptNotFound(String)`
- `MissingPromptArgument { prompt: String, argument: String }`
- `ResourceNotFound(String)`
- `Database(#[from] sqlx::Error)`

### 3. Guided MCP Prompts Catalog (`src/mcp/prompts.rs`)
| Prompt Name | Required Args | Optional Args | Purpose |
| :--- | :--- | :--- | :--- |
| `model_enterprise_pipeline` | — | `domain`, `environment` | Guides the assistant to consult `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy`, browse existing nodes (`dataflow_browse`, `topology_browse`, `app_browse`) to prevent duplicates, capture data assets, hosting platforms, processing/enrichment steps (`CALLS` required vs. optional vs. redundant), schedules/events (`on_success`/`on_arrival`/`scheduled` vs. `on_failure`), and cross-layer bridges, then commit atomically via `dataflow_register_pipeline`. |
| `investigate_outage_blast_radius` | `failed_component` | `environment` | Guides the assistant to resolve the canonical key of `failed_component`, execute `analyze_blast_radius` and `analyze_lineage`, separate `total_outage` from `degraded`, call out `activated_failure_handlers`, highlight any `feedback_loops`, and summarize concrete provenance paths. |
| `audit_spof_and_common_mode_risks` | — | `environment`, `domain`, `targets` | Guides the assistant to inspect `depgraph://graph/summary`, invoke `analyze_spof_risks` and `analyze_common_mode_failures`, rank non-redundant shared bottlenecks across crates, infrastructure, storage/streaming platforms, callable APIs, and schedulers, and report unmodeled coverage gaps. |
| `register_application_and_topology` | `app_name` | `app_version`, `environment` | Guides the assistant to register software dependencies (`app_register_dependencies`, `dependency_register_transitive`), reuse existing infrastructure nodes (`topology_browse`), register deployments (`deployment_register`, `topology_link`) with explicit redundancy/criticality, and verify with `app_get_dependencies` and `analyze_lineage`. |

### 4. Self-Served MCP Resources Catalog (`src/mcp/resources.rs`)
| Resource URI | MIME Type | Backing | Contents |
| :--- | :--- | :--- | :--- |
| `depgraph://docs/modeling-guide` | `text/markdown` | Static | 6-layer architecture overview, fixed-position canonical key conventions, dependency-polarity table (`SourceDependsOnTarget`, `TargetDependsOnSource`, `DeploymentBridge`), AND/OR/optional/`on_failure` rules, API-driven enrichment pattern, and browse-before-create deduplication checklist. |
| `depgraph://docs/taxonomy` | `application/json` | Static (generated from canonical Rust constants) | Authoritative machine-readable JSON generated directly from `ALL_LAYERS`, `INFRA_NODE_KINDS`, `DATA_NODE_KINDS`, `PROCESSING_NODE_KINDS`, `EVENT_NODE_KINDS`, `ALL_CANONICAL_RELATIONS`, `polarity_for_relation`, delivery modes, criticality levels, and trigger conditions. |
| `depgraph://docs/examples/enterprise-pipeline` | `application/json` | Static | Valid worked `dataflow_register_pipeline` JSON payload illustrating Billing + Sales batch exports, SFTP/S3 platforms, ingest+split Kafka stream, API-driven enrichment (required internal API + optional external API), AND-join, report, timed Airflow schedule, and `on_success`/`on_failure` events. |
| `depgraph://graph/summary` | `application/json` | Live PostgreSQL | Read-only inventory snapshot: `{ total_nodes, total_edges, counts_by_layer, counts_by_domain, counts_by_environment, registered_applications }`. Returns zero counts cleanly on an empty graph. |

---

## Test Strategy (TDD)

### Unit Tests (`src/mcp/prompts.rs`, `src/mcp/resources.rs`)
1. `list_prompts()` returns all 4 prompts with accurate required/optional argument metadata.
2. `get_prompt()` renders parameterized instructions for all 4 prompts, rejects missing required arguments (`investigate_outage_blast_radius` without `failed_component`, `register_application_and_topology` without `app_name`) with `McpError::MissingPromptArgument`, and rejects unknown prompt names with `McpError::PromptNotFound`.
3. `list_resources()` returns all 4 resources with valid URIs and MIME types.
4. `depgraph://docs/taxonomy` JSON matches 100% of `ALL_LAYERS`, `INFRA_NODE_KINDS`, `DATA_NODE_KINDS`, `PROCESSING_NODE_KINDS`, `EVENT_NODE_KINDS`, and `ALL_CANONICAL_RELATIONS` + polarities.
5. `depgraph://docs/examples/enterprise-pipeline` deserializes cleanly into `DataflowRegisterPipelineRequest` (proving the served example is always schema-valid!).
6. Unknown URI returns `McpError::ResourceNotFound`.

### PostgreSQL & Router Integration Tests (`src/routes.rs`, `src/mcp/resources.rs`)
1. `initialize` advertises `tools`, `prompts`, and `resources` capabilities.
2. `POST /api/dependency-graph/v1/mcp` handles `prompts/list`, `prompts/get` (valid + missing arg `-32602` + unknown `-32602`), `resources/list`, and `resources/read` (all 3 static resources + live `depgraph://graph/summary` on empty & populated graphs + unknown URI `-32002`).

### Robot Framework Integration Tests (`integration-tests/tests/05_mcp_prompts_and_resources.robot`)
1. Verifies `initialize` advertises `prompts` and `resources`, `prompts/list` returns 4 prompts, `prompts/get` renders `model_enterprise_pipeline` and `investigate_outage_blast_radius` and returns `-32602` on missing required args.
2. Verifies `resources/list` returns 4 resources, `resources/read` returns valid Markdown/JSON for static docs and accurate live counts for `depgraph://graph/summary` before and after registering nodes (with clean teardown), and returns `-32002` on unknown URI.

### Verification Gate
- `cargo clippy --all-targets -- -D warnings` passes cleanly.
- `make test` passes all unit, DB, and router tests.
- `make test-robot` passes all 5 Robot Framework suites against the live backend.
- `helm lint` passes cleanly.
