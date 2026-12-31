use crate::graph::topology::merge_redundancy_group;
use crate::scenario::error::ScenarioError;
use crate::scenario::model::{
    CanonicalSnapshot, SNAPSHOT_FORMAT_VERSION, SnapshotEdge, SnapshotInput, SnapshotNode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExportQuery {
    pub environment: Option<String>,
    pub layer: Option<String>,
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotImportResult {
    pub format_version: u32,
    pub mode: String,
    pub replaced_existing: bool,
    pub nodes_upserted: usize,
    pub edges_upserted: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeTriple {
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReversedEdgeMismatch {
    pub expected_source: String,
    pub relation: String,
    pub expected_target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeAttributeMismatch {
    pub canonical_key: String,
    pub field: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeAttributeMismatch {
    pub source_key: String,
    pub relation: String,
    pub target_key: String,
    pub field: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDiffResult {
    pub matches: bool,
    pub expected_node_count: usize,
    pub actual_node_count: usize,
    pub expected_edge_count: usize,
    pub actual_edge_count: usize,
    pub missing_nodes: Vec<String>,
    pub extra_nodes: Vec<String>,
    pub node_attribute_mismatches: Vec<NodeAttributeMismatch>,
    pub missing_edges: Vec<EdgeTriple>,
    pub extra_edges: Vec<EdgeTriple>,
    pub reversed_edges: Vec<ReversedEdgeMismatch>,
    pub edge_attribute_mismatches: Vec<EdgeAttributeMismatch>,
}

/// Exports the persisted dependency graph (optionally filtered by environment/layer/domain)
/// into a deterministically ordered `CanonicalSnapshot`.
pub async fn export_snapshot(
    pool: &PgPool,
    query: &ExportQuery,
) -> Result<CanonicalSnapshot, ScenarioError> {
    let env_filter = query
        .environment
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let layer_filter = query
        .layer
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let domain_filter = query
        .domain
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let node_rows = sqlx::query(
        "SELECT id, canonical_key, layer, node_kind, name, domain, version, ecosystem, environment, metadata \
         FROM graph_nodes \
         ORDER BY canonical_key ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut included_ids: HashSet<Uuid> = HashSet::new();
    let mut id_to_key: HashMap<Uuid, String> = HashMap::new();
    let mut nodes: Vec<SnapshotNode> = Vec::new();

    for row in node_rows {
        let id: Uuid = row.get("id");
        let canonical_key: String = row.get("canonical_key");
        let layer: String = row.get("layer");
        let node_kind: String = row.get("node_kind");
        let name: String = row.get("name");
        let domain: Option<String> = row.get("domain");
        let version: Option<String> = row.get("version");
        let ecosystem: Option<String> = row.get("ecosystem");
        let environment: Option<String> = row.get("environment");
        let metadata: Value = row.get("metadata");

        if let Some(ref f) = env_filter
            && environment.as_deref() != Some(f.as_str())
        {
            continue;
        }
        if let Some(ref f) = layer_filter
            && layer != *f
        {
            continue;
        }
        if let Some(ref f) = domain_filter
            && domain.as_deref() != Some(f.as_str())
        {
            continue;
        }

        included_ids.insert(id);
        id_to_key.insert(id, canonical_key.clone());
        nodes.push(SnapshotNode {
            canonical_key,
            layer,
            node_kind,
            name,
            domain,
            version,
            ecosystem,
            environment,
            metadata,
        });
    }

    let edge_rows = sqlx::query(
        "SELECT source_id, target_id, relation, criticality, redundancy, trigger_condition, dependency_scope, metadata \
         FROM graph_edges",
    )
    .fetch_all(pool)
    .await?;

    let mut edges: Vec<SnapshotEdge> = Vec::new();
    for row in edge_rows {
        let source_id: Uuid = row.get("source_id");
        let target_id: Uuid = row.get("target_id");
        if !included_ids.contains(&source_id) || !included_ids.contains(&target_id) {
            continue;
        }
        let Some(source_key) = id_to_key.get(&source_id).cloned() else {
            continue;
        };
        let Some(target_key) = id_to_key.get(&target_id).cloned() else {
            continue;
        };
        let relation: String = row.get("relation");
        let criticality: String = row.get("criticality");
        let redundancy: Option<String> = row.get("redundancy");
        let trigger_condition: Option<String> = row.get("trigger_condition");
        let dependency_scope: Option<String> = row.get("dependency_scope");
        let metadata: Value = row.get("metadata");
        let redundancy_group = metadata
            .get("redundancy_group")
            .and_then(Value::as_str)
            .map(ToString::to_string);

        edges.push(SnapshotEdge {
            source_key,
            target_key,
            relation,
            criticality,
            redundancy,
            redundancy_group,
            trigger_condition,
            dependency_scope,
            metadata,
        });
    }

    edges.sort_by(|a, b| {
        a.source_key
            .cmp(&b.source_key)
            .then_with(|| a.relation.cmp(&b.relation))
            .then_with(|| a.target_key.cmp(&b.target_key))
    });

    Ok(CanonicalSnapshot {
        format_version: SNAPSHOT_FORMAT_VERSION,
        nodes,
        edges,
    })
}

/// Transactionally imports a domain `ScenarioDocument` or `CanonicalSnapshot`.
/// Validates and compiles completely before mutating PostgreSQL so invalid payloads roll back cleanly.
pub async fn import_snapshot(
    pool: &PgPool,
    input: SnapshotInput,
    replace: bool,
) -> Result<SnapshotImportResult, ScenarioError> {
    let (canonical, mode) = input.into_canonical()?;
    let mut tx = pool.begin().await?;

    if replace {
        sqlx::query("DELETE FROM graph_edges")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM graph_nodes")
            .execute(&mut *tx)
            .await?;
    }

    let mut key_to_id: HashMap<String, Uuid> = HashMap::with_capacity(canonical.nodes.len());
    for node in &canonical.nodes {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, version, ecosystem, environment, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (canonical_key) DO UPDATE \
             SET layer = EXCLUDED.layer, \
                 node_kind = EXCLUDED.node_kind, \
                 name = EXCLUDED.name, \
                 domain = COALESCE(EXCLUDED.domain, graph_nodes.domain), \
                 version = COALESCE(EXCLUDED.version, graph_nodes.version), \
                 ecosystem = COALESCE(EXCLUDED.ecosystem, graph_nodes.ecosystem), \
                 environment = COALESCE(EXCLUDED.environment, graph_nodes.environment), \
                 metadata = graph_nodes.metadata || EXCLUDED.metadata, \
                 updated_at = NOW() \
             RETURNING id",
        )
        .bind(&node.canonical_key)
        .bind(&node.layer)
        .bind(&node.node_kind)
        .bind(&node.name)
        .bind(&node.domain)
        .bind(&node.version)
        .bind(&node.ecosystem)
        .bind(&node.environment)
        .bind(&node.metadata)
        .fetch_one(&mut *tx)
        .await?;
        key_to_id.insert(node.canonical_key.clone(), id);
    }

    for edge in &canonical.edges {
        let source_id = *key_to_id.get(&edge.source_key).ok_or_else(|| {
            ScenarioError::InvalidScenario(format!(
                "missing resolved source node '{}'",
                edge.source_key
            ))
        })?;
        let target_id = *key_to_id.get(&edge.target_key).ok_or_else(|| {
            ScenarioError::InvalidScenario(format!(
                "missing resolved target node '{}'",
                edge.target_key
            ))
        })?;
        let meta = merge_redundancy_group(
            Some(edge.metadata.clone()),
            edge.redundancy_group.as_deref(),
        );

        sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, criticality, redundancy, trigger_condition, dependency_scope, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (source_id, target_id, relation) DO UPDATE \
             SET criticality = EXCLUDED.criticality, \
                 redundancy = COALESCE(EXCLUDED.redundancy, graph_edges.redundancy), \
                 trigger_condition = COALESCE(EXCLUDED.trigger_condition, graph_edges.trigger_condition), \
                 dependency_scope = COALESCE(EXCLUDED.dependency_scope, graph_edges.dependency_scope), \
                 metadata = graph_edges.metadata || EXCLUDED.metadata, \
                 updated_at = NOW()",
        )
        .bind(source_id)
        .bind(target_id)
        .bind(&edge.relation)
        .bind(&edge.criticality)
        .bind(&edge.redundancy)
        .bind(&edge.trigger_condition)
        .bind(&edge.dependency_scope)
        .bind(&meta)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(SnapshotImportResult {
        format_version: SNAPSHOT_FORMAT_VERSION,
        mode: mode.to_string(),
        replaced_existing: replace,
        nodes_upserted: canonical.nodes.len(),
        edges_upserted: canonical.edges.len(),
    })
}

/// Compares a submitted `ScenarioDocument` or `CanonicalSnapshot` against the live graph
/// without mutating database state.
pub async fn diff_snapshot(
    pool: &PgPool,
    input: SnapshotInput,
    scope: &ExportQuery,
) -> Result<SnapshotDiffResult, ScenarioError> {
    let (expected, _) = input.into_canonical()?;
    let actual = export_snapshot(pool, scope).await?;
    Ok(compute_structural_diff(&expected, &actual))
}

pub fn compute_structural_diff(
    expected: &CanonicalSnapshot,
    actual: &CanonicalSnapshot,
) -> SnapshotDiffResult {
    let exp_nodes: BTreeMap<&str, &SnapshotNode> = expected
        .nodes
        .iter()
        .map(|n| (n.canonical_key.as_str(), n))
        .collect();
    let act_nodes: BTreeMap<&str, &SnapshotNode> = actual
        .nodes
        .iter()
        .map(|n| (n.canonical_key.as_str(), n))
        .collect();

    let mut missing_nodes = Vec::new();
    let mut extra_nodes = Vec::new();
    let mut node_attribute_mismatches = Vec::new();

    for (&key, exp) in &exp_nodes {
        match act_nodes.get(key) {
            None => missing_nodes.push(key.to_string()),
            Some(act) => {
                for (field, ev, av) in [
                    ("layer", Some(exp.layer.as_str()), Some(act.layer.as_str())),
                    (
                        "node_kind",
                        Some(exp.node_kind.as_str()),
                        Some(act.node_kind.as_str()),
                    ),
                    ("name", Some(exp.name.as_str()), Some(act.name.as_str())),
                    ("domain", exp.domain.as_deref(), act.domain.as_deref()),
                    ("version", exp.version.as_deref(), act.version.as_deref()),
                    (
                        "ecosystem",
                        exp.ecosystem.as_deref(),
                        act.ecosystem.as_deref(),
                    ),
                    (
                        "environment",
                        exp.environment.as_deref(),
                        act.environment.as_deref(),
                    ),
                ] {
                    if ev != av {
                        node_attribute_mismatches.push(NodeAttributeMismatch {
                            canonical_key: key.to_string(),
                            field: field.to_string(),
                            expected: ev.map(ToString::to_string),
                            actual: av.map(ToString::to_string),
                        });
                    }
                }
            }
        }
    }

    for &key in act_nodes.keys() {
        if !exp_nodes.contains_key(key) {
            extra_nodes.push(key.to_string());
        }
    }

    let exp_edges: BTreeMap<(&str, &str, &str), &SnapshotEdge> = expected
        .edges
        .iter()
        .map(|e| {
            (
                (
                    e.source_key.as_str(),
                    e.relation.as_str(),
                    e.target_key.as_str(),
                ),
                e,
            )
        })
        .collect();
    let act_edges: BTreeMap<(&str, &str, &str), &SnapshotEdge> = actual
        .edges
        .iter()
        .map(|e| {
            (
                (
                    e.source_key.as_str(),
                    e.relation.as_str(),
                    e.target_key.as_str(),
                ),
                e,
            )
        })
        .collect();

    let mut missing_edges = Vec::new();
    let mut extra_edges = Vec::new();
    let mut reversed_edges = Vec::new();
    let mut reversed_actual_keys: HashSet<(&str, &str, &str)> = HashSet::new();
    let mut edge_attribute_mismatches = Vec::new();

    for (&(src, rel, tgt), exp) in &exp_edges {
        match act_edges.get(&(src, rel, tgt)) {
            None => {
                if act_edges.contains_key(&(tgt, rel, src))
                    && !exp_edges.contains_key(&(tgt, rel, src))
                {
                    reversed_edges.push(ReversedEdgeMismatch {
                        expected_source: src.to_string(),
                        relation: rel.to_string(),
                        expected_target: tgt.to_string(),
                    });
                    reversed_actual_keys.insert((tgt, rel, src));
                } else {
                    missing_edges.push(EdgeTriple {
                        source_key: src.to_string(),
                        relation: rel.to_string(),
                        target_key: tgt.to_string(),
                    });
                }
            }
            Some(act) => {
                for (field, ev, av) in [
                    (
                        "criticality",
                        Some(exp.criticality.as_str()),
                        Some(act.criticality.as_str()),
                    ),
                    (
                        "redundancy",
                        exp.redundancy.as_deref(),
                        act.redundancy.as_deref(),
                    ),
                    (
                        "redundancy_group",
                        exp.redundancy_group.as_deref(),
                        act.redundancy_group.as_deref(),
                    ),
                    (
                        "trigger_condition",
                        exp.trigger_condition.as_deref(),
                        act.trigger_condition.as_deref(),
                    ),
                    (
                        "dependency_scope",
                        exp.dependency_scope.as_deref(),
                        act.dependency_scope.as_deref(),
                    ),
                ] {
                    if ev != av {
                        edge_attribute_mismatches.push(EdgeAttributeMismatch {
                            source_key: src.to_string(),
                            relation: rel.to_string(),
                            target_key: tgt.to_string(),
                            field: field.to_string(),
                            expected: ev.map(ToString::to_string),
                            actual: av.map(ToString::to_string),
                        });
                    }
                }
            }
        }
    }

    for &(src, rel, tgt) in act_edges.keys() {
        if !exp_edges.contains_key(&(src, rel, tgt))
            && !reversed_actual_keys.contains(&(src, rel, tgt))
        {
            extra_edges.push(EdgeTriple {
                source_key: src.to_string(),
                relation: rel.to_string(),
                target_key: tgt.to_string(),
            });
        }
    }

    let matches = missing_nodes.is_empty()
        && extra_nodes.is_empty()
        && node_attribute_mismatches.is_empty()
        && missing_edges.is_empty()
        && extra_edges.is_empty()
        && reversed_edges.is_empty()
        && edge_attribute_mismatches.is_empty();

    SnapshotDiffResult {
        matches,
        expected_node_count: expected.nodes.len(),
        actual_node_count: actual.nodes.len(),
        expected_edge_count: expected.edges.len(),
        actual_edge_count: actual.edges.len(),
        missing_nodes,
        extra_nodes,
        node_attribute_mismatches,
        missing_edges,
        extra_edges,
        reversed_edges,
        edge_attribute_mismatches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;
    use crate::graph::curation::{EdgeDeleteRequest, delete_edge};
    use crate::graph::topology::{TopologyLinkRequest, link_topology_nodes};
    use crate::scenario::model::tests::acme_env_path;

    #[tokio::test]
    async fn test_scenario_import_export_idempotency_and_diff_detection() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        let raw = std::fs::read_to_string(acme_env_path()).unwrap();

        // 1. Clean replace import of Acme FinOps scenario YAML
        let input1 = SnapshotInput::parse_yaml(&raw).unwrap();
        let res1 = import_snapshot(&pool, input1, true).await.unwrap();
        assert_eq!(res1.mode, "scenario");
        assert!(res1.replaced_existing);
        assert!(res1.nodes_upserted >= 30);
        assert!(res1.edges_upserted >= 35);

        // 2. Immediate structural diff must be 100% exact match
        let diff_ok = diff_snapshot(
            &pool,
            SnapshotInput::parse_yaml(&raw).unwrap(),
            &ExportQuery::default(),
        )
        .await
        .unwrap();
        assert!(diff_ok.matches, "expected zero diff, got: {diff_ok:?}");

        // 3. Re-importing additively is strictly idempotent
        let res2 = import_snapshot(&pool, SnapshotInput::parse_yaml(&raw).unwrap(), false)
            .await
            .unwrap();
        assert_eq!(res1.nodes_upserted, res2.nodes_upserted);
        assert_eq!(res1.edges_upserted, res2.edges_upserted);

        // 4. Export canonical snapshot -> YAML -> re-import -> exact match
        let exported = export_snapshot(&pool, &ExportQuery::default())
            .await
            .unwrap();
        let exported_yaml = serde_yaml::to_string(&exported).unwrap();
        let reimported = import_snapshot(
            &pool,
            SnapshotInput::parse_yaml(&exported_yaml).unwrap(),
            true,
        )
        .await
        .unwrap();
        assert_eq!(reimported.mode, "canonical");
        assert_eq!(reimported.nodes_upserted, exported.nodes.len());

        // 5. Invalid scenario import fails fast and does NOT wipe existing DB
        let broken = "scenario:\n  name: bad\ndeployments:\n  - name: x\n    app: nope\n";
        assert!(
            import_snapshot(&pool, SnapshotInput::parse_yaml(broken).unwrap(), true)
                .await
                .is_err()
        );
        let still_intact = export_snapshot(&pool, &ExportQuery::default())
            .await
            .unwrap();
        assert_eq!(still_intact.nodes.len(), exported.nodes.len());

        // 6. Negative diff: delete one edge & reverse another edge -> diff catches both cleanly
        delete_edge(
            &pool,
            EdgeDeleteRequest {
                source_key: "data:external_service:external:prod:fx-rates-primary".to_string(),
                relation: "ROUTES_THROUGH".to_string(),
                target_key: "infra:firewall:dev:egress-fw".to_string(),
            },
        )
        .await
        .unwrap();

        delete_edge(
            &pool,
            EdgeDeleteRequest {
                source_key: "infra:cluster:prod:k8s-eu-a".to_string(),
                relation: "LOCATED_IN".to_string(),
                target_key: "infra:zone:prod:eu-west-1a".to_string(),
            },
        )
        .await
        .unwrap();
        link_topology_nodes(
            &pool,
            TopologyLinkRequest {
                source_key: "infra:zone:prod:eu-west-1a".to_string(),
                relation: "LOCATED_IN".to_string(),
                target_key: "infra:cluster:prod:k8s-eu-a".to_string(),
                criticality: None,
                redundancy: None,
                redundancy_group: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        let diff_bad = diff_snapshot(
            &pool,
            SnapshotInput::parse_yaml(&raw).unwrap(),
            &ExportQuery::default(),
        )
        .await
        .unwrap();
        assert!(!diff_bad.matches);
        assert!(diff_bad.missing_edges.iter().any(|e| {
            e.source_key == "data:external_service:external:prod:fx-rates-primary"
                && e.relation == "ROUTES_THROUGH"
                && e.target_key == "infra:firewall:dev:egress-fw"
        }));
        assert!(diff_bad.reversed_edges.iter().any(|r| {
            r.expected_source == "infra:cluster:prod:k8s-eu-a"
                && r.relation == "LOCATED_IN"
                && r.expected_target == "infra:zone:prod:eu-west-1a"
        }));

        test_support::truncate_graph(&pool).await;
    }
}
