use thiserror::Error;

#[derive(Debug, Error)]
pub enum GraphError {
    #[error("field '{0}' must not be empty")]
    EmptyField(&'static str),
    #[error("invalid layer '{0}'")]
    InvalidLayer(String),
    #[error("invalid node kind '{0}'")]
    InvalidNodeKind(String),
    #[error("invalid relation '{0}'")]
    InvalidRelation(String),
    #[error("invalid dependency scope '{0}'")]
    InvalidDependencyScope(String),
    #[error("invalid criticality '{0}'")]
    InvalidCriticality(String),
    #[error("invalid redundancy '{0}'")]
    InvalidRedundancy(String),
    #[error("invalid trigger condition '{0}'")]
    InvalidTriggerCondition(String),
    #[error("trigger_condition is only allowed on TRIGGERS or EMITS relations, not '{0}'")]
    TriggerConditionNotAllowed(String),
    #[error("invalid delivery mode '{0}'")]
    InvalidDeliveryMode(String),
    #[error("self-loop edge is not allowed for node '{0}'")]
    SelfLoopNotAllowed(String),
    #[error("node not found: '{0}'")]
    NodeNotFound(String),
    #[error("edge not found: '{source_key}' --[{relation}]--> '{target_key}'")]
    EdgeNotFound {
        source_key: String,
        relation: String,
        target_key: String,
    },
    #[error(
        "cannot delete '{canonical_key}': {dependent_count} active dependent(s) exist (pass force=true to override)"
    )]
    HasDependents {
        canonical_key: String,
        dependent_count: i64,
    },
    #[error("unknown pipeline alias or node key '{0}'")]
    UnknownPipelineAlias(String),
    #[error("duplicate pipeline alias '{0}'")]
    DuplicatePipelineAlias(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}
