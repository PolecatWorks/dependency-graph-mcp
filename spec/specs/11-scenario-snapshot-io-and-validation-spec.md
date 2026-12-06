# Spec 11: Reference Production Scenario, Structured Snapshot I/O, Prompt Pack Generator & Two-Layer Validator

**Status:** `complete`
**Derived From:**
* [Reference Production Scenarios, Structured Snapshot I/O & Validation PRD](../prds/scenario-snapshot-and-validation-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Deliver a repeatable, production-realistic reference scenario and hybrid structured I/O + LLM-evaluation harness:
1. **Domain-Style Reference Production Environment (`examples/acme-finops/`)**: Store a realistic multi-environment YAML scenario (`environment.yaml`) + declarative expected analytical assertions (`assertions.yaml`) + generated multi-turn LLM prompt pack (`PROMPTS.md`) exercising all 6 layers, multi-AZ `prod` vs. `dev` isolation, crate version fragmentation, independent `redundancy_group` pairs, optional vs. required APIs, `on_failure` alert isolation, shared global infra, and a deliberate `prod → dev` boundary leak.
2. **Structured Snapshot I/O REST API (`GET /snapshot`, `POST /snapshot/import`, `POST /snapshot/diff`)**: Expose minimal machine-to-machine bulk endpoints (supporting both `application/json` and `application/yaml`) alongside `/mcp` so deterministic seeding, GitOps, backup/export, and structural diffing work cleanly without overflowing LLM context windows.
3. **Pure Scenario-to-Canonical Compiler (`src/scenario/`)**: Deterministically compile a domain-style `ScenarioDocument` into a lossless `CanonicalSnapshot` using the exact same canonical key builders and validators as the MCP tools, guaranteeing identical semantics across conversational MCP tools and bulk snapshot import/diff.
4. **Scenario-to-Prompt Pack Generator & Two-Layer CLI Validator (`app scenario ...` + `Makefile`)**: Provide `clap`-derived CLI subcommands (`generate-prompts`, `import`, `export`, `check`) and root `Makefile` targets to seed the reference scenario, generate role-based multi-turn Markdown prompts for external MCP clients (Gemini CLI, Claude, etc.), and validate any live server against **Layer 1 (Structural Graph Diff)** and **Layer 2 (Behavioral Analytical Assertions)**.

---

## Architecture & Data Flow

```mermaid
flowchart TD
    YAML["examples/acme-finops/\nenvironment.yaml + assertions.yaml"]

    subgraph RustEngine["src/scenario/ (Single Source of Truth)"]
        Model["ScenarioDocument & CanonicalSnapshot\n(serde JSON + YAML)"]
        Compiler["compile_scenario_to_canonical()\n(reuses graph::keys & polarity)"]
        SnapOps["export_snapshot / import_snapshot / diff_snapshot\n(transactional SQLx)"]
        PromptGen["generate_prompt_pack()\n(4 Stakeholder Turns -> Markdown)"]
        Checker["run_behavioral_assertions()\n(HTTP /mcp or in-process PgPool)"]
    end

    subgraph HTTP["Primary Axum Router (:8080)"]
        GetSnap["GET ${api_prefix}/snapshot\n(?format=json|yaml, filters)"]
        PostImp["POST ${api_prefix}/snapshot/import\n(?replace=true|false)"]
        PostDiff["POST ${api_prefix}/snapshot/diff\n(non-mutating structural diff)"]
        Mcp["POST ${api_prefix}/mcp\n(25 MCP Tools, 5 Prompts, 4 Resources)"]
    end

    subgraph CLI["CLI (app scenario ...) & Makefile"]
        CmdSeed["app scenario import"]
        CmdExp["app scenario export"]
        CmdPrompts["app scenario generate-prompts"]
        CmdCheck["app scenario check\n(Layer 1 Diff + Layer 2 MCP Assertions)"]
    end

    DB[("PostgreSQL")]

    YAML --> Model --> Compiler --> SnapOps
    GetSnap --> SnapOps --> DB
    PostImp --> SnapOps
    PostDiff --> SnapOps
    CmdSeed --> PostImp
    CmdExp --> GetSnap
    CmdPrompts --> PromptGen
    CmdCheck --> PostDiff
    CmdCheck --> Mcp
```

---

## Detailed Engineering Specification

### 1. Dependencies (`dependency-graph-container/Cargo.toml`)
- Add `serde_yaml = "0.9"` (already present in `Cargo.lock` via `figment`).
- Add `reqwest = { version = "0.12", default-features = false, features = ["json"] }` (already present in `Cargo.lock`) for CLI HTTP client calls in `app scenario import|export|check`.

### 2. Scenario & Snapshot Domain Module (`src/scenario/`)
Export `pub mod scenario;` in `src/main.rs` with modular submodules:

#### 2.1 `src/scenario/error.rs`
Typed `ScenarioError` deriving `thiserror::Error` (zero `Result<_, String>`):
- `Graph(#[from] GraphError)`
- `Analysis(#[from] AnalysisError)`
- `Database(#[from] sqlx::Error)`
- `JsonParse(#[from] serde_json::Error)`
- `YamlParse(#[from] serde_yaml::Error)`
- `Io(#[from] std::io::Error)`
- `Http(#[from] reqwest::Error)`
- `UnsupportedContentType(String)`
- `InvalidScenario(String)`
- `RemoteApi { status: u16, body: String }`

#### 2.2 `src/scenario/model.rs`
- **Domain-Style Scenario Schema (`ScenarioDocument`)**:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct ScenarioDocument {
      pub scenario: ScenarioMetadata,
      #[serde(default)]
      pub applications: Vec<ScenarioApplication>,
      #[serde(default)]
      pub transitive_dependencies: Vec<ScenarioTransitiveDependency>,
      #[serde(default)]
      pub infrastructure: ScenarioInfrastructure,
      #[serde(default)]
      pub deployments: Vec<ScenarioDeployment>,
      #[serde(default)]
      pub data_pipelines: Vec<ScenarioDataPipeline>,
  }
  ```
  - `ScenarioMetadata { name: String, description: String }`
  - `ScenarioApplication { name: String, version: String, ecosystem: Option<String>, dependencies: Vec<ScenarioDependency>, metadata: Option<Value> }`
  - `ScenarioDependency { name: String, version: String, ecosystem: Option<String>, dependency_scope: Option<String>, version_req: Option<String>, metadata: Option<Value> }`
  - `ScenarioTransitiveDependency { dependency: ScenarioDepRef, requires: Vec<ScenarioDependency> }`
  - `ScenarioInfrastructure { shared: Vec<ScenarioInfraNode>, environments: BTreeMap<String, Vec<ScenarioInfraNode>>, links: Vec<ScenarioTopologyLink> }`
  - `ScenarioInfraNode { node_kind: String, name: String, metadata: Option<Value> }`
  - `ScenarioTopologyLink { source: String, relation: String, target: String, criticality: Option<String>, redundancy: Option<String>, redundancy_group: Option<String>, metadata: Option<Value> }`
  - `ScenarioDeployment { name: String, app: String /* "app_name@app_version" */, environment: Option<String>, metadata: Option<Value>, links: Vec<InfraLinkInput> }`
  - `ScenarioDataPipeline { name: String, default_environment: Option<String>, nodes: Vec<PipelineNodeSpec>, links: Vec<PipelineLinkSpec> }`
- **Lossless Canonical Snapshot Schema (`CanonicalSnapshot`)**:
  ```rust
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct CanonicalSnapshot {
      pub format_version: u32, // 1
      pub nodes: Vec<SnapshotNode>, // sorted by canonical_key
      pub edges: Vec<SnapshotEdge>, // sorted by (source_key, relation, target_key)
  }
  ```
  - `SnapshotNode { canonical_key, layer, node_kind, name, domain, version, ecosystem, environment, metadata }`
  - `SnapshotEdge { source_key, target_key, relation, criticality, redundancy, redundancy_group, trigger_condition, dependency_scope, metadata }`
- **Dual-Format Input Wrapper (`SnapshotInput`)**:
  - `enum SnapshotInput { Scenario(ScenarioDocument), Canonical(CanonicalSnapshot) }` (deserialized cleanly via presence of `"scenario"` vs. `"nodes"` / `"format_version"` keys so error messages remain specific and actionable).
- **Pure Compiler (`compile_scenario_to_canonical`)**:
  - Validates and lowers every section of `ScenarioDocument` into deterministic `BTreeMap<String, SnapshotNode>` and `BTreeMap<(String, String, String), SnapshotEdge>` using the **exact same canonical key functions and validators** (`app_key`, `app_version_key`, `dependency_key`, `deployment_key`, `infra_key`, `dataflow_key`, `validate_infra_node_kind`, `validate_dataflow_node_kind`, `polarity_for_relation`, `merge_redundancy_group`).
  - Validates that every edge endpoint exists in the compiled node set (`InvalidScenario` if dangling).
  - Returns a sorted `CanonicalSnapshot` with `format_version: 1`.

#### 2.3 `src/scenario/snapshot.rs`
- `ExportQuery { environment: Option<String>, layer: Option<String>, domain: Option<String> }`
- `export_snapshot(pool: &PgPool, query: &ExportQuery) -> Result<CanonicalSnapshot, ScenarioError>`:
  - Fetches matching `graph_nodes` ordered by `canonical_key ASC` and `graph_edges` where both endpoints are in the included node set, ordered by `(source_key, relation, target_key)`.
  - Extracts `redundancy_group` from `metadata["redundancy_group"]`.
- `import_snapshot(pool: &PgPool, input: SnapshotInput, replace: bool) -> Result<SnapshotImportResult, ScenarioError>`:
  - Compiles/validates `CanonicalSnapshot` completely **before** opening the DB transaction (fail-fast).
  - Opens a single `sqlx::Transaction`:
    - When `replace == true`: `DELETE FROM graph_edges; DELETE FROM graph_nodes;`.
    - Upserts all nodes (`ON CONFLICT (canonical_key) DO UPDATE`) and collects `canonical_key -> Uuid`.
    - Upserts all edges (`ON CONFLICT (source_id, target_id, relation) DO UPDATE`) merging `redundancy_group` into `metadata`.
    - Commits atomically; returns `SnapshotImportResult { format_version, mode, replaced_existing, nodes_upserted, edges_upserted }`.
- `diff_snapshot(pool: &PgPool, input: SnapshotInput, scope: &ExportQuery) -> Result<SnapshotDiffResult, ScenarioError>`:
  - Compiles expected `CanonicalSnapshot` without mutating DB, exports live `actual` snapshot with `scope`, and returns:
    - `matches: bool`
    - `expected_node_count`, `actual_node_count`, `expected_edge_count`, `actual_edge_count`
    - `missing_nodes: Vec<String>`, `extra_nodes: Vec<String>`
    - `node_attribute_mismatches: Vec<NodeAttributeMismatch>` (checking `layer`, `node_kind`, `name`, `domain`, `version`, `ecosystem`, `environment`)
    - `missing_edges: Vec<EdgeTriple>`, `extra_edges: Vec<EdgeTriple>`
    - `reversed_edges: Vec<ReversedEdgeMismatch>` (whenever expected `(S, R, T)` is missing and actual contains `(T, R, S)`)
    - `edge_attribute_mismatches: Vec<EdgeAttributeMismatch>` (checking `criticality`, `redundancy`, `redundancy_group`, `trigger_condition`, `dependency_scope`)

#### 2.4 `src/scenario/prompts.rs`
- `generate_prompt_pack(scenario: &ScenarioDocument, assertions: Option<&ScenarioAssertionsFile>) -> String`
- Renders a clean, self-contained, multi-turn Markdown prompt pack organized into 4 turns:
  1. **Turn 1 — Application Engineer**: Register all applications, versions, direct dependencies, and transitive dependencies using `app_register_dependencies` and `dependency_register_transitive`.
  2. **Turn 2 — Platform SRE**: Model global shared infrastructure (`environment` omitted / `shared: true`), environment-dedicated infrastructure (`prod`, `dev`, etc.), topology links, and deployments using `infra_upsert_node`, `topology_link`, and `deployment_register`.
  3. **Turn 3 — Data Engineer**: Model each enterprise data, API-enrichment, and event pipeline using `dataflow_register_pipeline` (spelling out criticality, `redundancy_group`, `trigger_condition`, shared platforms, and cross-layer bridges).
  4. **Turn 4 — Reliability & Isolation Auditor**: Natural-language verification questions derived directly from `assertions.yaml` (blast-radius simulations, environment-coupling audit, SPOF ranking, and lineage trace) instructing the assistant to verify via MCP analysis tools.

#### 2.5 `src/scenario/assertions.rs`
- Declarative `ScenarioAssertionsFile` schema supporting 4 assertion groups:
  - `blast_radius`: verifies `impact_level` (`total_outage` | `degraded`) per key, `expected_absent` keys, `expected_activated_handlers`, and optional `expected_impacted_environments`.
  - `environment_coupling`: verifies `isolated` boolean, `expected_shared_dependencies`, `expected_excluded_shared_dependencies`, and `expected_boundary_crossings` (`source_environment`, `target_environment`, `target_key`, `crossing_type`).
  - `spof_risks`: verifies `expected_top_spofs` are present in returned `risks`.
  - `lineage`: verifies `expected_dependencies` and/or `expected_dependents` are present in returned lineage.
- Exposes:
  - `evaluate_assertions_in_process(pool: &PgPool, assertions: &ScenarioAssertionsFile) -> Result<AssertionReport, ScenarioError>` (for deterministic Rust integration tests).
  - `evaluate_assertions_over_http(client: &reqwest::Client, base_url: &str, assertions: &ScenarioAssertionsFile) -> Result<AssertionReport, ScenarioError>` (calls live `${base_url}/mcp` `tools/call` for CLI `app scenario check`).

### 3. Structured Snapshot HTTP Endpoints (`src/routes.rs`)
Mount at both `/snapshot*` and `${api_prefix}/snapshot*` (matching `/hello` and `/mcp` conventions):
- `GET /snapshot` (and `${api_prefix}/snapshot`):
  - Query params: `environment`, `layer`, `domain`, `format` (`json` | `yaml`).
  - Response format chosen via `?format=yaml` or `Accept: application/yaml` / `text/yaml` (default `application/json`).
- `POST /snapshot/import` (and `${api_prefix}/snapshot/import`):
  - Query param: `replace: Option<bool>` (default `false`).
  - Parses body as YAML when `Content-Type` contains `yaml`, else JSON (with clean fallback error `400 Bad Request` on invalid syntax or validation errors, `503 Service Unavailable` on DB failures).
- `POST /snapshot/diff` (and `${api_prefix}/snapshot/diff`):
  - Query params: `environment`, `layer`, `domain`, `format` (`json` | `yaml`).
  - Parses body as JSON or YAML, runs non-mutating `diff_snapshot`, returns `200 OK` with `SnapshotDiffResult`.

### 4. CLI Subcommands (`src/cli.rs`, `src/main.rs`) & `Makefile`
Add `Commands::Scenario(ScenarioArgs)` using `clap` derive:
- `app scenario generate-prompts --scenario <FILE> [--assertions <FILE>] [--output <FILE>]`
- `app scenario import --url <API_BASE_URL> --file <FILE> [--replace]`
- `app scenario export --url <API_BASE_URL> [--format yaml|json] [--environment <ENV>] [--layer <LAYER>] [--domain <DOMAIN>] [--output <FILE>]`
- `app scenario check --url <API_BASE_URL> --scenario <FILE> [--assertions <FILE>] [--structural-only | --behavioral-only]`
  - Calls `POST <API_BASE_URL>/snapshot/diff` (unless `--behavioral-only`) and evaluates `assertions.yaml` via `POST <API_BASE_URL>/mcp` (unless `--structural-only`).
  - Prints a concise pass/fail scorecard detailing any structural diffs or failed assertions; exits `0` iff all requested layers pass, else `1`.

Add root `Makefile` targets:
- `make scenario-seed`
- `make scenario-export`
- `make scenario-prompts`
- `make scenario-check`
- `make scenario-check-behavioral`

### 5. Reference Production Environment Assets (`examples/acme-finops/`)
- `examples/acme-finops/environment.yaml` — Multi-AZ `prod` + `dev` **Acme FinOps** scenario across all 6 layers (3 apps with crate fragmentation + transitive deps, shared global WAF/DNS/region/AWS + env-dedicated `prod`/`dev` clusters/zones/ALB/egress-fw, multi-AZ vs. single-AZ deployments, nightly FinOps pipeline with shared `partner-sftp`, required `customer-master-api`, active-active `fx-rates` failover pair, optional `fraud-score-api`, `on_success` GL action, `on_failure` PagerDuty alert, and deliberate `prod → dev` firewall leak).
- `examples/acme-finops/assertions.yaml` — 8 comprehensive behavioral assertions covering blast radius, redundancy groups, optional APIs, CVE impact, `on_failure` isolation, cross-environment coupling, SPOF ranking, and cross-layer lineage.
- `examples/acme-finops/PROMPTS.md` — Checked-in generated multi-turn prompt pack (verified in unit tests to stay in sync with `environment.yaml` + `assertions.yaml`).
- `examples/acme-finops/README.md` — Quickstart guide for both Path A (deterministic seed & check) and Path B (LLM-via-MCP evaluation).

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests (`make test`)
1. **`src/cli.rs`**: Parse tests for `scenario generate-prompts`, `scenario import`, `scenario export`, and `scenario check` flags (including mutual-exclusion / missing required flags).
2. **`src/scenario/model.rs`**:
   - Compile `examples/acme-finops/environment.yaml` cleanly to `CanonicalSnapshot` and verify expected canonical keys (`infra:firewall:prod:egress-fw`, `infra:firewall:dev:egress-fw`, `infra:waf:cloudflare-global`, `data:sftp_server:default:default:partner-sftp`).
   - Reject dangling edge references, invalid relations, and malformed `app` strings (`name@version`).
3. **`src/scenario/snapshot.rs` (PostgreSQL)**:
   - Round-trip fidelity: `import_snapshot(..., replace=true)` on `examples/acme-finops/environment.yaml`, followed by `diff_snapshot(...)` → `matches == true`, zero missing/extra/reversed/mismatches.
   - Idempotency: importing twice yields identical node/edge counts.
   - Transactional rollback: invalid payload leaves existing DB untouched.
   - Negative diff detection: deleting an edge reports `missing_edges`; reversing an edge reports `reversed_edges`; changing criticality reports `edge_attribute_mismatches`.
4. **`src/scenario/assertions.rs` & `src/scenario/prompts.rs`**:
   - Run all 8 assertions in `examples/acme-finops/assertions.yaml` against the imported Acme FinOps graph → 100% pass.
   - Verify `generate_prompt_pack` output covers every application, infra node, deployment, pipeline, and assertion and matches checked-in `examples/acme-finops/PROMPTS.md`.
5. **`src/routes.rs`**:
   - HTTP tests for `POST /api/dependency-graph/v1/snapshot/import` (YAML + JSON, `replace=true`), `GET /api/dependency-graph/v1/snapshot?format=yaml` & `format=json`, `POST /api/dependency-graph/v1/snapshot/diff` (`matches: true` and negative diff), and `400 Bad Request` on malformed payloads.

### Robot Framework Integration Tests (`make test-robot`)
- Add **Suite 07 (`integration-tests/tests/07_scenario_snapshot_and_validation.robot`)**:
  - Seeds `examples/acme-finops/environment.yaml` via `POST /api/dependency-graph/v1/snapshot/import?replace=true` (`Content-Type: application/yaml`).
  - Verifies `GET /api/dependency-graph/v1/snapshot?format=yaml` returns valid YAML snapshot.
  - Verifies `POST /api/dependency-graph/v1/snapshot/diff` returns `matches == True`.
  - Exercises live behavioral queries + negative diff detection after deleting the accidental `prod → dev` link via MCP `edge_delete`.
  - Runs `app scenario check` against the live server and confirms exit code `0`, then restores clean empty state in `[Teardown]`.

### Verification Gate
- `cargo clippy --manifest-path dependency-graph-container/Cargo.toml --all-targets -- -D warnings` — 0 warnings, 0 errors.
- `make test` — 100% pass.
- `make test-robot` — 100% pass across all 7 suites against live binary (`:8080` + `:8079` + PostgreSQL).
- `helm lint` — 0 failures.
