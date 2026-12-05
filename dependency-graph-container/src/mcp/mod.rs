pub mod prompts;
pub mod resources;
pub mod rpc;
pub mod server;

use crate::analysis::error::AnalysisError;
use crate::graph::error::GraphError;
use serde::{Deserialize, Serialize};

#[derive(thiserror::Error, Debug)]
pub enum McpError {
    #[error("MCP server_name cannot be empty")]
    EmptyServerName,
    #[error("MCP instructions cannot be empty")]
    EmptyInstructions,
    #[error("Unknown MCP tool: '{0}'")]
    ToolNotFound(String),
    #[error("Invalid tool arguments: {0}")]
    InvalidArguments(String),
    #[error("Greeting name cannot be empty")]
    EmptyGreetingName,
    #[error("Unknown MCP prompt: '{0}'")]
    PromptNotFound(String),
    #[error("Missing required argument '{argument}' for prompt '{prompt}'")]
    MissingPromptArgument { prompt: String, argument: String },
    #[error("Resource not found: '{0}'")]
    ResourceNotFound(String),
    #[error(transparent)]
    Graph(#[from] GraphError),
    #[error(transparent)]
    Analysis(#[from] AnalysisError),
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpConfig {
    pub enabled: bool,
    pub server_name: String,
    pub instructions: String,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            server_name: "dependency-graph-mcp".to_string(),
            instructions: "Dependency Graph MCP Server for modeling application crate dependencies, deployment/infrastructure topologies, and enterprise data, API-enrichment, and event pipelines for end-to-end lineage and common-mode failure analysis. Express data/event edges naturally (READS, WRITES, CALLS, TRIGGERS, EMITS, STORED_IN, STREAMED_VIA, HOSTED_ON, EXECUTED_BY); criticality defaults to required (AND) unless marked optional or redundant. Inspect prompts/list for guided workflows and resources/list (depgraph://docs/modeling-guide, depgraph://docs/taxonomy, depgraph://docs/examples/enterprise-pipeline, depgraph://graph/summary) for full modeling guidance.".to_string(),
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
    fn test_disabled_skips_validation() {
        let config = McpConfig {
            enabled: false,
            server_name: String::new(),
            instructions: String::new(),
        };
        assert!(config.validate().is_ok());
    }
}
