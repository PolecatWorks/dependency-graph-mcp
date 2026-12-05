# Spec 09: Native `rmcp` ServerHandler, Macro Routers & Streamable HTTP Transport Refactor

**Status:** `complete`
**Derived From:**
* [Backend Foundations Architecture](../architecture/backend-foundations.md)
* [MCP HTTP Interface PRD](../prds/mcp-http-interface-prd.md)
* Supersedes the bespoke JSON-RPC dispatcher (`src/mcp/rpc.rs`) and manual dispatch layers introduced in [Spec 03](./03-axum-hams-and-mcp-foundation-spec.md) and [Spec 08](./08-mcp-prompts-and-resources-spec.md).

## Objective
Replace all hand-rolled MCP protocol plumbing and custom MCP DTOs in `dependency-graph-container/src/mcp/` and `src/routes.rs` with native `rmcp 3.12` SDK capabilities:
1. Delete bespoke `src/mcp/rpc.rs` and mount `rmcp::transport::streamable_http_server::StreamableHttpService` (configured statelessly via `NeverSessionManager`, `legacy_session_mode: false`, `json_response: true`, and wired to the HaMS graceful-shutdown `CancellationToken`).
2. Implement `rmcp::ServerHandler` on `DependencyGraphMcpServer` using stacked `#[tool_handler]` and `#[prompt_handler]` macros, eliminating the duplicated ~200-line `match name` tool dispatcher in `src/mcp/server.rs`.
3. Strongly type all MCP tool outputs with `rmcp::Json<T>` (deriving `schemars::JsonSchema` on all graph and analysis response types) so `rmcp` auto-generates `outputSchema` and emits both `structuredContent` and backward-compatible text `content`, while preserving tool-level error envelopes (`isError: true`) for invalid arguments and domain errors via `McpToolError`.
4. Refactor `src/mcp/prompts.rs` to use `rmcp`'s `#[prompt_router]` + `#[prompt]` + strongly-typed `Parameters<T>` argument structs and native `rmcp::model::{GetPromptResult, PromptMessage, Role}`.
5. Refactor `src/mcp/resources.rs` to return native `rmcp::model::{Resource, ListResourcesResult, ReadResourceResult, ResourceContents}` directly without custom DTO wrappers.

---

## Architecture Flow

```mermaid
flowchart LR
    Client["MCP Client / Robot Tests\n(POST + Accept: application/json, text/event-stream)"]
    Axum["Axum Router (src/routes.rs)\n/mcp, /api/v1/mcp, ${api_prefix}/mcp"]
    Transport["rmcp::StreamableHttpService\n(NeverSessionManager, legacy_session_mode: false,\njson_response: true, allowed_hosts, CancellationToken)"]
    Handler["DependencyGraphMcpServer\n(impl rmcp::ServerHandler)"]
    Tools["#[tool_router] + #[tool_handler]\n21 typed tools (Json<T> + McpToolError)"]
    Prompts["#[prompt_router] + #[prompt_handler]\n4 typed prompts (Parameters<Args>)"]
    Resources["list_resources / read_resource\n4 native rmcp::model::Resource URIs"]
    PG[("PostgreSQL (PgPool)")]

    Client --> Axum
    Axum --> Transport
    Transport --> Handler
    Handler --> Tools
    Handler --> Prompts
    Handler --> Resources
    Tools --> PG
    Resources --> PG
```

---

## Detailed Engineering Specification

### 1. Crate Features (`dependency-graph-container/Cargo.toml`)
- Update `rmcp` dependency to enable the Streamable HTTP server transport:
  ```toml
  rmcp = { version = "3.12", features = ["transport-streamable-http-server"] }
  ```
  *(Default features already enable `base64`, `chrono`, `macros`, and `server`.)*

### 2. Configuration & DNS-Rebinding Protection (`src/mcp/mod.rs`, `config.yaml`, Helm Chart)
- `rmcp`'s `StreamableHttpService` enforces `Host` header validation to mitigate DNS rebinding attacks. Its default allowlist only permits loopback (`localhost`, `127.0.0.1`, `::1`), which would block Kubernetes in-cluster Service hostnames (`dependency-graph-mcp`, `dependency-graph-mcp.default.svc.cluster.local`, etc.) unless configured.
- Extend `McpConfig` (`src/mcp/mod.rs`):
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct McpConfig {
      pub enabled: bool,
      pub server_name: String,
      pub instructions: String,
      pub allowed_hosts: Vec<String>,
  }
  ```
- Fail-fast validation in `McpConfig::validate()` when `enabled == true`:
  - `server_name.trim().is_empty()` → `Err(McpError::EmptyServerName)`
  - `instructions.trim().is_empty()` → `Err(McpError::EmptyInstructions)`
  - `allowed_hosts.is_empty()` → `Err(McpError::EmptyAllowedHosts)`
  - Any entry in `allowed_hosts` with `entry.trim().is_empty()` → `Err(McpError::InvalidAllowedHost(entry))`
- Update `McpError` (`thiserror::Error`):
  - Add `EmptyAllowedHosts` and `InvalidAllowedHost(String)`.
  - Remove unused bespoke dispatch variants (`ToolNotFound`, `InvalidArguments`, `PromptNotFound`, `MissingPromptArgument`) that are now handled natively by `rmcp::ErrorData` / `ToolRouter` / `PromptRouter`.
- Populate `mcp.allowed_hosts` explicitly (no `#[serde(default)]` / no hardcoded runtime fallbacks):
  - `dependency-graph-container/config.yaml`: `["localhost", "127.0.0.1", "::1"]`
  - `charts/dependency-graph-mcp/values.yaml` & `charts/dependency-graph-mcp/configs/config.yaml`: includes loopback plus Kubernetes service hostnames (e.g., `["localhost", "127.0.0.1", "::1", "dependency-graph-mcp", "dependency-graph-mcp.default.svc.cluster.local"]`, configurable via `.Values.config.mcpAllowedHosts`).

### 3. Tool Error Envelope Preservation (`McpToolError` in `src/mcp/mod.rs`)
To uphold the PRD invariant (*Protocol vs. Tool Error Separation*), domain/validation/database errors inside `#[tool]` functions must return `CallToolResult::error(...)` (`isError: true`) rather than opaque JSON-RPC protocol errors:
- Define `McpToolError(pub McpError)` implementing `From<McpError>`, `From<GraphError>`, `From<AnalysisError>`, `From<sqlx::Error>`, and `rmcp::handler::server::tool::IntoCallToolResult`:
  ```rust
  impl IntoCallToolResult for McpToolError {
      fn into_call_tool_result(self) -> Result<CallToolResponse, rmcp::ErrorData> {
          Ok(CallToolResult::error(vec![ContentBlock::text(format!(
              "Error: {}",
              self.0
          ))])
          .into())
      }
  }
  ```
- Combined with `rmcp::handler::server::tool::IntoCallToolResult for Result<T, E>`:
  - `Ok(Json(value))` → `CallToolResult::structured(value)` (`isError: false`, `structuredContent` + serialized JSON text block in `content`, plus auto-generated `outputSchema` in `tools/list`).
  - `Ok(String)` (for `hello`) → `CallToolResult::success(vec![ContentBlock::text(...)])` (`isError: false`).
  - `Err(McpToolError(err))` → `CallToolResult::error(vec![ContentBlock::text("Error: ...")])` (`isError: true`).
  - Parameter deserialization errors inside `Parameters<T>` → automatically converted by `rmcp::ToolRouter::call` (`into_tool_argument_error`) into `CallToolResult::error(...)` (`isError: true`).
  - Unknown tool names → returned by `rmcp::ToolRouter::call` as JSON-RPC `-32602` (`tool not found`).

### 4. Strongly-Typed Tool Outputs & Annotations (`src/graph/`, `src/analysis/`, `src/mcp/server.rs`)
- Derive `schemars::JsonSchema` on all tool response structs (and their nested field structs) across:
  - `src/graph/software.rs`: `AppRegisterDependenciesResult`, `DependencyRegisterTransitiveResult`, `AppSummary`, `AppVersionSummary`, `AppDependenciesResult`, `DependencyEdgeInfo`, `FindCommonDependenciesResult`, `SharedDependencySummary`, `AppDeleteResult`, etc.
  - `src/graph/topology.rs`: `DeploymentRegisterResult`, `TopologyNodeRecord`, `TopologyLinkResult`, `DeleteNodeResult`.
  - `src/graph/dataflow.rs`: `DataflowNodeRecord`, `DataflowLinkResult`, `DataflowRegisterPipelineResult`, `DataflowDeleteResult`.
  - `src/analysis/graph_view.rs`, `lineage.rs`, `blast_radius.rs`, `commonality.rs`, `spof.rs`: `NodeInfo`, `LineageNodeEntry`, `AnalyzeLineageResult`, `AnalyzeBlastRadiusResult`, `ImpactedNode`, `ActivatedFailureHandler`, `AnalyzeCommonModeResult`, `CommonDependencyItem`, `AnalyzeSpofRisksResult`, `SpofRiskEntry`, `CoverageMetadata`, etc.
- Refactor `DependencyGraphMcpServer` (`src/mcp/server.rs`):
  - Holds `pool: PgPool`, `mcp_config: Arc<McpConfig>`, `tool_router: ToolRouter<Self>`, `prompt_router: PromptRouter<Self>`.
  - **Remove** the entire manual `call_tool(&self, name: &str, arguments: Value)` `match name` block and `serialize_tool_output` helper.
  - All 20 graph/analysis `#[tool]` methods return `Result<rmcp::Json<ResponseT>, McpToolError>` and carry accurate `annotations(...)` (`read_only_hint = true` on browse/get/find/analyze tools, `destructive_hint = true` on delete tools, `idempotent_hint = true` on upsert/register/link tools).
  - `hello` returns `Result<String, McpToolError>` (`annotations(read_only_hint = true)`).
  - Implement `rmcp::ServerHandler` with stacked attributes:
    ```rust
    #[tool_handler(router = self.tool_router)]
    #[prompt_handler(router = self.prompt_router)]
    impl ServerHandler for DependencyGraphMcpServer {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(
                ServerCapabilities::builder()
                    .enable_tools()
                    .enable_prompts()
                    .enable_resources()
                    .build(),
            )
            .with_server_info(Implementation::new(
                self.mcp_config.server_name.clone(),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(self.mcp_config.instructions.clone())
        }

        async fn list_resources(
            &self,
            _request: Option<PaginatedRequestParams>,
            _context: RequestContext<RoleServer>,
        ) -> Result<ListResourcesResult, ErrorData> {
            Ok(ListResourcesResult::with_all_items(resources::list_resources()))
        }

        async fn read_resource(
            &self,
            request: ReadResourceRequestParams,
            _context: RequestContext<RoleServer>,
        ) -> Result<ReadResourceResponse, ErrorData> {
            resources::read_resource(&self.pool, &request.uri)
                .await
                .map(Into::into)
        }
    }
    ```

### 5. Native `rmcp` Prompts (`src/mcp/prompts.rs`)
- Delete all bespoke prompt DTO structs (`PromptArgument`, `PromptDescriptor`, `PromptMessageContent`, `PromptMessage`, `PromptGetResult`) and manual `Map<String, Value>` extraction helpers.
- Define strongly-typed parameter structs deriving `Deserialize` + `schemars::JsonSchema` with doc comments (which `#[prompt]` converts into `rmcp::model::PromptArgument` descriptions and `required` flags):
  - `ModelEnterprisePipelineArgs { domain: Option<String>, environment: Option<String> }`
  - `InvestigateOutageBlastRadiusArgs { failed_component: String, environment: Option<String> }`
  - `AuditSpofArgs { environment: Option<String>, domain: Option<String>, targets: Option<String> }`
  - `RegisterApplicationAndTopologyArgs { app_name: String, app_version: Option<String>, environment: Option<String> }`
- Define `#[prompt_router(router = prompt_router, vis = "pub(crate)")] impl DependencyGraphMcpServer` with 4 `#[prompt(...)]` methods returning `Result<GetPromptResult, ErrorData>` using `PromptMessage::new_text(Role::User, ...)`.
- Validate non-blank required strings (`failed_component`, `app_name`) and return `ErrorData::invalid_params(...)` if blank after trimming.

### 6. Native `rmcp` Resources (`src/mcp/resources.rs`)
- Delete bespoke resource DTO structs (`ResourceDescriptor`, `ResourceContent`, `ResourceReadResult`).
- `list_resources() -> Vec<rmcp::model::Resource>` constructs the 4 resources via `Resource::new(uri, name).with_description(...).with_mime_type(...)`.
- `read_resource(pool: &PgPool, uri: &str) -> Result<ReadResourceResult, ErrorData>`:
  - Uses `ResourceContents::text(content, uri).with_mime_type(mime_type)` wrapped in `ReadResourceResult::new(vec![...])`.
  - Unknown URI returns `Err(ErrorData::resource_not_found(format!("Resource not found: '{unknown}'. Call resources/list to inspect available URIs."), None))` (`-32002` for legacy peers, `-32602` for `2026-07-28+` peers automatically handled by `rmcp`).
  - Database/serialization failures return `Err(ErrorData::internal_error(...))` (`-32603`).

### 7. Native `StreamableHttpService` & Axum Integration (`src/routes.rs`, `src/state.rs`, `src/main.rs`)
- **Delete `src/mcp/rpc.rs`** and remove `pub mod rpc;` from `src/mcp/mod.rs`.
- Pass the graceful-shutdown `CancellationToken` into `build_router(state, shutdown_token)` (or construct `StreamableHttpService` in `build_router` using `state.mcp_server` and `state.shutdown_token`).
- When `state.config.mcp.enabled` is `true`, construct:
  ```rust
  let mut http_config = StreamableHttpServerConfig::default();
  http_config.legacy_session_mode = false;
  http_config.json_response = true;
  http_config.allowed_hosts = state.config.mcp.allowed_hosts.clone();
  http_config.cancellation_token = state.shutdown_token.clone();

  let mcp_server = state.mcp_server.clone();
  let mcp_service = StreamableHttpService::new(
      move || Ok((*mcp_server).clone()),
      Arc::new(NeverSessionManager::default()),
      http_config,
  );
  ```
- Mount `mcp_service` via Axum `.route_service("/mcp", ...)` / `.route_service("/api/v1/mcp", ...)` / `.route_service(&prefixed_mcp, ...)` when `config.mcp.enabled == true` (when `mcp.enabled == false`, do not mount MCP endpoints or return `503 Service Unavailable`).
- **Streamable HTTP Wire Contract Alignment**:
  - Requests include `Content-Type: application/json`, `Accept: application/json, text/event-stream`, and valid `Host` header.
  - `initialize` sends standard typed `InitializeRequestParams` (`protocolVersion`, `capabilities`, `clientInfo`).
  - `notifications/initialized` returns HTTP `202 Accepted`.
  - Requests missing `Accept` receive HTTP `406 Not Acceptable`; malformed JSON-RPC envelopes receive HTTP `400 Bad Request` with JSON-RPC `-32700` / `-32600`; unknown methods receive `-32601`; unknown tools receive `-32602`; invalid tool arguments and domain/DB errors receive HTTP `200 OK` with `result.isError = true`.
- Update `README.md` `curl` examples and `integration-tests/lib/DependencyGraphApiLibrary.py` + `integration-tests/tests/02_mcp_protocol_and_hello.robot` to match standard MCP Streamable HTTP headers and status codes.

---

## Test Strategy (TDD)

### Unit Tests
1. **`src/mcp/mod.rs`**:
   - `McpConfig::validate()` rejects empty `allowed_hosts` (`EmptyAllowedHosts`) and blank entries (`InvalidAllowedHost`), accepts valid host lists, and skips validation when `enabled = false`.
   - `McpToolError::into_call_tool_result()` produces `CallToolResult` with `is_error == Some(true)` and `"Error: ..."` text content.
2. **`src/mcp/server.rs`**:
   - `tool_router.list_all()` returns all 21 tools with valid `input_schema`, accurate `annotations`, and `output_schema` populated on object-returning tools.
   - Direct `ServerHandler` calls (`get_info`, `list_tools`, `call_tool`, `list_prompts`, `get_prompt`, `list_resources`, `read_resource`) verify end-to-end macro routing without manual `match` tables.
3. **`src/mcp/prompts.rs`**:
   - `prompt_router.list_all()` returns all 4 prompts with auto-generated `PromptArgument` definitions matching required/optional fields.
   - `prompt_router.get_prompt(...)` renders all 4 prompts, rejects missing or blank required arguments with `ErrorCode::INVALID_PARAMS` (`-32602`), and rejects unknown prompt names with `-32602`.
4. **`src/mcp/resources.rs`**:
   - Returns native `rmcp::model::Resource` and `ReadResourceResult` for all 4 URIs, verifies taxonomy parity and schema-valid worked example, verifies live PostgreSQL summary, and returns `ErrorCode::RESOURCE_NOT_FOUND` (`-32002`) on unknown URI.

### Router & Streamable HTTP Integration Tests (`src/routes.rs`)
1. `GET /hello` and `GET /api/dependency-graph/v1/hello` return `200 OK` `"Hello, World!"`.
2. `POST` with `Host: localhost`, `Content-Type: application/json`, and `Accept: application/json, text/event-stream`:
   - `initialize` (with typed `InitializeRequestParams`) returns `200 OK`, negotiated `protocolVersion`, `serverInfo`, `instructions`, and `capabilities` (`tools`, `prompts`, `resources`).
   - `notifications/initialized` returns `202 Accepted`.
   - `ping` returns `200 OK` with `{}`.
   - `tools/list` returns 21 tools with `inputSchema`, `outputSchema` (for object outputs), and `annotations`.
   - `tools/call` for `hello` returns `isError: false` on valid trimmed name and `isError: true` on blank name; structured tool calls populate both `content` text JSON and `structuredContent`.
   - `tools/call` with invalid arguments returns `isError: true`; unknown tool returns `-32602`.
   - `prompts/list`, `prompts/get` (valid + missing required arg `-32602` + unknown `-32602`).
   - `resources/list`, `resources/read` (static docs + live `depgraph://graph/summary` + unknown URI `-32002`).
   - Missing `Accept` header returns `406 Not Acceptable`; disallowed `Host` header returns `403 Forbidden`; invalid JSON-RPC envelope returns `400 Bad Request` (`-32600`); unknown method returns `-32601`.

### Robot Framework Integration Tests (`make test-robot`)
- Update `DependencyGraphApiLibrary.py` to send `Accept: application/json, text/event-stream` and typed `initialize` params, and expect `202` on `notifications/initialized`.
- Update `02_mcp_protocol_and_hello.robot` for `202` notification status, `outputSchema` verification, `-32602` on unknown tool, and `isError: true` on invalid tool arguments.
- All 5 Robot Framework suites (`01`–`05`) pass cleanly against the live binary (`:8080` + `:8079` + PostgreSQL).

### Verification Gate
- `cargo clippy --manifest-path dependency-graph-container/Cargo.toml --all-targets -- -D warnings` — 0 warnings, 0 errors.
- `make test` — 100% pass.
- `make test-robot` — 100% pass across all 5 suites.
- `make helm-lint` — 0 failures.
