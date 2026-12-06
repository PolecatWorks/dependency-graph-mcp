use crate::graph::error::GraphError;
use crate::graph::keys::{dataflow_key, normalize_ident};
use crate::graph::topology::{
    count_active_dependents, merge_redundancy_group, resolve_criticality, validate_redundancy,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::collections::HashMap;
use uuid::Uuid;

pub const DATA_NODE_KINDS: &[&str] = &[
    "table",
    "dataset",
    "report",
    "file_drop",
    "object_prefix",
    "record_stream",
    "topic",
    "queue",
    "database",
    "warehouse",
    "object_store",
    "sftp_server",
    "file_share",
    "message_broker",
    "streaming_platform",
    "api_endpoint",
    "external_service",
    "custom",
];

pub const PROCESSING_NODE_KINDS: &[&str] = &[
    "batch_export",
    "ingest",
    "split",
    "enrich",
    "transform",
    "aggregate",
    "join",
    "stream_processor",
    "action",
    "webhook",
    "notification",
    "custom",
];

pub const EVENT_NODE_KINDS: &[&str] = &[
    "schedule",
    "timer",
    "file_arrival",
    "job_completion",
    "record_event",
    "domain_event",
    "failure_event",
    "scheduler",
    "event_bus",
    "custom",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DataflowLayer {
    Data,
    Processing,
    Event,
}

impl DataflowLayer {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Processing => "processing",
            Self::Event => "event",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryMode {
    Batch,
    Streaming,
    MicroBatch,
    EventDriven,
}

impl DeliveryMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Batch => "batch",
            Self::Streaming => "streaming",
            Self::MicroBatch => "micro_batch",
            Self::EventDriven => "event_driven",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Criticality {
    Required,
    Optional,
    Redundant,
}

impl Criticality {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Optional => "optional",
            Self::Redundant => "redundant",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TriggerCondition {
    Scheduled,
    OnSuccess,
    OnArrival,
    OnRecord,
    OnCompletion,
    OnFailure,
}

impl TriggerCondition {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::OnSuccess => "on_success",
            Self::OnArrival => "on_arrival",
            Self::OnRecord => "on_record",
            Self::OnCompletion => "on_completion",
            Self::OnFailure => "on_failure",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DataflowRelation {
    Reads,
    Writes,
    Calls,
    Triggers,
    Emits,
    StoredIn,
    StreamedVia,
    HostedOn,
    ExecutedBy,
    RunsOn,
    RoutesThrough,
    ResolvedBy,
    ProtectedBy,
    ExposedVia,
    Uses,
}

impl DataflowRelation {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Reads => "READS",
            Self::Writes => "WRITES",
            Self::Calls => "CALLS",
            Self::Triggers => "TRIGGERS",
            Self::Emits => "EMITS",
            Self::StoredIn => "STORED_IN",
            Self::StreamedVia => "STREAMED_VIA",
            Self::HostedOn => "HOSTED_ON",
            Self::ExecutedBy => "EXECUTED_BY",
            Self::RunsOn => "RUNS_ON",
            Self::RoutesThrough => "ROUTES_THROUGH",
            Self::ResolvedBy => "RESOLVED_BY",
            Self::ProtectedBy => "PROTECTED_BY",
            Self::ExposedVia => "EXPOSED_VIA",
            Self::Uses => "USES",
        }
    }

    pub fn allows_trigger_condition(&self) -> bool {
        matches!(self, Self::Triggers | Self::Emits)
    }
}

pub fn validate_dataflow_node_kind(
    layer: DataflowLayer,
    node_kind: &str,
) -> Result<String, GraphError> {
    let norm = normalize_ident(node_kind, "node_kind")?;
    let valid = match layer {
        DataflowLayer::Data => DATA_NODE_KINDS.contains(&norm.as_str()),
        DataflowLayer::Processing => PROCESSING_NODE_KINDS.contains(&norm.as_str()),
        DataflowLayer::Event => EVENT_NODE_KINDS.contains(&norm.as_str()),
    };
    if valid {
        Ok(norm)
    } else {
        Err(GraphError::InvalidNodeKind(format!(
            "{}:{}",
            layer.as_str(),
            node_kind
        )))
    }
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DataflowUpsertNodeRequest {
    pub layer: DataflowLayer,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    /// Optional multi-operation tags for compound jobs (e.g., ["ingest", "split"] or ["ingest", "enrich"]).
    pub operations: Option<Vec<String>>,
    pub delivery_mode: Option<DeliveryMode>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DataflowNodeRecord {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub metadata: Value,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DataflowLinkRequest {
    pub source_key: String,
    pub relation: DataflowRelation,
    pub target_key: String,
    pub criticality: Option<Criticality>,
    pub redundancy: Option<String>,
    /// Optional explicit redundancy group name for grouping independent failover pairs (stored in metadata.redundancy_group).
    pub redundancy_group: Option<String>,
    pub trigger_condition: Option<TriggerCondition>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DataflowLinkResult {
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
    pub criticality: String,
    pub redundancy: Option<String>,
    pub trigger_condition: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PipelineNodeSpec {
    /// Optional local alias referenced by `links` in the same pipeline registration call.
    pub alias: Option<String>,
    pub layer: DataflowLayer,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    /// When true, marks this node as shared across environments (`environment = None`), overriding `default_environment`.
    pub shared: Option<bool>,
    pub operations: Option<Vec<String>>,
    pub delivery_mode: Option<DeliveryMode>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PipelineLinkSpec {
    /// Local alias from `nodes` OR an existing persisted canonical_key (e.g., deployment:..., infra:..., app_version:...).
    pub source: String,
    pub relation: DataflowRelation,
    /// Local alias from `nodes` OR an existing persisted canonical_key.
    pub target: String,
    pub criticality: Option<Criticality>,
    pub redundancy: Option<String>,
    /// Optional explicit redundancy group name for grouping independent failover pairs (stored in metadata.redundancy_group).
    pub redundancy_group: Option<String>,
    pub trigger_condition: Option<TriggerCondition>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DataflowRegisterPipelineRequest {
    pub nodes: Vec<PipelineNodeSpec>,
    pub links: Vec<PipelineLinkSpec>,
    pub default_domain: Option<String>,
    pub default_environment: Option<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DataflowRegisterPipelineResult {
    pub nodes_upserted: usize,
    pub edges_upserted: usize,
    pub resolved_keys: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DataflowBrowseRequest {
    pub layer: Option<DataflowLayer>,
    pub node_kind: Option<String>,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub delivery_mode: Option<DeliveryMode>,
    pub q: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DataflowDeleteNodeRequest {
    pub canonical_key: String,
    pub force: Option<bool>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DataflowDeleteResult {
    pub deleted_key: String,
    pub forced: bool,
}

pub fn build_node_metadata(
    operations: Option<&[String]>,
    delivery_mode: Option<DeliveryMode>,
    metadata: Option<Value>,
) -> Value {
    let mut base = metadata.unwrap_or_else(|| json!({}));
    if let Some(obj) = base.as_object_mut() {
        if let Some(ops) = operations
            && !ops.is_empty()
        {
            obj.insert("operations".to_string(), json!(ops));
        }
        if let Some(dm) = delivery_mode {
            obj.insert("delivery_mode".to_string(), json!(dm.as_str()));
        }
    }
    base
}

pub async fn upsert_dataflow_node(
    pool: &PgPool,
    req: DataflowUpsertNodeRequest,
) -> Result<DataflowNodeRecord, GraphError> {
    let kind = validate_dataflow_node_kind(req.layer, &req.node_kind)?;
    let domain_norm = match req.domain.as_deref() {
        Some(d) => Some(normalize_ident(d, "domain")?),
        None => None,
    };
    let env_norm = match req.environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "environment")?),
        None => None,
    };
    let name_norm = normalize_ident(&req.name, "name")?;
    let key = dataflow_key(
        req.layer.as_str(),
        &kind,
        domain_norm.as_deref(),
        env_norm.as_deref(),
        &req.name,
    )?;
    let meta = build_node_metadata(req.operations.as_deref(), req.delivery_mode, req.metadata);

    let row = sqlx::query(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, environment, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (canonical_key) DO UPDATE \
         SET domain = COALESCE(EXCLUDED.domain, graph_nodes.domain), \
             environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
             metadata = graph_nodes.metadata || EXCLUDED.metadata, \
             updated_at = NOW() \
         RETURNING canonical_key, layer, node_kind, name, domain, environment, metadata",
    )
    .bind(&key)
    .bind(req.layer.as_str())
    .bind(&kind)
    .bind(&name_norm)
    .bind(&domain_norm)
    .bind(&env_norm)
    .bind(&meta)
    .fetch_one(pool)
    .await?;

    Ok(DataflowNodeRecord {
        canonical_key: row.get("canonical_key"),
        layer: row.get("layer"),
        node_kind: row.get("node_kind"),
        name: row.get("name"),
        domain: row.get("domain"),
        environment: row.get("environment"),
        metadata: row.get("metadata"),
    })
}

pub async fn link_dataflow_nodes(
    pool: &PgPool,
    req: DataflowLinkRequest,
) -> Result<DataflowLinkResult, GraphError> {
    let source_key = req.source_key.trim().to_string();
    let target_key = req.target_key.trim().to_string();
    if source_key.is_empty() {
        return Err(GraphError::EmptyField("source_key"));
    }
    if target_key.is_empty() {
        return Err(GraphError::EmptyField("target_key"));
    }
    if source_key == target_key {
        return Err(GraphError::SelfLoopNotAllowed(source_key));
    }
    if req.trigger_condition.is_some() && !req.relation.allows_trigger_condition() {
        return Err(GraphError::TriggerConditionNotAllowed(
            req.relation.as_str().to_string(),
        ));
    }

    let redundancy = validate_redundancy(req.redundancy.as_deref())?;
    let criticality =
        resolve_criticality(req.criticality.map(|c| c.as_str()), redundancy.as_deref())?;
    let trigger_cond = req.trigger_condition.map(|tc| tc.as_str().to_string());
    let meta = merge_redundancy_group(req.metadata, req.redundancy_group.as_deref());

    let source_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
            .bind(&source_key)
            .fetch_optional(pool)
            .await?;
    let Some(source_id) = source_id else {
        return Err(GraphError::NodeNotFound(source_key));
    };

    let target_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
            .bind(&target_key)
            .fetch_optional(pool)
            .await?;
    let Some(target_id) = target_id else {
        return Err(GraphError::NodeNotFound(target_key));
    };

    sqlx::query(
        "INSERT INTO graph_edges (source_id, target_id, relation, criticality, redundancy, trigger_condition, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (source_id, target_id, relation) DO UPDATE \
         SET criticality = EXCLUDED.criticality, \
             redundancy = COALESCE(EXCLUDED.redundancy, graph_edges.redundancy), \
             trigger_condition = COALESCE(EXCLUDED.trigger_condition, graph_edges.trigger_condition), \
             metadata = graph_edges.metadata || EXCLUDED.metadata, \
             updated_at = NOW()",
    )
    .bind(source_id)
    .bind(target_id)
    .bind(req.relation.as_str())
    .bind(&criticality)
    .bind(&redundancy)
    .bind(&trigger_cond)
    .bind(&meta)
    .execute(pool)
    .await?;

    Ok(DataflowLinkResult {
        source_key,
        relation: req.relation.as_str().to_string(),
        target_key,
        criticality,
        redundancy,
        trigger_condition: trigger_cond,
    })
}

pub async fn register_pipeline(
    pool: &PgPool,
    req: DataflowRegisterPipelineRequest,
) -> Result<DataflowRegisterPipelineResult, GraphError> {
    let default_domain = match req.default_domain.as_deref() {
        Some(d) => Some(normalize_ident(d, "default_domain")?),
        None => None,
    };
    let default_env = match req.default_environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "default_environment")?),
        None => None,
    };

    let mut tx = pool.begin().await?;
    let mut alias_to_id: HashMap<String, (Uuid, String)> = HashMap::new();
    let mut resolved_keys: HashMap<String, String> = HashMap::new();

    for node in &req.nodes {
        let kind = validate_dataflow_node_kind(node.layer, &node.node_kind)?;
        let domain_norm = match node.domain.as_deref() {
            Some(d) => Some(normalize_ident(d, "domain")?),
            None => default_domain.clone(),
        };
        let env_norm = if node.shared == Some(true) {
            None
        } else {
            match node.environment.as_deref() {
                Some(e) => Some(normalize_ident(e, "environment")?),
                None => default_env.clone(),
            }
        };
        let name_norm = normalize_ident(&node.name, "name")?;
        let canonical = dataflow_key(
            node.layer.as_str(),
            &kind,
            domain_norm.as_deref(),
            env_norm.as_deref(),
            &node.name,
        )?;
        let meta = build_node_metadata(
            node.operations.as_deref(),
            node.delivery_mode,
            node.metadata.clone(),
        );

        let node_id: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, environment, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (canonical_key) DO UPDATE \
             SET domain = COALESCE(EXCLUDED.domain, graph_nodes.domain), \
                 environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
                 metadata = graph_nodes.metadata || EXCLUDED.metadata, \
                 updated_at = NOW() \
             RETURNING id",
        )
        .bind(&canonical)
        .bind(node.layer.as_str())
        .bind(&kind)
        .bind(&name_norm)
        .bind(&domain_norm)
        .bind(&env_norm)
        .bind(&meta)
        .fetch_one(&mut *tx)
        .await?;

        if let Some(ref alias) = node.alias {
            let trimmed = alias.trim();
            if trimmed.is_empty() {
                return Err(GraphError::EmptyField("alias"));
            }
            if alias_to_id.contains_key(trimmed) {
                return Err(GraphError::DuplicatePipelineAlias(trimmed.to_string()));
            }
            alias_to_id.insert(trimmed.to_string(), (node_id, canonical.clone()));
            resolved_keys.insert(trimmed.to_string(), canonical.clone());
        } else {
            resolved_keys.insert(node.name.clone(), canonical.clone());
        }
        // Also allow referencing by canonical_key directly in links
        alias_to_id
            .entry(canonical.clone())
            .or_insert((node_id, canonical));
    }

    for link in &req.links {
        if link.trigger_condition.is_some() && !link.relation.allows_trigger_condition() {
            return Err(GraphError::TriggerConditionNotAllowed(
                link.relation.as_str().to_string(),
            ));
        }

        let src_ref = link.source.trim();
        let tgt_ref = link.target.trim();
        let (source_id, source_key) =
            resolve_pipeline_endpoint(&mut tx, &alias_to_id, src_ref).await?;
        let (target_id, target_key) =
            resolve_pipeline_endpoint(&mut tx, &alias_to_id, tgt_ref).await?;

        if source_id == target_id {
            return Err(GraphError::SelfLoopNotAllowed(source_key));
        }

        let redundancy = validate_redundancy(link.redundancy.as_deref())?;
        let criticality =
            resolve_criticality(link.criticality.map(|c| c.as_str()), redundancy.as_deref())?;
        let trigger_cond = link.trigger_condition.map(|tc| tc.as_str().to_string());
        let meta = merge_redundancy_group(link.metadata.clone(), link.redundancy_group.as_deref());

        let _ = target_key; // kept for clarity & symmetry
        sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, criticality, redundancy, trigger_condition, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (source_id, target_id, relation) DO UPDATE \
             SET criticality = EXCLUDED.criticality, \
                 redundancy = COALESCE(EXCLUDED.redundancy, graph_edges.redundancy), \
                 trigger_condition = COALESCE(EXCLUDED.trigger_condition, graph_edges.trigger_condition), \
                 metadata = graph_edges.metadata || EXCLUDED.metadata, \
                 updated_at = NOW()",
        )
        .bind(source_id)
        .bind(target_id)
        .bind(link.relation.as_str())
        .bind(&criticality)
        .bind(&redundancy)
        .bind(&trigger_cond)
        .bind(&meta)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(DataflowRegisterPipelineResult {
        nodes_upserted: req.nodes.len(),
        edges_upserted: req.links.len(),
        resolved_keys,
    })
}

async fn resolve_pipeline_endpoint(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    alias_to_id: &HashMap<String, (Uuid, String)>,
    reference: &str,
) -> Result<(Uuid, String), GraphError> {
    if reference.is_empty() {
        return Err(GraphError::EmptyField("pipeline_link_endpoint"));
    }
    if let Some((id, key)) = alias_to_id.get(reference) {
        return Ok((*id, key.clone()));
    }
    let persisted: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
            .bind(reference)
            .fetch_optional(&mut **tx)
            .await?;
    match persisted {
        Some(id) => Ok((id, reference.to_string())),
        None => Err(GraphError::UnknownPipelineAlias(reference.to_string())),
    }
}

pub async fn browse_dataflow_nodes(
    pool: &PgPool,
    req: DataflowBrowseRequest,
) -> Result<Vec<DataflowNodeRecord>, GraphError> {
    let limit = req.limit.unwrap_or(100).min(500) as i64;
    let offset = req.offset.unwrap_or(0) as i64;
    let layer_filter = req.layer.map(|l| l.as_str().to_string());
    let kind_filter = match req.node_kind.as_deref() {
        Some(k) => Some(normalize_ident(k, "node_kind")?),
        None => None,
    };
    let domain_filter = match req.domain.as_deref() {
        Some(d) => Some(normalize_ident(d, "domain")?),
        None => None,
    };
    let env_filter = match req.environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "environment")?),
        None => None,
    };
    let dm_filter = req.delivery_mode.map(|dm| dm.as_str().to_string());
    let q_filter = req
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let rows = sqlx::query(
        "SELECT canonical_key, layer, node_kind, name, domain, environment, metadata \
         FROM graph_nodes \
         WHERE layer IN ('data', 'processing', 'event') \
           AND ($1::text IS NULL OR layer = $1) \
           AND ($2::text IS NULL OR node_kind = $2) \
           AND ($3::text IS NULL OR domain = $3) \
           AND ($4::text IS NULL OR environment = $4) \
           AND ($5::text IS NULL OR metadata->>'delivery_mode' = $5) \
           AND ($6::text IS NULL OR LOWER(name) LIKE $6 OR LOWER(canonical_key) LIKE $6) \
         ORDER BY layer ASC, domain ASC NULLS LAST, node_kind ASC, name ASC \
         LIMIT $7 OFFSET $8",
    )
    .bind(&layer_filter)
    .bind(&kind_filter)
    .bind(&domain_filter)
    .bind(&env_filter)
    .bind(&dm_filter)
    .bind(&q_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| DataflowNodeRecord {
            canonical_key: r.get("canonical_key"),
            layer: r.get("layer"),
            node_kind: r.get("node_kind"),
            name: r.get("name"),
            domain: r.get("domain"),
            environment: r.get("environment"),
            metadata: r.get("metadata"),
        })
        .collect())
}

pub async fn delete_dataflow_node(
    pool: &PgPool,
    req: DataflowDeleteNodeRequest,
) -> Result<DataflowDeleteResult, GraphError> {
    let key = req.canonical_key.trim().to_string();
    if key.is_empty() {
        return Err(GraphError::EmptyField("canonical_key"));
    }
    let force = req.force.unwrap_or(false);

    let node_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
            .bind(&key)
            .fetch_optional(pool)
            .await?;
    let Some(node_id) = node_id else {
        return Err(GraphError::NodeNotFound(key));
    };

    if !force {
        let dependents = count_active_dependents(pool, node_id).await?;
        if dependents > 0 {
            return Err(GraphError::HasDependents {
                canonical_key: key,
                dependent_count: dependents,
            });
        }
    }

    sqlx::query("DELETE FROM graph_nodes WHERE id = $1")
        .bind(node_id)
        .execute(pool)
        .await?;

    Ok(DataflowDeleteResult {
        deleted_key: key,
        forced: force,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::blast_radius::{
        AnalyzeBlastRadiusRequest, ImpactLevel, simulate_failure_blast_radius,
    };
    use crate::analysis::commonality::{AnalyzeCommonModeRequest, analyze_common_dependencies};
    use crate::analysis::lineage::{AnalyzeLineageRequest, trace_lineage};
    use crate::analysis::spof::{AnalyzeSpofRisksRequest, rank_common_mode_risks};
    use crate::db::test_support;
    use crate::graph::software::{
        AppRegisterDependenciesRequest, DependencyInput, register_application_dependencies,
    };
    use crate::graph::topology::{
        DeploymentRegisterRequest, InfraUpsertNodeRequest, register_deployment, upsert_infra_node,
    };

    fn pnode(
        alias: &str,
        layer: DataflowLayer,
        node_kind: &str,
        name: &str,
        domain: Option<&str>,
    ) -> PipelineNodeSpec {
        PipelineNodeSpec {
            alias: Some(alias.to_string()),
            layer,
            node_kind: node_kind.to_string(),
            name: name.to_string(),
            domain: domain.map(ToString::to_string),
            environment: Some("prod".to_string()),
            shared: None,
            operations: None,
            delivery_mode: None,
            metadata: None,
        }
    }

    fn plink(
        source: &str,
        relation: DataflowRelation,
        target: &str,
        criticality: Option<Criticality>,
        trigger_condition: Option<TriggerCondition>,
    ) -> PipelineLinkSpec {
        PipelineLinkSpec {
            source: source.to_string(),
            relation,
            target: target.to_string(),
            criticality,
            redundancy: None,
            redundancy_group: None,
            trigger_condition,
            metadata: None,
        }
    }

    #[tokio::test]
    async fn test_full_enterprise_billing_sales_enrichment_events_and_cross_layer_blast_radius() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // 1. Setup software & infra layer nodes for cross-layer bridging
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "customer-api".to_string(),
                app_version: "1.0.0".to_string(),
                dependencies: vec![DependencyInput {
                    name: "openssl".to_string(),
                    version: "3.0.12".to_string(),
                    ecosystem: Some("crates.io".to_string()),
                    dependency_scope: Some("runtime".to_string()),
                    version_req: None,
                    metadata: None,
                }],
                ecosystem: Some("crates.io".to_string()),
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        register_deployment(
            &pool,
            DeploymentRegisterRequest {
                app_name: "customer-api".to_string(),
                app_version: "1.0.0".to_string(),
                deployment_name: "customer-api-prod".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
                infrastructure_links: None,
            },
        )
        .await
        .unwrap();

        upsert_infra_node(
            &pool,
            InfraUpsertNodeRequest {
                node_kind: "cluster".to_string(),
                name: "ops-eu".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
            },
        )
        .await
        .unwrap();

        upsert_infra_node(
            &pool,
            InfraUpsertNodeRequest {
                node_kind: "firewall".to_string(),
                name: "egress-fw-1".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
            },
        )
        .await
        .unwrap();

        // 2. Register entire enterprise pipeline in ONE transactional call
        let mut ingest_split = pnode(
            "ingest_split",
            DataflowLayer::Processing,
            "ingest",
            "invoice-ingest-split",
            Some("billing"),
        );
        ingest_split.operations = Some(vec!["ingest".to_string(), "split".to_string()]);
        ingest_split.delivery_mode = Some(DeliveryMode::Streaming);

        let mut join_job = pnode(
            "join_job",
            DataflowLayer::Processing,
            "join",
            "revenue-reconciliation-join",
            Some("finance"),
        );
        join_job.operations = Some(vec![
            "transform".to_string(),
            "aggregate".to_string(),
            "join".to_string(),
        ]);
        join_job.delivery_mode = Some(DeliveryMode::Batch);

        let pipeline_req = DataflowRegisterPipelineRequest {
            default_domain: None,
            default_environment: Some("prod".to_string()),
            nodes: vec![
                pnode(
                    "sched",
                    DataflowLayer::Event,
                    "schedule",
                    "nightly-close",
                    None,
                ),
                pnode(
                    "airflow",
                    DataflowLayer::Event,
                    "scheduler",
                    "airflow-prod",
                    None,
                ),
                pnode(
                    "bill_tbl",
                    DataflowLayer::Data,
                    "table",
                    "invoices",
                    Some("billing"),
                ),
                pnode(
                    "bill_exp",
                    DataflowLayer::Processing,
                    "batch_export",
                    "billing-export-job",
                    Some("billing"),
                ),
                pnode(
                    "sftp_drop",
                    DataflowLayer::Data,
                    "file_drop",
                    "daily_invoices.csv",
                    Some("billing"),
                ),
                pnode(
                    "sftp_srv",
                    DataflowLayer::Data,
                    "sftp_server",
                    "sftp-partner-eu",
                    None,
                ),
                pnode(
                    "file_evt",
                    DataflowLayer::Event,
                    "file_arrival",
                    "billing-file-arrived",
                    Some("billing"),
                ),
                ingest_split,
                pnode(
                    "stream",
                    DataflowLayer::Data,
                    "record_stream",
                    "invoice-records-topic",
                    Some("billing"),
                ),
                pnode(
                    "kafka",
                    DataflowLayer::Data,
                    "message_broker",
                    "kafka-prod-eu",
                    None,
                ),
                pnode(
                    "enrich_step",
                    DataflowLayer::Processing,
                    "enrich",
                    "invoice-enrichment-step",
                    Some("billing"),
                ),
                pnode(
                    "cust_api",
                    DataflowLayer::Data,
                    "api_endpoint",
                    "customer-master-api",
                    Some("crm"),
                ),
                pnode(
                    "fx_api",
                    DataflowLayer::Data,
                    "external_service",
                    "fx-rates-api",
                    Some("external"),
                ),
                pnode(
                    "enriched_stream",
                    DataflowLayer::Data,
                    "record_stream",
                    "enriched-invoices-topic",
                    Some("billing"),
                ),
                pnode(
                    "sales_tbl",
                    DataflowLayer::Data,
                    "table",
                    "orders",
                    Some("sales"),
                ),
                pnode(
                    "sales_exp",
                    DataflowLayer::Processing,
                    "batch_export",
                    "sales-export-job",
                    Some("sales"),
                ),
                pnode(
                    "obj_rep",
                    DataflowLayer::Data,
                    "report",
                    "daily_orders.parquet",
                    Some("sales"),
                ),
                pnode(
                    "obj_store",
                    DataflowLayer::Data,
                    "object_store",
                    "s3-enterprise-lake",
                    None,
                ),
                join_job,
                pnode(
                    "fin_rep",
                    DataflowLayer::Data,
                    "report",
                    "daily_revenue_summary",
                    Some("finance"),
                ),
                pnode(
                    "done_evt",
                    DataflowLayer::Event,
                    "job_completion",
                    "reconciliation-completed",
                    Some("finance"),
                ),
                pnode(
                    "gl_action",
                    DataflowLayer::Processing,
                    "action",
                    "post-gl-journal-action",
                    Some("finance"),
                ),
                pnode(
                    "fail_evt",
                    DataflowLayer::Event,
                    "failure_event",
                    "reconciliation-failed",
                    Some("finance"),
                ),
                pnode(
                    "pager_action",
                    DataflowLayer::Processing,
                    "notification",
                    "pagerduty-alert-action",
                    Some("finance"),
                ),
            ],
            links: vec![
                // Schedule -> Airflow -> Cluster + Triggers Billing & Sales exports
                plink("sched", DataflowRelation::HostedOn, "airflow", None, None),
                plink(
                    "airflow",
                    DataflowRelation::RunsOn,
                    "infra:cluster:prod:ops-eu",
                    None,
                    None,
                ),
                plink(
                    "sched",
                    DataflowRelation::Triggers,
                    "bill_exp",
                    None,
                    Some(TriggerCondition::Scheduled),
                ),
                plink(
                    "sched",
                    DataflowRelation::Triggers,
                    "sales_exp",
                    None,
                    Some(TriggerCondition::Scheduled),
                ),
                // Billing export -> SFTP -> File Arrival -> Ingest+Split -> Kafka
                plink("bill_exp", DataflowRelation::Reads, "bill_tbl", None, None),
                plink(
                    "bill_exp",
                    DataflowRelation::Writes,
                    "sftp_drop",
                    None,
                    None,
                ),
                plink(
                    "sftp_drop",
                    DataflowRelation::StoredIn,
                    "sftp_srv",
                    None,
                    None,
                ),
                plink(
                    "sftp_srv",
                    DataflowRelation::RoutesThrough,
                    "infra:firewall:prod:egress-fw-1",
                    None,
                    None,
                ),
                plink(
                    "sftp_drop",
                    DataflowRelation::Emits,
                    "file_evt",
                    None,
                    Some(TriggerCondition::OnArrival),
                ),
                plink(
                    "file_evt",
                    DataflowRelation::Triggers,
                    "ingest_split",
                    None,
                    Some(TriggerCondition::OnArrival),
                ),
                plink(
                    "ingest_split",
                    DataflowRelation::Reads,
                    "sftp_drop",
                    None,
                    None,
                ),
                plink(
                    "ingest_split",
                    DataflowRelation::Writes,
                    "stream",
                    None,
                    None,
                ),
                plink("stream", DataflowRelation::StreamedVia, "kafka", None, None),
                // API-driven Enrichment (Customer API required -> deployment -> openssl; FX API optional -> egress-fw-1)
                plink(
                    "enrich_step",
                    DataflowRelation::Reads,
                    "stream",
                    Some(Criticality::Required),
                    None,
                ),
                plink(
                    "enrich_step",
                    DataflowRelation::Calls,
                    "cust_api",
                    Some(Criticality::Required),
                    None,
                ),
                plink(
                    "cust_api",
                    DataflowRelation::ExecutedBy,
                    "deployment:customer-api-prod",
                    None,
                    None,
                ),
                plink(
                    "enrich_step",
                    DataflowRelation::Calls,
                    "fx_api",
                    Some(Criticality::Optional),
                    None,
                ),
                plink(
                    "fx_api",
                    DataflowRelation::RoutesThrough,
                    "infra:firewall:prod:egress-fw-1",
                    None,
                    None,
                ),
                plink(
                    "enrich_step",
                    DataflowRelation::Writes,
                    "enriched_stream",
                    None,
                    None,
                ),
                plink(
                    "enriched_stream",
                    DataflowRelation::StreamedVia,
                    "kafka",
                    None,
                    None,
                ),
                // Sales export -> S3
                plink(
                    "sales_exp",
                    DataflowRelation::Reads,
                    "sales_tbl",
                    None,
                    None,
                ),
                plink("sales_exp", DataflowRelation::Writes, "obj_rep", None, None),
                plink(
                    "obj_rep",
                    DataflowRelation::StoredIn,
                    "obj_store",
                    None,
                    None,
                ),
                // AND-Join -> Finance Report -> Success Action & on_failure Alert Action
                plink(
                    "join_job",
                    DataflowRelation::Reads,
                    "enriched_stream",
                    Some(Criticality::Required),
                    None,
                ),
                plink(
                    "join_job",
                    DataflowRelation::Reads,
                    "obj_rep",
                    Some(Criticality::Required),
                    None,
                ),
                plink("join_job", DataflowRelation::Writes, "fin_rep", None, None),
                plink(
                    "join_job",
                    DataflowRelation::Emits,
                    "done_evt",
                    None,
                    Some(TriggerCondition::OnSuccess),
                ),
                plink(
                    "done_evt",
                    DataflowRelation::Triggers,
                    "gl_action",
                    None,
                    Some(TriggerCondition::OnSuccess),
                ),
                plink(
                    "join_job",
                    DataflowRelation::Emits,
                    "fail_evt",
                    None,
                    Some(TriggerCondition::OnFailure),
                ),
                plink(
                    "fail_evt",
                    DataflowRelation::Triggers,
                    "pager_action",
                    None,
                    Some(TriggerCondition::OnFailure),
                ),
            ],
        };

        let res1 = register_pipeline(&pool, pipeline_req.clone())
            .await
            .unwrap();
        assert_eq!(res1.nodes_upserted, 24);
        assert_eq!(res1.edges_upserted, 30);

        // Idempotent re-registration yields exact same keys & 0 duplicates
        let res2 = register_pipeline(&pool, pipeline_req).await.unwrap();
        assert_eq!(res1.resolved_keys, res2.resolved_keys);

        let gl_key = &res1.resolved_keys["gl_action"];
        let fin_rep_key = &res1.resolved_keys["fin_rep"];
        let enrich_key = &res1.resolved_keys["enrich_step"];
        let cust_api_key = &res1.resolved_keys["cust_api"];
        let fx_api_key = &res1.resolved_keys["fx_api"];
        let sftp_drop_key = &res1.resolved_keys["sftp_drop"];
        let obj_rep_key = &res1.resolved_keys["obj_rep"];
        let sftp_srv_key = &res1.resolved_keys["sftp_srv"];
        let fail_evt_key = &res1.resolved_keys["fail_evt"];
        let pager_key = &res1.resolved_keys["pager_action"];

        // 3. End-to-end provenance lineage of post-gl-journal-action
        let lineage = trace_lineage(
            &pool,
            AnalyzeLineageRequest {
                node_key: gl_key.clone(),
                direction: Some("dependencies".to_string()),
                layers: None,
                domains: None,
                environment: None,
                include_failure_triggers: Some(false),
                max_depth: Some(20),
            },
        )
        .await
        .unwrap();
        let dep_keys: Vec<&str> = lineage
            .dependencies
            .iter()
            .map(|d| d.canonical_key.as_str())
            .collect();
        for expected in [
            res1.resolved_keys["bill_tbl"].as_str(),
            res1.resolved_keys["sales_tbl"].as_str(),
            res1.resolved_keys["sched"].as_str(),
            res1.resolved_keys["airflow"].as_str(),
            sftp_srv_key.as_str(),
            cust_api_key.as_str(),
            fx_api_key.as_str(),
            "dep:crates.io:openssl@3.0.12",
            "infra:firewall:prod:egress-fw-1",
        ] {
            assert!(
                dep_keys.contains(&expected),
                "Expected provenance of GL action to include {expected}, got: {dep_keys:?}"
            );
        }

        // 4. Failing OPTIONAL external/fx-rates-api => enrich_step, fin_rep, gl_action are DEGRADED
        let fx_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![fx_api_key.clone()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(20),
            },
        )
        .await
        .unwrap();
        for k in [enrich_key, fin_rep_key, gl_key] {
            let hit = fx_blast
                .impacted_nodes
                .iter()
                .find(|n| &n.canonical_key == k)
                .expect("expected downstream node to be impacted");
            assert_eq!(hit.impact_level, ImpactLevel::Degraded);
        }

        // 5. Failing REQUIRED crm/customer-master-api OR underlying crate openssl@3.0.12 => TOTAL_OUTAGE
        for root_fail in [
            cust_api_key.clone(),
            "dep:crates.io:openssl@3.0.12".to_string(),
        ] {
            let blast = simulate_failure_blast_radius(
                &pool,
                AnalyzeBlastRadiusRequest {
                    failed_node_keys: vec![root_fail.clone()],
                    layers: None,
                    domains: None,
                    environment: None,
                    max_depth: Some(20),
                },
            )
            .await
            .unwrap();
            for k in [enrich_key, fin_rep_key, gl_key] {
                let hit = blast
                    .impacted_nodes
                    .iter()
                    .find(|n| &n.canonical_key == k)
                    .unwrap_or_else(|| panic!("expected {k} impacted by {root_fail}"));
                assert_eq!(hit.impact_level, ImpactLevel::TotalOutage);
            }
            // on_failure handler must NOT be in impacted_nodes, and fail_evt IS in activated_failure_handlers
            assert!(
                !blast
                    .impacted_nodes
                    .iter()
                    .any(|n| &n.canonical_key == pager_key)
            );
            assert!(
                blast
                    .activated_failure_handlers
                    .iter()
                    .any(|h| &h.canonical_key == fail_evt_key)
            );
        }

        // 6. Failing 1 of 2 AND-join inputs (sales daily_orders.parquet) => TOTAL_OUTAGE on fin_rep & gl_action
        let sales_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![obj_rep_key.clone()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(20),
            },
        )
        .await
        .unwrap();
        let fin_hit = sales_blast
            .impacted_nodes
            .iter()
            .find(|n| &n.canonical_key == fin_rep_key)
            .unwrap();
        assert_eq!(fin_hit.impact_level, ImpactLevel::TotalOutage);

        // 7. Failing infra:firewall:egress-fw-1 propagates via both sftp-partner-eu (required) & fx-rates-api (optional) => TOTAL_OUTAGE
        let fw_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec!["infra:firewall:prod:egress-fw-1".to_string()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(20),
            },
        )
        .await
        .unwrap();
        let fw_gl = fw_blast
            .impacted_nodes
            .iter()
            .find(|n| &n.canonical_key == gl_key)
            .unwrap();
        assert_eq!(fw_gl.impact_level, ImpactLevel::TotalOutage);

        // 8. Common-mode failure between billing SFTP drop & sales S3 report surfaces nightly-close + airflow-prod
        let cmf = analyze_common_dependencies(
            &pool,
            AnalyzeCommonModeRequest {
                app_names: None,
                target_keys: Some(vec![sftp_drop_key.clone(), obj_rep_key.clone()]),
                layers: None,
                domains: None,
                environment: None,
                min_shared_count: Some(2),
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        let shared: Vec<&str> = cmf
            .shared_dependencies
            .iter()
            .map(|s| s.canonical_key.as_str())
            .collect();
        assert!(shared.contains(&res1.resolved_keys["sched"].as_str()));
        assert!(shared.contains(&res1.resolved_keys["airflow"].as_str()));
        assert!(shared.contains(&"infra:cluster:prod:ops-eu"));

        // 9. SPOF coverage reports unbridged data platforms/jobs (e.g., kafka-prod-eu, s3-enterprise-lake)
        let spofs = rank_common_mode_risks(
            &pool,
            AnalyzeSpofRisksRequest {
                environment: Some("prod".to_string()),
                layers: None,
                domains: None,
                limit: Some(20),
            },
        )
        .await
        .unwrap();
        assert!(
            spofs
                .coverage
                .data_nodes_without_runtime_or_infra_bridge
                .contains(&res1.resolved_keys["kafka"])
        );

        // 10. Polarity-aware delete guard blocks deleting sftp-partner-eu while daily_invoices.csv depends on it
        let del_blocked = delete_dataflow_node(
            &pool,
            DataflowDeleteNodeRequest {
                canonical_key: sftp_srv_key.clone(),
                force: Some(false),
            },
        )
        .await;
        assert!(matches!(del_blocked, Err(GraphError::HasDependents { .. })));

        delete_dataflow_node(
            &pool,
            DataflowDeleteNodeRequest {
                canonical_key: sftp_srv_key.clone(),
                force: Some(true),
            },
        )
        .await
        .unwrap();

        test_support::truncate_graph(&pool).await;
    }

    #[tokio::test]
    async fn test_namespace_isolation_feedback_loops_and_transactional_rollback() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // 1. Namespace isolation: billing/daily_summary vs sales/daily_summary
        let n1 = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Data,
                node_kind: "report".to_string(),
                name: "daily_summary".to_string(),
                domain: Some("billing".to_string()),
                environment: Some("prod".to_string()),
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();
        let n2 = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Data,
                node_kind: "report".to_string(),
                name: "daily_summary".to_string(),
                domain: Some("sales".to_string()),
                environment: Some("prod".to_string()),
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();
        assert_ne!(n1.canonical_key, n2.canonical_key);

        let billing_only = browse_dataflow_nodes(
            &pool,
            DataflowBrowseRequest {
                layer: Some(DataflowLayer::Data),
                node_kind: Some("report".to_string()),
                domain: Some("billing".to_string()),
                environment: Some("prod".to_string()),
                delivery_mode: None,
                q: Some("daily".to_string()),
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
        assert_eq!(billing_only.len(), 1);
        assert_eq!(billing_only[0].canonical_key, n1.canonical_key);

        // 2. Feedback loop cycle detection (action-a -> evt-a -> action-b -> evt-b -> action-a)
        let cyc = register_pipeline(
            &pool,
            DataflowRegisterPipelineRequest {
                default_domain: Some("ops".to_string()),
                default_environment: Some("prod".to_string()),
                nodes: vec![
                    pnode(
                        "a",
                        DataflowLayer::Processing,
                        "action",
                        "action-a",
                        Some("ops"),
                    ),
                    pnode(
                        "ea",
                        DataflowLayer::Event,
                        "domain_event",
                        "evt-a",
                        Some("ops"),
                    ),
                    pnode(
                        "b",
                        DataflowLayer::Processing,
                        "action",
                        "action-b",
                        Some("ops"),
                    ),
                    pnode(
                        "eb",
                        DataflowLayer::Event,
                        "domain_event",
                        "evt-b",
                        Some("ops"),
                    ),
                ],
                links: vec![
                    plink(
                        "a",
                        DataflowRelation::Emits,
                        "ea",
                        None,
                        Some(TriggerCondition::OnSuccess),
                    ),
                    plink(
                        "ea",
                        DataflowRelation::Triggers,
                        "b",
                        None,
                        Some(TriggerCondition::OnSuccess),
                    ),
                    plink(
                        "b",
                        DataflowRelation::Emits,
                        "eb",
                        None,
                        Some(TriggerCondition::OnSuccess),
                    ),
                    plink(
                        "eb",
                        DataflowRelation::Triggers,
                        "a",
                        None,
                        Some(TriggerCondition::OnSuccess),
                    ),
                ],
            },
        )
        .await
        .unwrap();

        let lin = trace_lineage(
            &pool,
            AnalyzeLineageRequest {
                node_key: cyc.resolved_keys["a"].clone(),
                direction: Some("dependents".to_string()),
                layers: None,
                domains: None,
                environment: None,
                include_failure_triggers: None,
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        assert!(lin.feedback_loops_detected);
        assert!(!lin.feedback_loops.is_empty());

        // 3. Transactional rollback on invalid alias (0 partial nodes persisted)
        let bad = register_pipeline(
            &pool,
            DataflowRegisterPipelineRequest {
                default_domain: Some("rollback".to_string()),
                default_environment: Some("prod".to_string()),
                nodes: vec![pnode(
                    "good_node",
                    DataflowLayer::Data,
                    "table",
                    "should_not_persist",
                    Some("rollback"),
                )],
                links: vec![plink(
                    "good_node",
                    DataflowRelation::StoredIn,
                    "nonexistent_alias",
                    None,
                    None,
                )],
            },
        )
        .await;
        assert!(matches!(bad, Err(GraphError::UnknownPipelineAlias(_))));

        let check = browse_dataflow_nodes(
            &pool,
            DataflowBrowseRequest {
                layer: None,
                node_kind: None,
                domain: Some("rollback".to_string()),
                environment: None,
                delivery_mode: None,
                q: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
        assert!(check.is_empty());

        test_support::truncate_graph(&pool).await;
    }
}
