use crate::analysis::graph_view::ALL_LAYERS;
use crate::graph::dataflow::{DATA_NODE_KINDS, EVENT_NODE_KINDS, PROCESSING_NODE_KINDS};
use crate::graph::polarity::{ALL_CANONICAL_RELATIONS, EdgePolarity, polarity_for_relation};
use crate::graph::topology::INFRA_NODE_KINDS;
use crate::mcp::McpError;
use rmcp::{
    ErrorData,
    model::{ReadResourceResult, Resource, ResourceContents},
};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::collections::BTreeMap;

pub const URI_MODELING_GUIDE: &str = "depgraph://docs/modeling-guide";
pub const URI_TAXONOMY: &str = "depgraph://docs/taxonomy";
pub const URI_EXAMPLE_PIPELINE: &str = "depgraph://docs/examples/enterprise-pipeline";
pub const URI_GRAPH_SUMMARY: &str = "depgraph://graph/summary";

#[derive(Debug, Clone, Serialize)]
pub struct GraphSummarySnapshot {
    pub total_nodes: i64,
    pub total_edges: i64,
    pub counts_by_layer: BTreeMap<String, i64>,
    pub counts_by_domain: BTreeMap<String, i64>,
    pub counts_by_environment: BTreeMap<String, i64>,
    pub registered_applications: Vec<String>,
}

pub fn list_resources() -> Vec<Resource> {
    vec![
        Resource::new(URI_MODELING_GUIDE, "Dependency Graph Modeling Guide")
            .with_description(
                "Concise modeling reference covering all 6 layers, canonical key formats, natural relation polarity, AND/OR/optional criticality, on_failure isolation, and API-driven enrichment.",
            )
            .with_mime_type("text/markdown"),
        Resource::new(URI_TAXONOMY, "Canonical Layer, Node Kind & Relation Taxonomy")
            .with_description(
                "Machine-readable single-source-of-truth JSON listing all valid layers, node kinds, relations, polarities, delivery modes, criticality levels, and trigger conditions.",
            )
            .with_mime_type("application/json"),
        Resource::new(URI_EXAMPLE_PIPELINE, "Enterprise Pipeline Reference Example")
            .with_description(
                "Worked JSON payload for dataflow_register_pipeline demonstrating Billing + Sales exports, SFTP/S3 platforms, ingest+split Kafka stream, API enrichment, AND-join, schedule, and on_success/on_failure events.",
            )
            .with_mime_type("application/json"),
        Resource::new(URI_GRAPH_SUMMARY, "Live Graph Inventory Summary")
            .with_description(
                "Live read-only PostgreSQL summary of total nodes/edges, counts grouped by layer, domain, and environment, and registered applications.",
            )
            .with_mime_type("application/json"),
    ]
}

const MODELING_GUIDE_MD: &str = r#"# Dependency Graph MCP — Modeling Guide

## 1. Six Unified Graph Layers
1. `software`: `application` -> `app_version` -> `dependency` (crates, packages, internal services)
2. `deployment`: `deployment` instances of an `app_version` (`DEPLOYED_AS`)
3. `infrastructure`: `pod`, `host`, `cluster`, `zone`, `region`, `cloud_provider`, `network`, `waf`, `filter`, `firewall`, `load_balancer`, `dns`, `custom`
4. `data`: logical data assets (`table`, `dataset`, `report`, `file_drop`, `object_prefix`, `record_stream`, `topic`, `queue`), hosting platforms (`database`, `warehouse`, `object_store`, `sftp_server`, `file_share`, `message_broker`, `streaming_platform`), and callable APIs (`api_endpoint`, `external_service`)
5. `processing`: `batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `stream_processor`, `action`, `webhook`, `notification`, `custom` (supports `operations` tags and `delivery_mode`)
6. `event`: `schedule`, `timer`, `file_arrival`, `job_completion`, `record_event`, `domain_event`, `failure_event`, `scheduler`, `event_bus`, `custom`

## 2. Canonical Key Conventions
- Application: `app:<name>`
- Application Version: `app_version:<name>@<version>`
- Software Dependency: `dep:<ecosystem>:<name>@<version>` (default ecosystem: `crates.io`)
- Deployment: `deployment:<name>` (carries `environment`, e.g., `prod`, `dev`)
- Infrastructure (environment-dedicated): `infra:<node_kind>:<environment>:<name>`
- Infrastructure (global / shared across environments, `environment: null`): `infra:<node_kind>:<name>`
- Enterprise Data / Processing / Event (fixed-position): `<layer>:<node_kind>:<domain_or_default>:<env_or_default>:<name>`

## 3. Natural Relations & Dependency Polarity
Express edges naturally; the engine normalizes dependency direction deterministically:
- **Source depends on Target**: `READS`, `CALLS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, `EXECUTED_BY`, `DEPENDS_ON`, `RUNS_ON`, `SCHEDULED_ON`, `MEMBER_OF`, `LOCATED_IN`, `PART_OF`, `PROVIDED_BY`, `EXPOSED_VIA`, `PROTECTED_BY`, `ROUTES_THROUGH`, `ATTACHED_TO`, `RESOLVED_BY`, `USES`
- **Target depends on Source**: `WRITES`, `EMITS`, `TRIGGERS`
- **Dual Runtime Bridge (`DEPLOYED_AS`)**: software/crate outages on `app_version` propagate into its `deployment`(s), while multi-deployment availability rolls up with OR redundancy **strictly within the same environment** (`deployed_as:<env>`). A healthy `dev` deployment never masks a `prod` outage.

## 4. Failure Semantics (AND vs. OR / Optional / `on_failure` / Environments)
- **`required` (default / AND)**: losing *any* required input (e.g., 1 of 2 `join` inputs, or a required `CALLS` enrichment API) causes `total_outage`.
- **`optional`**: losing an optional enrichment input or API lookup causes `degraded`.
- **`redundant` (OR)**: losing 1 of N redundant paths in the same `redundancy_group` causes `degraded`; losing all causes `total_outage`. Pass explicit `redundancy_group` when a node has multiple independent failover pairs of the same `(relation, node_kind)`.
- **`trigger_condition: "on_failure"`**: excluded from outage propagation and reported separately under `activated_failure_handlers`.
- **Independent Environments & Coupling Audits**: `dev`, `staging`, `uat`, and `prod` are independent failure domains. Use `analyze_environment_coupling` to detect shared cross-environment dependencies (firewalls, WAFs, SFTP servers, brokers, schedulers, APIs) and direct/transitive environment boundary crossings.

## 5. Best Practices for Assistants
- **Browse before creating** (`dataflow_browse`, `topology_browse`, `app_browse`) so shared SFTP servers, brokers, schedulers, firewalls, and APIs are reused.
- **Inspect and curate granularly**: use `node_get` and `edge_get` to inspect exact edge criticality, redundancy, and trigger metadata before editing, and `edge_delete` to remove a single mistaken or retired edge without deleting endpoint nodes.
- **Prefer `dataflow_register_pipeline`** for multi-step enterprise flows so all nodes and links commit atomically in one transaction.
- **Keep read/query operations in tools**: use `analyze_lineage`, `analyze_blast_radius`, `analyze_common_mode_failures`, `analyze_environment_coupling`, and `analyze_spof_risks` for parameterized analysis.
"#;

pub fn build_taxonomy_json() -> Value {
    let relations: Vec<Value> = ALL_CANONICAL_RELATIONS
        .iter()
        .map(|rel| {
            let polarity =
                match polarity_for_relation(rel).expect("canonical relation must resolve") {
                    EdgePolarity::SourceDependsOnTarget => "source_depends_on_target",
                    EdgePolarity::TargetDependsOnSource => "target_depends_on_source",
                    EdgePolarity::DeploymentBridge => "deployment_bridge",
                };
            json!({
                "relation": rel,
                "polarity": polarity,
            })
        })
        .collect();

    json!({
        "layers": ALL_LAYERS,
        "node_kinds": {
            "software": ["application", "app_version", "dependency"],
            "deployment": ["deployment"],
            "infrastructure": INFRA_NODE_KINDS,
            "data": DATA_NODE_KINDS,
            "processing": PROCESSING_NODE_KINDS,
            "event": EVENT_NODE_KINDS,
        },
        "relations": relations,
        "delivery_modes": ["batch", "streaming", "micro_batch", "event_driven"],
        "criticalities": ["required", "optional", "redundant"],
        "redundancies": ["single", "active-active", "active-passive"],
        "trigger_conditions": ["scheduled", "on_success", "on_arrival", "on_record", "on_completion", "on_failure"],
        "canonical_key_patterns": {
            "application": "app:<name>",
            "app_version": "app_version:<name>@<version>",
            "dependency": "dep:<ecosystem>:<name>@<version>",
            "deployment": "deployment:<name>",
            "infrastructure_env_dedicated": "infra:<node_kind>:<environment>:<name>",
            "infrastructure_global_shared": "infra:<node_kind>:<name>",
            "data_processing_event": "<layer>:<node_kind>:<domain_or_default>:<env_or_default>:<name>"
        }
    })
}

pub fn build_example_pipeline_json() -> Value {
    json!({
        "default_environment": "prod",
        "nodes": [
            {"alias": "sched", "layer": "event", "node_kind": "schedule", "name": "nightly-close", "metadata": {"cron": "0 2 * * *"}},
            {"alias": "airflow", "layer": "event", "node_kind": "scheduler", "name": "airflow-prod"},
            {"alias": "bill_tbl", "layer": "data", "node_kind": "table", "name": "invoices", "domain": "billing"},
            {"alias": "bill_exp", "layer": "processing", "node_kind": "batch_export", "name": "billing-export-job", "domain": "billing", "delivery_mode": "batch"},
            {"alias": "sftp_drop", "layer": "data", "node_kind": "file_drop", "name": "daily_invoices.csv", "domain": "billing"},
            {"alias": "sftp_srv", "layer": "data", "node_kind": "sftp_server", "name": "sftp-partner-eu"},
            {"alias": "file_evt", "layer": "event", "node_kind": "file_arrival", "name": "billing-file-arrived", "domain": "billing"},
            {"alias": "ingest_split", "layer": "processing", "node_kind": "ingest", "name": "invoice-ingest-split", "domain": "billing", "operations": ["ingest", "split"], "delivery_mode": "streaming"},
            {"alias": "stream", "layer": "data", "node_kind": "record_stream", "name": "invoice-records-topic", "domain": "billing"},
            {"alias": "kafka", "layer": "data", "node_kind": "message_broker", "name": "kafka-prod-eu"},
            {"alias": "enrich", "layer": "processing", "node_kind": "enrich", "name": "invoice-enrichment-step", "domain": "billing", "delivery_mode": "streaming"},
            {"alias": "cust_api", "layer": "data", "node_kind": "api_endpoint", "name": "customer-master-api", "domain": "crm"},
            {"alias": "fx_api", "layer": "data", "node_kind": "external_service", "name": "fx-rates-api", "domain": "external"},
            {"alias": "enriched_stream", "layer": "data", "node_kind": "record_stream", "name": "enriched-invoices-topic", "domain": "billing"},
            {"alias": "sales_tbl", "layer": "data", "node_kind": "table", "name": "orders", "domain": "sales"},
            {"alias": "sales_exp", "layer": "processing", "node_kind": "batch_export", "name": "sales-export-job", "domain": "sales", "delivery_mode": "batch"},
            {"alias": "sales_rep", "layer": "data", "node_kind": "report", "name": "daily_orders.parquet", "domain": "sales"},
            {"alias": "s3_lake", "layer": "data", "node_kind": "object_store", "name": "s3-enterprise-lake"},
            {"alias": "join_job", "layer": "processing", "node_kind": "join", "name": "revenue-reconciliation-join", "domain": "finance", "operations": ["transform", "aggregate", "join"], "delivery_mode": "batch"},
            {"alias": "fin_rep", "layer": "data", "node_kind": "report", "name": "daily_revenue_summary", "domain": "finance"},
            {"alias": "gl_action", "layer": "processing", "node_kind": "action", "name": "post-gl-journal-action", "domain": "finance"},
            {"alias": "alert_action", "layer": "processing", "node_kind": "notification", "name": "pagerduty-alert-action", "domain": "finance"}
        ],
        "links": [
            {"source": "sched", "relation": "HOSTED_ON", "target": "airflow"},
            {"source": "sched", "relation": "TRIGGERS", "target": "bill_exp", "trigger_condition": "scheduled"},
            {"source": "sched", "relation": "TRIGGERS", "target": "sales_exp", "trigger_condition": "scheduled"},
            {"source": "bill_exp", "relation": "READS", "target": "bill_tbl"},
            {"source": "bill_exp", "relation": "WRITES", "target": "sftp_drop"},
            {"source": "sftp_drop", "relation": "STORED_IN", "target": "sftp_srv"},
            {"source": "sftp_drop", "relation": "EMITS", "target": "file_evt", "trigger_condition": "on_arrival"},
            {"source": "file_evt", "relation": "TRIGGERS", "target": "ingest_split", "trigger_condition": "on_arrival"},
            {"source": "ingest_split", "relation": "READS", "target": "sftp_drop"},
            {"source": "ingest_split", "relation": "WRITES", "target": "stream"},
            {"source": "stream", "relation": "STREAMED_VIA", "target": "kafka"},
            {"source": "enrich", "relation": "READS", "target": "stream", "criticality": "required"},
            {"source": "enrich", "relation": "CALLS", "target": "cust_api", "criticality": "required"},
            {"source": "enrich", "relation": "CALLS", "target": "fx_api", "criticality": "optional"},
            {"source": "enrich", "relation": "WRITES", "target": "enriched_stream"},
            {"source": "enriched_stream", "relation": "STREAMED_VIA", "target": "kafka"},
            {"source": "sales_exp", "relation": "READS", "target": "sales_tbl"},
            {"source": "sales_exp", "relation": "WRITES", "target": "sales_rep"},
            {"source": "sales_rep", "relation": "STORED_IN", "target": "s3_lake"},
            {"source": "join_job", "relation": "READS", "target": "enriched_stream", "criticality": "required"},
            {"source": "join_job", "relation": "READS", "target": "sales_rep", "criticality": "required"},
            {"source": "join_job", "relation": "WRITES", "target": "fin_rep"},
            {"source": "join_job", "relation": "TRIGGERS", "target": "gl_action", "trigger_condition": "on_success"},
            {"source": "join_job", "relation": "TRIGGERS", "target": "alert_action", "trigger_condition": "on_failure"}
        ]
    })
}

async fn query_graph_summary(pool: &PgPool) -> Result<GraphSummarySnapshot, McpError> {
    let total_nodes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM graph_nodes")
        .fetch_one(pool)
        .await?;
    let total_edges: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM graph_edges")
        .fetch_one(pool)
        .await?;

    let layer_rows =
        sqlx::query("SELECT layer, COUNT(*) AS cnt FROM graph_nodes GROUP BY layer ORDER BY layer")
            .fetch_all(pool)
            .await?;
    let mut counts_by_layer = BTreeMap::new();
    for r in layer_rows {
        counts_by_layer.insert(r.get::<String, _>("layer"), r.get::<i64, _>("cnt"));
    }

    let domain_rows = sqlx::query(
        "SELECT COALESCE(domain, 'default') AS dom, COUNT(*) AS cnt \
         FROM graph_nodes \
         WHERE domain IS NOT NULL \
         GROUP BY dom ORDER BY dom",
    )
    .fetch_all(pool)
    .await?;
    let mut counts_by_domain = BTreeMap::new();
    for r in domain_rows {
        counts_by_domain.insert(r.get::<String, _>("dom"), r.get::<i64, _>("cnt"));
    }

    let env_rows = sqlx::query(
        "SELECT environment, COUNT(*) AS cnt \
         FROM graph_nodes \
         WHERE environment IS NOT NULL \
         GROUP BY environment ORDER BY environment",
    )
    .fetch_all(pool)
    .await?;
    let mut counts_by_environment = BTreeMap::new();
    for r in env_rows {
        counts_by_environment.insert(r.get::<String, _>("environment"), r.get::<i64, _>("cnt"));
    }

    let registered_applications: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM graph_nodes \
         WHERE layer = 'software' AND node_kind = 'application' \
         ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(GraphSummarySnapshot {
        total_nodes,
        total_edges,
        counts_by_layer,
        counts_by_domain,
        counts_by_environment,
        registered_applications,
    })
}

fn json_resource(uri: &str, value: &impl Serialize) -> Result<ReadResourceResult, ErrorData> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| ErrorData::internal_error(format!("Serialization error: {err}"), None))?;
    Ok(ReadResourceResult::new(vec![
        ResourceContents::text(text, uri).with_mime_type("application/json"),
    ]))
}

pub async fn read_resource(pool: &PgPool, uri: &str) -> Result<ReadResourceResult, ErrorData> {
    match uri.trim() {
        URI_MODELING_GUIDE => Ok(ReadResourceResult::new(vec![
            ResourceContents::text(MODELING_GUIDE_MD, URI_MODELING_GUIDE)
                .with_mime_type("text/markdown"),
        ])),
        URI_TAXONOMY => json_resource(URI_TAXONOMY, &build_taxonomy_json()),
        URI_EXAMPLE_PIPELINE => json_resource(URI_EXAMPLE_PIPELINE, &build_example_pipeline_json()),
        URI_GRAPH_SUMMARY => {
            let summary = query_graph_summary(pool).await.map_err(|err| {
                ErrorData::internal_error(format!("Failed to read graph summary: {err}"), None)
            })?;
            json_resource(URI_GRAPH_SUMMARY, &summary)
        }
        unknown => Err(ErrorData::resource_not_found(
            format!(
                "Resource not found: '{unknown}'. Call resources/list to inspect available URIs."
            ),
            None,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;
    use crate::graph::dataflow::{DataflowRegisterPipelineRequest, register_pipeline};
    use rmcp::model::ErrorCode;

    fn extract_text(res: &ReadResourceResult) -> (&str, Option<&str>) {
        match &res.contents[0] {
            ResourceContents::TextResourceContents {
                text, mime_type, ..
            } => (text.as_str(), mime_type.as_deref()),
            _ => panic!("expected TextResourceContents"),
        }
    }

    #[test]
    fn test_list_resources_and_static_taxonomy_parity() {
        let resources = list_resources();
        assert_eq!(resources.len(), 4);

        let tax = build_taxonomy_json();
        let layers: Vec<&str> = tax["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(layers, ALL_LAYERS);

        let rels = tax["relations"].as_array().unwrap();
        assert_eq!(rels.len(), ALL_CANONICAL_RELATIONS.len());

        // Verify worked example deserializes cleanly into DataflowRegisterPipelineRequest
        let example = build_example_pipeline_json();
        let parsed: DataflowRegisterPipelineRequest =
            serde_json::from_value(example).expect("example pipeline JSON must stay schema-valid");
        assert!(!parsed.nodes.is_empty());
        assert!(!parsed.links.is_empty());
    }

    #[tokio::test]
    async fn test_read_resources_static_live_summary_and_unknown_uri() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        let guide = read_resource(&pool, URI_MODELING_GUIDE).await.unwrap();
        let (guide_text, guide_mime) = extract_text(&guide);
        assert_eq!(guide_mime, Some("text/markdown"));
        assert!(guide_text.contains("CALLS"));

        let empty_summary = read_resource(&pool, URI_GRAPH_SUMMARY).await.unwrap();
        let (empty_text, _) = extract_text(&empty_summary);
        let empty_json: Value = serde_json::from_str(empty_text).unwrap();
        assert_eq!(empty_json["total_nodes"], 0);
        assert_eq!(empty_json["total_edges"], 0);

        // Register the worked example pipeline directly into PostgreSQL
        let example_req: DataflowRegisterPipelineRequest =
            serde_json::from_value(build_example_pipeline_json()).unwrap();
        register_pipeline(&pool, example_req).await.unwrap();

        let live_summary = read_resource(&pool, URI_GRAPH_SUMMARY).await.unwrap();
        let (live_text, live_mime) = extract_text(&live_summary);
        assert_eq!(live_mime, Some("application/json"));
        let live_json: Value = serde_json::from_str(live_text).unwrap();
        assert_eq!(live_json["total_nodes"], 22);
        assert_eq!(live_json["total_edges"], 24);
        assert!(live_json["counts_by_domain"]["billing"].as_i64().unwrap() > 0);
        assert!(live_json["counts_by_layer"]["processing"].as_i64().unwrap() > 0);

        let err = read_resource(&pool, "depgraph://docs/unknown")
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::RESOURCE_NOT_FOUND);

        test_support::truncate_graph(&pool).await;
    }
}
