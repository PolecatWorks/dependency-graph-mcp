use crate::graph::error::GraphError;
use crate::graph::keys::{app_version_key, deployment_key, infra_key, normalize_ident};
use crate::graph::polarity::{EdgePolarity, polarity_for_relation};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub const INFRA_NODE_KINDS: &[&str] = &[
    "pod",
    "host",
    "cluster",
    "zone",
    "region",
    "cloud_provider",
    "network",
    "waf",
    "filter",
    "firewall",
    "load_balancer",
    "dns",
    "custom",
];

pub const TOPOLOGY_RELATIONS: &[&str] = &[
    "DEPLOYED_AS",
    "RUNS_ON",
    "SCHEDULED_ON",
    "MEMBER_OF",
    "LOCATED_IN",
    "PART_OF",
    "PROVIDED_BY",
    "EXPOSED_VIA",
    "PROTECTED_BY",
    "ROUTES_THROUGH",
    "ATTACHED_TO",
    "RESOLVED_BY",
    "USES",
];

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InfraLinkInput {
    /// Relation from the deployment to the infrastructure component (e.g., RUNS_ON, EXPOSED_VIA, PROTECTED_BY, ROUTES_THROUGH, RESOLVED_BY, USES).
    pub relation: String,
    /// Infrastructure node kind (pod, host, cluster, zone, region, cloud_provider, network, waf, filter, firewall, load_balancer, dns, custom).
    pub node_kind: String,
    /// Name of the infrastructure node (upserted idempotently).
    pub name: String,
    /// Optional explicit environment override for the infrastructure node (defaults to the deployment's environment unless `shared: true`).
    pub environment: Option<String>,
    /// When true, links to a global/shared infrastructure node (`infra:<node_kind>:<name>`, `environment: null`) shared across environments.
    pub shared: Option<bool>,
    /// Optional criticality: required (default) | optional | redundant.
    pub criticality: Option<String>,
    /// Optional redundancy: single | active-active | active-passive.
    pub redundancy: Option<String>,
    /// Optional explicit redundancy group name for grouping independent failover pairs (stored in metadata.redundancy_group).
    pub redundancy_group: Option<String>,
    /// Optional metadata for this edge.
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DeploymentRegisterRequest {
    pub app_name: String,
    pub app_version: String,
    pub deployment_name: String,
    pub environment: Option<String>,
    pub metadata: Option<Value>,
    pub infrastructure_links: Option<Vec<InfraLinkInput>>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DeploymentRegisterResult {
    pub app_version_key: String,
    pub deployment_key: String,
    pub links_upserted: usize,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct InfraUpsertNodeRequest {
    pub node_kind: String,
    pub name: String,
    /// Optional environment scope (e.g., prod, dev). Omit for global/shared infrastructure (`infra:<kind>:<name>`).
    pub environment: Option<String>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TopologyNodeRecord {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub environment: Option<String>,
    pub metadata: Value,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct TopologyLinkRequest {
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
    pub criticality: Option<String>,
    pub redundancy: Option<String>,
    /// Optional explicit redundancy group name for grouping independent failover pairs (stored in metadata.redundancy_group).
    pub redundancy_group: Option<String>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TopologyLinkResult {
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
    pub criticality: String,
    pub redundancy: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct TopologyBrowseRequest {
    pub layer: Option<String>,
    pub node_kind: Option<String>,
    pub environment: Option<String>,
    pub q: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct InfraDeleteNodeRequest {
    pub canonical_key: String,
    pub force: Option<bool>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DeleteNodeResult {
    pub deleted_key: String,
    pub forced: bool,
}

pub fn validate_infra_node_kind(kind: &str) -> Result<String, GraphError> {
    let norm = normalize_ident(kind, "node_kind")?;
    if INFRA_NODE_KINDS.contains(&norm.as_str()) {
        Ok(norm)
    } else {
        Err(GraphError::InvalidNodeKind(kind.to_string()))
    }
}

pub fn validate_redundancy(redundancy: Option<&str>) -> Result<Option<String>, GraphError> {
    match redundancy {
        None => Ok(None),
        Some(raw) => {
            let norm = raw.trim().to_lowercase();
            match norm.as_str() {
                "single" | "active-active" | "active-passive" => Ok(Some(norm)),
                _ => Err(GraphError::InvalidRedundancy(raw.to_string())),
            }
        }
    }
}

pub fn resolve_criticality(
    criticality: Option<&str>,
    redundancy: Option<&str>,
) -> Result<String, GraphError> {
    if let Some(raw) = criticality {
        let norm = raw.trim().to_lowercase();
        return match norm.as_str() {
            "required" | "optional" | "redundant" => Ok(norm),
            _ => Err(GraphError::InvalidCriticality(raw.to_string())),
        };
    }
    if matches!(redundancy, Some("active-active" | "active-passive")) {
        return Ok("redundant".to_string());
    }
    Ok("required".to_string())
}

pub async fn count_active_dependents(pool: &PgPool, node_id: Uuid) -> Result<i64, GraphError> {
    let rows = sqlx::query(
        "SELECT source_id, target_id, relation FROM graph_edges WHERE source_id = $1 OR target_id = $1",
    )
    .bind(node_id)
    .fetch_all(pool)
    .await?;

    let mut count = 0i64;
    for row in rows {
        let source_id: Uuid = row.get("source_id");
        let target_id: Uuid = row.get("target_id");
        let relation: String = row.get("relation");
        match polarity_for_relation(&relation)? {
            EdgePolarity::SourceDependsOnTarget => {
                if target_id == node_id {
                    count += 1;
                }
            }
            EdgePolarity::TargetDependsOnSource => {
                if source_id == node_id {
                    count += 1;
                }
            }
            EdgePolarity::DeploymentBridge => {
                if target_id == node_id {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

pub fn merge_redundancy_group(metadata: Option<Value>, redundancy_group: Option<&str>) -> Value {
    let mut base = metadata.unwrap_or_else(|| json!({}));
    if let Some(group) = redundancy_group.map(str::trim).filter(|s| !s.is_empty())
        && let Some(obj) = base.as_object_mut()
    {
        obj.insert("redundancy_group".to_string(), json!(group));
    }
    base
}

pub async fn register_deployment(
    pool: &PgPool,
    req: DeploymentRegisterRequest,
) -> Result<DeploymentRegisterResult, GraphError> {
    let ver_key = app_version_key(&req.app_name, &req.app_version)?;
    let dep_key = deployment_key(&req.deployment_name)?;
    let dep_name = normalize_ident(&req.deployment_name, "deployment_name")?;
    let env_norm = match req.environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "environment")?),
        None => None,
    };
    let dep_meta = req.metadata.unwrap_or_else(|| json!({}));

    let mut tx = pool.begin().await?;

    let app_ver_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
            .bind(&ver_key)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(app_ver_id) = app_ver_id else {
        return Err(GraphError::NodeNotFound(ver_key));
    };

    let dep_id: Uuid = sqlx::query_scalar(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, environment, metadata) \
         VALUES ($1, 'deployment', 'deployment', $2, $3, $4) \
         ON CONFLICT (canonical_key) DO UPDATE \
         SET environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
             metadata = graph_nodes.metadata || EXCLUDED.metadata, \
             updated_at = NOW() \
         RETURNING id",
    )
    .bind(&dep_key)
    .bind(&dep_name)
    .bind(&env_norm)
    .bind(&dep_meta)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO graph_edges (source_id, target_id, relation, criticality) \
         VALUES ($1, $2, 'DEPLOYED_AS', 'required') \
         ON CONFLICT (source_id, target_id, relation) DO UPDATE SET updated_at = NOW()",
    )
    .bind(app_ver_id)
    .bind(dep_id)
    .execute(&mut *tx)
    .await?;

    let mut links_upserted = 0usize;
    if let Some(links) = req.infrastructure_links {
        for link in links {
            let rel_upper = link.relation.trim().to_uppercase();
            if !TOPOLOGY_RELATIONS.contains(&rel_upper.as_str()) {
                return Err(GraphError::InvalidRelation(link.relation));
            }
            let kind = validate_infra_node_kind(&link.node_kind)?;
            let target_env = if link.shared == Some(true) {
                None
            } else if let Some(ref explicit_env) = link.environment {
                Some(normalize_ident(explicit_env, "environment")?)
            } else {
                env_norm.clone()
            };
            let target_key = infra_key(&kind, target_env.as_deref(), &link.name)?;
            let target_name = normalize_ident(&link.name, "name")?;
            let redundancy = validate_redundancy(link.redundancy.as_deref())?;
            let criticality =
                resolve_criticality(link.criticality.as_deref(), redundancy.as_deref())?;
            let edge_meta =
                merge_redundancy_group(link.metadata, link.redundancy_group.as_deref());

            let target_id: Uuid = sqlx::query_scalar(
                "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, environment) \
                 VALUES ($1, 'infrastructure', $2, $3, $4) \
                 ON CONFLICT (canonical_key) DO UPDATE \
                 SET environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
                     updated_at = NOW() \
                 RETURNING id",
            )
            .bind(&target_key)
            .bind(&kind)
            .bind(&target_name)
            .bind(&target_env)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT INTO graph_edges (source_id, target_id, relation, criticality, redundancy, metadata) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (source_id, target_id, relation) DO UPDATE \
                 SET criticality = EXCLUDED.criticality, \
                     redundancy = COALESCE(EXCLUDED.redundancy, graph_edges.redundancy), \
                     metadata = graph_edges.metadata || EXCLUDED.metadata, \
                     updated_at = NOW()",
            )
            .bind(dep_id)
            .bind(target_id)
            .bind(&rel_upper)
            .bind(&criticality)
            .bind(&redundancy)
            .bind(&edge_meta)
            .execute(&mut *tx)
            .await?;

            links_upserted += 1;
        }
    }

    tx.commit().await?;
    Ok(DeploymentRegisterResult {
        app_version_key: ver_key,
        deployment_key: dep_key,
        links_upserted,
    })
}

pub async fn upsert_infra_node(
    pool: &PgPool,
    req: InfraUpsertNodeRequest,
) -> Result<TopologyNodeRecord, GraphError> {
    let kind = validate_infra_node_kind(&req.node_kind)?;
    let env_norm = match req.environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "environment")?),
        None => None,
    };
    let key = infra_key(&kind, env_norm.as_deref(), &req.name)?;
    let name = normalize_ident(&req.name, "name")?;
    let meta = req.metadata.unwrap_or_else(|| json!({}));

    let row = sqlx::query(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, environment, metadata) \
         VALUES ($1, 'infrastructure', $2, $3, $4, $5) \
         ON CONFLICT (canonical_key) DO UPDATE \
         SET environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
             metadata = graph_nodes.metadata || EXCLUDED.metadata, \
             updated_at = NOW() \
         RETURNING canonical_key, layer, node_kind, name, environment, metadata",
    )
    .bind(&key)
    .bind(&kind)
    .bind(&name)
    .bind(&env_norm)
    .bind(&meta)
    .fetch_one(pool)
    .await?;

    Ok(TopologyNodeRecord {
        canonical_key: row.get("canonical_key"),
        layer: row.get("layer"),
        node_kind: row.get("node_kind"),
        name: row.get("name"),
        environment: row.get("environment"),
        metadata: row.get("metadata"),
    })
}

pub async fn link_topology_nodes(
    pool: &PgPool,
    req: TopologyLinkRequest,
) -> Result<TopologyLinkResult, GraphError> {
    let rel_upper = req.relation.trim().to_uppercase();
    if !TOPOLOGY_RELATIONS.contains(&rel_upper.as_str()) {
        return Err(GraphError::InvalidRelation(req.relation));
    }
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

    let redundancy = validate_redundancy(req.redundancy.as_deref())?;
    let criticality = resolve_criticality(req.criticality.as_deref(), redundancy.as_deref())?;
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
        "INSERT INTO graph_edges (source_id, target_id, relation, criticality, redundancy, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (source_id, target_id, relation) DO UPDATE \
         SET criticality = EXCLUDED.criticality, \
             redundancy = COALESCE(EXCLUDED.redundancy, graph_edges.redundancy), \
             metadata = graph_edges.metadata || EXCLUDED.metadata, \
             updated_at = NOW()",
    )
    .bind(source_id)
    .bind(target_id)
    .bind(&rel_upper)
    .bind(&criticality)
    .bind(&redundancy)
    .bind(&meta)
    .execute(pool)
    .await?;

    Ok(TopologyLinkResult {
        source_key,
        relation: rel_upper,
        target_key,
        criticality,
        redundancy,
    })
}

pub async fn browse_topology_nodes(
    pool: &PgPool,
    req: TopologyBrowseRequest,
) -> Result<Vec<TopologyNodeRecord>, GraphError> {
    let limit = req.limit.unwrap_or(100).min(500) as i64;
    let layer_filter = match req.layer.as_deref() {
        Some(l) => {
            let norm = normalize_ident(l, "layer")?;
            if !matches!(norm.as_str(), "deployment" | "infrastructure") {
                return Err(GraphError::InvalidLayer(l.to_string()));
            }
            Some(norm)
        }
        None => None,
    };
    let kind_filter = match req.node_kind.as_deref() {
        Some(k) => Some(normalize_ident(k, "node_kind")?),
        None => None,
    };
    let env_filter = match req.environment.as_deref() {
        Some(e) => Some(normalize_ident(e, "environment")?),
        None => None,
    };
    let q_filter = req
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let rows = sqlx::query(
        "SELECT canonical_key, layer, node_kind, name, environment, metadata \
         FROM graph_nodes \
         WHERE layer IN ('deployment', 'infrastructure') \
           AND ($1::text IS NULL OR layer = $1) \
           AND ($2::text IS NULL OR node_kind = $2) \
           AND ($3::text IS NULL OR environment = $3) \
           AND ($4::text IS NULL OR LOWER(name) LIKE $4 OR LOWER(canonical_key) LIKE $4) \
         ORDER BY layer ASC, node_kind ASC, name ASC \
         LIMIT $5",
    )
    .bind(&layer_filter)
    .bind(&kind_filter)
    .bind(&env_filter)
    .bind(&q_filter)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| TopologyNodeRecord {
            canonical_key: r.get("canonical_key"),
            layer: r.get("layer"),
            node_kind: r.get("node_kind"),
            name: r.get("name"),
            environment: r.get("environment"),
            metadata: r.get("metadata"),
        })
        .collect())
}

pub async fn delete_infra_node(
    pool: &PgPool,
    req: InfraDeleteNodeRequest,
) -> Result<DeleteNodeResult, GraphError> {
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

    Ok(DeleteNodeResult {
        deleted_key: key,
        forced: force,
    })
}
