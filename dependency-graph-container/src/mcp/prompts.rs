use crate::mcp::server::DependencyGraphMcpServer;
use rmcp::{
    ErrorData,
    handler::server::wrapper::Parameters,
    model::{GetPromptResult, PromptMessage, Role},
    prompt, prompt_router, schemars,
};
use serde::Deserialize;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ModelEnterprisePipelineArgs {
    /// Optional primary business domain namespace (e.g., billing, sales, finance).
    pub domain: Option<String>,
    /// Optional target environment (e.g., prod, staging).
    pub environment: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct InvestigateOutageBlastRadiusArgs {
    /// Name or canonical key of the failed library, infrastructure node, storage platform, callable API, scheduler, table, or job.
    pub failed_component: String,
    /// Optional environment scope filter (e.g., prod).
    pub environment: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AuditSpofArgs {
    /// Optional environment filter (e.g., prod).
    pub environment: Option<String>,
    /// Optional enterprise domain filter (e.g., billing, finance).
    pub domain: Option<String>,
    /// Optional comma-separated list of application names or canonical keys to compare directly.
    pub targets: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RegisterApplicationAndTopologyArgs {
    /// Application name to register.
    pub app_name: String,
    /// Optional application version (e.g., 0.1.0).
    pub app_version: Option<String>,
    /// Optional deployment environment (e.g., prod, staging).
    pub environment: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AuditEnvironmentIsolationArgs {
    /// Optional comma-separated environments to compare (e.g., prod,dev). Omit to evaluate all modeled environments.
    pub environments: Option<String>,
    /// Optional flag ("true" / "false") indicating whether shared software crates should be included (defaults to false).
    pub include_software: Option<String>,
    /// Optional enterprise domain filter (e.g., billing, finance).
    pub domain: Option<String>,
}

fn non_empty_opt(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn require_non_empty<'a>(prompt: &str, field: &str, value: &'a str) -> Result<&'a str, ErrorData> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ErrorData::invalid_params(
            format!("Required argument '{field}' for prompt '{prompt}' cannot be empty"),
            None,
        ));
    }
    Ok(trimmed)
}

#[prompt_router(vis = "pub(crate)")]
impl DependencyGraphMcpServer {
    #[prompt(
        name = "model_enterprise_pipeline",
        description = "Guided workflow for modeling a multi-step enterprise data, API-enrichment, and event-driven pipeline and bridging it to deployments and infrastructure."
    )]
    async fn model_enterprise_pipeline_prompt(
        &self,
        Parameters(args): Parameters<ModelEnterprisePipelineArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        let domain =
            non_empty_opt(args.domain.as_deref()).unwrap_or("unspecified (ask or infer per node)");
        let environment = non_empty_opt(args.environment.as_deref()).unwrap_or("prod");
        let text = format!(
            "You are modeling an enterprise data, API-enrichment, and event-driven pipeline in Dependency Graph MCP.\n\
             Target domain: {domain}\n\
             Target environment: {environment}\n\n\
             Follow these steps:\n\
             1. Consult `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy` (and `depgraph://docs/examples/enterprise-pipeline` if you need a template).\n\
             2. Browse existing nodes first (`dataflow_browse`, `topology_browse`, `app_browse`) so shared SFTP servers, object stores, Kafka brokers, schedulers, APIs, deployments, and firewalls are reused instead of duplicated.\n\
             3. Separate logical data assets (`table`, `report`, `file_drop`, `record_stream`, `topic`) from hosting platforms (`sftp_server`, `object_store`, `message_broker`, `database`) via `STORED_IN` / `STREAMED_VIA`.\n\
             4. Model processing & action steps (`batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `action`, `notification`) with optional `operations` tags and `delivery_mode`.\n\
             5. For API-driven enrichment steps, use `CALLS` to `api_endpoint` / `external_service` (or existing `deployment:*`) with explicit `criticality` (`required` for AND-blocking lookups, `optional` for graceful degradation, `redundant` for primary/fallback failover with explicit `redundancy_group`).\n\
             6. Model timed schedules (`schedule`/`timer` -> `HOSTED_ON` `scheduler`) and action-triggered events (`EMITS` / `TRIGGERS`), marking error/alert paths with `trigger_condition: \"on_failure\"`.\n\
             7. Persist the pipeline transactionally in one call via `dataflow_register_pipeline` using local aliases and canonical keys for cross-layer bridges (`EXECUTED_BY`, `RUNS_ON`, `ROUTES_THROUGH`), inspect edges with `node_get` / `edge_get`, remove mistakes with `edge_delete`, and verify with `analyze_lineage`."
        );
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)]).with_description(
                "Guided enterprise data, API-enrichment, and event pipeline modeling workflow.",
            ),
        )
    }

    #[prompt(
        name = "investigate_outage_blast_radius",
        description = "Guided incident/what-if workflow to resolve a failed component and trace total_outage vs. degraded impact, activated on_failure handlers, and provenance paths."
    )]
    async fn investigate_outage_blast_radius_prompt(
        &self,
        Parameters(args): Parameters<InvestigateOutageBlastRadiusArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        let failed_component = require_non_empty(
            "investigate_outage_blast_radius",
            "failed_component",
            &args.failed_component,
        )?;
        let env_clause = match non_empty_opt(args.environment.as_deref()) {
            Some(env) => format!("Scope analysis to environment '{env}'."),
            None => "Analyze across all environments unless the user narrows scope.".to_string(),
        };
        let text = format!(
            "Investigate the blast radius if `{failed_component}` fails.\n\
             {env_clause}\n\n\
             Follow these steps:\n\
             1. If `{failed_component}` is not already a canonical key, resolve its exact `canonical_key` using `dataflow_browse`, `topology_browse`, or `app_browse`, and inspect its immediate edges with `node_get`.\n\
             2. Run `analyze_blast_radius` with `failed_node_keys: [\"<canonical_key>\"]` and inspect `analyze_lineage` (direction: `dependents`) for full reachability.\n\
             3. Present findings separated into:\n\
                - **Impacted Environments** (`impacted_environments`: remember `dev`, `staging`, and `prod` are independent failure domains)\n\
                - **Total Outage** (`total_outage`: broken required/AND dependencies, broken joins, failed required enrichment APIs, or exhausted same-environment redundant groups)\n\
                - **Degraded** (`degraded`: surviving same-environment redundant AZ/failover paths or failed optional enrichment lookups)\n\
                - **Activated Failure Handlers** (`activated_failure_handlers`: `on_failure` alerting/remediation actions that fire rather than break)\n\
                - **Feedback Loops** (`feedback_loops`, if any)\n\
             4. Cite exact provenance paths explaining why each application, report, stream, or triggered action is affected."
        );
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
                .with_description(format!(
                    "Blast-radius investigation workflow for '{failed_component}'."
                )),
        )
    }

    #[prompt(
        name = "audit_spof_and_common_mode_risks",
        description = "Guided architecture review workflow to uncover shared common-mode failure risks, rank non-redundant SPOFs, and report unmodeled coverage gaps."
    )]
    async fn audit_spof_and_common_mode_risks_prompt(
        &self,
        Parameters(args): Parameters<AuditSpofArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        let env_line = non_empty_opt(args.environment.as_deref()).unwrap_or("all");
        let domain_line = non_empty_opt(args.domain.as_deref()).unwrap_or("all");
        let targets_line = non_empty_opt(args.targets.as_deref())
            .unwrap_or("all registered applications/targets");
        let text = format!(
            "Run a cross-layer common-mode failure and single-point-of-failure (SPOF) audit.\n\
             Environment: {env_line}\n\
             Domain: {domain_line}\n\
             Targets: {targets_line}\n\n\
             Follow these steps:\n\
             1. Read `depgraph://graph/summary` to understand current inventory across layers and domains.\n\
             2. Run `analyze_spof_risks` (applying environment/domain filters if specified) to rank the highest-concentration non-redundant bottlenecks across crates, infrastructure (WAF/DNS/AZ/firewalls), storage/streaming platforms (SFTP/S3/Kafka), callable APIs, and schedulers.\n\
             3. Run `analyze_common_mode_failures` on the target applications or data/action keys to retrieve concrete shared provenance paths, and run `analyze_environment_coupling` if auditing multiple environments.\n\
             4. Explicitly report coverage gaps from `coverage.apps_without_deployments` and `coverage.data_nodes_without_runtime_or_infra_bridge` so unmodeled layers are never mistaken for zero risk.\n\
             5. Summarize top risks with concrete mitigation recommendations (e.g., active-active redundancy, failover APIs, or decoupling shared schedulers)."
        );
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
                .with_description("Cross-layer common-mode failure and SPOF audit workflow."),
        )
    }

    #[prompt(
        name = "audit_environment_isolation",
        description = "Guided workflow to audit independence between environments (e.g., dev, staging, prod), uncover shared cross-environment dependencies, and detect environment boundary crossings."
    )]
    async fn audit_environment_isolation_prompt(
        &self,
        Parameters(args): Parameters<AuditEnvironmentIsolationArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        let envs = non_empty_opt(args.environments.as_deref())
            .unwrap_or("all modeled environments (auto-discovered)");
        let include_sw = non_empty_opt(args.include_software.as_deref()).unwrap_or("false");
        let domain = non_empty_opt(args.domain.as_deref()).unwrap_or("all");
        let text = format!(
            "Audit environment isolation and cross-environment coupling.\n\
             Environments: {envs}\n\
             Include software layer: {include_sw}\n\
             Domain filter: {domain}\n\n\
             Follow these steps:\n\
             1. Read `depgraph://graph/summary` to see which environments are currently modeled.\n\
             2. Run `analyze_environment_coupling` (setting `environments`, `include_software`, and `domains` as requested) to identify:\n\
                - **Shared Cross-Environment Dependencies** (e.g., shared firewalls, WAFs, clusters, SFTP servers, Kafka brokers, callable APIs, or schedulers creating noisy-neighbor or blast-radius bleed risk across `dev`/`staging`/`prod`).\n\
                - **Environment Boundary Crossings** (direct or transitive paths where one environment such as `prod` depends on a node scoped to `dev` or `staging`).\n\
             3. For each suspicious link, call `edge_get` or `node_get` to inspect exact edge criticality, redundancy, and metadata.\n\
             4. Run `analyze_blast_radius` on the highest-risk shared nodes to verify which environments suffer `total_outage` vs. `degraded`.\n\
             5. Recommend remediation (dedicated per-environment infrastructure `infra:<kind>:<env>:<name>`, or severing accidental cross-environment links via `edge_delete`)."
        );
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
                .with_description("Cross-environment isolation and coupling audit workflow."),
        )
    }

    #[prompt(
        name = "register_application_and_topology",
        description = "Guided workflow to register an application's versioned dependencies (e.g., Cargo.toml crates) and link its deployments to shared infrastructure topology."
    )]
    async fn register_application_and_topology_prompt(
        &self,
        Parameters(args): Parameters<RegisterApplicationAndTopologyArgs>,
    ) -> Result<GetPromptResult, ErrorData> {
        let app_name = require_non_empty(
            "register_application_and_topology",
            "app_name",
            &args.app_name,
        )?;
        let app_version =
            non_empty_opt(args.app_version.as_deref()).unwrap_or("<specify version>");
        let environment = non_empty_opt(args.environment.as_deref()).unwrap_or("prod");
        let text = format!(
            "Register application `{app_name}` (version `{app_version}`) and its deployment topology in environment `{environment}`.\n\n\
             Follow these steps:\n\
             1. Register direct software dependencies via `app_register_dependencies` (default ecosystem `crates.io`; specify `ecosystem` for `npm`, `pypi`, `go`, or `internal-service`) and any known transitive dependencies via `dependency_register_transitive`.\n\
             2. Call `topology_browse` first to reuse existing shared global (`infra:<kind>:<name>`) or environment-dedicated (`infra:<kind>:{environment}:<name>`) clusters, availability zones, regions, WAFs, firewalls, load balancers, and DNS nodes.\n\
             3. Register each deployment instance with `deployment_register` (marking cross-environment infra links `shared: true` when intentionally global) and connect multi-hop infrastructure hierarchy edges via `topology_link` (setting `redundancy` / `criticality` / `redundancy_group` accurately).\n\
             4. Verify the connected graph with `node_get`, `app_get_dependencies`, and `analyze_lineage` on `app:{app_name}`."
        );
        Ok(
            GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
                .with_description(format!(
                    "Application and deployment topology registration workflow for '{app_name}'."
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::db::test_support;
    use crate::mcp::McpConfig;
    use crate::mcp::server::{DependencyGraphMcpServer, test_oneshot_request};
    use rmcp::model::{
        ClientRequest, ErrorCode, GetPromptRequest, GetPromptRequestParams, ServerJsonRpcMessage,
        ServerResult,
    };
    use serde_json::{Map, json};
    use std::sync::Arc;

    async fn test_server() -> DependencyGraphMcpServer {
        let pool = test_support::test_pool().await;
        DependencyGraphMcpServer::new(pool, Arc::new(McpConfig::default()))
    }

    async fn get_prompt_msg(
        server: &DependencyGraphMcpServer,
        name: &str,
        arguments: Option<Map<String, serde_json::Value>>,
    ) -> ServerJsonRpcMessage {
        let mut params = GetPromptRequestParams::new(name);
        if let Some(args) = arguments {
            params = params.with_arguments(args);
        }
        test_oneshot_request(
            server,
            ClientRequest::GetPromptRequest(GetPromptRequest::new(params)),
        )
        .await
    }

    #[tokio::test]
    async fn test_prompt_router_lists_all_five_prompts_with_generated_arguments() {
        let server = test_server().await;
        let prompts = server.list_prompts_catalog();
        assert_eq!(prompts.len(), 5);

        let names: Vec<&str> = prompts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "audit_environment_isolation",
                "audit_spof_and_common_mode_risks",
                "investigate_outage_blast_radius",
                "model_enterprise_pipeline",
                "register_application_and_topology",
            ]
        );

        let blast = prompts
            .iter()
            .find(|p| p.name == "investigate_outage_blast_radius")
            .unwrap();
        let args = blast.arguments.as_ref().unwrap();
        let failed = args.iter().find(|a| a.name == "failed_component").unwrap();
        assert_eq!(failed.required, Some(true));
        let env = args.iter().find(|a| a.name == "environment").unwrap();
        assert_eq!(env.required, Some(false));
    }

    #[tokio::test]
    async fn test_prompt_router_renders_and_validates_arguments() {
        let server = test_server().await;

        let mut args = Map::new();
        args.insert("domain".to_string(), json!("billing"));
        args.insert("environment".to_string(), json!("prod"));
        let ServerJsonRpcMessage::Response(resp) =
            get_prompt_msg(&server, "model_enterprise_pipeline", Some(args)).await
        else {
            panic!("expected prompt response");
        };
        let ServerResult::GetPromptResult(res) = resp.result else {
            panic!("expected GetPromptResult");
        };
        assert_eq!(res.messages.len(), 1);
        let text = &res.messages[0].content.as_text().unwrap().text;
        assert!(text.contains("billing"));
        assert!(text.contains("dataflow_register_pipeline"));

        // Missing required argument fails with INVALID_PARAMS (-32602)
        let ServerJsonRpcMessage::Error(missing) =
            get_prompt_msg(&server, "investigate_outage_blast_radius", Some(Map::new())).await
        else {
            panic!("expected error for missing required prompt arg");
        };
        assert_eq!(missing.error.code, ErrorCode::INVALID_PARAMS);

        // Blank required argument also fails with INVALID_PARAMS (-32602)
        let mut blank_args = Map::new();
        blank_args.insert("failed_component".to_string(), json!("   "));
        let ServerJsonRpcMessage::Error(blank) = get_prompt_msg(
            &server,
            "investigate_outage_blast_radius",
            Some(blank_args),
        )
        .await
        else {
            panic!("expected error for blank required prompt arg");
        };
        assert_eq!(blank.error.code, ErrorCode::INVALID_PARAMS);

        // Valid required argument renders cleanly
        let mut blast_args = Map::new();
        blast_args.insert("failed_component".to_string(), json!("sftp-partner-eu"));
        let ServerJsonRpcMessage::Response(blast_resp) = get_prompt_msg(
            &server,
            "investigate_outage_blast_radius",
            Some(blast_args),
        )
        .await
        else {
            panic!("expected prompt response");
        };
        let ServerResult::GetPromptResult(blast_res) = blast_resp.result else {
            panic!("expected GetPromptResult");
        };
        assert!(
            blast_res.messages[0]
                .content
                .as_text()
                .unwrap()
                .text
                .contains("sftp-partner-eu")
        );

        // Unknown prompt returns INVALID_PARAMS (-32602)
        let ServerJsonRpcMessage::Error(unknown) =
            get_prompt_msg(&server, "does_not_exist", Some(Map::new())).await
        else {
            panic!("expected error for unknown prompt");
        };
        assert_eq!(unknown.error.code, ErrorCode::INVALID_PARAMS);
    }
}
