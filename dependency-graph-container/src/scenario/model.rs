use crate::analysis::graph_view::ALL_LAYERS;
use crate::graph::dataflow::{
    PipelineLinkSpec, PipelineNodeSpec, build_node_metadata, validate_dataflow_node_kind,
};
use crate::graph::keys::{
    app_key, app_version_key, dataflow_key, dependency_key, deployment_key, infra_key,
    normalize_ident, normalize_version,
};
use crate::graph::polarity::polarity_for_relation;
use crate::graph::topology::{
    InfraLinkInput, merge_redundancy_group, resolve_criticality, validate_infra_node_kind,
    validate_redundancy,
};
use crate::scenario::error::ScenarioError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

pub const SNAPSHOT_FORMAT_VERSION: u32 = 1;
const DEFAULT_ECOSYSTEM: &str = "crates.io";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioMetadata {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDependency {
    pub name: String,
    pub version: String,
    pub ecosystem: Option<String>,
    pub dependency_scope: Option<String>,
    pub version_req: Option<String>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioApplication {
    pub name: String,
    pub version: String,
    pub ecosystem: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<ScenarioDependency>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDepRef {
    pub name: String,
    pub version: String,
    pub ecosystem: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioTransitiveDependency {
    pub dependency: ScenarioDepRef,
    #[serde(default)]
    pub requires: Vec<ScenarioDependency>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioInfraNode {
    pub node_kind: String,
    pub name: String,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioTopologyLink {
    pub source: String,
    pub relation: String,
    pub target: String,
    pub criticality: Option<String>,
    pub redundancy: Option<String>,
    pub redundancy_group: Option<String>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScenarioInfrastructure {
    #[serde(default)]
    pub shared: Vec<ScenarioInfraNode>,
    #[serde(default)]
    pub environments: BTreeMap<String, Vec<ScenarioInfraNode>>,
    #[serde(default)]
    pub links: Vec<ScenarioTopologyLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDeployment {
    pub name: String,
    /// Application version reference in `<app_name>@<app_version>` format.
    pub app: String,
    pub environment: Option<String>,
    pub metadata: Option<Value>,
    #[serde(default)]
    pub links: Vec<InfraLinkInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDataPipeline {
    pub name: String,
    pub default_domain: Option<String>,
    pub default_environment: Option<String>,
    #[serde(default)]
    pub nodes: Vec<PipelineNodeSpec>,
    #[serde(default)]
    pub links: Vec<PipelineLinkSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDocument {
    pub scenario: ScenarioMetadata,
    #[serde(default)]
    pub applications: Vec<ScenarioApplication>,
    #[serde(default)]
    pub transitive_dependencies: Vec<ScenarioTransitiveDependency>,
    #[serde(default)]
    pub infrastructure: ScenarioInfrastructure,
    #[serde(default)]
    pub deployments: Vec<ScenarioDeployment>,
    #[serde(default)]
    pub data_pipelines: Vec<ScenarioDataPipeline>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotNode {
    pub canonical_key: String,
    pub layer: String,
    pub node_kind: String,
    pub name: String,
    pub domain: Option<String>,
    pub version: Option<String>,
    pub ecosystem: Option<String>,
    pub environment: Option<String>,
    #[serde(default = "default_json_object")]
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotEdge {
    pub source_key: String,
    pub target_key: String,
    pub relation: String,
    pub criticality: String,
    pub redundancy: Option<String>,
    pub redundancy_group: Option<String>,
    pub trigger_condition: Option<String>,
    pub dependency_scope: Option<String>,
    #[serde(default = "default_json_object")]
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalSnapshot {
    pub format_version: u32,
    pub nodes: Vec<SnapshotNode>,
    pub edges: Vec<SnapshotEdge>,
}

fn default_json_object() -> Value {
    json!({})
}

#[derive(Debug, Clone)]
pub enum SnapshotInput {
    Scenario(ScenarioDocument),
    Canonical(CanonicalSnapshot),
}

impl SnapshotInput {
    pub fn parse_yaml(raw: &str) -> Result<Self, ScenarioError> {
        let value: Value = serde_yaml::from_str(raw)?;
        Self::from_value(value)
    }

    pub fn parse_json(raw: &str) -> Result<Self, ScenarioError> {
        let value: Value = serde_json::from_str(raw)?;
        Self::from_value(value)
    }

    pub fn from_value(value: Value) -> Result<Self, ScenarioError> {
        let obj = value.as_object().ok_or_else(|| {
            ScenarioError::InvalidScenario("root document must be a JSON/YAML mapping".to_string())
        })?;
        if obj.contains_key("scenario") {
            let doc: ScenarioDocument = serde_json::from_value(value)?;
            Ok(Self::Scenario(doc))
        } else if obj.contains_key("nodes") || obj.contains_key("format_version") {
            let snap: CanonicalSnapshot = serde_json::from_value(value)?;
            Ok(Self::Canonical(snap))
        } else {
            Err(ScenarioError::InvalidScenario(
                "document must contain either top-level 'scenario' (domain scenario format) or 'format_version'/'nodes' (canonical snapshot format)".to_string(),
            ))
        }
    }

    pub fn into_canonical(self) -> Result<(CanonicalSnapshot, &'static str), ScenarioError> {
        match self {
            Self::Scenario(doc) => Ok((compile_scenario_to_canonical(&doc)?, "scenario")),
            Self::Canonical(snap) => Ok((validate_canonical_snapshot(snap)?, "canonical")),
        }
    }
}

fn upsert_compiled_node(map: &mut BTreeMap<String, SnapshotNode>, node: SnapshotNode) {
    if let Some(existing) = map.get_mut(&node.canonical_key) {
        if existing.domain.is_none() {
            existing.domain = node.domain;
        }
        if existing.version.is_none() {
            existing.version = node.version;
        }
        if existing.ecosystem.is_none() {
            existing.ecosystem = node.ecosystem;
        }
        if existing.environment.is_none() {
            existing.environment = node.environment;
        }
        if let (Some(dst), Some(src)) =
            (existing.metadata.as_object_mut(), node.metadata.as_object())
        {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
    } else {
        map.insert(node.canonical_key.clone(), node);
    }
}

fn upsert_compiled_edge(
    map: &mut BTreeMap<(String, String, String), SnapshotEdge>,
    edge: SnapshotEdge,
) {
    let key = (
        edge.source_key.clone(),
        edge.relation.clone(),
        edge.target_key.clone(),
    );
    map.insert(key, edge);
}

fn parse_app_version_ref(raw: &str) -> Result<(&str, &str), ScenarioError> {
    let trimmed = raw.trim();
    let (name, ver) = trimmed.split_once('@').ok_or_else(|| {
        ScenarioError::InvalidScenario(format!(
            "deployment app reference '{raw}' must be in '<app_name>@<app_version>' format"
        ))
    })?;
    if name.trim().is_empty() || ver.trim().is_empty() {
        return Err(ScenarioError::InvalidScenario(format!(
            "deployment app reference '{raw}' has empty name or version"
        )));
    }
    Ok((name.trim(), ver.trim()))
}

fn normalize_dep_scope(scope: Option<&str>) -> String {
    match scope.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s.to_lowercase(),
        None => "runtime".to_string(),
    }
}

/// Pure, deterministic compiler that lowers a domain-style `ScenarioDocument` into a
/// lossless `CanonicalSnapshot` using the exact same canonical key builders and validators
/// as the MCP tools.
pub fn compile_scenario_to_canonical(
    doc: &ScenarioDocument,
) -> Result<CanonicalSnapshot, ScenarioError> {
    if doc.scenario.name.trim().is_empty() {
        return Err(ScenarioError::InvalidScenario(
            "scenario.name cannot be empty".to_string(),
        ));
    }

    let mut nodes: BTreeMap<String, SnapshotNode> = BTreeMap::new();
    let mut edges: BTreeMap<(String, String, String), SnapshotEdge> = BTreeMap::new();

    // 1. Applications & direct software dependencies
    for app in &doc.applications {
        let app_name = normalize_ident(&app.name, "app_name")?;
        let app_ver = normalize_version(&app.version, "app_version")?;
        let default_eco = app
            .ecosystem
            .as_deref()
            .map(|e| normalize_ident(e, "ecosystem"))
            .transpose()?
            .unwrap_or_else(|| DEFAULT_ECOSYSTEM.to_string());

        let a_key = app_key(&app.name)?;
        let av_key = app_version_key(&app.name, &app.version)?;

        upsert_compiled_node(
            &mut nodes,
            SnapshotNode {
                canonical_key: a_key.clone(),
                layer: "software".to_string(),
                node_kind: "application".to_string(),
                name: app_name.clone(),
                domain: None,
                version: None,
                ecosystem: None,
                environment: None,
                metadata: json!({}),
            },
        );
        upsert_compiled_node(
            &mut nodes,
            SnapshotNode {
                canonical_key: av_key.clone(),
                layer: "software".to_string(),
                node_kind: "app_version".to_string(),
                name: app_name,
                domain: None,
                version: Some(app_ver),
                ecosystem: None,
                environment: None,
                metadata: app.metadata.clone().unwrap_or_else(|| json!({})),
            },
        );
        upsert_compiled_edge(
            &mut edges,
            SnapshotEdge {
                source_key: a_key,
                target_key: av_key.clone(),
                relation: "HAS_VERSION".to_string(),
                criticality: "required".to_string(),
                redundancy: None,
                redundancy_group: None,
                trigger_condition: None,
                dependency_scope: None,
                metadata: json!({}),
            },
        );

        for dep in &app.dependencies {
            let eco = dep
                .ecosystem
                .as_deref()
                .map(|e| normalize_ident(e, "ecosystem"))
                .transpose()?
                .unwrap_or_else(|| default_eco.clone());
            let dep_name = normalize_ident(&dep.name, "dependency_name")?;
            let dep_ver = normalize_version(&dep.version, "dependency_version")?;
            let d_key = dependency_key(&eco, &dep.name, &dep.version)?;
            let scope = normalize_dep_scope(dep.dependency_scope.as_deref());
            let mut edge_meta = dep.metadata.clone().unwrap_or_else(|| json!({}));
            if let Some(ref req_str) = dep.version_req
                && let Some(obj) = edge_meta.as_object_mut()
            {
                obj.insert("version_req".to_string(), json!(req_str));
            }

            upsert_compiled_node(
                &mut nodes,
                SnapshotNode {
                    canonical_key: d_key.clone(),
                    layer: "software".to_string(),
                    node_kind: "dependency".to_string(),
                    name: dep_name,
                    domain: None,
                    version: Some(dep_ver),
                    ecosystem: Some(eco),
                    environment: None,
                    metadata: json!({}),
                },
            );
            upsert_compiled_edge(
                &mut edges,
                SnapshotEdge {
                    source_key: av_key.clone(),
                    target_key: d_key,
                    relation: "DEPENDS_ON".to_string(),
                    criticality: "required".to_string(),
                    redundancy: None,
                    redundancy_group: None,
                    trigger_condition: None,
                    dependency_scope: Some(scope),
                    metadata: edge_meta,
                },
            );
        }
    }

    // 2. Transitive software dependencies
    for tdep in &doc.transitive_dependencies {
        let src_eco = tdep
            .dependency
            .ecosystem
            .as_deref()
            .map(|e| normalize_ident(e, "ecosystem"))
            .transpose()?
            .unwrap_or_else(|| DEFAULT_ECOSYSTEM.to_string());
        let src_name = normalize_ident(&tdep.dependency.name, "dependency_name")?;
        let src_ver = normalize_version(&tdep.dependency.version, "dependency_version")?;
        let src_key = dependency_key(&src_eco, &tdep.dependency.name, &tdep.dependency.version)?;

        upsert_compiled_node(
            &mut nodes,
            SnapshotNode {
                canonical_key: src_key.clone(),
                layer: "software".to_string(),
                node_kind: "dependency".to_string(),
                name: src_name,
                domain: None,
                version: Some(src_ver),
                ecosystem: Some(src_eco.clone()),
                environment: None,
                metadata: json!({}),
            },
        );

        for req_dep in &tdep.requires {
            let tgt_eco = req_dep
                .ecosystem
                .as_deref()
                .map(|e| normalize_ident(e, "ecosystem"))
                .transpose()?
                .unwrap_or_else(|| src_eco.clone());
            let tgt_name = normalize_ident(&req_dep.name, "dependency_name")?;
            let tgt_ver = normalize_version(&req_dep.version, "dependency_version")?;
            let tgt_key = dependency_key(&tgt_eco, &req_dep.name, &req_dep.version)?;
            let scope = normalize_dep_scope(req_dep.dependency_scope.as_deref());

            upsert_compiled_node(
                &mut nodes,
                SnapshotNode {
                    canonical_key: tgt_key.clone(),
                    layer: "software".to_string(),
                    node_kind: "dependency".to_string(),
                    name: tgt_name,
                    domain: None,
                    version: Some(tgt_ver),
                    ecosystem: Some(tgt_eco),
                    environment: None,
                    metadata: json!({}),
                },
            );
            upsert_compiled_edge(
                &mut edges,
                SnapshotEdge {
                    source_key: src_key.clone(),
                    target_key: tgt_key,
                    relation: "DEPENDS_ON".to_string(),
                    criticality: "required".to_string(),
                    redundancy: None,
                    redundancy_group: None,
                    trigger_condition: None,
                    dependency_scope: Some(scope),
                    metadata: req_dep.metadata.clone().unwrap_or_else(|| json!({})),
                },
            );
        }
    }

    // 3. Infrastructure nodes (shared global + environment-dedicated)
    for infra in &doc.infrastructure.shared {
        let kind = validate_infra_node_kind(&infra.node_kind)?;
        let name = normalize_ident(&infra.name, "name")?;
        let key = infra_key(&kind, None, &infra.name)?;
        upsert_compiled_node(
            &mut nodes,
            SnapshotNode {
                canonical_key: key,
                layer: "infrastructure".to_string(),
                node_kind: kind,
                name,
                domain: None,
                version: None,
                ecosystem: None,
                environment: None,
                metadata: infra.metadata.clone().unwrap_or_else(|| json!({})),
            },
        );
    }

    for (env_raw, infra_list) in &doc.infrastructure.environments {
        let env_norm = normalize_ident(env_raw, "environment")?;
        for infra in infra_list {
            let kind = validate_infra_node_kind(&infra.node_kind)?;
            let name = normalize_ident(&infra.name, "name")?;
            let key = infra_key(&kind, Some(&env_norm), &infra.name)?;
            upsert_compiled_node(
                &mut nodes,
                SnapshotNode {
                    canonical_key: key,
                    layer: "infrastructure".to_string(),
                    node_kind: kind,
                    name,
                    domain: None,
                    version: None,
                    ecosystem: None,
                    environment: Some(env_norm.clone()),
                    metadata: infra.metadata.clone().unwrap_or_else(|| json!({})),
                },
            );
        }
    }

    // 4. Deployments & inline infrastructure links
    for dep in &doc.deployments {
        let (app_name_raw, app_ver_raw) = parse_app_version_ref(&dep.app)?;
        let av_key = app_version_key(app_name_raw, app_ver_raw)?;
        if !nodes.contains_key(&av_key) {
            return Err(ScenarioError::InvalidScenario(format!(
                "deployment '{}' references undeclared app_version '{av_key}'",
                dep.name
            )));
        }

        let dep_name = normalize_ident(&dep.name, "deployment_name")?;
        let dep_key = deployment_key(&dep.name)?;
        let dep_env = dep
            .environment
            .as_deref()
            .map(|e| normalize_ident(e, "environment"))
            .transpose()?;

        upsert_compiled_node(
            &mut nodes,
            SnapshotNode {
                canonical_key: dep_key.clone(),
                layer: "deployment".to_string(),
                node_kind: "deployment".to_string(),
                name: dep_name,
                domain: None,
                version: None,
                ecosystem: None,
                environment: dep_env.clone(),
                metadata: dep.metadata.clone().unwrap_or_else(|| json!({})),
            },
        );
        upsert_compiled_edge(
            &mut edges,
            SnapshotEdge {
                source_key: av_key,
                target_key: dep_key.clone(),
                relation: "DEPLOYED_AS".to_string(),
                criticality: "required".to_string(),
                redundancy: None,
                redundancy_group: None,
                trigger_condition: None,
                dependency_scope: None,
                metadata: json!({}),
            },
        );

        for link in &dep.links {
            let rel = link.relation.trim().to_uppercase();
            polarity_for_relation(&rel)?;
            let kind = validate_infra_node_kind(&link.node_kind)?;
            let infra_name = normalize_ident(&link.name, "infra_name")?;
            let target_env = if link.shared == Some(true) {
                None
            } else if let Some(ref explicit_env) = link.environment {
                Some(normalize_ident(explicit_env, "environment")?)
            } else {
                dep_env.clone()
            };
            let i_key = infra_key(&kind, target_env.as_deref(), &link.name)?;
            upsert_compiled_node(
                &mut nodes,
                SnapshotNode {
                    canonical_key: i_key.clone(),
                    layer: "infrastructure".to_string(),
                    node_kind: kind,
                    name: infra_name,
                    domain: None,
                    version: None,
                    ecosystem: None,
                    environment: target_env,
                    metadata: json!({}),
                },
            );

            let redundancy = validate_redundancy(link.redundancy.as_deref())?;
            let criticality =
                resolve_criticality(link.criticality.as_deref(), redundancy.as_deref())?;
            let red_group = link
                .redundancy_group
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let meta = merge_redundancy_group(link.metadata.clone(), red_group.as_deref());

            upsert_compiled_edge(
                &mut edges,
                SnapshotEdge {
                    source_key: dep_key.clone(),
                    target_key: i_key,
                    relation: rel,
                    criticality,
                    redundancy,
                    redundancy_group: red_group,
                    trigger_condition: None,
                    dependency_scope: None,
                    metadata: meta,
                },
            );
        }
    }

    // 5. Explicit infrastructure/topology links
    for link in &doc.infrastructure.links {
        let src = link.source.trim().to_string();
        let tgt = link.target.trim().to_string();
        let rel = link.relation.trim().to_uppercase();
        polarity_for_relation(&rel)?;
        if src == tgt {
            return Err(ScenarioError::InvalidScenario(format!(
                "self-loop not allowed on '{src}'"
            )));
        }
        let redundancy = validate_redundancy(link.redundancy.as_deref())?;
        let criticality = resolve_criticality(link.criticality.as_deref(), redundancy.as_deref())?;
        let red_group = link
            .redundancy_group
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let meta = merge_redundancy_group(link.metadata.clone(), red_group.as_deref());

        upsert_compiled_edge(
            &mut edges,
            SnapshotEdge {
                source_key: src,
                target_key: tgt,
                relation: rel,
                criticality,
                redundancy,
                redundancy_group: red_group,
                trigger_condition: None,
                dependency_scope: None,
                metadata: meta,
            },
        );
    }

    // 6. Enterprise data, API-enrichment, and event pipelines
    for pipeline in &doc.data_pipelines {
        let default_domain = pipeline
            .default_domain
            .as_deref()
            .map(|d| normalize_ident(d, "default_domain"))
            .transpose()?;
        let default_env = pipeline
            .default_environment
            .as_deref()
            .map(|e| normalize_ident(e, "default_environment"))
            .transpose()?;

        let mut alias_to_key: HashMap<String, String> = HashMap::new();

        for node in &pipeline.nodes {
            let kind = validate_dataflow_node_kind(node.layer, &node.node_kind)?;
            let domain_norm = match node.domain.as_deref() {
                Some(d) => Some(normalize_ident(d, "domain")?),
                None => default_domain.clone(),
            };
            let env_norm = if node.shared == Some(true) {
                None
            } else {
                match node.environment.as_deref() {
                    Some(e) => Some(normalize_ident(e, "environment")?),
                    None => default_env.clone(),
                }
            };
            let name_norm = normalize_ident(&node.name, "name")?;
            let canonical = dataflow_key(
                node.layer.as_str(),
                &kind,
                domain_norm.as_deref(),
                env_norm.as_deref(),
                &node.name,
            )?;
            let meta = build_node_metadata(
                node.operations.as_deref(),
                node.delivery_mode,
                node.metadata.clone(),
            );

            upsert_compiled_node(
                &mut nodes,
                SnapshotNode {
                    canonical_key: canonical.clone(),
                    layer: node.layer.as_str().to_string(),
                    node_kind: kind,
                    name: name_norm,
                    domain: domain_norm,
                    version: None,
                    ecosystem: None,
                    environment: env_norm,
                    metadata: meta,
                },
            );

            if let Some(ref alias) = node.alias {
                let trimmed = alias.trim();
                if trimmed.is_empty() {
                    return Err(ScenarioError::InvalidScenario(format!(
                        "pipeline '{}' contains an empty node alias",
                        pipeline.name
                    )));
                }
                if alias_to_key.contains_key(trimmed) {
                    return Err(ScenarioError::InvalidScenario(format!(
                        "pipeline '{}' defines duplicate alias '{trimmed}'",
                        pipeline.name
                    )));
                }
                alias_to_key.insert(trimmed.to_string(), canonical.clone());
            }
            alias_to_key.entry(canonical.clone()).or_insert(canonical);
        }

        for link in &pipeline.links {
            if link.trigger_condition.is_some() && !link.relation.allows_trigger_condition() {
                return Err(ScenarioError::InvalidScenario(format!(
                    "pipeline '{}' uses trigger_condition on relation '{}' which does not allow it",
                    pipeline.name,
                    link.relation.as_str()
                )));
            }
            let src_ref = link.source.trim();
            let tgt_ref = link.target.trim();
            let src_key = alias_to_key
                .get(src_ref)
                .cloned()
                .unwrap_or_else(|| src_ref.to_string());
            let tgt_key = alias_to_key
                .get(tgt_ref)
                .cloned()
                .unwrap_or_else(|| tgt_ref.to_string());

            if src_key == tgt_key {
                return Err(ScenarioError::InvalidScenario(format!(
                    "pipeline '{}' contains self-loop on '{src_key}'",
                    pipeline.name
                )));
            }

            let redundancy = validate_redundancy(link.redundancy.as_deref())?;
            let criticality =
                resolve_criticality(link.criticality.map(|c| c.as_str()), redundancy.as_deref())?;
            let trigger_cond = link.trigger_condition.map(|tc| tc.as_str().to_string());
            let red_group = link
                .redundancy_group
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let meta = merge_redundancy_group(link.metadata.clone(), red_group.as_deref());

            upsert_compiled_edge(
                &mut edges,
                SnapshotEdge {
                    source_key: src_key,
                    target_key: tgt_key,
                    relation: link.relation.as_str().to_string(),
                    criticality,
                    redundancy,
                    redundancy_group: red_group,
                    trigger_condition: trigger_cond,
                    dependency_scope: None,
                    metadata: meta,
                },
            );
        }
    }

    let snap = CanonicalSnapshot {
        format_version: SNAPSHOT_FORMAT_VERSION,
        nodes: nodes.into_values().collect(),
        edges: edges.into_values().collect(),
    };
    validate_canonical_snapshot(snap)
}

/// Validates and canonically sorts a `CanonicalSnapshot` before DB import or diff.
pub fn validate_canonical_snapshot(
    mut snap: CanonicalSnapshot,
) -> Result<CanonicalSnapshot, ScenarioError> {
    if snap.format_version != SNAPSHOT_FORMAT_VERSION {
        return Err(ScenarioError::InvalidScenario(format!(
            "unsupported snapshot format_version {} (expected {})",
            snap.format_version, SNAPSHOT_FORMAT_VERSION
        )));
    }

    let mut seen_nodes: BTreeMap<String, SnapshotNode> = BTreeMap::new();
    for mut node in snap.nodes {
        let key = node.canonical_key.trim().to_string();
        if key.is_empty() {
            return Err(ScenarioError::InvalidScenario(
                "snapshot node canonical_key cannot be empty".to_string(),
            ));
        }
        let layer = node.layer.trim().to_lowercase();
        if !ALL_LAYERS.contains(&layer.as_str()) {
            return Err(ScenarioError::InvalidScenario(format!(
                "invalid layer '{}' on node '{key}'",
                node.layer
            )));
        }
        if node.node_kind.trim().is_empty() || node.name.trim().is_empty() {
            return Err(ScenarioError::InvalidScenario(format!(
                "node '{key}' must have non-empty node_kind and name"
            )));
        }
        node.canonical_key = key.clone();
        node.layer = layer;
        node.node_kind = node.node_kind.trim().to_lowercase();
        node.name = node.name.trim().to_lowercase();
        if !node.metadata.is_object() {
            node.metadata = json!({});
        }
        seen_nodes.insert(key, node);
    }

    let mut seen_edges: BTreeMap<(String, String, String), SnapshotEdge> = BTreeMap::new();
    for mut edge in snap.edges {
        let src = edge.source_key.trim().to_string();
        let tgt = edge.target_key.trim().to_string();
        let rel = edge.relation.trim().to_uppercase();
        polarity_for_relation(&rel)?;
        if src == tgt {
            return Err(ScenarioError::InvalidScenario(format!(
                "self-loop not allowed on '{src}'"
            )));
        }
        if !seen_nodes.contains_key(&src) {
            return Err(ScenarioError::InvalidScenario(format!(
                "edge ({src} -[{rel}]-> {tgt}) references unknown source node '{src}'"
            )));
        }
        if !seen_nodes.contains_key(&tgt) {
            return Err(ScenarioError::InvalidScenario(format!(
                "edge ({src} -[{rel}]-> {tgt}) references unknown target node '{tgt}'"
            )));
        }
        let redundancy = validate_redundancy(edge.redundancy.as_deref())?;
        let criticality = resolve_criticality(Some(&edge.criticality), redundancy.as_deref())?;
        let red_group = edge
            .redundancy_group
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                edge.metadata
                    .get("redundancy_group")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            });
        let meta = merge_redundancy_group(Some(edge.metadata), red_group.as_deref());

        edge.source_key = src.clone();
        edge.target_key = tgt.clone();
        edge.relation = rel.clone();
        edge.criticality = criticality;
        edge.redundancy = redundancy;
        edge.redundancy_group = red_group;
        edge.metadata = meta;
        seen_edges.insert((src, rel, tgt), edge);
    }

    snap.nodes = seen_nodes.into_values().collect();
    snap.edges = seen_edges.into_values().collect();
    Ok(snap)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    pub(crate) fn acme_env_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/acme-finops/environment.yaml")
    }

    #[test]
    fn test_compile_acme_finops_reference_scenario() {
        let raw = std::fs::read_to_string(acme_env_path()).expect("read acme environment.yaml");
        let input = SnapshotInput::parse_yaml(&raw).expect("parse acme scenario YAML");
        let (snap, mode) = input.into_canonical().expect("compile acme scenario");
        assert_eq!(mode, "scenario");
        assert_eq!(snap.format_version, SNAPSHOT_FORMAT_VERSION);

        let keys: Vec<&str> = snap
            .nodes
            .iter()
            .map(|n| n.canonical_key.as_str())
            .collect();
        assert!(keys.contains(&"app:billing-api"));
        assert!(keys.contains(&"app_version:billing-api@2.4.0"));
        assert!(keys.contains(&"dep:crates.io:openssl@3.0.12"));
        assert!(keys.contains(&"dep:crates.io:openssl@3.0.14"));
        assert!(keys.contains(&"dep:crates.io:tokio@1.54.1"));
        assert!(keys.contains(&"infra:firewall:prod:egress-fw"));
        assert!(keys.contains(&"infra:firewall:dev:egress-fw"));
        assert!(keys.contains(&"infra:waf:cloudflare-global"));
        assert!(keys.contains(&"data:sftp_server:default:default:partner-sftp"));
        assert!(keys.contains(&"data:report:finance:prod:daily-revenue-summary"));

        // Verify redundancy_group preserved on FX failover pair
        let fx_edge = snap
            .edges
            .iter()
            .find(|e| {
                e.source_key == "processing:enrich:billing:prod:invoice-enrich"
                    && e.target_key == "data:external_service:external:prod:fx-rates-primary"
            })
            .expect("fx_pri CALLS edge must exist");
        assert_eq!(fx_edge.criticality, "redundant");
        assert_eq!(fx_edge.redundancy_group.as_deref(), Some("fx-rates"));

        // Verify deliberate prod -> dev firewall link compiled
        assert!(snap.edges.iter().any(|e| {
            e.source_key == "data:external_service:external:prod:fx-rates-primary"
                && e.relation == "ROUTES_THROUGH"
                && e.target_key == "infra:firewall:dev:egress-fw"
        }));
    }

    #[test]
    fn test_invalid_scenario_rejects_dangling_edge_and_bad_app_ref() {
        let bad_ref = r#"
scenario:
  name: broken
deployments:
  - name: bad-dep
    app: missing-version
"#;
        let err = SnapshotInput::parse_yaml(bad_ref)
            .unwrap()
            .into_canonical()
            .unwrap_err();
        assert!(matches!(err, ScenarioError::InvalidScenario(_)));

        let dangling = r#"
scenario:
  name: dangling
infrastructure:
  links:
    - source: infra:cluster:prod:ghost-a
      relation: LOCATED_IN
      target: infra:zone:prod:ghost-z
"#;
        let err = SnapshotInput::parse_yaml(dangling)
            .unwrap()
            .into_canonical()
            .unwrap_err();
        assert!(matches!(err, ScenarioError::InvalidScenario(_)));
    }
}
