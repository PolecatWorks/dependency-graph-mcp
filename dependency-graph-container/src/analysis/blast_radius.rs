use crate::analysis::error::AnalysisError;
use crate::analysis::graph_view::{
    EdgeCriticality, GraphSnapshot, normalize_domain_filter, normalize_layer_filter,
};
use crate::analysis::lineage::{FeedbackLoop, traverse_from};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ImpactLevel {
    Degraded,
    TotalOutage,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeBlastRadiusRequest {
    /// Canonical keys of one or more failed components across any layer (e.g., infra:waf:cloudflare-prod, dep:crates.io:openssl@3.0.12, data:sftp_server:default:prod:sftp-partner-eu).
    pub failed_node_keys: Vec<String>,
    /// Optional layer filter on reported impacted nodes.
    pub layers: Option<Vec<String>>,
    /// Optional enterprise domain filter on reported impacted nodes.
    pub domains: Option<Vec<String>>,
    /// Optional environment filter on reported impacted nodes.
    pub environment: Option<String>,
    /// Maximum propagation depth (defaults to 15).
    pub max_depth: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImpactedNode {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub impact_level: ImpactLevel,
    pub provenance_paths: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ActivatedFailureHandler {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub trigger_path: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeBlastRadiusResult {
    pub failed_node_keys: Vec<String>,
    pub impacted_environments: Vec<String>,
    pub impacted_nodes: Vec<ImpactedNode>,
    pub impacted_applications: Vec<ImpactedNode>,
    pub activated_failure_handlers: Vec<ActivatedFailureHandler>,
    pub feedback_loops_detected: bool,
    pub feedback_loops: Vec<FeedbackLoop>,
    pub truncated: bool,
}

fn software_node_impacted_in_env(
    snapshot: &GraphSnapshot,
    node_id: Uuid,
    node_kind: &str,
    target_env: &str,
    impact: &HashMap<Uuid, ImpactLevel>,
) -> bool {
    match node_kind {
        "app_version" => snapshot.deps_of.get(&node_id).is_some_and(|edges| {
            edges.iter().any(|e| {
                e.is_deployment_bridge
                    && !e.is_software_to_deployment
                    && e.deployment_env.as_deref() == Some(target_env)
                    && impact.contains_key(&e.dependency_id)
            })
        }),
        "application" => snapshot.deps_of.get(&node_id).is_some_and(|edges| {
            edges.iter().any(|e| {
                e.relation == "HAS_VERSION"
                    && impact.contains_key(&e.dependency_id)
                    && software_node_impacted_in_env(
                        snapshot,
                        e.dependency_id,
                        "app_version",
                        target_env,
                        impact,
                    )
            })
        }),
        _ => false,
    }
}

pub fn evaluate_blast_radius(
    snapshot: &GraphSnapshot,
    failed_keys: &[String],
    layers: Option<&HashSet<String>>,
    domains: Option<&HashSet<String>>,
    environment: Option<&str>,
    max_depth: usize,
) -> Result<AnalyzeBlastRadiusResult, AnalysisError> {
    if failed_keys.is_empty() {
        return Err(AnalysisError::UnknownTargets(vec![
            "failed_node_keys cannot be empty".to_string(),
        ]));
    }

    let env_filter_norm = environment
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty());

    let mut missing = Vec::new();
    let mut failed_ids = Vec::with_capacity(failed_keys.len());
    let mut cleaned_keys = Vec::with_capacity(failed_keys.len());
    for raw in failed_keys {
        let key = raw.trim().to_string();
        if let Some(&id) = snapshot.key_to_id.get(&key) {
            failed_ids.push(id);
            cleaned_keys.push(key);
        } else {
            missing.push(key);
        }
    }
    if !missing.is_empty() {
        return Err(AnalysisError::UnknownTargets(missing));
    }

    let initial_failed_set: HashSet<Uuid> = failed_ids.iter().copied().collect();

    // Precompute shortest paths & feedback loops from failed nodes in dependents direction
    let mut provenance_paths: HashMap<Uuid, Vec<Vec<String>>> = HashMap::new();
    let mut all_loops: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut truncated = false;
    let mut reachable_candidates: HashSet<Uuid> = HashSet::new();

    for &fid in &failed_ids {
        let out = traverse_from(snapshot, fid, false, false, max_depth);
        truncated |= out.truncated;
        for fl in out.feedback_loops {
            all_loops.insert(fl.cycle_path);
        }
        for (reached_id, (_depth, path)) in out.reached {
            reachable_candidates.insert(reached_id);
            provenance_paths.entry(reached_id).or_default().push(path);
        }
        // Also collect direct paths to on_failure handlers via failure-inclusive traversal
        let out_with_fail = traverse_from(snapshot, fid, false, true, max_depth);
        for (reached_id, (_depth, path)) in out_with_fail.reached {
            provenance_paths.entry(reached_id).or_default().push(path);
        }
    }

    // Track impact level + whether failure originated via non-deployment-bridge path (software/direct).
    let mut impact: HashMap<Uuid, ImpactLevel> = HashMap::new();
    let mut software_or_direct_failure: HashSet<Uuid> = HashSet::new();
    for &fid in &failed_ids {
        impact.insert(fid, ImpactLevel::TotalOutage);
        software_or_direct_failure.insert(fid);
    }

    // Fixed-point AND/OR/optional evaluation bounded by max_depth iterations
    let max_iters = max_depth.max(1) + 2;
    for _ in 0..max_iters {
        let mut changed = false;

        for &node_id in &reachable_candidates {
            if initial_failed_set.contains(&node_id) {
                continue;
            }
            let Some(dep_edges) = snapshot.deps_of.get(&node_id) else {
                continue;
            };

            let mut required_total = false;
            let mut required_degraded = false;
            let mut optional_impacted = false;
            let mut has_non_bridge_impact = false;

            // Group redundant edges by redundancy_group to check OR semantics
            let mut redundant_groups: HashMap<&str, (usize, usize, usize)> = HashMap::new();

            for edge in dep_edges {
                if edge.is_failure_trigger {
                    continue;
                }
                // Software-to-deployment bridge ONLY propagates when app_version failed directly or via software
                if edge.is_software_to_deployment
                    && !software_or_direct_failure.contains(&edge.dependency_id)
                {
                    continue;
                }
                // When scoped to a specific environment, ignore DEPLOYED_AS availability rollups from other environments
                if edge.is_deployment_bridge
                    && !edge.is_software_to_deployment
                    && let Some(ref target_env) = env_filter_norm
                    && edge.deployment_env.as_deref() != Some(target_env.as_str())
                {
                    continue;
                }

                let dep_impact = impact.get(&edge.dependency_id).copied();

                match edge.criticality {
                    EdgeCriticality::Required => match dep_impact {
                        Some(ImpactLevel::TotalOutage) => {
                            required_total = true;
                            if !edge.is_deployment_bridge {
                                has_non_bridge_impact = true;
                            }
                        }
                        Some(ImpactLevel::Degraded) => {
                            required_degraded = true;
                            if !edge.is_deployment_bridge {
                                has_non_bridge_impact = true;
                            }
                        }
                        None => {}
                    },
                    EdgeCriticality::Optional => {
                        if dep_impact.is_some() {
                            optional_impacted = true;
                            if !edge.is_deployment_bridge {
                                has_non_bridge_impact = true;
                            }
                        }
                    }
                    EdgeCriticality::Redundant => {
                        let entry = redundant_groups
                            .entry(edge.redundancy_group.as_str())
                            .or_insert((0, 0, 0));
                        entry.0 += 1; // total paths in group
                        match dep_impact {
                            Some(ImpactLevel::TotalOutage) => entry.1 += 1,
                            Some(ImpactLevel::Degraded) => entry.2 += 1,
                            None => {}
                        }
                    }
                }
            }

            let mut redundant_all_total = false;
            let mut redundant_partial = false;
            for (total_in_group, total_outage_count, degraded_count) in redundant_groups.values() {
                if *total_in_group > 0 && *total_outage_count == *total_in_group {
                    redundant_all_total = true;
                } else if *total_outage_count > 0 || *degraded_count > 0 {
                    redundant_partial = true;
                }
            }

            let computed = if required_total || redundant_all_total {
                Some(ImpactLevel::TotalOutage)
            } else if required_degraded || optional_impacted || redundant_partial {
                Some(ImpactLevel::Degraded)
            } else {
                None
            };

            if let Some(new_level) = computed {
                let prev = impact.get(&node_id).copied();
                if prev != Some(new_level) {
                    impact.insert(node_id, new_level);
                    changed = true;
                }
                if has_non_bridge_impact && software_or_direct_failure.insert(node_id) {
                    changed = true;
                }
            }
        }

        if !changed {
            break;
        }
    }

    // Collect activated on_failure handlers triggered by any impacted node
    let mut activated_map: HashMap<Uuid, Vec<String>> = HashMap::new();
    for &src_id in impact.keys() {
        if let Some(edges) = snapshot.dependents_of.get(&src_id) {
            for edge in edges {
                if edge.is_failure_trigger && !impact.contains_key(&edge.dependent_id) {
                    let trigger_path = provenance_paths
                        .get(&edge.dependent_id)
                        .and_then(|ps| ps.first().cloned())
                        .unwrap_or_else(|| {
                            let s_key = snapshot
                                .nodes
                                .get(&src_id)
                                .map(|n| n.canonical_key.clone())
                                .unwrap_or_default();
                            let t_key = snapshot
                                .nodes
                                .get(&edge.dependent_id)
                                .map(|n| n.canonical_key.clone())
                                .unwrap_or_default();
                            vec![s_key, t_key]
                        });
                    activated_map
                        .entry(edge.dependent_id)
                        .or_insert(trigger_path);
                }
            }
        }
    }

    let mut impacted_nodes = Vec::new();
    let mut impacted_applications = Vec::new();
    let mut env_set: BTreeSet<String> = BTreeSet::new();

    for &fid in &failed_ids {
        if let Some(node) = snapshot.nodes.get(&fid)
            && let Some(ref env) = node.environment
            && env_filter_norm.as_deref().is_none_or(|f| f == env.as_str())
        {
            env_set.insert(env.clone());
        }
    }

    for (&node_id, &lvl) in &impact {
        if initial_failed_set.contains(&node_id) {
            continue;
        }
        let Some(node) = snapshot.nodes.get(&node_id) else {
            continue;
        };
        let env_matches = match env_filter_norm.as_deref() {
            None => true,
            Some(target_env) => {
                if node.environment.as_deref() == Some(target_env) {
                    true
                } else if node.layer == "software"
                    && matches!(node.node_kind.as_str(), "application" | "app_version")
                {
                    software_node_impacted_in_env(
                        snapshot,
                        node_id,
                        &node.node_kind,
                        target_env,
                        &impact,
                    )
                } else {
                    false
                }
            }
        };
        if !env_matches || !snapshot.matches_filters(node, layers, domains, None) {
            continue;
        }

        if let Some(ref env) = node.environment {
            env_set.insert(env.clone());
        }

        let mut paths = provenance_paths.get(&node_id).cloned().unwrap_or_default();
        paths.sort();
        paths.dedup();

        let entry = ImpactedNode {
            canonical_key: node.canonical_key.clone(),
            layer: node.layer.clone(),
            node_kind: node.node_kind.clone(),
            name: node.name.clone(),
            domain: node.domain.clone(),
            environment: node.environment.clone(),
            impact_level: lvl,
            provenance_paths: paths,
        };
        if node.layer == "software"
            && matches!(node.node_kind.as_str(), "application" | "app_version")
        {
            impacted_applications.push(entry.clone());
        }
        impacted_nodes.push(entry);
    }

    impacted_nodes.sort_by(|a, b| {
        b.impact_level
            .cmp(&a.impact_level)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });
    impacted_applications.sort_by(|a, b| {
        b.impact_level
            .cmp(&a.impact_level)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });

    let mut activated_failure_handlers: Vec<ActivatedFailureHandler> = activated_map
        .into_iter()
        .filter_map(|(id, trigger_path)| {
            let node = snapshot.nodes.get(&id)?;
            Some(ActivatedFailureHandler {
                canonical_key: node.canonical_key.clone(),
                layer: node.layer.clone(),
                node_kind: node.node_kind.clone(),
                name: node.name.clone(),
                trigger_path,
            })
        })
        .collect();
    activated_failure_handlers.sort_by(|a, b| a.canonical_key.cmp(&b.canonical_key));

    let feedback_loops: Vec<FeedbackLoop> = all_loops
        .into_iter()
        .map(|cycle_path| FeedbackLoop { cycle_path })
        .collect();
    let feedback_loops_detected = !feedback_loops.is_empty();

    Ok(AnalyzeBlastRadiusResult {
        failed_node_keys: cleaned_keys,
        impacted_environments: env_set.into_iter().collect(),
        impacted_nodes,
        impacted_applications,
        activated_failure_handlers,
        feedback_loops_detected,
        feedback_loops,
        truncated,
    })
}

pub async fn simulate_failure_blast_radius(
    pool: &PgPool,
    req: AnalyzeBlastRadiusRequest,
) -> Result<AnalyzeBlastRadiusResult, AnalysisError> {
    let layer_filter = normalize_layer_filter(req.layers.as_deref())?;
    let domain_filter = normalize_domain_filter(req.domains.as_deref());
    let max_depth = usize::from(req.max_depth.unwrap_or(15).max(1));
    let snapshot = GraphSnapshot::load(pool).await?;

    evaluate_blast_radius(
        &snapshot,
        &req.failed_node_keys,
        layer_filter.as_ref(),
        domain_filter.as_ref(),
        req.environment.as_deref(),
        max_depth,
    )
}
