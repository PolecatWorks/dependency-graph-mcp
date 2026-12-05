use crate::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::time::Instant;
use tracing::{debug, warn};

const PROTOCOL_VERSION: &str = "2024-11-05";

fn jsonrpc_ok(id: Value, result: Value) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        })),
    )
        .into_response()
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": code,
                "message": message.into(),
            },
        })),
    )
        .into_response()
}

pub async fn handle_json_rpc(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let started = Instant::now();
    let id = payload.get("id").cloned().unwrap_or(Value::Null);

    let Some(method) = payload.get("method").and_then(Value::as_str) else {
        warn!("MCP JSON-RPC request missing 'method' field");
        return jsonrpc_error(id, -32600, "Invalid Request: missing 'method'");
    };

    if !state.config.mcp.enabled {
        return jsonrpc_error(id, -32000, "MCP server is disabled");
    }

    match method {
        "initialize" => {
            debug!(
                method = "initialize",
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP initialize"
            );
            jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": state.config.mcp.server_name,
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": state.config.mcp.instructions,
                }),
            )
        }
        "notifications/initialized" => {
            debug!(
                method = "notifications/initialized",
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP notifications/initialized"
            );
            StatusCode::NO_CONTENT.into_response()
        }
        "ping" => {
            debug!(
                method = "ping",
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP ping"
            );
            jsonrpc_ok(id, json!({}))
        }
        "tools/list" => {
            let tools = state.mcp_server.list_tools();
            let tool_count = tools.len();
            debug!(
                method = "tools/list",
                tool_count,
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP tools/list"
            );
            jsonrpc_ok(id, json!({ "tools": tools }))
        }
        "tools/call" => {
            let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
            let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
                warn!("MCP tools/call missing 'params.name'");
                return jsonrpc_error(id, -32602, "Invalid params: missing 'params.name'");
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            match state.mcp_server.call_tool(tool_name, arguments).await {
                Ok(value) => {
                    let text = match value {
                        Value::String(s) => s,
                        other => serde_json::to_string_pretty(&other)
                            .unwrap_or_else(|_| other.to_string()),
                    };
                    debug!(
                        method = "tools/call",
                        tool = tool_name,
                        outcome = "ok",
                        elapsed_ms = started.elapsed().as_millis(),
                        "Handled MCP tools/call"
                    );
                    jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "isError": false,
                        }),
                    )
                }
                Err(err) => {
                    warn!(
                        method = "tools/call",
                        tool = tool_name,
                        outcome = "error",
                        error = %err,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP tool execution error"
                    );
                    jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": format!("Error: {err}") }],
                            "isError": true,
                        }),
                    )
                }
            }
        }
        unknown => {
            warn!(method = unknown, "Unknown MCP JSON-RPC method");
            jsonrpc_error(id, -32601, format!("Method not found: '{unknown}'"))
        }
    }
}
