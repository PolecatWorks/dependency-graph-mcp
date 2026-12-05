use crate::analysis::error::AnalysisError;
use crate::analysis::graph_view::{GraphSnapshot, normalize_domain_filter, normalize_layer_filter};
use crate::analysis::lineage::traverse_from;
use crate::graph::keys::app_key;
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeCommonModeRequest {
    /// Application names to compare (resolved to app:<name>).
    pub app_names: Option<Vec<String>>,
    /// Arbitrary target canonical keys to compare (applications, deployments, reports, streams, jobs, or actions).
    pub target_keys: Option<Vec<String>>,
    /// Optional layer filter on reported shared dependencies.
    pub layers: Option<Vec<String>>,
    /// Optional enterprise domain filter on reported shared dependencies.
    pub domains: Option<Vec<String>>,
    /// Optional environment filter.
    pub environment: Option<String>,
    /// Minimum number of targets that must share a dependency (defaults to 2).
    pub min_shared_count: Option<usize>,
    /// Maximum traversal depth (defaults to 15).
    pub max_depth: Option<u8>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TargetProvenance {
    pub target_key: String,
    pub hop_depth: usize,
    pub path: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SharedCommonModeNode {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub shared_by_count: usize,
    pub shared_by_targets: Vec<String>,
    pub provenance: Vec<TargetProvenance>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AnalyzeCommonModeResult {
    pub targets_evaluated: Vec<String>,
    pub shared_dependencies: Vec<SharedCommonModeNode>,
    pub truncated: bool,
}

pub async fn analyze_common_dependencies(
    pool: &PgPool,
    req: AnalyzeCommonModeRequest,
) -> Result<AnalyzeCommonModeResult, AnalysisError> {
    let layer_filter = normalize_layer_filter(req.layers.as_deref())?;
    let domain_filter = normalize_domain_filter(req.domains.as_deref());
    let min_shared_count = req.min_shared_count.unwrap_or(2).max(1);
    let max_depth = usize::from(req.max_depth.unwrap_or(15).max(1));

    let snapshot = GraphSnapshot::load(pool).await?;

    let mut target_ids: Vec<(Uuid, String)> = Vec::new();
    let mut missing = Vec::new();

    if let Some(ref names) = req.app_names {
        for name in names {
            let key = app_key(name)?;
            if let Some(&id) = snapshot.key_to_id.get(&key) {
                target_ids.push((id, key));
            } else {
                missing.push(key);
            }
        }
    }

    if let Some(ref keys) = req.target_keys {
        for raw in keys {
            let key = raw.trim().to_string();
            if let Some(&id) = snapshot.key_to_id.get(&key) {
                if !target_ids.iter().any(|(tid, _)| *tid == id) {
                    target_ids.push((id, key));
                }
            } else {
                missing.push(key);
            }
        }
    }

    if !missing.is_empty() {
        return Err(AnalysisError::UnknownTargets(missing));
    }

    if target_ids.is_empty() {
        // Default to all registered applications
        for node in snapshot.nodes.values() {
            if node.layer == "software" && node.node_kind == "application" {
                target_ids.push((node.id, node.canonical_key.clone()));
            }
        }
        target_ids.sort_by(|a, b| a.1.cmp(&b.1));
    }

    let mut shared_map: HashMap<Uuid, BTreeMap<String, (usize, Vec<String>)>> = HashMap::new();
    let mut truncated = false;

    for (tid, tkey) in &target_ids {
        let out = traverse_from(&snapshot, *tid, true, false, max_depth);
        truncated |= out.truncated;
        for (dep_id, (hop_depth, path)) in out.reached {
            if dep_id == *tid {
                continue;
            }
            shared_map
                .entry(dep_id)
                .or_default()
                .insert(tkey.clone(), (hop_depth, path));
        }
    }

    let mut shared_dependencies = Vec::new();
    for (dep_id, target_hits) in shared_map {
        if target_hits.len() < min_shared_count {
            continue;
        }
        let Some(node) = snapshot.nodes.get(&dep_id) else {
            continue;
        };
        if !snapshot.matches_filters(
            node,
            layer_filter.as_ref(),
            domain_filter.as_ref(),
            req.environment.as_deref(),
        ) {
            continue;
        }

        let shared_by_targets: Vec<String> = target_hits.keys().cloned().collect();
        let provenance: Vec<TargetProvenance> = target_hits
            .into_iter()
            .map(|(target_key, (hop_depth, path))| TargetProvenance {
                target_key,
                hop_depth,
                path,
            })
            .collect();

        shared_dependencies.push(SharedCommonModeNode {
            canonical_key: node.canonical_key.clone(),
            layer: node.layer.clone(),
            node_kind: node.node_kind.clone(),
            name: node.name.clone(),
            domain: node.domain.clone(),
            environment: node.environment.clone(),
            shared_by_count: shared_by_targets.len(),
            shared_by_targets,
            provenance,
        });
    }

    shared_dependencies.sort_by(|a, b| {
        b.shared_by_count
            .cmp(&a.shared_by_count)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });

    Ok(AnalyzeCommonModeResult {
        targets_evaluated: target_ids.into_iter().map(|(_, k)| k).collect(),
        shared_dependencies,
        truncated,
    })
}
