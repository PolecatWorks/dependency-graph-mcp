pub mod prompts;
pub mod resources;
pub mod server;

use crate::analysis::error::AnalysisError;
use crate::graph::error::GraphError;
use rmcp::{
    ErrorData,
    handler::server::tool::IntoCallToolResult,
    model::{CallToolResponse, CallToolResult, ContentBlock},
};
use serde::{Deserialize, Serialize};

#[derive(thiserror::Error, Debug)]
pub enum McpError {
    #[error("MCP server_name cannot be empty")]
    EmptyServerName,
    #[error("MCP instructions cannot be empty")]
    EmptyInstructions,
    #[error("MCP allowed_hosts cannot be empty when MCP is enabled")]
    EmptyAllowedHosts,
    #[error("MCP allowed_hosts contains invalid empty host entry: '{0}'")]
    InvalidAllowedHost(String),
    #[error("Greeting name cannot be empty")]
    EmptyGreetingName,
    #[error(transparent)]
    Graph(#[from] GraphError),
    #[error(transparent)]
    Analysis(#[from] AnalysisError),
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Wrapper that converts domain, validation, and database errors into MCP tool error results
/// (`isError: true`) so connected chat clients receive actionable error text rather than
/// opaque JSON-RPC protocol errors.
#[derive(Debug)]
pub struct McpToolError(pub McpError);

impl From<McpError> for McpToolError {
    fn from(err: McpError) -> Self {
        Self(err)
    }
}

impl From<GraphError> for McpToolError {
    fn from(err: GraphError) -> Self {
        Self(McpError::from(err))
    }
}

impl From<AnalysisError> for McpToolError {
    fn from(err: AnalysisError) -> Self {
        Self(McpError::from(err))
    }
}

impl From<sqlx::Error> for McpToolError {
    fn from(err: sqlx::Error) -> Self {
        Self(McpError::from(err))
    }
}

impl IntoCallToolResult for McpToolError {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        Ok(CallToolResult::error(vec![ContentBlock::text(format!("Error: {}", self.0))]).into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpConfig {
    pub enabled: bool,
    pub server_name: String,
    pub instructions: String,
    pub allowed_hosts: Vec<String>,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            server_name: "dependency-graph-mcp".to_string(),
            instructions: "Dependency Graph MCP Server for modeling application crate dependencies, deployment/infrastructure topologies, and enterprise data, API-enrichment, and event pipelines for end-to-end lineage and common-mode failure analysis. Express data/event edges naturally (READS, WRITES, CALLS, TRIGGERS, EMITS, STORED_IN, STREAMED_VIA, HOSTED_ON, EXECUTED_BY); criticality defaults to required (AND) unless marked optional or redundant. Inspect prompts/list for guided workflows and resources/list (depgraph://docs/modeling-guide, depgraph://docs/taxonomy, depgraph://docs/examples/enterprise-pipeline, depgraph://graph/summary) for full modeling guidance.".to_string(),
            allowed_hosts: vec![
                "localhost".to_string(),
                "127.0.0.1".to_string(),
                "::1".to_string(),
            ],
        }
    }
}

impl McpConfig {
    pub fn validate(&self) -> Result<(), McpError> {
        if self.enabled {
            if self.server_name.trim().is_empty() {
                return Err(McpError::EmptyServerName);
            }
            if self.instructions.trim().is_empty() {
                return Err(McpError::EmptyInstructions);
            }
            if self.allowed_hosts.is_empty() {
                return Err(McpError::EmptyAllowedHosts);
            }
            for host in &self.allowed_hosts {
                if host.trim().is_empty() {
                    return Err(McpError::InvalidAllowedHost(host.clone()));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_mcp_config() {
        let config = McpConfig::default();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn test_empty_server_name_rejected() {
        let config = McpConfig {
            server_name: "   ".to_string(),
            ..McpConfig::default()
        };
        assert!(matches!(config.validate(), Err(McpError::EmptyServerName)));
    }

    #[test]
    fn test_empty_instructions_rejected() {
        let config = McpConfig {
            instructions: "   ".to_string(),
            ..McpConfig::default()
        };
        assert!(matches!(
            config.validate(),
            Err(McpError::EmptyInstructions)
        ));
    }

    #[test]
    fn test_empty_or_blank_allowed_hosts_rejected() {
        let empty = McpConfig {
            allowed_hosts: vec![],
            ..McpConfig::default()
        };
        assert!(matches!(empty.validate(), Err(McpError::EmptyAllowedHosts)));

        let blank_entry = McpConfig {
            allowed_hosts: vec!["localhost".to_string(), "   ".to_string()],
            ..McpConfig::default()
        };
        assert!(matches!(
            blank_entry.validate(),
            Err(McpError::InvalidAllowedHost(_))
        ));
    }

    #[test]
    fn test_disabled_skips_validation() {
        let config = McpConfig {
            enabled: false,
            server_name: String::new(),
            instructions: String::new(),
            allowed_hosts: vec![],
        };
        assert!(config.validate().is_ok());
    }

    #[test]
    fn test_mcp_tool_error_converts_to_is_error_call_tool_result() {
        let response = McpToolError::from(McpError::EmptyGreetingName)
            .into_call_tool_result()
            .expect("McpToolError must produce CallToolResult::error");
        let CallToolResponse::Complete(result) = response else {
            panic!("expected Complete CallToolResult");
        };
        assert_eq!(result.is_error, Some(true));
        let text = result.content[0].as_text().expect("text content");
        assert!(text.text.starts_with("Error: "));
        assert!(text.text.contains("Greeting name cannot be empty"));
    }
}
