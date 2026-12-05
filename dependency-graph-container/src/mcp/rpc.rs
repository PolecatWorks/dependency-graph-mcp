use crate::mcp::{McpError, prompts, resources};
use crate::state::AppState;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Map, Value, json};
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
                        "tools": {},
                        "prompts": {},
                        "resources": {}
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
        "prompts/list" => {
            let prompt_list = prompts::list_prompts();
            debug!(
                method = "prompts/list",
                prompt_count = prompt_list.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP prompts/list"
            );
            jsonrpc_ok(id, json!({ "prompts": prompt_list }))
        }
        "prompts/get" => {
            let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
            let Some(prompt_name) = params.get("name").and_then(Value::as_str) else {
                warn!("MCP prompts/get missing 'params.name'");
                return jsonrpc_error(id, -32602, "Invalid params: missing 'params.name'");
            };
            let arguments = match params.get("arguments") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(map)) => map.clone(),
                Some(_) => {
                    return jsonrpc_error(
                        id,
                        -32602,
                        "Invalid params: 'params.arguments' must be an object",
                    );
                }
            };

            match prompts::get_prompt(prompt_name, &arguments) {
                Ok(rendered) => {
                    debug!(
                        method = "prompts/get",
                        prompt = prompt_name,
                        outcome = "ok",
                        elapsed_ms = started.elapsed().as_millis(),
                        "Handled MCP prompts/get"
                    );
                    match serde_json::to_value(rendered) {
                        Ok(val) => jsonrpc_ok(id, val),
                        Err(err) => {
                            jsonrpc_error(id, -32603, format!("Serialization error: {err}"))
                        }
                    }
                }
                Err(err) => {
                    warn!(
                        method = "prompts/get",
                        prompt = prompt_name,
                        error = %err,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP prompts/get error"
                    );
                    jsonrpc_error(id, -32602, err.to_string())
                }
            }
        }
        "resources/list" => {
            let resource_list = resources::list_resources();
            debug!(
                method = "resources/list",
                resource_count = resource_list.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "Handled MCP resources/list"
            );
            jsonrpc_ok(id, json!({ "resources": resource_list }))
        }
        "resources/read" => {
            let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
            let Some(uri) = params.get("uri").and_then(Value::as_str) else {
                warn!("MCP resources/read missing 'params.uri'");
                return jsonrpc_error(id, -32602, "Invalid params: missing 'params.uri'");
            };

            match resources::read_resource(&state.pool, uri).await {
                Ok(result) => {
                    debug!(
                        method = "resources/read",
                        uri,
                        outcome = "ok",
                        elapsed_ms = started.elapsed().as_millis(),
                        "Handled MCP resources/read"
                    );
                    match serde_json::to_value(result) {
                        Ok(val) => jsonrpc_ok(id, val),
                        Err(err) => {
                            jsonrpc_error(id, -32603, format!("Serialization error: {err}"))
                        }
                    }
                }
                Err(McpError::ResourceNotFound(missing)) => {
                    warn!(
                        method = "resources/read",
                        uri = missing,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP resource not found"
                    );
                    jsonrpc_error(
                        id,
                        -32002,
                        format!(
                            "Resource not found: '{missing}'. Call resources/list to inspect available URIs."
                        ),
                    )
                }
                Err(err) => {
                    warn!(
                        method = "resources/read",
                        uri,
                        error = %err,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP resources/read internal error"
                    );
                    jsonrpc_error(
                        id,
                        -32603,
                        format!("Internal error reading resource: {err}"),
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
