pub mod blast_radius;
pub mod commonality;
pub mod env_coupling;
pub mod error;
pub mod graph_view;
pub mod lineage;
pub mod spof;

#[cfg(test)]
mod tests {
    use super::blast_radius::{
        AnalyzeBlastRadiusRequest, ImpactLevel, simulate_failure_blast_radius,
    };
    use super::commonality::{AnalyzeCommonModeRequest, analyze_common_dependencies};
    use super::spof::{AnalyzeSpofRisksRequest, rank_common_mode_risks};
    use crate::db::test_support;
    use crate::graph::error::GraphError;
    use crate::graph::software::{
        AppRegisterDependenciesRequest, DependencyInput, register_application_dependencies,
    };
    use crate::graph::topology::{
        DeploymentRegisterRequest, InfraDeleteNodeRequest, InfraLinkInput, InfraUpsertNodeRequest,
        TopologyLinkRequest, delete_infra_node, link_topology_nodes, register_deployment,
        upsert_infra_node,
    };

    fn crate_dep(name: &str, version: &str) -> DependencyInput {
        DependencyInput {
            name: name.to_string(),
            version: version.to_string(),
            ecosystem: Some("crates.io".to_string()),
            dependency_scope: Some("runtime".to_string()),
            version_req: None,
            metadata: None,
        }
    }

    #[tokio::test]
    async fn test_multi_app_topology_blast_radius_commonality_spof_and_delete_guard() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // 1. Register two apps sharing axum + sqlx
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![crate_dep("axum", "0.8.9"), crate_dep("sqlx", "0.8.6")],
                ecosystem: None,
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "graphrag".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![crate_dep("axum", "0.8.9"), crate_dep("sqlx", "0.8.6")],
                ecosystem: None,
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        // Register a 3rd app with NO deployment to verify coverage reporting
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "unmodeled-svc".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![crate_dep("axum", "0.8.9")],
                ecosystem: None,
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        // 2. Build infrastructure hierarchy (all prod-scoped)
        for (kind, name) in [
            ("cluster", "prod-k8s-a"),
            ("cluster", "prod-k8s-b"),
            ("zone", "eu-west-1a"),
            ("zone", "eu-west-1b"),
            ("region", "eu-west-1"),
            ("cloud_provider", "aws"),
            ("waf", "cloudflare-prod"),
            ("dns", "route53"),
            ("load_balancer", "prod-alb"),
            ("firewall", "egress-fw-1"),
        ] {
            upsert_infra_node(
                &pool,
                InfraUpsertNodeRequest {
                    node_kind: kind.to_string(),
                    name: name.to_string(),
                    environment: Some("prod".to_string()),
                    metadata: None,
                },
            )
            .await
            .unwrap();
        }

        for (src, rel, tgt) in [
            (
                "infra:cluster:prod:prod-k8s-a",
                "LOCATED_IN",
                "infra:zone:prod:eu-west-1a",
            ),
            (
                "infra:cluster:prod:prod-k8s-b",
                "LOCATED_IN",
                "infra:zone:prod:eu-west-1b",
            ),
            (
                "infra:zone:prod:eu-west-1a",
                "PART_OF",
                "infra:region:prod:eu-west-1",
            ),
            (
                "infra:zone:prod:eu-west-1b",
                "PART_OF",
                "infra:region:prod:eu-west-1",
            ),
            (
                "infra:region:prod:eu-west-1",
                "PROVIDED_BY",
                "infra:cloud_provider:prod:aws",
            ),
            (
                "infra:load_balancer:prod:prod-alb",
                "PROTECTED_BY",
                "infra:waf:prod:cloudflare-prod",
            ),
            (
                "infra:waf:prod:cloudflare-prod",
                "RESOLVED_BY",
                "infra:dns:prod:route53",
            ),
        ] {
            link_topology_nodes(
                &pool,
                TopologyLinkRequest {
                    source_key: src.to_string(),
                    relation: rel.to_string(),
                    target_key: tgt.to_string(),
                    criticality: None,
                    redundancy: None,
                    redundancy_group: None,
                    metadata: None,
                },
            )
            .await
            .unwrap();
        }

        // 3. Multi-AZ deployment for dependency-graph-mcp (active-active across eu-west-1a & eu-west-1b)
        register_deployment(
            &pool,
            DeploymentRegisterRequest {
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                deployment_name: "depgraph-eu-a".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
                infrastructure_links: Some(vec![
                    InfraLinkInput {
                        relation: "RUNS_ON".to_string(),
                        node_kind: "cluster".to_string(),
                        name: "prod-k8s-a".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
                        redundancy_group: None,
                        metadata: None,
                    },
                    InfraLinkInput {
                        relation: "EXPOSED_VIA".to_string(),
                        node_kind: "load_balancer".to_string(),
                        name: "prod-alb".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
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
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                deployment_name: "depgraph-eu-b".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
                infrastructure_links: Some(vec![
                    InfraLinkInput {
                        relation: "RUNS_ON".to_string(),
                        node_kind: "cluster".to_string(),
                        name: "prod-k8s-b".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
                        redundancy_group: None,
                        metadata: None,
                    },
                    InfraLinkInput {
                        relation: "EXPOSED_VIA".to_string(),
                        node_kind: "load_balancer".to_string(),
                        name: "prod-alb".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
                        redundancy_group: None,
                        metadata: None,
                    },
                ]),
            },
        )
        .await
        .unwrap();

        // Single-AZ deployment for graphrag (only eu-west-1a)
        register_deployment(
            &pool,
            DeploymentRegisterRequest {
                app_name: "graphrag".to_string(),
                app_version: "0.1.0".to_string(),
                deployment_name: "graphrag-eu-a".to_string(),
                environment: Some("prod".to_string()),
                metadata: None,
                infrastructure_links: Some(vec![
                    InfraLinkInput {
                        relation: "RUNS_ON".to_string(),
                        node_kind: "cluster".to_string(),
                        name: "prod-k8s-a".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
                        redundancy_group: None,
                        metadata: None,
                    },
                    InfraLinkInput {
                        relation: "EXPOSED_VIA".to_string(),
                        node_kind: "load_balancer".to_string(),
                        name: "prod-alb".to_string(),
                        environment: None,
                        shared: None,
                        criticality: None,
                        redundancy: Some("single".to_string()),
                        redundancy_group: None,
                        metadata: None,
                    },
                ]),
            },
        )
        .await
        .unwrap();

        // 4. Failing eu-west-1a => dependency-graph-mcp is DEGRADED, graphrag is TOTAL_OUTAGE
        let az_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec!["infra:zone:prod:eu-west-1a".to_string()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();

        let depgraph_hit = az_blast
            .impacted_applications
            .iter()
            .find(|a| a.canonical_key == "app:dependency-graph-mcp")
            .unwrap();
        assert_eq!(depgraph_hit.impact_level, ImpactLevel::Degraded);

        let graphrag_hit = az_blast
            .impacted_applications
            .iter()
            .find(|a| a.canonical_key == "app:graphrag")
            .unwrap();
        assert_eq!(graphrag_hit.impact_level, ImpactLevel::TotalOutage);

        // Ensure sibling deployment in eu-west-1b was NOT falsely marked impacted
        assert!(
            !az_blast
                .impacted_nodes
                .iter()
                .any(|n| n.canonical_key == "deployment:depgraph-eu-b")
        );

        // 5. Failing shared WAF => BOTH apps suffer TOTAL_OUTAGE
        let waf_blast = simulate_failure_blast_radius(
            &pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: vec!["infra:waf:prod:cloudflare-prod".to_string()],
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        for app_k in ["app:dependency-graph-mcp", "app:graphrag"] {
            let hit = waf_blast
                .impacted_applications
                .iter()
                .find(|a| a.canonical_key == app_k)
                .unwrap();
            assert_eq!(hit.impact_level, ImpactLevel::TotalOutage);
            assert!(!hit.provenance_paths.is_empty());
        }

        // 6. Common-mode analysis surfaces shared crates AND shared infra
        let cmf = analyze_common_dependencies(
            &pool,
            AnalyzeCommonModeRequest {
                app_names: Some(vec![
                    "dependency-graph-mcp".to_string(),
                    "graphrag".to_string(),
                ]),
                target_keys: None,
                layers: None,
                domains: None,
                environment: None,
                min_shared_count: Some(2),
                max_depth: Some(15),
            },
        )
        .await
        .unwrap();
        let shared_keys: Vec<&str> = cmf
            .shared_dependencies
            .iter()
            .map(|s| s.canonical_key.as_str())
            .collect();
        assert!(shared_keys.contains(&"dep:crates.io:axum@0.8.9"));
        assert!(shared_keys.contains(&"infra:waf:prod:cloudflare-prod"));
        assert!(shared_keys.contains(&"infra:dns:prod:route53"));
        assert!(shared_keys.contains(&"infra:cloud_provider:prod:aws"));

        // 7. SPOF ranking puts shared non-redundant bottlenecks on top and reports unmodeled-svc coverage gap
        let spofs = rank_common_mode_risks(
            &pool,
            AnalyzeSpofRisksRequest {
                environment: None,
                layers: None,
                domains: None,
                limit: Some(20),
            },
        )
        .await
        .unwrap();
        assert_eq!(spofs.coverage.total_apps_evaluated, 3);
        assert_eq!(
            spofs.coverage.apps_without_deployments,
            vec!["app:unmodeled-svc"]
        );
        let waf_rank = spofs
            .risks
            .iter()
            .position(|r| r.canonical_key == "infra:waf:prod:cloudflare-prod")
            .unwrap();
        let az_rank = spofs
            .risks
            .iter()
            .position(|r| r.canonical_key == "infra:zone:prod:eu-west-1a")
            .unwrap();
        assert!(waf_rank < az_rank);

        // 8. Delete guard blocks deleting node with dependents unless force=true
        let del_err = delete_infra_node(
            &pool,
            InfraDeleteNodeRequest {
                canonical_key: "infra:waf:prod:cloudflare-prod".to_string(),
                force: Some(false),
            },
        )
        .await;
        assert!(matches!(del_err, Err(GraphError::HasDependents { .. })));

        let del_ok = delete_infra_node(
            &pool,
            InfraDeleteNodeRequest {
                canonical_key: "infra:waf:prod:cloudflare-prod".to_string(),
                force: Some(true),
            },
        )
        .await
        .unwrap();
        assert!(del_ok.forced);

        test_support::truncate_graph(&pool).await;
    }
}
