# Spec 03: Minimal Axum Service, HaMS Sidecar & MCP HTTP JSON-RPC 2.0 Foundation

**Status:** `complete`
**Derived From:**
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)
* [Backend Foundations](../architecture/backend-foundations.md)

## Objective
Stand up the minimal HTTP service (`src/routes.rs`, `src/state.rs`, `src/main.rs`), the embedded HaMS health/metrics sidecar (`src/hams_tools.rs` on `:8079`), and the stateless MCP HTTP JSON-RPC 2.0 transport (`src/mcp/mod.rs`, `src/mcp/rpc.rs`, `src/mcp/server.rs`) powered by `rmcp` + `schemars` with the canonical `hello` smoke-test tool.

---

## Detailed Requirements & Contracts

### 1. Minimal HTTP Surface Area (`src/routes.rs`)
No Keycloak/JWT middleware and no separate REST BREAD endpoints:
- Primary prefixed routes under `config.api_prefix` (default `/api/dependency-graph/v1`):
  - `GET ${api_prefix}/hello` → `200 OK` (`text/plain`: `"Hello, World!"`)
  - `POST ${api_prefix}/mcp` → Stateless JSON-RPC 2.0 MCP handler
- Root compatibility aliases:
  - `GET /hello` → `200 OK`
  - `POST /mcp` → MCP handler
  - `POST /api/v1/mcp` → MCP handler
- Middleware: `tower_http::trace::TraceLayer::new_for_http()` for structured HTTP request/response tracing.

### 2. Health Monitoring Sidecar (`src/hams_tools.rs`)
- Integrates `hams = { git = "https://github.com/PolecatWorks/hams.git", version = "0.3.0" }`.
- Exposes `:8079` endpoints (`/hams/alive`, `/hams/ready`, `/hams/startup`, `/hams/version`, `/hams/metrics`, `/hams/shutdown`).
- Defines `HamsError` (`thiserror::Error`).
- Registers graceful shutdown callback cancelling the shared `tokio_util::sync::CancellationToken` that terminates the Axum server cleanly.

### 3. MCP Config, Errors & JSON-RPC 2.0 Dispatcher (`src/mcp/`)
- `src/mcp/mod.rs`:
  - `McpConfig { pub enabled: bool, pub server_name: String, pub instructions: String }`
  - `McpConfig::validate() -> Result<(), McpError>`: When `enabled`, rejects empty `server_name` (`McpError::EmptyServerName`) and empty `instructions` (`McpError::EmptyInstructions`).
  - `McpError` (`thiserror::Error`): `EmptyServerName`, `EmptyInstructions`, `ToolNotFound(String)`, `InvalidArguments(String)`, `EmptyGreetingName`, `Graph(#[from] GraphError)`, `Analysis(#[from] AnalysisError)`, `Serialization(#[from] serde_json::Error)`.
- `src/mcp/rpc.rs`:
  - Processes JSON-RPC 2.0 payloads over HTTP `POST`:
    - `initialize`: Returns `protocolVersion: "2024-11-05"`, `capabilities: { "tools": {} }`, `serverInfo: { "name": config.mcp.server_name, "version": env!("CARGO_PKG_VERSION") }`, and `instructions`.
    - `notifications/initialized`: Returns `204 No Content`.
    - `ping`: Returns `{}`.
    - `tools/list`: Returns all registered `rmcp` tools with auto-generated `schemars` Draft-07 `inputSchema`.
    - `tools/call`: Dispatches to `DependencyGraphMcpServer::call_tool(&state, name, arguments)`.
  - Protocol errors:
    - Missing `method` → JSON-RPC error `-32600`.
    - Unknown `method` → JSON-RPC error `-32601`.
    - Missing `params.name` in `tools/call` → JSON-RPC error `-32602`.
  - Tool errors (`McpError`): HTTP `200 OK` with `{ "content": [{ "type": "text", "text": "Error: ..." }], "isError": true }`.
  - Instrumented with `tracing::instrument` / `debug!` events capturing method, tool name, latency, and outcome.
- `src/mcp/server.rs`:
  - `DependencyGraphMcpServer` using `rmcp` (`#[tool_router]`, `#[tool]`, `Parameters<T>`) + `schemars::JsonSchema`.
  - Baseline tool: `hello` accepting `HelloRequest { pub name: String }`, trimming whitespace, rejecting empty strings with `McpError::EmptyGreetingName`, returning `"Hello, <name>!"`.

### 4. Fail-Fast Boot Sequence (`src/main.rs`)
`BootError` (`thiserror::Error`) wrapping `figment::Error`, `ConfigError`, `LoggingError`, `DatabaseError`, `HamsError`, and bind/serve `std::io::Error`:
1. `Cli::parse()`
2. `AppConfig::load(...)` & `config.validate()?`
3. Init `tracing_subscriber` from `config.logging`
4. `db::init_db(...)` (connect + run migrations)
5. Build `AppState` & Axum `Router`, bind `TcpListener`
6. Start HaMS sidecar (`:8079`) & mark ready
7. Serve Axum with `with_graceful_shutdown(ct.cancelled_owned())`

---

## Test Strategy (TDD)

### Unit & Router Tests (via `tower::ServiceExt::oneshot`)
1. `GET /hello` and `GET /api/dependency-graph/v1/hello` return `200 OK` `"Hello, World!"`.
2. `POST /api/dependency-graph/v1/mcp` and `POST /mcp`:
   - `initialize` returns `protocolVersion: "2024-11-05"` and configured `serverInfo.name` / `instructions`.
   - `notifications/initialized` returns `204 No Content`.
   - `ping` returns `{}`.
   - `tools/list` returns `hello` with a valid Draft-07 `inputSchema`.
   - `tools/call` `hello` with `{"name": "  Antigravity  "}` returns `"Hello, Antigravity!"` (`isError: false`).
   - `tools/call` `hello` with `{"name": "   "}` returns `isError: true`.
   - Missing `method` (`-32600`), unknown `method` (`-32601`), missing `params.name` (`-32602`), unknown tool (`isError: true`).
3. `McpConfig::validate()` rejects empty `server_name` and empty `instructions`.

### Verification Gate
- `make test` passes cleanly.
