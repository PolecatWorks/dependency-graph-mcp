use crate::mcp::rpc::handle_json_rpc;
use crate::state::AppState;
use axum::{
    Router,
    routing::{get, post},
};
use tower_http::trace::TraceLayer;

async fn hello_handler() -> &'static str {
    "Hello, World!"
}

pub fn build_router(state: AppState) -> Router {
    let prefix = state.config.api_prefix.trim_end_matches('/');

    let mut router = Router::new()
        .route("/hello", get(hello_handler))
        .route("/mcp", post(handle_json_rpc))
        .route("/api/v1/mcp", post(handle_json_rpc));

    if !prefix.is_empty() && prefix != "/" {
        let prefixed_hello = format!("{prefix}/hello");
        let prefixed_mcp = format!("{prefix}/mcp");
        if prefixed_hello != "/hello" {
            router = router.route(&prefixed_hello, get(hello_handler));
        }
        if prefixed_mcp != "/mcp" && prefixed_mcp != "/api/v1/mcp" {
            router = router.route(&prefixed_mcp, post(handle_json_rpc));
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
        build_router(AppState::new(pool, config))
    }

    async fn post_mcp(app: &Router, path: &str, body: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let parsed = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, parsed)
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
    async fn test_mcp_lifecycle_hello_and_protocol_errors() {
        let app = test_router().await;

        // 1. initialize
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(body["result"]["serverInfo"]["name"], "dependency-graph-mcp");
        assert!(!body["result"]["instructions"].as_str().unwrap().is_empty());

        // 2. notifications/initialized -> 204
        let (status, _) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        // 3. ping -> {}
        let (status, body) = post_mcp(
            &app,
            "/api/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"], json!({}));

        // 4. tools/list -> contains hello with valid JSON schema
        let (status, body) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let tools = body["result"]["tools"].as_array().unwrap();
        let hello_tool = tools.iter().find(|t| t["name"] == "hello").unwrap();
        assert_eq!(hello_tool["inputSchema"]["type"], "object");
        assert!(hello_tool["inputSchema"]["properties"]["name"].is_object());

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

        // 7. Protocol errors: missing method (-32600), unknown method (-32601), missing params.name (-32602), unknown tool (isError: true)
        let (_, body) = post_mcp(&app, "/mcp", json!({"jsonrpc": "2.0", "id": 6})).await;
        assert_eq!(body["error"]["code"], -32600);

        let (_, body) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "id": 7, "method": "bogus/method"}),
        )
        .await;
        assert_eq!(body["error"]["code"], -32601);

        let (_, body) = post_mcp(
            &app,
            "/mcp",
            json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {}}),
        )
        .await;
        assert_eq!(body["error"]["code"], -32602);

        let (_, body) = post_mcp(
            &app,
            "/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": {"name": "nonexistent_tool", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(body["result"]["isError"], true);
    }

    #[tokio::test]
    async fn test_mcp_prompts_and_resources_over_http() {
        let app = test_router().await;

        // initialize advertises tools, prompts, and resources
        let (status, init) = post_mcp(
            &app,
            "/api/dependency-graph/v1/mcp",
            json!({"jsonrpc": "2.0", "id": 100, "method": "initialize", "params": {}}),
        )
        .await;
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
        assert_eq!(list["result"]["prompts"].as_array().unwrap().len(), 4);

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
}
