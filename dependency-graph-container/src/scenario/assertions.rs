use crate::analysis::blast_radius::{AnalyzeBlastRadiusResult, ImpactLevel};
use crate::analysis::env_coupling::AnalyzeEnvironmentCouplingResult;
use crate::analysis::lineage::AnalyzeLineageResult;
use crate::analysis::spof::AnalyzeSpofRisksResult;
use crate::scenario::error::ScenarioError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

#[cfg(test)]
use crate::analysis::{
    blast_radius::{AnalyzeBlastRadiusRequest, simulate_failure_blast_radius},
    env_coupling::{AnalyzeEnvironmentCouplingRequest, analyze_environment_coupling},
    lineage::{AnalyzeLineageRequest, trace_lineage},
    spof::{AnalyzeSpofRisksRequest, rank_common_mode_risks},
};
#[cfg(test)]
use sqlx::PgPool;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScenarioAssertionsFile {
    #[serde(default)]
    pub blast_radius: Vec<BlastRadiusAssertion>,
    #[serde(default)]
    pub environment_coupling: Vec<EnvCouplingAssertion>,
    #[serde(default)]
    pub spof_risks: Vec<SpofAssertion>,
    #[serde(default)]
    pub lineage: Vec<LineageAssertion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlastRadiusAssertion {
    pub name: String,
    pub failed_node_keys: Vec<String>,
    pub environment: Option<String>,
    #[serde(default)]
    pub expected_impacts: BTreeMap<String, String>,
    #[serde(default)]
    pub expected_absent: Vec<String>,
    #[serde(default)]
    pub expected_activated_handlers: Vec<String>,
    pub expected_impacted_environments: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedBoundaryCrossing {
    pub source_environment: String,
    pub target_environment: String,
    pub target_key: String,
    pub crossing_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvCouplingAssertion {
    pub name: String,
    pub environments: Option<Vec<String>>,
    pub include_software: Option<bool>,
    pub expected_isolated: bool,
    #[serde(default)]
    pub expected_shared_dependencies: Vec<String>,
    #[serde(default)]
    pub expected_excluded_shared_dependencies: Vec<String>,
    #[serde(default)]
    pub expected_boundary_crossings: Vec<ExpectedBoundaryCrossing>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpofAssertion {
    pub name: String,
    pub environment: Option<String>,
    #[serde(default)]
    pub expected_top_spofs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineageAssertion {
    pub name: String,
    pub node_key: String,
    pub direction: String,
    #[serde(default)]
    pub expected_dependencies: Vec<String>,
    #[serde(default)]
    pub expected_dependents: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertionOutcome {
    pub category: String,
    pub name: String,
    pub passed: bool,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertionReport {
    pub passed: bool,
    pub total: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub outcomes: Vec<AssertionOutcome>,
}

impl ScenarioAssertionsFile {
    pub fn parse_yaml(raw: &str) -> Result<Self, ScenarioError> {
        Ok(serde_yaml::from_str(raw)?)
    }
}

fn impact_level_str(level: ImpactLevel) -> &'static str {
    match level {
        ImpactLevel::Degraded => "degraded",
        ImpactLevel::TotalOutage => "total_outage",
    }
}

fn check_blast_radius(
    spec: &BlastRadiusAssertion,
    actual: &AnalyzeBlastRadiusResult,
) -> AssertionOutcome {
    let mut failures = Vec::new();
    let impact_map: HashMap<&str, &str> = actual
        .impacted_nodes
        .iter()
        .map(|n| (n.canonical_key.as_str(), impact_level_str(n.impact_level)))
        .collect();

    for (key, expected_lvl) in &spec.expected_impacts {
        match impact_map.get(key.as_str()) {
            Some(&act_lvl) if act_lvl == expected_lvl.as_str() => {}
            Some(&act_lvl) => failures.push(format!(
                "node '{key}': expected impact '{expected_lvl}', got '{act_lvl}'"
            )),
            None => failures.push(format!(
                "node '{key}': expected impact '{expected_lvl}', but node was not impacted"
            )),
        }
    }

    for absent_key in &spec.expected_absent {
        if let Some(&act_lvl) = impact_map.get(absent_key.as_str()) {
            failures.push(format!(
                "node '{absent_key}' should NOT be in impacted_nodes, but got '{act_lvl}'"
            ));
        }
    }

    let handlers: HashSet<&str> = actual
        .activated_failure_handlers
        .iter()
        .map(|h| h.canonical_key.as_str())
        .collect();
    for expected_handler in &spec.expected_activated_handlers {
        if !handlers.contains(expected_handler.as_str()) {
            failures.push(format!(
                "expected failure handler '{expected_handler}' to be activated"
            ));
        }
    }

    if let Some(ref expected_envs) = spec.expected_impacted_environments {
        let mut exp_sorted = expected_envs.clone();
        exp_sorted.sort();
        let mut act_sorted = actual.impacted_environments.clone();
        act_sorted.sort();
        if exp_sorted != act_sorted {
            failures.push(format!(
                "impacted_environments mismatch: expected {exp_sorted:?}, got {act_sorted:?}"
            ));
        }
    }

    AssertionOutcome {
        category: "blast_radius".to_string(),
        name: spec.name.clone(),
        passed: failures.is_empty(),
        failures,
    }
}

fn check_env_coupling(
    spec: &EnvCouplingAssertion,
    actual: &AnalyzeEnvironmentCouplingResult,
) -> AssertionOutcome {
    let mut failures = Vec::new();
    if actual.isolated != spec.expected_isolated {
        failures.push(format!(
            "expected isolated={}, got {}",
            spec.expected_isolated, actual.isolated
        ));
    }

    let shared_set: HashSet<&str> = actual
        .shared_dependencies
        .iter()
        .map(|d| d.canonical_key.as_str())
        .collect();
    for expected_dep in &spec.expected_shared_dependencies {
        if !shared_set.contains(expected_dep.as_str()) {
            failures.push(format!(
                "expected shared dependency '{expected_dep}' missing from shared_dependencies"
            ));
        }
    }
    for excluded_dep in &spec.expected_excluded_shared_dependencies {
        if shared_set.contains(excluded_dep.as_str()) {
            failures.push(format!(
                "unexpected shared dependency '{excluded_dep}' present in shared_dependencies"
            ));
        }
    }

    for exp_cross in &spec.expected_boundary_crossings {
        let found = actual.boundary_crossings.iter().any(|c| {
            c.source_environment == exp_cross.source_environment
                && c.target_environment == exp_cross.target_environment
                && c.target_key == exp_cross.target_key
                && c.crossing_type == exp_cross.crossing_type
        });
        if !found {
            failures.push(format!(
                "expected {} boundary crossing {} -> {} (target '{}') not found",
                exp_cross.crossing_type,
                exp_cross.source_environment,
                exp_cross.target_environment,
                exp_cross.target_key
            ));
        }
    }

    AssertionOutcome {
        category: "environment_coupling".to_string(),
        name: spec.name.clone(),
        passed: failures.is_empty(),
        failures,
    }
}

fn check_spof(spec: &SpofAssertion, actual: &AnalyzeSpofRisksResult) -> AssertionOutcome {
    let mut failures = Vec::new();
    let risk_keys: HashSet<&str> = actual
        .risks
        .iter()
        .map(|r| r.canonical_key.as_str())
        .collect();
    for expected_spof in &spec.expected_top_spofs {
        if !risk_keys.contains(expected_spof.as_str()) {
            failures.push(format!(
                "expected SPOF '{expected_spof}' not found in ranked risks"
            ));
        }
    }
    AssertionOutcome {
        category: "spof_risks".to_string(),
        name: spec.name.clone(),
        passed: failures.is_empty(),
        failures,
    }
}

fn check_lineage(spec: &LineageAssertion, actual: &AnalyzeLineageResult) -> AssertionOutcome {
    let mut failures = Vec::new();
    let deps: HashSet<&str> = actual
        .dependencies
        .iter()
        .map(|n| n.canonical_key.as_str())
        .collect();
    let dependents: HashSet<&str> = actual
        .dependents
        .iter()
        .map(|n| n.canonical_key.as_str())
        .collect();

    for exp_dep in &spec.expected_dependencies {
        if !deps.contains(exp_dep.as_str()) {
            failures.push(format!(
                "expected dependency '{exp_dep}' missing from lineage of '{}'",
                spec.node_key
            ));
        }
    }
    for exp_parent in &spec.expected_dependents {
        if !dependents.contains(exp_parent.as_str()) {
            failures.push(format!(
                "expected dependent '{exp_parent}' missing from lineage of '{}'",
                spec.node_key
            ));
        }
    }

    AssertionOutcome {
        category: "lineage".to_string(),
        name: spec.name.clone(),
        passed: failures.is_empty(),
        failures,
    }
}

fn summarize_outcomes(outcomes: Vec<AssertionOutcome>) -> AssertionReport {
    let total = outcomes.len();
    let passed_count = outcomes.iter().filter(|o| o.passed).count();
    let failed_count = total - passed_count;
    AssertionReport {
        passed: failed_count == 0,
        total,
        passed_count,
        failed_count,
        outcomes,
    }
}

/// Evaluates all behavioral assertions directly against PostgreSQL in-process (for tests).
#[cfg(test)]
pub async fn evaluate_assertions_in_process(
    pool: &PgPool,
    assertions: &ScenarioAssertionsFile,
) -> Result<AssertionReport, ScenarioError> {
    let mut outcomes = Vec::new();

    for spec in &assertions.blast_radius {
        let res = simulate_failure_blast_radius(
            pool,
            AnalyzeBlastRadiusRequest {
                failed_node_keys: spec.failed_node_keys.clone(),
                layers: None,
                domains: None,
                environment: spec.environment.clone(),
                max_depth: Some(20),
            },
        )
        .await;
        match res {
            Ok(actual) => outcomes.push(check_blast_radius(spec, &actual)),
            Err(err) => outcomes.push(AssertionOutcome {
                category: "blast_radius".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![format!("tool error: {err}")],
            }),
        }
    }

    for spec in &assertions.environment_coupling {
        let res = analyze_environment_coupling(
            pool,
            AnalyzeEnvironmentCouplingRequest {
                environments: spec.environments.clone(),
                layers: None,
                include_software: spec.include_software,
                domains: None,
                max_depth: Some(20),
            },
        )
        .await;
        match res {
            Ok(actual) => outcomes.push(check_env_coupling(spec, &actual)),
            Err(err) => outcomes.push(AssertionOutcome {
                category: "environment_coupling".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![format!("tool error: {err}")],
            }),
        }
    }

    for spec in &assertions.spof_risks {
        let res = rank_common_mode_risks(
            pool,
            AnalyzeSpofRisksRequest {
                environment: spec.environment.clone(),
                layers: None,
                domains: None,
                limit: Some(50),
            },
        )
        .await;
        match res {
            Ok(actual) => outcomes.push(check_spof(spec, &actual)),
            Err(err) => outcomes.push(AssertionOutcome {
                category: "spof_risks".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![format!("tool error: {err}")],
            }),
        }
    }

    for spec in &assertions.lineage {
        let res = trace_lineage(
            pool,
            AnalyzeLineageRequest {
                node_key: spec.node_key.clone(),
                direction: Some(spec.direction.clone()),
                layers: None,
                domains: None,
                environment: None,
                max_depth: Some(20),
                include_failure_triggers: Some(false),
            },
        )
        .await;
        match res {
            Ok(actual) => outcomes.push(check_lineage(spec, &actual)),
            Err(err) => outcomes.push(AssertionOutcome {
                category: "lineage".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![format!("tool error: {err}")],
            }),
        }
    }

    Ok(summarize_outcomes(outcomes))
}

async fn call_mcp_tool_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    mcp_url: &str,
    id: u64,
    tool_name: &str,
    arguments: Value,
) -> Result<Result<T, String>, ScenarioError> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": arguments
        }
    });
    let resp = client
        .post(mcp_url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .json(&payload)
        .send()
        .await?;
    let status = resp.status();
    let body_text = resp.text().await?;
    if !status.is_success() {
        return Err(ScenarioError::RemoteApi {
            status: status.as_u16(),
            body: body_text,
        });
    }
    let body: Value = serde_json::from_str(&body_text)?;
    if let Some(err) = body.get("error") {
        return Ok(Err(format!("MCP JSON-RPC error: {err}")));
    }
    let result = body.get("result").cloned().unwrap_or(Value::Null);
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        let msg = result
            .pointer("/content/0/text")
            .and_then(Value::as_str)
            .unwrap_or("unknown MCP tool error");
        return Ok(Err(msg.to_string()));
    }
    if let Some(sc) = result.get("structuredContent") {
        let parsed: T = serde_json::from_value(sc.clone())?;
        return Ok(Ok(parsed));
    }
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ScenarioError::InvalidScenario(format!(
                "MCP tool '{tool_name}' response missing structuredContent and text content"
            ))
        })?;
    let parsed: T = serde_json::from_str(text)?;
    Ok(Ok(parsed))
}

/// Evaluates all behavioral assertions over live MCP Streamable HTTP (`<base_url>/mcp`).
pub async fn evaluate_assertions_over_http(
    client: &reqwest::Client,
    base_url: &str,
    assertions: &ScenarioAssertionsFile,
) -> Result<AssertionReport, ScenarioError> {
    let mcp_url = format!("{}/mcp", base_url.trim_end_matches('/'));
    let mut outcomes = Vec::new();
    let mut req_id = 1u64;

    for spec in &assertions.blast_radius {
        let mut args = json!({
            "failed_node_keys": spec.failed_node_keys,
            "max_depth": 20,
        });
        if let Some(ref env) = spec.environment {
            args["environment"] = json!(env);
        }
        match call_mcp_tool_json::<AnalyzeBlastRadiusResult>(
            client,
            &mcp_url,
            req_id,
            "analyze_blast_radius",
            args,
        )
        .await?
        {
            Ok(actual) => outcomes.push(check_blast_radius(spec, &actual)),
            Err(msg) => outcomes.push(AssertionOutcome {
                category: "blast_radius".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![msg],
            }),
        }
        req_id += 1;
    }

    for spec in &assertions.environment_coupling {
        let mut args = json!({"max_depth": 20});
        if let Some(ref envs) = spec.environments {
            args["environments"] = json!(envs);
        }
        if let Some(inc) = spec.include_software {
            args["include_software"] = json!(inc);
        }
        match call_mcp_tool_json::<AnalyzeEnvironmentCouplingResult>(
            client,
            &mcp_url,
            req_id,
            "analyze_environment_coupling",
            args,
        )
        .await?
        {
            Ok(actual) => outcomes.push(check_env_coupling(spec, &actual)),
            Err(msg) => outcomes.push(AssertionOutcome {
                category: "environment_coupling".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![msg],
            }),
        }
        req_id += 1;
    }

    for spec in &assertions.spof_risks {
        let mut args = json!({"limit": 50});
        if let Some(ref env) = spec.environment {
            args["environment"] = json!(env);
        }
        match call_mcp_tool_json::<AnalyzeSpofRisksResult>(
            client,
            &mcp_url,
            req_id,
            "analyze_spof_risks",
            args,
        )
        .await?
        {
            Ok(actual) => outcomes.push(check_spof(spec, &actual)),
            Err(msg) => outcomes.push(AssertionOutcome {
                category: "spof_risks".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![msg],
            }),
        }
        req_id += 1;
    }

    for spec in &assertions.lineage {
        let args = json!({
            "node_key": spec.node_key,
            "direction": spec.direction,
            "max_depth": 20,
        });
        match call_mcp_tool_json::<AnalyzeLineageResult>(
            client,
            &mcp_url,
            req_id,
            "analyze_lineage",
            args,
        )
        .await?
        {
            Ok(actual) => outcomes.push(check_lineage(spec, &actual)),
            Err(msg) => outcomes.push(AssertionOutcome {
                category: "lineage".to_string(),
                name: spec.name.clone(),
                passed: false,
                failures: vec![msg],
            }),
        }
        req_id += 1;
    }

    Ok(summarize_outcomes(outcomes))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::test_support;
    use crate::scenario::model::SnapshotInput;
    use crate::scenario::model::tests::acme_env_path;
    use crate::scenario::snapshot::import_snapshot;
    use std::path::PathBuf;

    pub(crate) fn acme_assertions_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/acme-finops/assertions.yaml")
    }

    #[tokio::test]
    async fn test_acme_finops_behavioral_assertions_all_pass() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        let env_raw = std::fs::read_to_string(acme_env_path()).unwrap();
        let assert_raw = std::fs::read_to_string(acme_assertions_path()).unwrap();

        import_snapshot(&pool, SnapshotInput::parse_yaml(&env_raw).unwrap(), true)
            .await
            .unwrap();
        let assertions = ScenarioAssertionsFile::parse_yaml(&assert_raw).unwrap();

        let report = evaluate_assertions_in_process(&pool, &assertions)
            .await
            .unwrap();
        assert_eq!(report.total, 8);
        assert!(
            report.passed,
            "expected all 8 Acme FinOps behavioral assertions to pass, got: {report:#?}"
        );

        test_support::truncate_graph(&pool).await;
    }
}
