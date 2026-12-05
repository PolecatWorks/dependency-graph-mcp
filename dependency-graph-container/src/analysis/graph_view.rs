use crate::analysis::error::AnalysisError;
use crate::graph::polarity::normalize_edge;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const ALL_LAYERS: &[&str] = &[
    "software",
    "deployment",
    "infrastructure",
    "data",
    "processing",
    "event",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeCriticality {
    Required,
    Optional,
    Redundant,
}

impl EdgeCriticality {
    pub fn from_db(raw: &str, redundancy: Option<&str>) -> Self {
        match raw {
            "optional" => Self::Optional,
            "redundant" => Self::Redundant,
            _ => {
                if matches!(redundancy, Some("active-active" | "active-passive")) {
                    Self::Redundant
                } else {
                    Self::Required
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub id: Uuid,
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub version: Option<String>,
    pub ecosystem: Option<String>,
    pub environment: Option<String>,
    pub metadata: Value,
}

#[derive(Debug, Clone)]
pub struct NormalizedGraphEdge {
    pub dependent_id: Uuid,
    pub dependency_id: Uuid,
    pub relation: String,
    pub criticality: EdgeCriticality,
    pub redundancy: Option<String>,
    pub redundancy_group: String,
    pub trigger_condition: Option<String>,
    pub is_failure_trigger: bool,
    pub is_deployment_bridge: bool,
    pub is_software_to_deployment: bool,
    /// Environment bucket of the target deployment on `DEPLOYED_AS` availability-rollup edges.
    pub deployment_env: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GraphSnapshot {
    pub nodes: HashMap<Uuid, NodeInfo>,
    pub key_to_id: HashMap<String, Uuid>,
    /// `deps_of[dependent]` = list of dependencies that `dependent` relies on.
    pub deps_of: HashMap<Uuid, Vec<NormalizedGraphEdge>>,
    /// `dependents_of[dependency]` = list of dependents that rely on `dependency`.
    pub dependents_of: HashMap<Uuid, Vec<NormalizedGraphEdge>>,
}

pub fn normalize_layer_filter(
    layers: Option<&[String]>,
) -> Result<Option<HashSet<String>>, AnalysisError> {
    let Some(list) = layers else {
        return Ok(None);
    };
    if list.is_empty() {
        return Ok(None);
    }
    let mut set = HashSet::with_capacity(list.len());
    for l in list {
        let norm = l.trim().to_lowercase();
        if !ALL_LAYERS.contains(&norm.as_str()) {
            return Err(AnalysisError::InvalidLayer(l.clone()));
        }
        set.insert(norm);
    }
    Ok(Some(set))
}

pub fn normalize_domain_filter(domains: Option<&[String]>) -> Option<HashSet<String>> {
    let list = domains?;
    if list.is_empty() {
        return None;
    }
    Some(
        list.iter()
            .map(|d| d.trim().to_lowercase())
            .filter(|d| !d.is_empty())
            .collect(),
    )
}

impl GraphSnapshot {
    pub async fn load(pool: &PgPool) -> Result<Self, AnalysisError> {
        let node_rows = sqlx::query(
            "SELECT id, canonical_key, layer, node_kind, name, domain, version, ecosystem, environment, metadata \
             FROM graph_nodes",
        )
        .fetch_all(pool)
        .await?;

        let mut nodes = HashMap::with_capacity(node_rows.len());
        let mut key_to_id = HashMap::with_capacity(node_rows.len());
        for row in node_rows {
            let info = NodeInfo {
                id: row.get("id"),
                canonical_key: row.get("canonical_key"),
                layer: row.get("layer"),
                node_kind: row.get("node_kind"),
                name: row.get("name"),
                domain: row.get("domain"),
                version: row.get("version"),
                ecosystem: row.get("ecosystem"),
                environment: row.get("environment"),
                metadata: row.get("metadata"),
            };
            key_to_id.insert(info.canonical_key.clone(), info.id);
            nodes.insert(info.id, info);
        }

        let edge_rows = sqlx::query(
            "SELECT source_id, target_id, relation, criticality, redundancy, trigger_condition, metadata \
             FROM graph_edges",
        )
        .fetch_all(pool)
        .await?;

        // Count deployments per (app_version_id, environment) so OR redundancy applies strictly
        // within the same environment—dev/staging deployments never mask a prod outage.
        let mut deployments_per_app_version_env: HashMap<(Uuid, String), usize> = HashMap::new();
        for row in &edge_rows {
            let relation: String = row.get("relation");
            if relation == "DEPLOYED_AS" {
                let source_id: Uuid = row.get("source_id");
                let target_id: Uuid = row.get("target_id");
                let env_bucket = nodes
                    .get(&target_id)
                    .and_then(|n| n.environment.as_deref())
                    .unwrap_or("default")
                    .to_string();
                *deployments_per_app_version_env
                    .entry((source_id, env_bucket))
                    .or_insert(0) += 1;
            }
        }

        let mut deps_of: HashMap<Uuid, Vec<NormalizedGraphEdge>> = HashMap::new();
        let mut dependents_of: HashMap<Uuid, Vec<NormalizedGraphEdge>> = HashMap::new();

        for row in edge_rows {
            let source_id: Uuid = row.get("source_id");
            let target_id: Uuid = row.get("target_id");
            let relation: String = row.get("relation");
            let raw_crit: String = row.get("criticality");
            let redundancy: Option<String> = row.get("redundancy");
            let trigger_condition: Option<String> = row.get("trigger_condition");
            let metadata: Value = row.get("metadata");
            let is_failure_trigger = trigger_condition.as_deref() == Some("on_failure");

            let explicit_group = metadata
                .get("redundancy_group")
                .and_then(Value::as_str)
                .map(ToString::to_string);

            let normalized_list = normalize_edge(source_id, target_id, &relation)?;
            for ne in normalized_list {
                let target_kind = nodes
                    .get(&ne.dependency_id)
                    .map(|n| n.node_kind.as_str())
                    .unwrap_or("unknown");

                let (criticality, redundancy_group, deployment_env) = if ne.is_deployment_bridge {
                    if ne.is_software_to_deployment {
                        (
                            EdgeCriticality::Required,
                            "software_version".to_string(),
                            None,
                        )
                    } else {
                        let env_bucket = nodes
                            .get(&ne.dependency_id)
                            .and_then(|n| n.environment.as_deref())
                            .unwrap_or("default")
                            .to_string();
                        let dep_count = deployments_per_app_version_env
                            .get(&(ne.dependent_id, env_bucket.clone()))
                            .copied()
                            .unwrap_or(1);
                        let group = format!("deployed_as:{env_bucket}");
                        let crit = if dep_count > 1 {
                            EdgeCriticality::Redundant
                        } else {
                            EdgeCriticality::Required
                        };
                        (crit, group, Some(env_bucket))
                    }
                } else {
                    let crit = EdgeCriticality::from_db(&raw_crit, redundancy.as_deref());
                    let grp = explicit_group
                        .clone()
                        .unwrap_or_else(|| format!("{relation}:{target_kind}"));
                    (crit, grp, None)
                };

                let edge = NormalizedGraphEdge {
                    dependent_id: ne.dependent_id,
                    dependency_id: ne.dependency_id,
                    relation: relation.clone(),
                    criticality,
                    redundancy: redundancy.clone(),
                    redundancy_group,
                    trigger_condition: trigger_condition.clone(),
                    is_failure_trigger,
                    is_deployment_bridge: ne.is_deployment_bridge,
                    is_software_to_deployment: ne.is_software_to_deployment,
                    deployment_env,
                };

                deps_of
                    .entry(edge.dependent_id)
                    .or_default()
                    .push(edge.clone());
                dependents_of
                    .entry(edge.dependency_id)
                    .or_default()
                    .push(edge);
            }
        }

        Ok(Self {
            nodes,
            key_to_id,
            deps_of,
            dependents_of,
        })
    }

    pub fn matches_filters(
        &self,
        node: &NodeInfo,
        layers: Option<&HashSet<String>>,
        domains: Option<&HashSet<String>>,
        environment: Option<&str>,
    ) -> bool {
        if let Some(layer_set) = layers
            && !layer_set.contains(&node.layer)
        {
            return false;
        }
        if let Some(domain_set) = domains {
            match node.domain.as_deref() {
                Some(d) if domain_set.contains(&d.to_lowercase()) => {}
                _ => return false,
            }
        }
        if let Some(env_req) = environment {
            let env_norm = env_req.trim().to_lowercase();
            match node.environment.as_deref() {
                Some(e) if e.to_lowercase() == env_norm => {}
                _ => return false,
            }
        }
        true
    }
}
