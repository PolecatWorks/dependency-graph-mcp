use crate::graph::error::GraphError;

/// Normalizes an identifier into a deterministic lowercase key segment:
/// trims whitespace, lowercases ASCII/Unicode, and collapses internal whitespace into '-'.
pub fn normalize_ident(raw: &str, field: &'static str) -> Result<String, GraphError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(GraphError::EmptyField(field));
    }
    let normalized = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    Ok(normalized)
}

/// Normalizes an optional segment; returns `"default"` when `None` or blank-rejected if explicitly empty.
pub fn normalize_optional_segment(
    raw: Option<&str>,
    field: &'static str,
) -> Result<String, GraphError> {
    match raw {
        None => Ok("default".to_string()),
        Some(val) => normalize_ident(val, field),
    }
}

pub fn normalize_version(raw: &str, field: &'static str) -> Result<String, GraphError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(GraphError::EmptyField(field));
    }
    Ok(trimmed.to_string())
}

pub fn app_key(name: &str) -> Result<String, GraphError> {
    let norm = normalize_ident(name, "app_name")?;
    Ok(format!("app:{norm}"))
}

pub fn app_version_key(name: &str, version: &str) -> Result<String, GraphError> {
    let norm = normalize_ident(name, "app_name")?;
    let ver = normalize_version(version, "app_version")?;
    Ok(format!("app_version:{norm}@{ver}"))
}

pub fn dependency_key(ecosystem: &str, name: &str, version: &str) -> Result<String, GraphError> {
    let eco = normalize_ident(ecosystem, "ecosystem")?;
    let norm = normalize_ident(name, "dependency_name")?;
    let ver = normalize_version(version, "dependency_version")?;
    Ok(format!("dep:{eco}:{norm}@{ver}"))
}

pub fn deployment_key(name: &str) -> Result<String, GraphError> {
    let norm = normalize_ident(name, "deployment_name")?;
    Ok(format!("deployment:{norm}"))
}

/// Canonical key for infrastructure nodes:
/// - Environment-dedicated (`environment = Some(env)`): `infra:<node_kind>:<environment>:<name>`
/// - Global / shared across environments (`environment = None`): `infra:<node_kind>:<name>`
pub fn infra_key(
    node_kind: &str,
    environment: Option<&str>,
    name: &str,
) -> Result<String, GraphError> {
    let kind = normalize_ident(node_kind, "node_kind")?;
    let norm = normalize_ident(name, "name")?;
    match environment {
        Some(env) => {
            let env_norm = normalize_ident(env, "environment")?;
            Ok(format!("infra:{kind}:{env_norm}:{norm}"))
        }
        None => Ok(format!("infra:{kind}:{norm}")),
    }
}

/// Fixed-position canonical key for enterprise `data`, `processing`, and `event` nodes:
/// `<layer>:<node_kind>:<domain_or_default>:<env_or_default>:<normalized_name>`
pub fn dataflow_key(
    layer: &str,
    node_kind: &str,
    domain: Option<&str>,
    environment: Option<&str>,
    name: &str,
) -> Result<String, GraphError> {
    let layer_norm = normalize_ident(layer, "layer")?;
    if !matches!(layer_norm.as_str(), "data" | "processing" | "event") {
        return Err(GraphError::InvalidLayer(layer.to_string()));
    }
    let kind_norm = normalize_ident(node_kind, "node_kind")?;
    let domain_norm = normalize_optional_segment(domain, "domain")?;
    let env_norm = normalize_optional_segment(environment, "environment")?;
    let name_norm = normalize_ident(name, "name")?;
    Ok(format!(
        "{layer_norm}:{kind_norm}:{domain_norm}:{env_norm}:{name_norm}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_software_and_infra_keys_normalized_and_collision_free() {
        assert_eq!(
            app_key("  Dependency Graph MCP ").unwrap(),
            "app:dependency-graph-mcp"
        );
        assert_eq!(
            app_version_key("GraphRAG", "0.1.0").unwrap(),
            "app_version:graphrag@0.1.0"
        );
        let crate_dep = dependency_key("crates.io", "axum", "0.8.9").unwrap();
        let npm_dep = dependency_key("npm", "axum", "0.8.9").unwrap();
        assert_eq!(crate_dep, "dep:crates.io:axum@0.8.9");
        assert_eq!(npm_dep, "dep:npm:axum@0.8.9");
        assert_ne!(crate_dep, npm_dep);

        assert_eq!(
            deployment_key("DepGraph Prod EU").unwrap(),
            "deployment:depgraph-prod-eu"
        );
        assert_eq!(
            infra_key("WAF", None, "Cloudflare Global").unwrap(),
            "infra:waf:cloudflare-global"
        );
        let prod_fw = infra_key("Firewall", Some("Prod"), "Egress FW").unwrap();
        let dev_fw = infra_key("Firewall", Some("Dev"), "Egress FW").unwrap();
        assert_eq!(prod_fw, "infra:firewall:prod:egress-fw");
        assert_eq!(dev_fw, "infra:firewall:dev:egress-fw");
        assert_ne!(prod_fw, dev_fw);
    }

    #[test]
    fn test_enterprise_dataflow_fixed_position_keys_prevent_collisions() {
        let domain_prod_no_env =
            dataflow_key("data", "report", Some("prod"), None, "daily_summary").unwrap();
        let no_domain_env_prod =
            dataflow_key("data", "report", None, Some("prod"), "daily_summary").unwrap();
        assert_eq!(domain_prod_no_env, "data:report:prod:default:daily_summary");
        assert_eq!(no_domain_env_prod, "data:report:default:prod:daily_summary");
        assert_ne!(domain_prod_no_env, no_domain_env_prod);

        let billing = dataflow_key(
            "data",
            "report",
            Some("billing"),
            Some("prod"),
            "daily_summary",
        )
        .unwrap();
        let sales = dataflow_key(
            "data",
            "report",
            Some("sales"),
            Some("prod"),
            "daily_summary",
        )
        .unwrap();
        assert_ne!(billing, sales);
        assert_eq!(billing, "data:report:billing:prod:daily_summary");
        assert_eq!(sales, "data:report:sales:prod:daily_summary");

        assert_eq!(
            dataflow_key(
                "processing",
                "enrich",
                Some("billing"),
                Some("prod"),
                "invoice enrichment step"
            )
            .unwrap(),
            "processing:enrich:billing:prod:invoice-enrichment-step"
        );
        assert_eq!(
            dataflow_key("event", "schedule", None, Some("prod"), "nightly-close").unwrap(),
            "event:schedule:default:prod:nightly-close"
        );
    }

    #[test]
    fn test_empty_fields_and_invalid_layer_rejected() {
        assert!(matches!(
            app_key("   "),
            Err(GraphError::EmptyField("app_name"))
        ));
        assert!(matches!(
            app_version_key("app", "  "),
            Err(GraphError::EmptyField("app_version"))
        ));
        assert!(matches!(
            dataflow_key("software", "table", None, None, "invoices"),
            Err(GraphError::InvalidLayer(_))
        ));
    }
}
