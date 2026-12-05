# Spec 04: Application & Crate Dependency Graph Repository & MCP Tools

**Status:** `complete`
**Derived From:**
* [Application & Version Dependency Graph PRD](../prds/application-dependency-graph-prd.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)

## Objective
Implement the software dependency graph repository (`src/graph/`) and MCP tools in `src/mcp/server.rs` for registering applications, versions, and ecosystem-qualified dependencies — focusing initially on Rust crates (`crates.io`) and dogfooding `dependency-graph-mcp` itself as the reference example while remaining extensible to any ecosystem (`npm`, `pypi`, `go`, `internal-service`, etc.).

---

## Detailed Requirements & Contracts

### 1. Domain Module (`src/graph/`)
- `src/graph/error.rs`: `GraphError` (`thiserror::Error`):
  - `EmptyField(&'static str)`
  - `InvalidRelation(String)`
  - `InvalidNodeKind(String)`
  - `NodeNotFound(String)`
  - `HasDependents { canonical_key: String, dependent_count: i64 }`
  - `Database(#[from] sqlx::Error)`
- `src/graph/keys.rs`:
  - Canonical key normalizer (`normalize_ident`: lowercase, trim, normalize whitespace to `-`).
  - Builders:
    - `app_key(name)` → `app:<norm>`
    - `app_version_key(name, version)` → `app_version:<norm>@<version>`
    - `dependency_key(ecosystem, name, version)` → `dep:<ecosystem>:<norm>@<version>`
    - `deployment_key(name)` → `deployment:<norm>`
    - `infra_key(node_kind, name)` → `infra:<kind>:<norm>`
- `src/graph/software.rs`:
  - `register_application_dependencies(...)`:
    - Transactional (`sqlx::Transaction`) idempotent upsert of:
      1. `application` node (`app:<name>`)
      2. `app_version` node (`app_version:<name>@<version>`) + `HAS_VERSION` edge
      3. Each dependency node (`dep:<ecosystem>:<dep_name>@<dep_version>`) + `DEPENDS_ON` edge (with optional `dependency_scope`: `runtime` | `build` | `dev` | `optional`, and optional `version_req` in edge metadata).
    - Supports `replace_existing: bool` (default `false` additive upsert; when `true`, removes stale `DEPENDS_ON` edges for that `app_version` not in the new list).
  - `register_dependency_dependencies(...)`:
    - Allows registering transitive dependencies of a crate/service itself (e.g., `axum@0.8.9` depends on `tokio@1.53.2`, `tower@0.5.3`) so multi-hop transitive graphs work cleanly.
  - `list_applications(filter)` & `get_application_dependencies(app_name, version, include_transitive, max_depth)`:
    - Uses PostgreSQL `WITH RECURSIVE` with cycle prevention (`NOT (e.target_id = ANY(visited_ids))`) and `depth <= max_depth` (default `10`).
    - Returns both direct (`depth == 1`) and transitive (`depth > 1`) dependencies with hop depth and path provenance.
  - `find_shared_dependencies(applications: Option<Vec<String>>, ecosystem: Option<String>, include_transitive: bool, min_shared_count: usize)`:
    - Finds dependencies shared by `>= min_shared_count` (default `2`) applications across the specified suite (or all registered applications).
    - Groups results by `(ecosystem, dependency_name)` showing:
      - `shared_by_count`
      - `versions_used`: distinct versions across apps (highlighting exact matches vs. version fragmentation)
      - `usages`: list of `{ app_name, app_version, dependency_version, hop_depth, path }`.
  - `delete_application(app_name, version: Option<String>)`:
    - Deletes a specific `app_version` (or all versions + `application` node when `version` is `None`) cleanly for curation and test teardown.

### 2. MCP Tools (`src/mcp/server.rs`)

| Tool Name | Request Struct | Required Fields | Optional Fields | Outcome |
| :--- | :--- | :--- | :--- | :--- |
| `app_register_dependencies` | `AppRegisterDependenciesRequest` | `app_name: String`, `app_version: String`, `dependencies: Vec<DependencyInput>` | `ecosystem: Option<String>` (defaults to `"crates.io"` per dep if omitted), `replace_existing: Option<bool>`, `metadata: Option<Value>` | Upserts app, version, and versioned dependencies transactionally; returns counts (`app_version_key`, `dependencies_upserted`, `edges_created`). |
| `dependency_register_transitive` | `DependencyRegisterTransitiveRequest` | `name: String`, `version: String`, `dependencies: Vec<DependencyInput>` | `ecosystem: Option<String>` (default `"crates.io"`), `replace_existing: Option<bool>` | Records dependencies of a crate/component itself to build multi-hop transitive graphs. |
| `app_browse` | `AppBrowseRequest` | — | `q: Option<String>`, `limit: Option<usize>`, `offset: Option<usize>` | Lists registered applications and their versions. |
| `app_get_dependencies` | `AppGetDependenciesRequest` | `app_name: String`, `app_version: String` | `include_transitive: Option<bool>`, `max_depth: Option<u8>` | Returns direct and (optionally) transitive dependencies with hop depths and paths. |
| `dependencies_find_common` | `FindCommonDependenciesRequest` | — | `app_names: Option<Vec<String>>`, `ecosystem: Option<String>`, `include_transitive: Option<bool>`, `min_shared_count: Option<usize>` | Finds shared dependencies across apps, reporting version spread and provenance paths. |
| `app_delete` | `AppDeleteRequest` | `app_name: String` | `app_version: Option<String>` | Deletes an application version (or entire application) and its outgoing edges. |

---

## Test Strategy (TDD)

### Unit & PostgreSQL Integration Tests
1. **Canonical Key Normalization**: Verifies `app_key`, `app_version_key`, and `dependency_key` produce deterministic, collision-free keys across ecosystems (`crates.io` vs `npm`).
2. **Dogfood Reference Scenario (`dependency-graph-mcp` + `graphrag`)**:
   - Registers `dependency-graph-mcp@0.1.0` with its real Rust crates (`axum@0.8.9`, `sqlx@0.9.0`, `tokio@1.53.2`, `rmcp@3.2.0`, `thiserror@2.0.21`) and a second app `graphrag@0.1.0` sharing `axum@0.8.9`, `sqlx@0.9.0`, `tokio@1.53.2` (plus a different version of `serde`).
   - Registers transitive crate deps (`axum@0.8.9 -> tower@0.5.3`, `sqlx@0.9.0 -> tokio@1.53.2`).
   - Verifies `app_register_dependencies` is idempotent (re-running yields 0 duplicate nodes/edges).
   - Verifies `app_get_dependencies` returns direct (`depth=1`) and transitive (`depth=2`) crates with exact paths.
   - Verifies `dependencies_find_common` identifies shared crates (`axum`, `sqlx`, `tokio`, `serde`) and surfaces version spread.
3. **Cycle Resilience**: Creates a cyclic dependency (`svc-a -> svc-b -> svc-a`) and confirms recursive traversal terminates cleanly without infinite loops.
4. **Validation & Teardown**: Rejects empty app name/version with `isError: true`; `app_delete` cleans up test data completely.

### Verification Gate
- `make test` passes cleanly.
