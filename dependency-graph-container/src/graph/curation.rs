use crate::graph::error::GraphError;
use crate::graph::polarity::{EdgePolarity, polarity_for_relation};
use chrono::{DateTime, Utc};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EdgeDirectionFilter {
    #[default]
    All,
    Incoming,
    Outgoing,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct NodeDetailRecord {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub version: Option<String>,
    pub ecosystem: Option<String>,
    pub environment: Option<String>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct EdgeDetailRecord {
    pub source_key: String,
    pub target_key: String,
    pub relation: String,
    pub dependency_polarity: String,
    pub criticality: String,
    pub redundancy: Option<String>,
    pub redundancy_group: Option<String>,
    pub trigger_condition: Option<String>,
    pub dependency_scope: Option<String>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct NodeGetRequest {
    /// Canonical key of the node to inspect across any layer.
    pub canonical_key: String,
    /// Which edges to include: all (default) | incoming | outgoing.
    pub direction: Option<EdgeDirectionFilter>,
    /// Optional canonical relation filter (e.g., CALLS, READS, ROUTES_THROUGH).
    pub relation: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct NodeGetResult {
    pub node: NodeDetailRecord,
    pub outgoing_edges: Vec<EdgeDetailRecord>,
    pub incoming_edges: Vec<EdgeDetailRecord>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct EdgeGetRequest {
    /// Canonical key of the edge source node.
    pub source_key: String,
    /// Canonical relation name (e.g., CALLS, READS, WRITES, ROUTES_THROUGH, DEPLOYED_AS).
    pub relation: String,
    /// Canonical key of the edge target node.
    pub target_key: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct EdgeDeleteRequest {
    /// Canonical key of the edge source node.
    pub source_key: String,
    /// Canonical relation name (e.g., CALLS, READS, WRITES, ROUTES_THROUGH).
    pub relation: String,
    /// Canonical key of the edge target node.
    pub target_key: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct EdgeDeleteResult {
    pub deleted: bool,
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
}

fn polarity_label(relation: &str) -> Result<&'static str, GraphError> {
    Ok(match polarity_for_relation(relation)? {
        EdgePolarity::SourceDependsOnTarget => "source_depends_on_target",
        EdgePolarity::TargetDependsOnSource => "target_depends_on_source",
        EdgePolarity::DeploymentBridge => "deployment_bridge",
    })
}

fn row_to_edge_detail(row: &sqlx::postgres::PgRow) -> Result<EdgeDetailRecord, GraphError> {
    let relation: String = row.get("relation");
    let metadata: Value = row.get("metadata");
    let redundancy_group = metadata
        .get("redundancy_group")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    Ok(EdgeDetailRecord {
        source_key: row.get("source_key"),
        target_key: row.get("target_key"),
        dependency_polarity: polarity_label(&relation)?.to_string(),
        relation,
        criticality: row.get("criticality"),
        redundancy: row.get("redundancy"),
        redundancy_group,
        trigger_condition: row.get("trigger_condition"),
        dependency_scope: row.get("dependency_scope"),
        metadata,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn normalize_relation(raw: &str) -> Result<String, GraphError> {
    let upper = raw.trim().to_uppercase();
    if upper.is_empty() {
        return Err(GraphError::EmptyField("relation"));
    }
    let _ = polarity_for_relation(&upper)?;
    Ok(upper)
}

async fn resolve_node_id(pool: &PgPool, key: &str) -> Result<Uuid, GraphError> {
    sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| GraphError::NodeNotFound(key.to_string()))
}

pub async fn get_node_with_edges(
    pool: &PgPool,
    req: NodeGetRequest,
) -> Result<NodeGetResult, GraphError> {
    let key = req.canonical_key.trim().to_string();
    if key.is_empty() {
        return Err(GraphError::EmptyField("canonical_key"));
    }
    let relation_filter = match req.relation.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(normalize_relation(raw)?),
        Some(_) => return Err(GraphError::EmptyField("relation")),
        None => None,
    };
    let direction = req.direction.unwrap_or(EdgeDirectionFilter::All);

    let node_row = sqlx::query(
        "SELECT id, canonical_key, layer, node_kind, name, domain, version, ecosystem, environment, \
                metadata, created_at, updated_at \
         FROM graph_nodes \
         WHERE canonical_key = $1",
    )
    .bind(&key)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| GraphError::NodeNotFound(key.clone()))?;

    let node_id: Uuid = node_row.get("id");
    let node = NodeDetailRecord {
        canonical_key: node_row.get("canonical_key"),
        layer: node_row.get("layer"),
        node_kind: node_row.get("node_kind"),
        name: node_row.get("name"),
        domain: node_row.get("domain"),
        version: node_row.get("version"),
        ecosystem: node_row.get("ecosystem"),
        environment: node_row.get("environment"),
        metadata: node_row.get("metadata"),
        created_at: node_row.get("created_at"),
        updated_at: node_row.get("updated_at"),
    };

    let mut outgoing_edges = Vec::new();
    if matches!(
        direction,
        EdgeDirectionFilter::All | EdgeDirectionFilter::Outgoing
    ) {
        let rows = sqlx::query(
            "SELECT s.canonical_key AS source_key, t.canonical_key AS target_key, \
                    e.relation, e.criticality, e.redundancy, e.trigger_condition, \
                    e.dependency_scope, e.metadata, e.created_at, e.updated_at \
             FROM graph_edges e \
             JOIN graph_nodes s ON s.id = e.source_id \
             JOIN graph_nodes t ON t.id = e.target_id \
             WHERE e.source_id = $1 \
               AND ($2::text IS NULL OR e.relation = $2) \
             ORDER BY e.relation ASC, t.canonical_key ASC",
        )
        .bind(node_id)
        .bind(&relation_filter)
        .fetch_all(pool)
        .await?;

        for row in &rows {
            outgoing_edges.push(row_to_edge_detail(row)?);
        }
    }

    let mut incoming_edges = Vec::new();
    if matches!(
        direction,
        EdgeDirectionFilter::All | EdgeDirectionFilter::Incoming
    ) {
        let rows = sqlx::query(
            "SELECT s.canonical_key AS source_key, t.canonical_key AS target_key, \
                    e.relation, e.criticality, e.redundancy, e.trigger_condition, \
                    e.dependency_scope, e.metadata, e.created_at, e.updated_at \
             FROM graph_edges e \
             JOIN graph_nodes s ON s.id = e.source_id \
             JOIN graph_nodes t ON t.id = e.target_id \
             WHERE e.target_id = $1 \
               AND ($2::text IS NULL OR e.relation = $2) \
             ORDER BY e.relation ASC, s.canonical_key ASC",
        )
        .bind(node_id)
        .bind(&relation_filter)
        .fetch_all(pool)
        .await?;

        for row in &rows {
            incoming_edges.push(row_to_edge_detail(row)?);
        }
    }

    Ok(NodeGetResult {
        node,
        outgoing_edges,
        incoming_edges,
    })
}

pub async fn get_edge(pool: &PgPool, req: EdgeGetRequest) -> Result<EdgeDetailRecord, GraphError> {
    let source_key = req.source_key.trim().to_string();
    let target_key = req.target_key.trim().to_string();
    if source_key.is_empty() {
        return Err(GraphError::EmptyField("source_key"));
    }
    if target_key.is_empty() {
        return Err(GraphError::EmptyField("target_key"));
    }
    let relation = normalize_relation(&req.relation)?;

    let source_id = resolve_node_id(pool, &source_key).await?;
    let target_id = resolve_node_id(pool, &target_key).await?;

    let row = sqlx::query(
        "SELECT s.canonical_key AS source_key, t.canonical_key AS target_key, \
                e.relation, e.criticality, e.redundancy, e.trigger_condition, \
                e.dependency_scope, e.metadata, e.created_at, e.updated_at \
         FROM graph_edges e \
         JOIN graph_nodes s ON s.id = e.source_id \
         JOIN graph_nodes t ON t.id = e.target_id \
         WHERE e.source_id = $1 AND e.target_id = $2 AND e.relation = $3",
    )
    .bind(source_id)
    .bind(target_id)
    .bind(&relation)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| GraphError::EdgeNotFound {
        source_key,
        relation,
        target_key,
    })?;

    row_to_edge_detail(&row)
}

pub async fn delete_edge(
    pool: &PgPool,
    req: EdgeDeleteRequest,
) -> Result<EdgeDeleteResult, GraphError> {
    let source_key = req.source_key.trim().to_string();
    let target_key = req.target_key.trim().to_string();
    if source_key.is_empty() {
        return Err(GraphError::EmptyField("source_key"));
    }
    if target_key.is_empty() {
        return Err(GraphError::EmptyField("target_key"));
    }
    let relation = normalize_relation(&req.relation)?;

    let source_id = resolve_node_id(pool, &source_key).await?;
    let target_id = resolve_node_id(pool, &target_key).await?;

    let result = sqlx::query(
        "DELETE FROM graph_edges WHERE source_id = $1 AND target_id = $2 AND relation = $3",
    )
    .bind(source_id)
    .bind(target_id)
    .bind(&relation)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(GraphError::EdgeNotFound {
            source_key,
            relation,
            target_key,
        });
    }

    Ok(EdgeDeleteResult {
        deleted: true,
        source_key,
        relation,
        target_key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;
    use crate::graph::dataflow::{
        Criticality, DataflowLayer, DataflowLinkRequest, DataflowRelation,
        DataflowUpsertNodeRequest, TriggerCondition, link_dataflow_nodes, upsert_dataflow_node,
    };
    use serde_json::json;

    #[tokio::test]
    async fn test_node_get_edge_get_and_edge_delete_preserve_endpoints() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        let step = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Processing,
                node_kind: "enrich".to_string(),
                name: "invoice-enrich".to_string(),
                domain: Some("billing".to_string()),
                environment: Some("prod".to_string()),
                operations: Some(vec!["enrich".to_string()]),
                delivery_mode: None,
                metadata: Some(json!({"owner": "billing-team"})),
            },
        )
        .await
        .unwrap();

        let api = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Data,
                node_kind: "api_endpoint".to_string(),
                name: "customer-api-primary".to_string(),
                domain: Some("crm".to_string()),
                environment: Some("prod".to_string()),
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        let alert = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Processing,
                node_kind: "notification".to_string(),
                name: "pagerduty-alert".to_string(),
                domain: Some("billing".to_string()),
                environment: Some("prod".to_string()),
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        link_dataflow_nodes(
            &pool,
            DataflowLinkRequest {
                source_key: step.canonical_key.clone(),
                relation: DataflowRelation::Calls,
                target_key: api.canonical_key.clone(),
                criticality: Some(Criticality::Redundant),
                redundancy: Some("active-passive".to_string()),
                redundancy_group: Some("customer-lookup".to_string()),
                trigger_condition: None,
                metadata: Some(json!({"timeout_ms": 500})),
            },
        )
        .await
        .unwrap();

        link_dataflow_nodes(
            &pool,
            DataflowLinkRequest {
                source_key: step.canonical_key.clone(),
                relation: DataflowRelation::Triggers,
                target_key: alert.canonical_key.clone(),
                criticality: None,
                redundancy: None,
                redundancy_group: None,
                trigger_condition: Some(TriggerCondition::OnFailure),
                metadata: None,
            },
        )
        .await
        .unwrap();

        // 1. node_get inspects full metadata + outgoing edges with redundancy_group & trigger_condition
        let inspected = get_node_with_edges(
            &pool,
            NodeGetRequest {
                canonical_key: step.canonical_key.clone(),
                direction: None,
                relation: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(inspected.node.metadata["owner"], "billing-team");
        assert_eq!(inspected.outgoing_edges.len(), 2);
        assert!(inspected.incoming_edges.is_empty());

        let calls_edge = inspected
            .outgoing_edges
            .iter()
            .find(|e| e.relation == "CALLS")
            .unwrap();
        assert_eq!(calls_edge.criticality, "redundant");
        assert_eq!(calls_edge.redundancy.as_deref(), Some("active-passive"));
        assert_eq!(
            calls_edge.redundancy_group.as_deref(),
            Some("customer-lookup")
        );
        assert_eq!(calls_edge.dependency_polarity, "source_depends_on_target");
        assert_eq!(calls_edge.metadata["timeout_ms"], 500);

        let trigger_edge = inspected
            .outgoing_edges
            .iter()
            .find(|e| e.relation == "TRIGGERS")
            .unwrap();
        assert_eq!(
            trigger_edge.trigger_condition.as_deref(),
            Some("on_failure")
        );
        assert_eq!(trigger_edge.dependency_polarity, "target_depends_on_source");

        // Direction & relation filter on node_get
        let incoming_api = get_node_with_edges(
            &pool,
            NodeGetRequest {
                canonical_key: api.canonical_key.clone(),
                direction: Some(EdgeDirectionFilter::Incoming),
                relation: Some("calls".to_string()),
            },
        )
        .await
        .unwrap();
        assert_eq!(incoming_api.incoming_edges.len(), 1);
        assert!(incoming_api.outgoing_edges.is_empty());

        // 2. edge_get returns the exact edge
        let single_edge = get_edge(
            &pool,
            EdgeGetRequest {
                source_key: step.canonical_key.clone(),
                relation: "calls".to_string(),
                target_key: api.canonical_key.clone(),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            single_edge.redundancy_group.as_deref(),
            Some("customer-lookup")
        );

        // 3. edge_delete removes ONLY the CALLS edge while leaving both endpoint nodes intact
        let deleted = delete_edge(
            &pool,
            EdgeDeleteRequest {
                source_key: step.canonical_key.clone(),
                relation: "CALLS".to_string(),
                target_key: api.canonical_key.clone(),
            },
        )
        .await
        .unwrap();
        assert!(deleted.deleted);

        // Second delete fails cleanly with EdgeNotFound
        let second_del = delete_edge(
            &pool,
            EdgeDeleteRequest {
                source_key: step.canonical_key.clone(),
                relation: "CALLS".to_string(),
                target_key: api.canonical_key.clone(),
            },
        )
        .await;
        assert!(matches!(second_del, Err(GraphError::EdgeNotFound { .. })));

        // edge_get confirms edge is gone, while both nodes and the TRIGGERS edge still exist
        assert!(matches!(
            get_edge(
                &pool,
                EdgeGetRequest {
                    source_key: step.canonical_key.clone(),
                    relation: "CALLS".to_string(),
                    target_key: api.canonical_key.clone(),
                }
            )
            .await,
            Err(GraphError::EdgeNotFound { .. })
        ));

        let after_step = get_node_with_edges(
            &pool,
            NodeGetRequest {
                canonical_key: step.canonical_key.clone(),
                direction: None,
                relation: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(after_step.outgoing_edges.len(), 1);
        assert_eq!(after_step.outgoing_edges[0].relation, "TRIGGERS");

        let after_api = get_node_with_edges(
            &pool,
            NodeGetRequest {
                canonical_key: api.canonical_key.clone(),
                direction: None,
                relation: None,
            },
        )
        .await
        .unwrap();
        assert!(after_api.incoming_edges.is_empty());

        test_support::truncate_graph(&pool).await;
    }
}
