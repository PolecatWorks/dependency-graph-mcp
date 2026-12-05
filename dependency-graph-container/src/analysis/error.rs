use crate::graph::error::GraphError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error("unknown target node(s): {}", .0.join(", "))]
    UnknownTargets(Vec<String>),
    #[error("invalid lineage direction '{0}': expected dependencies, dependents, or both")]
    InvalidDirection(String),
    #[error("invalid filter layer '{0}'")]
    InvalidLayer(String),
    #[error(transparent)]
    Graph(#[from] GraphError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}
