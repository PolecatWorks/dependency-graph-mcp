use crate::analysis::error::AnalysisError;
use crate::graph::error::GraphError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error(transparent)]
    Graph(#[from] GraphError),

    #[error(transparent)]
    Analysis(#[from] AnalysisError),

    #[error("Database error during scenario/snapshot operation: {0}")]
    Database(#[from] sqlx::Error),

    #[error("JSON parse/serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("YAML parse/serialization error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP client error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Unsupported content type or format: {0}")]
    UnsupportedFormat(String),

    #[error("Invalid scenario or snapshot definition: {0}")]
    InvalidScenario(String),

    #[error("Remote server returned HTTP {status}: {body}")]
    RemoteApi { status: u16, body: String },
}
