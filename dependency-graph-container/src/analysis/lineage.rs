use crate::analysis::error::AnalysisError;
use crate::analysis::graph_view::{GraphSnapshot, normalize_domain_filter, normalize_layer_filter};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineageDirection {
    Dependencies,
    Dependents,
    Both,
}

impl LineageDirection {
    pub fn parse(raw: Option<&str>) -> Result<Self, AnalysisError> {
        match raw.map(str::trim).map(str::to_lowercase).as_deref() {
            None | Some("both") => Ok(Self::Both),
            Some("dependencies") => Ok(Self::Dependencies),
            Some("dependents") => Ok(Self::Dependents),
            Some(other) => Err(AnalysisError::InvalidDirection(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeLineageRequest {
    /// Canonical key of the starting node (e.g., data:report:finance:prod:daily-revenue-summary, app:billing-api).
    pub node_key: String,
    /// Traversal direction: dependencies (provenance sources) | dependents (blast-radius reach) | both (default).
    pub direction: Option<String>,
    /// Optional layer filter (software, deployment, infrastructure, data, processing, event).
    pub layers: Option<Vec<String>>,
    /// Optional enterprise domain filter (e.g., billing, sales, finance).
    pub domains: Option<Vec<String>>,
    /// Optional environment filter (e.g., prod, staging).
    pub environment: Option<String>,
    /// Include on_failure error-handling trigger paths (defaults to false).
    pub include_failure_triggers: Option<bool>,
    /// Maximum hop depth (defaults to 15).
    pub max_depth: Option<u8>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LineageNodeEntry {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub hop_depth: usize,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, schemars::JsonSchema)]
pub struct FeedbackLoop {
    pub cycle_path: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AnalyzeLineageResult {
    pub root_key: String,
    pub dependencies: Vec<LineageNodeEntry>,
    pub dependents: Vec<LineageNodeEntry>,
    pub feedback_loops_detected: bool,
    pub feedback_loops: Vec<FeedbackLoop>,
    pub truncated: bool,
}

pub struct TraversalOutput {
    pub reached: HashMap<Uuid, (usize, Vec<String>)>,
    pub feedback_loops: Vec<FeedbackLoop>,
    pub truncated: bool,
}

struct TraversalStep {
    curr_id: Uuid,
    parent_id: Option<Uuid>,
    came_via_bridge: bool,
    path_ids: Vec<Uuid>,
    path_keys: Vec<String>,
}

/// Traverses normalized edges from `start_id` in either `dependencies` (`follow_deps = true`)
/// or `dependents` (`follow_deps = false`) direction, tracking shortest paths and detecting
/// genuine non-bridge feedback loops.
pub fn traverse_from(
    snapshot: &GraphSnapshot,
    start_id: Uuid,
    follow_deps: bool,
    include_failure_triggers: bool,
    max_depth: usize,
) -> TraversalOutput {
    let mut reached: HashMap<Uuid, (usize, Vec<String>)> = HashMap::new();
    let mut feedback_loop_keys: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut truncated = false;

    let start_key = snapshot
        .nodes
        .get(&start_id)
        .map(|n| n.canonical_key.clone())
        .unwrap_or_default();

    let mut queue: VecDeque<TraversalStep> = VecDeque::new();
    queue.push_back(TraversalStep {
        curr_id: start_id,
        parent_id: None,
        came_via_bridge: false,
        path_ids: vec![start_id],
        path_keys: vec![start_key],
    });

    while let Some(TraversalStep {
        curr_id,
        parent_id,
        came_via_bridge,
        path_ids,
        path_keys,
    }) = queue.pop_front()
    {
        let depth = path_ids.len() - 1;
        if depth >= max_depth {
            let has_more = if follow_deps {
                snapshot.deps_of.get(&curr_id)
            } else {
                snapshot.dependents_of.get(&curr_id)
            }
            .map(|edges| !edges.is_empty())
            .unwrap_or(false);
            if has_more {
                truncated = true;
            }
            continue;
        }

        let adj = if follow_deps {
            snapshot.deps_of.get(&curr_id)
        } else {
            snapshot.dependents_of.get(&curr_id)
        };
        let Some(edges) = adj else {
            continue;
        };

        for edge in edges {
            if edge.is_failure_trigger && !include_failure_triggers {
                continue;
            }
            let next_id = if follow_deps {
                edge.dependency_id
            } else {
                edge.dependent_id
            };

            // Avoid immediate 2-node bounce across the structural DEPLOYED_AS bridge
            if edge.is_deployment_bridge && parent_id == Some(next_id) {
                continue;
            }
            if came_via_bridge && edge.is_deployment_bridge && parent_id == Some(next_id) {
                continue;
            }

            let Some(next_node) = snapshot.nodes.get(&next_id) else {
                continue;
            };

            if let Some(cycle_start_idx) = path_ids.iter().position(|id| *id == next_id) {
                // Ignore pure 2-node DEPLOYED_AS structural loops
                if !(edge.is_deployment_bridge && path_ids.len() - cycle_start_idx <= 2) {
                    let mut cycle_keys = path_keys[cycle_start_idx..].to_vec();
                    cycle_keys.push(next_node.canonical_key.clone());
                    feedback_loop_keys.insert(cycle_keys);
                }
                continue;
            }

            let next_depth = depth + 1;
            let mut next_path_ids = path_ids.clone();
            next_path_ids.push(next_id);
            let mut next_path_keys = path_keys.clone();
            next_path_keys.push(next_node.canonical_key.clone());

            let should_expand = match reached.get(&next_id) {
                None => {
                    reached.insert(next_id, (next_depth, next_path_keys.clone()));
                    true
                }
                Some((existing_depth, _)) if next_depth < *existing_depth => {
                    reached.insert(next_id, (next_depth, next_path_keys.clone()));
                    true
                }
                Some(_) => false,
            };

            if should_expand {
                queue.push_back(TraversalStep {
                    curr_id: next_id,
                    parent_id: Some(curr_id),
                    came_via_bridge: edge.is_deployment_bridge,
                    path_ids: next_path_ids,
                    path_keys: next_path_keys,
                });
            }
        }
    }

    let feedback_loops = feedback_loop_keys
        .into_iter()
        .map(|cycle_path| FeedbackLoop { cycle_path })
        .collect();

    TraversalOutput {
        reached,
        feedback_loops,
        truncated,
    }
}

pub async fn trace_lineage(
    pool: &PgPool,
    req: AnalyzeLineageRequest,
) -> Result<AnalyzeLineageResult, AnalysisError> {
    let direction = LineageDirection::parse(req.direction.as_deref())?;
    let layer_filter = normalize_layer_filter(req.layers.as_deref())?;
    let domain_filter = normalize_domain_filter(req.domains.as_deref());
    let include_failure_triggers = req.include_failure_triggers.unwrap_or(false);
    let max_depth = usize::from(req.max_depth.unwrap_or(15).max(1));

    let snapshot = GraphSnapshot::load(pool).await?;
    let root_key = req.node_key.trim().to_string();
    let Some(&root_id) = snapshot.key_to_id.get(&root_key) else {
        return Err(AnalysisError::UnknownTargets(vec![root_key]));
    };

    let mut dependencies = Vec::new();
    let mut dependents = Vec::new();
    let mut all_loops: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut truncated = false;

    if matches!(
        direction,
        LineageDirection::Dependencies | LineageDirection::Both
    ) {
        let out = traverse_from(
            &snapshot,
            root_id,
            true,
            include_failure_triggers,
            max_depth,
        );
        truncated |= out.truncated;
        for fl in out.feedback_loops {
            all_loops.insert(fl.cycle_path);
        }
        dependencies = collect_entries(
            &snapshot,
            out.reached,
            layer_filter.as_ref(),
            domain_filter.as_ref(),
            req.environment.as_deref(),
        );
    }

    if matches!(
        direction,
        LineageDirection::Dependents | LineageDirection::Both
    ) {
        let out = traverse_from(
            &snapshot,
            root_id,
            false,
            include_failure_triggers,
            max_depth,
        );
        truncated |= out.truncated;
        for fl in out.feedback_loops {
            all_loops.insert(fl.cycle_path);
        }
        dependents = collect_entries(
            &snapshot,
            out.reached,
            layer_filter.as_ref(),
            domain_filter.as_ref(),
            req.environment.as_deref(),
        );
    }

    let feedback_loops: Vec<FeedbackLoop> = all_loops
        .into_iter()
        .map(|cycle_path| FeedbackLoop { cycle_path })
        .collect();
    let feedback_loops_detected = !feedback_loops.is_empty();

    Ok(AnalyzeLineageResult {
        root_key,
        dependencies,
        dependents,
        feedback_loops_detected,
        feedback_loops,
        truncated,
    })
}

fn collect_entries(
    snapshot: &GraphSnapshot,
    reached: HashMap<Uuid, (usize, Vec<String>)>,
    layers: Option<&HashSet<String>>,
    domains: Option<&HashSet<String>>,
    environment: Option<&str>,
) -> Vec<LineageNodeEntry> {
    let mut entries: Vec<LineageNodeEntry> = reached
        .into_iter()
        .filter_map(|(id, (hop_depth, path))| {
            let node = snapshot.nodes.get(&id)?;
            if !snapshot.matches_filters(node, layers, domains, environment) {
                return None;
            }
            Some(LineageNodeEntry {
                canonical_key: node.canonical_key.clone(),
                layer: node.layer.clone(),
                node_kind: node.node_kind.clone(),
                name: node.name.clone(),
                domain: node.domain.clone(),
                environment: node.environment.clone(),
                hop_depth,
                path,
            })
        })
        .collect();
    entries.sort_by(|a, b| {
        a.hop_depth
            .cmp(&b.hop_depth)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });
    entries
}
