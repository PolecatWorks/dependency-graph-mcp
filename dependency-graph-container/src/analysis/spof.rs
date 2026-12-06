use crate::analysis::blast_radius::{ImpactLevel, evaluate_blast_radius};
use crate::analysis::error::AnalysisError;
use crate::analysis::graph_view::{GraphSnapshot, normalize_domain_filter, normalize_layer_filter};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeSpofRisksRequest {
    pub environment: Option<String>,
    pub layers: Option<Vec<String>>,
    pub domains: Option<Vec<String>>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpofRiskEntry {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub total_outage_count: usize,
    pub degraded_count: usize,
    pub total_outage_targets: Vec<String>,
    pub degraded_targets: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoverageMetadata {
    pub total_apps_evaluated: usize,
    pub apps_without_deployments: Vec<String>,
    pub total_data_platforms_and_jobs_evaluated: usize,
    pub data_nodes_without_runtime_or_infra_bridge: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeSpofRisksResult {
    pub risks: Vec<SpofRiskEntry>,
    pub coverage: CoverageMetadata,
}

fn layer_weight(layer: &str, node_kind: &str) -> usize {
    match (layer, node_kind) {
        ("infrastructure", "cloud_provider" | "region" | "dns" | "waf" | "firewall") => 5,
        ("infrastructure", _) => 4,
        (
            "data",
            "sftp_server" | "database" | "warehouse" | "object_store" | "message_broker"
            | "streaming_platform" | "api_endpoint" | "external_service",
        ) => 4,
        ("event", "scheduler" | "event_bus" | "schedule" | "timer") => 4,
        ("software", "dependency") => 3,
        ("processing", _) => 2,
        _ => 1,
    }
}

fn is_high_value_target(layer: &str, node_kind: &str) -> bool {
    matches!(
        (layer, node_kind),
        ("software", "application")
            | (
                "data",
                "report" | "record_stream" | "table" | "dataset" | "file_drop" | "topic"
            )
            | ("processing", "action" | "webhook" | "notification" | "join")
    )
}

pub async fn rank_common_mode_risks(
    pool: &PgPool,
    req: AnalyzeSpofRisksRequest,
) -> Result<AnalyzeSpofRisksResult, AnalysisError> {
    let layer_filter = normalize_layer_filter(req.layers.as_deref())?;
    let domain_filter = normalize_domain_filter(req.domains.as_deref());
    let limit = req.limit.unwrap_or(20).min(200);

    let snapshot = GraphSnapshot::load(pool).await?;

    // Compute coverage indicators
    let mut total_apps_evaluated = 0usize;
    let mut apps_without_deployments = Vec::new();
    let mut total_data_platforms_and_jobs_evaluated = 0usize;
    let mut data_nodes_without_runtime_or_infra_bridge = Vec::new();

    for node in snapshot.nodes.values() {
        if node.layer == "software" && node.node_kind == "application" {
            total_apps_evaluated += 1;
            let has_deployment = snapshot
                .deps_of
                .get(&node.id)
                .into_iter()
                .flatten()
                .any(|e| {
                    snapshot
                        .deps_of
                        .get(&e.dependency_id)
                        .into_iter()
                        .flatten()
                        .any(|de| de.relation == "DEPLOYED_AS")
                });
            if !has_deployment {
                apps_without_deployments.push(node.canonical_key.clone());
            }
        }

        let is_bridgeable_data_node = matches!(
            (node.layer.as_str(), node.node_kind.as_str()),
            (
                "data",
                "database"
                    | "warehouse"
                    | "object_store"
                    | "sftp_server"
                    | "file_share"
                    | "message_broker"
                    | "streaming_platform"
                    | "api_endpoint"
                    | "external_service"
            ) | ("processing", _)
                | ("event", "scheduler" | "event_bus")
        );
        if is_bridgeable_data_node {
            total_data_platforms_and_jobs_evaluated += 1;
            let has_bridge = snapshot
                .deps_of
                .get(&node.id)
                .into_iter()
                .flatten()
                .any(|e| {
                    snapshot
                        .nodes
                        .get(&e.dependency_id)
                        .map(|t| {
                            matches!(
                                t.layer.as_str(),
                                "software" | "deployment" | "infrastructure"
                            )
                        })
                        .unwrap_or(false)
                });
            if !has_bridge {
                data_nodes_without_runtime_or_infra_bridge.push(node.canonical_key.clone());
            }
        }
    }
    apps_without_deployments.sort();
    data_nodes_without_runtime_or_infra_bridge.sort();

    // Evaluate candidate failure points
    let mut risks = Vec::new();
    for node in snapshot.nodes.values() {
        if node.layer == "software"
            && matches!(node.node_kind.as_str(), "application" | "app_version")
        {
            continue;
        }
        let candidate_env_ok = match req.environment.as_deref().map(str::trim) {
            Some(env_req) if !env_req.is_empty() => match node.environment.as_deref() {
                Some(e) => e.eq_ignore_ascii_case(env_req),
                None => true,
            },
            _ => true,
        };
        if !candidate_env_ok
            || !snapshot.matches_filters(node, layer_filter.as_ref(), domain_filter.as_ref(), None)
        {
            continue;
        }

        let sim = evaluate_blast_radius(
            &snapshot,
            std::slice::from_ref(&node.canonical_key),
            None,
            domain_filter.as_ref(),
            req.environment.as_deref(),
            15,
        )?;

        let mut total_outage_targets = Vec::new();
        let mut degraded_targets = Vec::new();
        for impacted in sim.impacted_nodes {
            if !is_high_value_target(&impacted.layer, &impacted.node_kind) {
                continue;
            }
            match impacted.impact_level {
                ImpactLevel::TotalOutage => total_outage_targets.push(impacted.canonical_key),
                ImpactLevel::Degraded => degraded_targets.push(impacted.canonical_key),
            }
        }

        if total_outage_targets.is_empty() && degraded_targets.is_empty() {
            continue;
        }

        risks.push((
            layer_weight(&node.layer, &node.node_kind),
            SpofRiskEntry {
                canonical_key: node.canonical_key.clone(),
                layer: node.layer.clone(),
                node_kind: node.node_kind.clone(),
                name: node.name.clone(),
                domain: node.domain.clone(),
                environment: node.environment.clone(),
                total_outage_count: total_outage_targets.len(),
                degraded_count: degraded_targets.len(),
                total_outage_targets,
                degraded_targets,
            },
        ));
    }

    risks.sort_by(|(w_a, a), (w_b, b)| {
        b.total_outage_count
            .cmp(&a.total_outage_count)
            .then_with(|| b.degraded_count.cmp(&a.degraded_count))
            .then_with(|| w_b.cmp(w_a))
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });

    let ranked = risks
        .into_iter()
        .take(limit)
        .map(|(_, entry)| entry)
        .collect();

    Ok(AnalyzeSpofRisksResult {
        risks: ranked,
        coverage: CoverageMetadata {
            total_apps_evaluated,
            apps_without_deployments,
            total_data_platforms_and_jobs_evaluated,
            data_nodes_without_runtime_or_infra_bridge,
        },
    })
}
