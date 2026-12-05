use crate::graph::error::GraphError;
use uuid::Uuid;

/// Canonical dependency direction for a graph edge `(source_id --[relation]--> target_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgePolarity {
    /// `source` depends on `target` (failure of `target` impacts `source`).
    SourceDependsOnTarget,
    /// `target` depends on `source` (failure of `source` impacts `target`).
    TargetDependsOnSource,
    /// Dual runtime bridge for `DEPLOYED_AS` (`app_version -> deployment`):
    /// - Software failures on `app_version` propagate `app_version -> deployment` (required).
    /// - Availability/infra failures on `deployment` roll up `deployment -> app_version` (OR across siblings).
    DeploymentBridge,
}

/// All canonical relation strings across software, deployment, infrastructure, data, processing, and event layers.
pub const ALL_CANONICAL_RELATIONS: &[&str] = &[
    // Software & Deployment
    "HAS_VERSION",
    "DEPENDS_ON",
    "DEPLOYED_AS",
    // Infrastructure topology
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
    // Enterprise data, API-enrichment & event flows
    "READS",
    "WRITES",
    "CALLS",
    "TRIGGERS",
    "EMITS",
    "STORED_IN",
    "STREAMED_VIA",
    "HOSTED_ON",
    "EXECUTED_BY",
];

pub fn polarity_for_relation(relation: &str) -> Result<EdgePolarity, GraphError> {
    match relation.trim().to_uppercase().as_str() {
        "HAS_VERSION" | "DEPENDS_ON" | "RUNS_ON" | "SCHEDULED_ON" | "MEMBER_OF" | "LOCATED_IN"
        | "PART_OF" | "PROVIDED_BY" | "EXPOSED_VIA" | "PROTECTED_BY" | "ROUTES_THROUGH"
        | "ATTACHED_TO" | "RESOLVED_BY" | "USES" | "READS" | "CALLS" | "STORED_IN"
        | "STREAMED_VIA" | "HOSTED_ON" | "EXECUTED_BY" => Ok(EdgePolarity::SourceDependsOnTarget),
        "WRITES" | "EMITS" | "TRIGGERS" => Ok(EdgePolarity::TargetDependsOnSource),
        "DEPLOYED_AS" => Ok(EdgePolarity::DeploymentBridge),
        _ => Err(GraphError::InvalidRelation(relation.to_string())),
    }
}

/// Normalized `(dependent_id, dependency_id)` pairs represented by a raw edge.
/// For `DeploymentBridge` (`app_version -> deployment`), returns the availability edge
/// `(app_version depends on deployment)` AND the software-inheritance edge
/// `(deployment depends on app_version)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalizedDependencyEdge {
    pub dependent_id: Uuid,
    pub dependency_id: Uuid,
    pub is_deployment_bridge: bool,
    pub is_software_to_deployment: bool,
}

pub fn normalize_edge(
    source_id: Uuid,
    target_id: Uuid,
    relation: &str,
) -> Result<Vec<NormalizedDependencyEdge>, GraphError> {
    match polarity_for_relation(relation)? {
        EdgePolarity::SourceDependsOnTarget => Ok(vec![NormalizedDependencyEdge {
            dependent_id: source_id,
            dependency_id: target_id,
            is_deployment_bridge: false,
            is_software_to_deployment: false,
        }]),
        EdgePolarity::TargetDependsOnSource => Ok(vec![NormalizedDependencyEdge {
            dependent_id: target_id,
            dependency_id: source_id,
            is_deployment_bridge: false,
            is_software_to_deployment: false,
        }]),
        EdgePolarity::DeploymentBridge => Ok(vec![
            // app_version depends on its deployment(s) for runtime availability
            NormalizedDependencyEdge {
                dependent_id: source_id,
                dependency_id: target_id,
                is_deployment_bridge: true,
                is_software_to_deployment: false,
            },
            // deployment depends on its app_version for software/crate integrity
            NormalizedDependencyEdge {
                dependent_id: target_id,
                dependency_id: source_id,
                is_deployment_bridge: true,
                is_software_to_deployment: true,
            },
        ]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_canonical_relations_have_deterministic_polarity() {
        for rel in ALL_CANONICAL_RELATIONS {
            assert!(
                polarity_for_relation(rel).is_ok(),
                "Expected canonical relation '{rel}' to resolve"
            );
        }

        assert_eq!(
            polarity_for_relation("READS").unwrap(),
            EdgePolarity::SourceDependsOnTarget
        );
        assert_eq!(
            polarity_for_relation("CALLS").unwrap(),
            EdgePolarity::SourceDependsOnTarget
        );
        assert_eq!(
            polarity_for_relation("STORED_IN").unwrap(),
            EdgePolarity::SourceDependsOnTarget
        );
        assert_eq!(
            polarity_for_relation("WRITES").unwrap(),
            EdgePolarity::TargetDependsOnSource
        );
        assert_eq!(
            polarity_for_relation("TRIGGERS").unwrap(),
            EdgePolarity::TargetDependsOnSource
        );
        assert_eq!(
            polarity_for_relation("EMITS").unwrap(),
            EdgePolarity::TargetDependsOnSource
        );
        assert_eq!(
            polarity_for_relation("DEPLOYED_AS").unwrap(),
            EdgePolarity::DeploymentBridge
        );
    }

    #[test]
    fn test_unknown_relation_rejected() {
        assert!(matches!(
            polarity_for_relation("MAGICALLY_LINKS"),
            Err(GraphError::InvalidRelation(_))
        ));
    }

    #[test]
    fn test_normalize_edge_directions() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        // Job(a) CALLS Api(b) => Job(a) depends on Api(b)
        let calls = normalize_edge(a, b, "CALLS").unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].dependent_id, a);
        assert_eq!(calls[0].dependency_id, b);

        // Job(a) WRITES Report(b) => Report(b) depends on Job(a)
        let writes = normalize_edge(a, b, "WRITES").unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].dependent_id, b);
        assert_eq!(writes[0].dependency_id, a);

        // AppVer(a) DEPLOYED_AS Deployment(b) => bidirectional bridge
        let dep = normalize_edge(a, b, "DEPLOYED_AS").unwrap();
        assert_eq!(dep.len(), 2);
        assert!(dep.iter().all(|e| e.is_deployment_bridge));
    }
}
