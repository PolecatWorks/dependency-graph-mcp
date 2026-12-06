use crate::scenario::{
    error::ScenarioError,
    model::SnapshotInput,
    snapshot::{ExportQuery, diff_snapshot, export_snapshot, import_snapshot},
};
use crate::state::AppState;
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tower_http::trace::TraceLayer;

async fn hello_handler() -> &'static str {
    "Hello, World!"
}

async fn mcp_disabled_handler() -> (StatusCode, &'static str) {
    (StatusCode::SERVICE_UNAVAILABLE, "MCP server is disabled")
}

#[derive(Debug, Default, Deserialize)]
struct SnapshotExportParams {
    environment: Option<String>,
    layer: Option<String>,
    domain: Option<String>,
    format: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SnapshotImportParams {
    #[serde(default)]
    replace: bool,
    format: Option<String>,
}

struct SnapshotHttpError(ScenarioError);

impl From<ScenarioError> for SnapshotHttpError {
    fn from(err: ScenarioError) -> Self {
        Self(err)
    }
}

impl IntoResponse for SnapshotHttpError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            ScenarioError::Database(_) => StatusCode::SERVICE_UNAVAILABLE,
            ScenarioError::UnsupportedFormat(_) => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ScenarioError::Json(_)
            | ScenarioError::Yaml(_)
            | ScenarioError::Graph(_)
            | ScenarioError::Analysis(_)
            | ScenarioError::InvalidScenario(_) => StatusCode::BAD_REQUEST,
            ScenarioError::Io(_) | ScenarioError::Http(_) | ScenarioError::RemoteApi { .. } => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponseFormat {
    Json,
    Yaml,
}

fn negotiate_response_format(
    query_format: Option<&str>,
    headers: &HeaderMap,
) -> Result<ResponseFormat, ScenarioError> {
    if let Some(fmt) = query_format.map(|s| s.trim().to_lowercase()) {
        return match fmt.as_str() {
            "" | "json" => Ok(ResponseFormat::Json),
            "yaml" | "yml" => Ok(ResponseFormat::Yaml),
            other => Err(ScenarioError::UnsupportedFormat(format!(
                "unsupported format '{other}' (expected 'json' or 'yaml')"
            ))),
        };
    }
    if let Some(accept) = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()) {
        let lower = accept.to_lowercase();
        if (lower.contains("application/yaml")
            || lower.contains("application/x-yaml")
            || lower.contains("text/yaml"))
            && !lower.contains("application/json")
        {
            return Ok(ResponseFormat::Yaml);
        }
    }
    Ok(ResponseFormat::Json)
}

fn serialize_response<T: Serialize>(
    value: &T,
    format: ResponseFormat,
) -> Result<Response, ScenarioError> {
    match format {
        ResponseFormat::Json => {
            let body = serde_json::to_vec(value)?;
            Ok((
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                )],
                body,
            )
                .into_response())
        }
        ResponseFormat::Yaml => {
            let body = serde_yaml::to_string(value)?;
            Ok((
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/yaml"),
                )],
                body,
            )
                .into_response())
        }
    }
}

fn parse_snapshot_input(headers: &HeaderMap, body: &str) -> Result<SnapshotInput, ScenarioError> {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_lowercase();
    if ct.contains("yaml") || ct.contains("yml") {
        SnapshotInput::parse_yaml(body)
    } else if ct.contains("json") || ct.is_empty() {
        SnapshotInput::parse_json(body)
    } else {
        Err(ScenarioError::UnsupportedFormat(format!(
            "unsupported Content-Type '{ct}' (expected application/json or application/yaml)"
        )))
    }
}

async fn snapshot_export_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SnapshotExportParams>,
) -> Result<Response, SnapshotHttpError> {
    let fmt = negotiate_response_format(params.format.as_deref(), &headers)?;
    let query = ExportQuery {
        environment: params.environment,
        layer: params.layer,
        domain: params.domain,
    };
    let snap = export_snapshot(&state.pool, &query).await?;
    Ok(serialize_response(&snap, fmt)?)
}

async fn snapshot_import_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SnapshotImportParams>,
    body: String,
) -> Result<Response, SnapshotHttpError> {
    let fmt = negotiate_response_format(params.format.as_deref(), &headers)?;
    let input = parse_snapshot_input(&headers, &body)?;
    let result = import_snapshot(&state.pool, input, params.replace).await?;
    Ok(serialize_response(&result, fmt)?)
}

async fn snapshot_diff_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SnapshotExportParams>,
    body: String,
) -> Result<Response, SnapshotHttpError> {
    let fmt = negotiate_response_format(params.format.as_deref(), &headers)?;
    let input = parse_snapshot_input(&headers, &body)?;
    let scope = ExportQuery {
        environment: params.environment,
        layer: params.layer,
        domain: params.domain,
    };
    let result = diff_snapshot(&state.pool, input, &scope).await?;
    Ok(serialize_response(&result, fmt)?)
}

pub fn build_router(state: AppState) -> Router {
    let prefix = state.config.api_prefix.trim_end_matches('/');
    let has_prefix = !prefix.is_empty() && prefix != "/";
    let prefixed_hello = has_prefix.then(|| format!("{prefix}/hello"));
    let prefixed_mcp = has_prefix.then(|| format!("{prefix}/mcp"));

    let mut router = Router::new()
        .route("/hello", get(hello_handler))
        .route("/snapshot", get(snapshot_export_handler))
        .route("/snapshot/import", post(snapshot_import_handler))
        .route("/snapshot/diff", post(snapshot_diff_handler));

    if let Some(ref path) = prefixed_hello
        && path != "/hello"
    {
        router = router.route(path, get(hello_handler));
    }
    if has_prefix {
        router = router
            .route(&format!("{prefix}/snapshot"), get(snapshot_export_handler))
            .route(
                &format!("{prefix}/snapshot/import"),
                post(snapshot_import_handler),
            )
            .route(
                &format!("{prefix}/snapshot/diff"),
                post(snapshot_diff_handler),
            );
    }

    if state.config.mcp.enabled {
        let mut http_config = StreamableHttpServerConfig::default();
        http_config.legacy_session_mode = false;
        http_config.json_response = true;
        http_config.allowed_hosts = state.config.mcp.allowed_hosts.clone();
        http_config.cancellation_token = state.shutdown_token.clone();

        let mcp_server = state.mcp_server.clone();
        let mcp_service = StreamableHttpService::new(
            move || Ok(mcp_server.clone()),
            Arc::new(NeverSessionManager::default()),
            http_config,
        );

        router = router
            .route_service("/mcp", mcp_service.clone())
            .route_service("/api/v1/mcp", mcp_service.clone());

        if let Some(ref path) = prefixed_mcp
            && path != "/mcp"
            && path != "/api/v1/mcp"
        {
            router = router.route_service(path, mcp_service);
        }
    } else {
        router = router
            .route("/mcp", axum::routing::any(mcp_disabled_handler))
            .route("/api/v1/mcp", axum::routing::any(mcp_disabled_handler));
        if let Some(ref path) = prefixed_mcp
            && path != "/mcp"
            && path != "/api/v1/mcp"
        {
            router = router.route(path, axum::routing::any(mcp_disabled_handler));
        }
    }

    router.layer(TraceLayer::new_for_http()).with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::db::{DatabaseConfig, DatabaseUrlConfig, test_support};
    use crate::logging::LoggingConfig;
    use crate::mcp::McpConfig;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use hams::hams::config::HamsConfig;
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt;

    async fn test_router() -> Router {
        let pool = test_support::test_pool().await;
        let hams: HamsConfig = serde_json::from_value(json!({
            "address": "127.0.0.1:8079",
            "name": "dependency-graph-mcp",
            "version": "0.1.0",
            "logging": false
        }))
        .unwrap();
        let config = AppConfig {
            api_prefix: "/api/dependency-graph/v1".to_string(),
            database: DatabaseConfig {
                url: DatabaseUrlConfig::new(test_support::test_database_url()),
                pool_size: 5,
                timeout_seconds: 10,
            },
            server_host: "127.0.0.1".to_string(),
            server_port: 8080,
            hams,
            mcp: McpConfig::default(),
            logging: LoggingConfig::default(),
        };
        build_router(AppState::new(pool, config, CancellationToken::new()))
    }

    async fn post_mcp(app: &Router, path: &str, body: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method("POST")
            .uri(path)
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let parsed = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                Value::String(String::from_utf8_lossy(&bytes).into_owned())
            })
        };
        (status, parsed)
    }

    fn init_payload(id: i64) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {
                    "name": "router-test-client",
                    "version": "0.1.0"
                }
            }
        })
    }

    #[tokio::test]
    async fn test_hello_endpoints_return_ok() {
        let app = test_router().await;

        for uri in ["/hello", "/api/dependency-graph/v1/hello"] {
            let req = Request::builder()
                .method("GET")
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(bytes.as_ref(), b"Hello, World!");
        }
    }

    #[tokio::test]
    async fn test_mcp_streamable_http_headers_and_dns_rebinding_guards() {
        let app = test_router().await;

        // Missing Accept header -> 406 Not Acceptable
        let req_no_accept = Request::builder()
            .method("POST")
            .uri("/api/dependency-graph/v1/mcp")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .body(Body::from(init_payload(1).to_string()))
            .unwrap();
        let resp = app.clone().oneshot(req_no_accept).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_ACCEPTABLE);

        // Disallowed Host header -> 403 Forbidden (DNS rebinding guard)
        let req_bad_host = Request::builder()
            .method("POST")
            .uri("/api/dependency-graph/v1/mcp")
            .header("host", "evil.example.com")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(Body::from(init_payload(1).to_string()))
            .unwrap();
        let resp = app.clone().oneshot(req_bad_host).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_mcp_lifecycle_hello_and_protocol_errors() {
        let app = test_router().await;

        // 1. initialize
        let (status, body) =
            post_mcp(&app, "/api/dependency-graph/v1/mcp", init_payload(1)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(body["result"]["serverInfo"]["name"], "dependency-graph-mcp");
        assert!(!body["result"]["instructions"].as_str().unwrap().is_empty());

        // 2. notifications/initialized -> 202 Accepted
        let (status, _) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);

        // 3. ping -> {}
        let (status, body) = post_mcp(
            &app,
            "/api/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"], json!({}));

        // 4. tools/list -> 25 tools with inputSchema, annotations, and outputSchema
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let tools = body["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 25);
        let hello_tool = tools.iter().find(|t| t["name"] == "hello").unwrap();
        assert_eq!(hello_tool["inputSchema"]["type"], "object");
        assert!(hello_tool["inputSchema"]["properties"]["name"].is_object());
        assert_eq!(hello_tool["annotations"]["readOnlyHint"], true);

        let blast_tool = tools
            .iter()
            .find(|t| t["name"] == "analyze_blast_radius")
            .unwrap();
        assert_eq!(blast_tool["outputSchema"]["type"], "object");

        // 5. tools/call hello valid trimmed
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {"name": "hello", "arguments": {"name": "  Antigravity  "}}
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["isError"], false);
        assert_eq!(body["result"]["content"][0]["text"], "Hello, Antigravity!");

        // 6. tools/call hello empty -> isError: true
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {"name": "hello", "arguments": {"name": "   "}}
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["isError"], true);

        // 7. tools/call invalid arguments -> isError: true (self-correctable tool error)
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {"name": "hello", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["isError"], true);

        // 8. Protocol errors: missing method (-32600), unknown method (-32601), missing params.name (-32600), unknown tool (-32602)
        let (status, body) = post_mcp(&app, "/mcp", json!({"jsonrpc": "2.0", "id": 7})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], -32600);

        let (_, body) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "id": 8, "method": "bogus/method"}),
        )
        .await;
        assert_eq!(body["error"]["code"], -32601);

        let (status, body) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["error"]["code"], -32602);

        let (_, body) = post_mcp(
            &app,
            "/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/call",
                "params": {"name": "nonexistent_tool", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(body["error"]["code"], -32602);
    }

    #[tokio::test]
    async fn test_mcp_prompts_and_resources_over_http() {
        let app = test_router().await;

        // initialize advertises tools, prompts, and resources
        let (status, init) =
            post_mcp(&app, "/api/dependency-graph/v1/mcp", init_payload(100)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(init["result"]["capabilities"]["prompts"].is_object());
        assert!(init["result"]["capabilities"]["resources"].is_object());

        // prompts/list
        let (_, list) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 101, "method": "prompts/list", "params": {}}),
        )
        .await;
        assert_eq!(list["result"]["prompts"].as_array().unwrap().len(), 5);

        // prompts/get valid parameterized prompt
        let (_, rendered) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 102,
                "method": "prompts/get",
                "params": {
                    "name": "investigate_outage_blast_radius",
                    "arguments": {"failed_component": "sftp-partner-eu", "environment": "prod"}
                }
            }),
        )
        .await;
        let prompt_text = rendered["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(prompt_text.contains("sftp-partner-eu"));
        assert!(prompt_text.contains("analyze_blast_radius"));

        // prompts/get missing required argument -> -32602
        let (_, missing_arg) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 103,
                "method": "prompts/get",
                "params": {"name": "investigate_outage_blast_radius", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(missing_arg["error"]["code"], -32602);

        // resources/list
        let (_, res_list) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 104, "method": "resources/list", "params": {}}),
        )
        .await;
        assert_eq!(res_list["result"]["resources"].as_array().unwrap().len(), 4);

        // resources/read static taxonomy & live summary
        let (_, tax_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 105,
                "method": "resources/read",
                "params": {"uri": "depgraph://docs/taxonomy"}
            }),
        )
        .await;
        assert_eq!(
            tax_resp["result"]["contents"][0]["mimeType"],
            "application/json"
        );
        let tax_val: Value =
            serde_json::from_str(tax_resp["result"]["contents"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(tax_val["layers"].as_array().unwrap().len(), 6);

        let (_, summary_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 106,
                "method": "resources/read",
                "params": {"uri": "depgraph://graph/summary"}
            }),
        )
        .await;
        let summary_val: Value = serde_json::from_str(
            summary_resp["result"]["contents"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert!(summary_val["total_nodes"].is_i64());

        // resources/read unknown URI -> -32002
        let (_, missing_res) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 107,
                "method": "resources/read",
                "params": {"uri": "depgraph://docs/nope"}
            }),
        )
        .await;
        assert_eq!(missing_res["error"]["code"], -32002);
    }

    #[tokio::test]
    async fn test_mcp_curation_and_env_coupling_over_http() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;
        let app = test_router().await;

        // Register app + prod & dev deployments sharing a global WAF
        let (_, reg) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 201,
                "method": "tools/call",
                "params": {
                    "name": "app_register_dependencies",
                    "arguments": {
                        "app_name": "http-curation-app",
                        "app_version": "1.0.0",
                        "dependencies": []
                    }
                }
            }),
        )
        .await;
        assert_eq!(reg["result"]["isError"], false);

        for (dep, env) in [("http-app-prod", "prod"), ("http-app-dev", "dev")] {
            let (_, dep_resp) = post_mcp(
                &app,
                "/api/dependency-graph/v1/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 202,
                    "method": "tools/call",
                    "params": {
                        "name": "deployment_register",
                        "arguments": {
                            "app_name": "http-curation-app",
                            "app_version": "1.0.0",
                            "deployment_name": dep,
                            "environment": env,
                            "infrastructure_links": [
                                {
                                    "relation": "PROTECTED_BY",
                                    "node_kind": "waf",
                                    "name": "shared-waf",
                                    "shared": true,
                                    "criticality": "redundant",
                                    "redundancy_group": "edge-waf"
                                }
                            ]
                        }
                    }
                }),
            )
            .await;
            assert_eq!(dep_resp["result"]["isError"], false);
        }

        // node_get
        let (_, node_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 203,
                "method": "tools/call",
                "params": {
                    "name": "node_get",
                    "arguments": {"canonical_key": "deployment:http-app-prod"}
                }
            }),
        )
        .await;
        assert_eq!(node_resp["result"]["isError"], false);
        let node_sc = &node_resp["result"]["structuredContent"];
        assert_eq!(node_sc["node"]["canonical_key"], "deployment:http-app-prod");
        assert_eq!(
            node_sc["outgoing_edges"][0]["redundancy_group"],
            "edge-waf"
        );

        // edge_get
        let (_, edge_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 204,
                "method": "tools/call",
                "params": {
                    "name": "edge_get",
                    "arguments": {
                        "source_key": "deployment:http-app-prod",
                        "relation": "PROTECTED_BY",
                        "target_key": "infra:waf:shared-waf"
                    }
                }
            }),
        )
        .await;
        assert_eq!(edge_resp["result"]["isError"], false);
        assert_eq!(
            edge_resp["result"]["structuredContent"]["criticality"],
            "redundant"
        );

        // analyze_environment_coupling detects shared WAF
        let (_, coupling_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 205,
                "method": "tools/call",
                "params": {
                    "name": "analyze_environment_coupling",
                    "arguments": {"environments": ["dev", "prod"]}
                }
            }),
        )
        .await;
        assert_eq!(coupling_resp["result"]["isError"], false);
        assert_eq!(
            coupling_resp["result"]["structuredContent"]["isolated"],
            false
        );
        assert_eq!(
            coupling_resp["result"]["structuredContent"]["shared_dependencies"][0]["canonical_key"],
            "infra:waf:shared-waf"
        );

        // edge_delete severs the link and leaves both nodes intact
        let (_, del_resp) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 206,
                "method": "tools/call",
                "params": {
                    "name": "edge_delete",
                    "arguments": {
                        "source_key": "deployment:http-app-prod",
                        "relation": "PROTECTED_BY",
                        "target_key": "infra:waf:shared-waf"
                    }
                }
            }),
        )
        .await;
        assert_eq!(del_resp["result"]["isError"], false);
        assert_eq!(del_resp["result"]["structuredContent"]["deleted"], true);

        // Subsequent analyze_environment_coupling is now isolated=true
        let (_, after_del) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 207,
                "method": "tools/call",
                "params": {
                    "name": "analyze_environment_coupling",
                    "arguments": {"environments": ["dev", "prod"]}
                }
            }),
        )
        .await;
        assert_eq!(after_del["result"]["isError"], false);
        assert_eq!(after_del["result"]["structuredContent"]["isolated"], true);

        test_support::truncate_graph(&pool).await;
    }

    #[tokio::test]
    async fn test_snapshot_rest_import_export_diff_yaml_and_json() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;
        let app = test_router().await;

        let scenario_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/acme-finops/environment.yaml");
        let scenario_yaml = std::fs::read_to_string(scenario_path).unwrap();

        // 1. POST /snapshot/import with YAML + replace=true
        let imp_req = Request::builder()
            .method("POST")
            .uri("/api/dependency-graph/v1/snapshot/import?replace=true")
            .header("content-type", "application/yaml")
            .body(Body::from(scenario_yaml.clone()))
            .unwrap();
        let imp_resp = app.clone().oneshot(imp_req).await.unwrap();
        assert_eq!(imp_resp.status(), StatusCode::OK);
        let imp_bytes = imp_resp.into_body().collect().await.unwrap().to_bytes();
        let imp_json: Value = serde_json::from_slice(&imp_bytes).unwrap();
        assert_eq!(imp_json["mode"], "scenario");
        assert_eq!(imp_json["replaced_existing"], true);
        assert!(imp_json["nodes_upserted"].as_u64().unwrap() >= 30);

        // 2. GET /snapshot?format=yaml returns valid YAML canonical snapshot
        let exp_req = Request::builder()
            .method("GET")
            .uri("/api/dependency-graph/v1/snapshot?format=yaml")
            .body(Body::empty())
            .unwrap();
        let exp_resp = app.clone().oneshot(exp_req).await.unwrap();
        assert_eq!(exp_resp.status(), StatusCode::OK);
        assert_eq!(
            exp_resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/yaml"
        );
        let exp_bytes = exp_resp.into_body().collect().await.unwrap().to_bytes();
        let exp_val: Value = serde_yaml::from_slice(&exp_bytes).unwrap();
        assert_eq!(exp_val["format_version"], 1);
        assert_eq!(
            exp_val["nodes"].as_array().unwrap().len() as u64,
            imp_json["nodes_upserted"].as_u64().unwrap()
        );

        // 3. POST /snapshot/diff against same YAML -> matches == true
        let diff_req = Request::builder()
            .method("POST")
            .uri("/api/dependency-graph/v1/snapshot/diff")
            .header("content-type", "application/yaml")
            .body(Body::from(scenario_yaml))
            .unwrap();
        let diff_resp = app.clone().oneshot(diff_req).await.unwrap();
        assert_eq!(diff_resp.status(), StatusCode::OK);
        let diff_bytes = diff_resp.into_body().collect().await.unwrap().to_bytes();
        let diff_json: Value = serde_json::from_slice(&diff_bytes).unwrap();
        assert_eq!(diff_json["matches"], true);

        // 4. Malformed payload returns 400 Bad Request (never 200 OK error)
        let bad_req = Request::builder()
            .method("POST")
            .uri("/api/dependency-graph/v1/snapshot/import")
            .header("content-type", "application/json")
            .body(Body::from("{not valid json"))
            .unwrap();
        let bad_resp = app.clone().oneshot(bad_req).await.unwrap();
        assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

        test_support::truncate_graph(&pool).await;
    }
}
