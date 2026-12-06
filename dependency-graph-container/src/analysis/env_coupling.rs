use crate::analysis::error::AnalysisError;
use crate::analysis::graph_view::{GraphSnapshot, normalize_domain_filter, normalize_layer_filter};
use crate::analysis::lineage::traverse_from;
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeEnvironmentCouplingRequest {
    /// Specific environments to compare (e.g., ["prod", "dev"]). Omit to auto-discover all distinct modeled environments.
    pub environments: Option<Vec<String>>,
    /// Optional layer filter on reported shared dependencies (defaults to runtime/data/processing/event layers unless `include_software` is true).
    pub layers: Option<Vec<String>>,
    /// Include `software` layer dependencies (e.g., shared crates/app versions) when `layers` is omitted (defaults to false).
    pub include_software: Option<bool>,
    /// Optional enterprise domain filter applied to workload roots.
    pub domains: Option<Vec<String>>,
    /// Maximum traversal depth (defaults to 15).
    pub max_depth: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EnvironmentProvenance {
    pub environment: String,
    pub root_key: String,
    pub hop_depth: usize,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CrossEnvironmentSharedDependency {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub shared_by_environments: Vec<String>,
    pub environment_provenance: Vec<EnvironmentProvenance>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EnvironmentBoundaryCrossing {
    pub source_environment: String,
    pub source_key: String,
    pub target_environment: String,
    pub target_key: String,
    pub target_layer: String,
    pub target_node_kind: String,
    pub crossing_type: String,
    pub hop_depth: usize,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AnalyzeEnvironmentCouplingResult {
    pub environments_evaluated: Vec<String>,
    pub shared_dependencies: Vec<CrossEnvironmentSharedDependency>,
    pub boundary_crossings: Vec<EnvironmentBoundaryCrossing>,
    pub isolated: bool,
    pub truncated: bool,
}

fn default_operational_layers(include_software: bool) -> HashSet<String> {
    let mut set = HashSet::from([
        "deployment".to_string(),
        "infrastructure".to_string(),
        "data".to_string(),
        "processing".to_string(),
        "event".to_string(),
    ]);
    if include_software {
        set.insert("software".to_string());
    }
    set
}

pub async fn analyze_environment_coupling(
    pool: &PgPool,
    req: AnalyzeEnvironmentCouplingRequest,
) -> Result<AnalyzeEnvironmentCouplingResult, AnalysisError> {
    let explicit_layers = normalize_layer_filter(req.layers.as_deref())?;
    let include_software = req.include_software.unwrap_or(false);
    let effective_layers =
        explicit_layers.unwrap_or_else(|| default_operational_layers(include_software));
    let domain_filter = normalize_domain_filter(req.domains.as_deref());
    let max_depth = usize::from(req.max_depth.unwrap_or(15).max(1));

    let snapshot = GraphSnapshot::load(pool).await?;

    // Resolve environments to evaluate (explicit or auto-discovered from graph_nodes.environment)
    let environments_evaluated: Vec<String> = match req.environments {
        Some(list) if !list.is_empty() => {
            let set: BTreeSet<String> = list
                .into_iter()
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            set.into_iter().collect()
        }
        _ => {
            let set: BTreeSet<String> = snapshot
                .nodes
                .values()
                .filter_map(|n| n.environment.as_ref().map(|e| e.to_lowercase()))
                .collect();
            set.into_iter().collect()
        }
    };

    if environments_evaluated.len() < 2 {
        return Ok(AnalyzeEnvironmentCouplingResult {
            environments_evaluated,
            shared_dependencies: Vec::new(),
            boundary_crossings: Vec::new(),
            isolated: true,
            truncated: false,
        });
    }

    let evaluated_set: HashSet<&str> = environments_evaluated.iter().map(String::as_str).collect();

    // dep_id -> (env -> best EnvironmentProvenance)
    let mut shared_map: HashMap<Uuid, BTreeMap<String, EnvironmentProvenance>> = HashMap::new();
    // (source_env, root_id, target_env, target_id) -> best EnvironmentBoundaryCrossing
    let mut crossings_map: HashMap<(String, Uuid, String, Uuid), EnvironmentBoundaryCrossing> =
        HashMap::new();
    let mut truncated = false;

    for env in &environments_evaluated {
        let mut env_roots: Vec<Uuid> = snapshot
            .nodes
            .values()
            .filter(|n| n.environment.as_deref() == Some(env.as_str()))
            .filter(|n| match domain_filter {
                Some(ref doms) => n
                    .domain
                    .as_deref()
                    .is_some_and(|d| doms.contains(&d.to_lowercase())),
                None => true,
            })
            .map(|n| n.id)
            .collect();
        env_roots.sort();

        for root_id in env_roots {
            let Some(root_node) = snapshot.nodes.get(&root_id) else {
                continue;
            };
            let out = traverse_from(&snapshot, root_id, true, false, max_depth);
            truncated |= out.truncated;

            for (dep_id, (hop_depth, path)) in out.reached {
                let Some(dep_node) = snapshot.nodes.get(&dep_id) else {
                    continue;
                };

                // 1. Track shared cross-environment dependencies (filtered by effective_layers)
                if effective_layers.contains(&dep_node.layer) {
                    let candidate = EnvironmentProvenance {
                        environment: env.clone(),
                        root_key: root_node.canonical_key.clone(),
                        hop_depth,
                        path: path.clone(),
                    };
                    let per_env = shared_map.entry(dep_id).or_default();
                    let replace = match per_env.get(env) {
                        None => true,
                        Some(existing) => {
                            candidate.hop_depth < existing.hop_depth
                                || (candidate.hop_depth == existing.hop_depth
                                    && candidate.root_key < existing.root_key)
                        }
                    };
                    if replace {
                        per_env.insert(env.clone(), candidate);
                    }
                }

                // 2. Track environment boundary crossings (env -> different target_env)
                if let Some(ref target_env) = dep_node.environment
                    && target_env != env
                    && evaluated_set.contains(target_env.as_str())
                {
                    let crossing = EnvironmentBoundaryCrossing {
                        source_environment: env.clone(),
                        source_key: root_node.canonical_key.clone(),
                        target_environment: target_env.clone(),
                        target_key: dep_node.canonical_key.clone(),
                        target_layer: dep_node.layer.clone(),
                        target_node_kind: dep_node.node_kind.clone(),
                        crossing_type: if hop_depth == 1 {
                            "direct".to_string()
                        } else {
                            "transitive".to_string()
                        },
                        hop_depth,
                        path,
                    };
                    let key = (env.clone(), root_id, target_env.clone(), dep_id);
                    let replace = match crossings_map.get(&key) {
                        None => true,
                        Some(existing) => crossing.hop_depth < existing.hop_depth,
                    };
                    if replace {
                        crossings_map.insert(key, crossing);
                    }
                }
            }
        }
    }

    let mut shared_dependencies = Vec::new();
    for (dep_id, env_provs) in shared_map {
        if env_provs.len() < 2 {
            continue;
        }
        let Some(node) = snapshot.nodes.get(&dep_id) else {
            continue;
        };
        let shared_by_environments: Vec<String> = env_provs.keys().cloned().collect();
        let environment_provenance: Vec<EnvironmentProvenance> = env_provs.into_values().collect();
        shared_dependencies.push(CrossEnvironmentSharedDependency {
            canonical_key: node.canonical_key.clone(),
            layer: node.layer.clone(),
            node_kind: node.node_kind.clone(),
            name: node.name.clone(),
            domain: node.domain.clone(),
            environment: node.environment.clone(),
            shared_by_environments,
            environment_provenance,
        });
    }
    shared_dependencies.sort_by(|a, b| {
        b.shared_by_environments
            .len()
            .cmp(&a.shared_by_environments.len())
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });

    let mut boundary_crossings: Vec<EnvironmentBoundaryCrossing> =
        crossings_map.into_values().collect();
    boundary_crossings.sort_by(|a, b| {
        a.hop_depth
            .cmp(&b.hop_depth)
            .then_with(|| a.source_environment.cmp(&b.source_environment))
            .then_with(|| a.source_key.cmp(&b.source_key))
            .then_with(|| a.target_key.cmp(&b.target_key))
    });

    let isolated = shared_dependencies.is_empty() && boundary_crossings.is_empty();

    Ok(AnalyzeEnvironmentCouplingResult {
        environments_evaluated,
        shared_dependencies,
        boundary_crossings,
        isolated,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::blast_radius::{
        AnalyzeBlastRadiusRequest, ImpactLevel, simulate_failure_blast_radius,
    };
    use crate::db::test_support;
    use crate::graph::curation::{EdgeDeleteRequest, delete_edge};
    use crate::graph::dataflow::{
        Criticality, DataflowLayer, DataflowLinkRequest, DataflowRelation,
        DataflowUpsertNodeRequest, link_dataflow_nodes, upsert_dataflow_node,
    };
    use crate::graph::software::{
        AppRegisterDependenciesRequest, DependencyInput, register_application_dependencies,
    };
    use crate::graph::topology::{
        DeploymentRegisterRequest, InfraLinkInput, InfraUpsertNodeRequest, TopologyLinkRequest,
        link_topology_nodes, register_deployment, upsert_infra_node,
    };

    #[tokio::test]
    async fn test_independent_environments_blast_radius_and_cross_env_coupling() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // 1. Register billing-api@1.0.0 with shared crate axum
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "billing-api".to_string(),
                app_version: "1.0.0".to_string(),
                dependencies: vec![DependencyInput {
                    name: "axum".to_string(),
                    version: "0.8.9".to_string(),
                    ecosystem: Some("crates.io".to_string()),
                    dependency_scope: Some("runtime".to_string()),
                    version_req: None,
                    metadata: None,
                }],
                ecosystem: None,
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        // 2. Dedicated prod & dev firewalls with the SAME logical name "egress-fw", plus one shared global WAF
        let prod_fw = upsert_infra_node(
            &pool,
            InfraUpsertNodeRequest {
                node_kind: "firewall".to_string(),
                name: "egress-fw".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
            },
        )
        .await
        .unwrap();
        let dev_fw = upsert_infra_node(
            &pool,
            InfraUpsertNodeRequest {
                node_kind: "firewall".to_string(),
                name: "egress-fw".to_string(),
                environment: Some("dev".to_string()),
                metadata: None,
            },
        )
        .await
        .unwrap();
        let shared_waf = upsert_infra_node(
            &pool,
            InfraUpsertNodeRequest {
                node_kind: "waf".to_string(),
                name: "cloudflare-global".to_string(),
                environment: None,
                metadata: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(prod_fw.canonical_key, "infra:firewall:prod:egress-fw");
        assert_eq!(dev_fw.canonical_key, "infra:firewall:dev:egress-fw");
        assert_eq!(shared_waf.canonical_key, "infra:waf:cloudflare-global");

        // 3. Single prod deployment + single dev deployment of the SAME app_version
        register_deployment(
            &pool,
            DeploymentRegisterRequest {
                app_name: "billing-api".to_string(),
                app_version: "1.0.0".to_string(),
                deployment_name: "billing-prod".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
                infrastructure_links: Some(vec![
                    InfraLinkInput {
                        relation: "ROUTES_THROUGH".to_string(),
                        node_kind: "firewall".to_string(),
                        name: "egress-fw".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: None,
                        redundancy_group: None,
                        metadata: None,
                    },
                    InfraLinkInput {
                        relation: "PROTECTED_BY".to_string(),
                        node_kind: "waf".to_string(),
                        name: "cloudflare-global".to_string(),
                        environment: None,
                        shared: Some(true),
                        criticality: None,
                        redundancy: None,
                        redundancy_group: None,
                        metadata: None,
                    },
                ]),
            },
        )
        .await
        .unwrap();

        register_deployment(
            &pool,
            DeploymentRegisterRequest {
                app_name: "billing-api".to_string(),
                app_version: "1.0.0".to_string(),
                deployment_name: "billing-dev".to_string(),
                environment: Some("dev".to_string()),
                metadata: None,
                infrastructure_links: Some(vec![
                    InfraLinkInput {
                        relation: "ROUTES_THROUGH".to_string(),
                        node_kind: "firewall".to_string(),
                        name: "egress-fw".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: None,
                        redundancy_group: None,
                        metadata: None,
                    },
                    InfraLinkInput {
                        relation: "PROTECTED_BY".to_string(),
                        node_kind: "waf".to_string(),
                        name: "cloudflare-global".to_string(),
                        environment: None,
                        shared: Some(true),
                        criticality: None,
                        redundancy: None,
                        redundancy_group: None,
                        metadata: None,
                    },
                ]),
            },
        )
        .await
        .unwrap();

        // 4. Environment independence: failing prod firewall causes TOTAL_OUTAGE on app:billing-api (NOT degraded by healthy dev!)
        let prod_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![prod_fw.canonical_key.clone()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        assert_eq!(prod_blast.impacted_environments, vec!["prod"]);
        let app_hit = prod_blast
            .impacted_applications
            .iter()
            .find(|n| n.canonical_key == "app:billing-api")
            .unwrap();
        assert_eq!(app_hit.impact_level, ImpactLevel::TotalOutage);
        assert!(
            !prod_blast
                .impacted_nodes
                .iter()
                .any(|n| n.canonical_key == "deployment:billing-dev")
        );

        // Failing dev firewall scoped to environment="prod" must report ZERO prod impact
        let dev_in_prod_scope = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![dev_fw.canonical_key.clone()],
                layers: None,
                domains: None,
                environment: Some("prod".to_string()),
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        assert!(dev_in_prod_scope.impacted_applications.is_empty());
        assert!(dev_in_prod_scope.impacted_nodes.is_empty());

        // 5. Add a shared SFTP server used by both prod and dev + an accidental prod -> dev link
        let shared_sftp = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Data,
                node_kind: "sftp_server".to_string(),
                name: "partner-sftp".to_string(),
                domain: None,
                environment: None,
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        for env_name in ["prod", "dev"] {
            let job = upsert_dataflow_node(
                &pool,
                DataflowUpsertNodeRequest {
                    layer: DataflowLayer::Processing,
                    node_kind: "batch_export".to_string(),
                    name: "invoice-export".to_string(),
                    domain: Some("billing".to_string()),
                    environment: Some(env_name.to_string()),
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
                    source_key: job.canonical_key,
                    relation: DataflowRelation::StoredIn,
                    target_key: shared_sftp.canonical_key.clone(),
                    criticality: None,
                    redundancy: None,
                    redundancy_group: None,
                    trigger_condition: None,
                    metadata: None,
                },
            )
            .await
            .unwrap();
        }

        // Accidental boundary crossing: billing-prod routes through dev firewall
        link_topology_nodes(
            &pool,
            TopologyLinkRequest {
                source_key: "deployment:billing-prod".to_string(),
                relation: "ROUTES_THROUGH".to_string(),
                target_key: dev_fw.canonical_key.clone(),
                criticality: None,
                redundancy: None,
                redundancy_group: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        // 6. analyze_environment_coupling (default include_software=false) catches shared WAF, SFTP, dev_fw, AND boundary crossing
        let coupling = analyze_environment_coupling(
            &pool,
            AnalyzeEnvironmentCouplingRequest {
                environments: None,
                layers: None,
                include_software: Some(false),
                domains: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        assert_eq!(coupling.environments_evaluated, vec!["dev", "prod"]);
        assert!(!coupling.isolated);
        let shared_keys: Vec<&str> = coupling
            .shared_dependencies
            .iter()
            .map(|d| d.canonical_key.as_str())
            .collect();
        assert!(shared_keys.contains(&"infra:waf:cloudflare-global"));
        assert!(shared_keys.contains(&shared_sftp.canonical_key.as_str()));
        assert!(!shared_keys.contains(&"dep:crates.io:axum@0.8.9"));

        assert!(coupling.boundary_crossings.iter().any(|c| {
            c.source_environment == "prod"
                && c.source_key == "deployment:billing-prod"
                && c.target_environment == "dev"
                && c.target_key == dev_fw.canonical_key
                && c.crossing_type == "direct"
        }));

        // With include_software=true, shared crate axum is also surfaced
        let coupling_with_sw = analyze_environment_coupling(
            &pool,
            AnalyzeEnvironmentCouplingRequest {
                environments: Some(vec!["prod".to_string(), "dev".to_string()]),
                layers: None,
                include_software: Some(true),
                domains: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        assert!(
            coupling_with_sw
                .shared_dependencies
                .iter()
                .any(|d| d.canonical_key == "dep:crates.io:axum@0.8.9")
        );

        // 7. Sever the accidental boundary crossing via edge_delete and confirm boundary_crossings clears
        delete_edge(
            &pool,
            EdgeDeleteRequest {
                source_key: "deployment:billing-prod".to_string(),
                relation: "ROUTES_THROUGH".to_string(),
                target_key: dev_fw.canonical_key.clone(),
            },
        )
        .await
        .unwrap();

        let after_fix = analyze_environment_coupling(
            &pool,
            AnalyzeEnvironmentCouplingRequest {
                environments: None,
                layers: None,
                include_software: Some(false),
                domains: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        assert!(after_fix.boundary_crossings.is_empty());

        // Decouple remaining shared edges so isolated becomes true
        for (src, rel, tgt) in [
            (
                "deployment:billing-prod",
                "PROTECTED_BY",
                "infra:waf:cloudflare-global",
            ),
            (
                "processing:batch_export:billing:prod:invoice-export",
                "STORED_IN",
                shared_sftp.canonical_key.as_str(),
            ),
        ] {
            delete_edge(
                &pool,
                EdgeDeleteRequest {
                    source_key: src.to_string(),
                    relation: rel.to_string(),
                    target_key: tgt.to_string(),
                },
            )
            .await
            .unwrap();
        }

        let isolated_res = analyze_environment_coupling(
            &pool,
            AnalyzeEnvironmentCouplingRequest {
                environments: None,
                layers: None,
                include_software: Some(false),
                domains: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        assert!(isolated_res.shared_dependencies.is_empty());
        assert!(isolated_res.boundary_crossings.is_empty());
        assert!(isolated_res.isolated);

        test_support::truncate_graph(&pool).await;
    }

    #[tokio::test]
    async fn test_same_env_redundancy_and_independent_redundancy_groups() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // Register app@2.0.0 with TWO prod deployments and ONE dev deployment
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "payments-svc".to_string(),
                app_version: "2.0.0".to_string(),
                ecosystem: None,
                replace_existing: Some(true),
                dependencies: vec![],
                metadata: None,
            },
        )
        .await
        .unwrap();

        for (dep_name, env_name) in [
            ("payments-prod-a", "prod"),
            ("payments-prod-b", "prod"),
            ("payments-dev-a", "dev"),
        ] {
            register_deployment(
                &pool,
                DeploymentRegisterRequest {
                    app_name: "payments-svc".to_string(),
                    app_version: "2.0.0".to_string(),
                    deployment_name: dep_name.to_string(),
                    environment: Some(env_name.to_string()),
                    metadata: None,
                    infrastructure_links: None,
                },
            )
            .await
            .unwrap();
        }

        // Losing 1 of 2 prod deployments -> degraded
        let one_down = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec!["deployment:payments-prod-a".to_string()],
                layers: None,
                domains: None,
                environment: Some("prod".to_string()),
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        let app_one = one_down
            .impacted_applications
            .iter()
            .find(|n| n.canonical_key == "app:payments-svc")
            .unwrap();
        assert_eq!(app_one.impact_level, ImpactLevel::Degraded);

        // Losing BOTH prod deployments -> total_outage even though payments-dev-a is healthy
        let both_down = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![
                    "deployment:payments-prod-a".to_string(),
                    "deployment:payments-prod-b".to_string(),
                ],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        let app_both = both_down
            .impacted_applications
            .iter()
            .find(|n| n.canonical_key == "app:payments-svc")
            .unwrap();
        assert_eq!(app_both.impact_level, ImpactLevel::TotalOutage);

        // Independent redundancy_group failover pairs on an enrichment step
        let enrich = upsert_dataflow_node(
            &pool,
            DataflowUpsertNodeRequest {
                layer: DataflowLayer::Processing,
                node_kind: "enrich".to_string(),
                name: "payment-enrich".to_string(),
                domain: Some("payments".to_string()),
                environment: Some("prod".to_string()),
                operations: None,
                delivery_mode: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        let mut api_keys = Vec::new();
        for (name, group) in [
            ("fx-primary", "fx-api"),
            ("fx-secondary", "fx-api"),
            ("sanctions-primary", "sanctions-api"),
            ("sanctions-secondary", "sanctions-api"),
        ] {
            let api = upsert_dataflow_node(
                &pool,
                DataflowUpsertNodeRequest {
                    layer: DataflowLayer::Data,
                    node_kind: "api_endpoint".to_string(),
                    name: name.to_string(),
                    domain: Some("payments".to_string()),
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
                    source_key: enrich.canonical_key.clone(),
                    relation: DataflowRelation::Calls,
                    target_key: api.canonical_key.clone(),
                    criticality: Some(Criticality::Redundant),
                    redundancy: Some("active-active".to_string()),
                    redundancy_group: Some(group.to_string()),
                    trigger_condition: None,
                    metadata: None,
                },
            )
            .await
            .unwrap();
            api_keys.push(api.canonical_key);
        }

        // Failing 1 of 2 in fx-api -> degraded
        let fx_one = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![api_keys[0].clone()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        let hit_one = fx_one
            .impacted_nodes
            .iter()
            .find(|n| n.canonical_key == enrich.canonical_key)
            .unwrap();
        assert_eq!(hit_one.impact_level, ImpactLevel::Degraded);

        // Failing BOTH fx-api endpoints -> total_outage even while sanctions-api pair is healthy!
        let fx_both = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec![api_keys[0].clone(), api_keys[1].clone()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        let hit_both = fx_both
            .impacted_nodes
            .iter()
            .find(|n| n.canonical_key == enrich.canonical_key)
            .unwrap();
        assert_eq!(hit_both.impact_level, ImpactLevel::TotalOutage);

        test_support::truncate_graph(&pool).await;
    }
}
