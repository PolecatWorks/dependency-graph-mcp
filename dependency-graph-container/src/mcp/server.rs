use crate::analysis::{
    blast_radius::{self, AnalyzeBlastRadiusRequest, AnalyzeBlastRadiusResult},
    commonality::{self, AnalyzeCommonModeRequest, AnalyzeCommonModeResult},
    env_coupling::{self, AnalyzeEnvironmentCouplingRequest, AnalyzeEnvironmentCouplingResult},
    lineage::{self, AnalyzeLineageRequest, AnalyzeLineageResult},
    spof::{self, AnalyzeSpofRisksRequest, AnalyzeSpofRisksResult},
};
use crate::graph::{
    curation::{
        self, EdgeDeleteRequest, EdgeDeleteResult, EdgeDetailRecord, EdgeGetRequest,
        NodeGetRequest, NodeGetResult,
    },
    dataflow::{
        self, DataflowBrowseRequest, DataflowDeleteNodeRequest, DataflowDeleteResult,
        DataflowLinkRequest, DataflowLinkResult, DataflowNodeRecord,
        DataflowRegisterPipelineRequest, DataflowRegisterPipelineResult, DataflowUpsertNodeRequest,
    },
    software::{
        self, AppBrowseRequest, AppDeleteRequest, AppDeleteResult, AppDependenciesResult,
        AppGetDependenciesRequest, AppRegisterDependenciesRequest, AppRegisterDependenciesResult,
        AppSummary, DependencyRegisterTransitiveRequest, DependencyRegisterTransitiveResult,
        FindCommonDependenciesRequest, FindCommonDependenciesResult,
    },
    topology::{
        self, DeleteNodeResult, DeploymentRegisterRequest, DeploymentRegisterResult,
        InfraDeleteNodeRequest, InfraUpsertNodeRequest, TopologyBrowseRequest, TopologyLinkRequest,
        TopologyLinkResult, TopologyNodeRecord,
    },
};
use crate::mcp::{McpConfig, McpError, McpToolError, resources};
use rmcp::{
    ErrorData, Json, RoleServer, ServerHandler,
    handler::server::{
        router::{prompt::PromptRouter, tool::ToolRouter},
        wrapper::Parameters,
    },
    model::{
        Implementation, ListResourcesResult, PaginatedRequestParams, ReadResourceRequestParams,
        ReadResourceResponse, ServerCapabilities, ServerConfig,
    },
    prompt_handler, schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HelloRequest {
    /// Name to greet for MCP connectivity smoke testing.
    pub name: String,
}

#[derive(Clone)]
pub struct DependencyGraphMcpServer {
    pool: PgPool,
    mcp_config: Arc<McpConfig>,
    tool_router: ToolRouter<Self>,
    prompt_router: PromptRouter<Self>,
}

#[tool_router]
impl DependencyGraphMcpServer {
    pub fn new(pool: PgPool, mcp_config: Arc<McpConfig>) -> Self {
        Self {
            pool,
            mcp_config,
            tool_router: Self::tool_router(),
            prompt_router: Self::prompt_router(),
        }
    }

    #[cfg(test)]
    pub(crate) fn list_prompts_catalog(&self) -> Vec<rmcp::model::Prompt> {
        self.prompt_router.list_all()
    }

    #[tool(
        name = "hello",
        description = "Connectivity smoke test that greets the supplied name.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn hello_tool(
        &self,
        Parameters(req): Parameters<HelloRequest>,
    ) -> Result<String, McpToolError> {
        let trimmed = req.name.trim();
        if trimmed.is_empty() {
            return Err(McpError::EmptyGreetingName.into());
        }
        Ok(format!("Hello, {trimmed}!"))
    }

    #[tool(
        name = "app_register_dependencies",
        description = "Registers an application, version, and its versioned dependencies (default ecosystem crates.io; supports replace_existing or additive upsert).",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn app_register_dependencies_tool(
        &self,
        Parameters(req): Parameters<AppRegisterDependenciesRequest>,
    ) -> Result<Json<AppRegisterDependenciesResult>, McpToolError> {
        Ok(Json(
            software::register_application_dependencies(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "dependency_register_transitive",
        description = "Records dependencies of a crate or component itself to build multi-hop transitive dependency graphs.",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn dependency_register_transitive_tool(
        &self,
        Parameters(req): Parameters<DependencyRegisterTransitiveRequest>,
    ) -> Result<Json<DependencyRegisterTransitiveResult>, McpToolError> {
        Ok(Json(
            software::register_dependency_dependencies(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "app_browse",
        description = "Lists registered applications and their versions with optional search and pagination.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn app_browse_tool(
        &self,
        Parameters(req): Parameters<AppBrowseRequest>,
    ) -> Result<Json<Vec<AppSummary>>, McpToolError> {
        Ok(Json(software::list_applications(&self.pool, req).await?))
    }

    #[tool(
        name = "app_get_dependencies",
        description = "Traverses direct and transitive dependencies for a specific (app_name, app_version) with hop depth and paths.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn app_get_dependencies_tool(
        &self,
        Parameters(req): Parameters<AppGetDependenciesRequest>,
    ) -> Result<Json<AppDependenciesResult>, McpToolError> {
        Ok(Json(
            software::get_application_dependencies(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "dependencies_find_common",
        description = "Finds dependencies shared across two or more applications, highlighting exact matches and version fragmentation.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn dependencies_find_common_tool(
        &self,
        Parameters(req): Parameters<FindCommonDependenciesRequest>,
    ) -> Result<Json<FindCommonDependenciesResult>, McpToolError> {
        Ok(Json(
            software::find_shared_dependencies(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "app_delete",
        description = "Deletes a specific application version (or an entire application) and its outgoing dependency links.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn app_delete_tool(
        &self,
        Parameters(req): Parameters<AppDeleteRequest>,
    ) -> Result<Json<AppDeleteResult>, McpToolError> {
        Ok(Json(software::delete_application(&self.pool, req).await?))
    }

    #[tool(
        name = "deployment_register",
        description = "Registers a deployment instance for an (app_name, app_version) and optionally links it to infrastructure nodes in one call.",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn deployment_register_tool(
        &self,
        Parameters(req): Parameters<DeploymentRegisterRequest>,
    ) -> Result<Json<DeploymentRegisterResult>, McpToolError> {
        Ok(Json(topology::register_deployment(&self.pool, req).await?))
    }

    #[tool(
        name = "infra_upsert_node",
        description = "Idempotently creates or updates an infrastructure node (pod, host, cluster, zone, region, cloud_provider, network, waf, filter, firewall, load_balancer, dns, custom).",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn infra_upsert_node_tool(
        &self,
        Parameters(req): Parameters<InfraUpsertNodeRequest>,
    ) -> Result<Json<TopologyNodeRecord>, McpToolError> {
        Ok(Json(topology::upsert_infra_node(&self.pool, req).await?))
    }

    #[tool(
        name = "topology_link",
        description = "Connects two topology nodes with a typed relation and optional criticality (required/optional/redundant) or redundancy (single/active-active/active-passive).",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn topology_link_tool(
        &self,
        Parameters(req): Parameters<TopologyLinkRequest>,
    ) -> Result<Json<TopologyLinkResult>, McpToolError> {
        Ok(Json(topology::link_topology_nodes(&self.pool, req).await?))
    }

    #[tool(
        name = "topology_browse",
        description = "Lists deployment and infrastructure nodes filtered by layer, node_kind, environment, or search query.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn topology_browse_tool(
        &self,
        Parameters(req): Parameters<TopologyBrowseRequest>,
    ) -> Result<Json<Vec<TopologyNodeRecord>>, McpToolError> {
        Ok(Json(
            topology::browse_topology_nodes(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "infra_delete_node",
        description = "Deletes an infrastructure node (blocks with HasDependents if active dependents exist unless force=true).",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn infra_delete_node_tool(
        &self,
        Parameters(req): Parameters<InfraDeleteNodeRequest>,
    ) -> Result<Json<DeleteNodeResult>, McpToolError> {
        Ok(Json(topology::delete_infra_node(&self.pool, req).await?))
    }

    #[tool(
        name = "analyze_lineage",
        description = "Traces polarity-normalized dependency/provenance sources and/or dependent impact across software, infrastructure, data, processing, and event layers, flagging feedback loops.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn analyze_lineage_tool(
        &self,
        Parameters(req): Parameters<AnalyzeLineageRequest>,
    ) -> Result<Json<AnalyzeLineageResult>, McpToolError> {
        Ok(Json(lineage::trace_lineage(&self.pool, req).await?))
    }

    #[tool(
        name = "analyze_common_mode_failures",
        description = "Finds shared software, infrastructure, data-platform, API, and scheduler dependencies across applications or arbitrary target keys with provenance paths.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn analyze_common_mode_failures_tool(
        &self,
        Parameters(req): Parameters<AnalyzeCommonModeRequest>,
    ) -> Result<Json<AnalyzeCommonModeResult>, McpToolError> {
        Ok(Json(
            commonality::analyze_common_dependencies(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "analyze_blast_radius",
        description = "Simulates failure of one or more nodes across any layer and classifies impacted entities (total_outage vs degraded) using AND/OR/optional semantics, isolating on_failure handlers.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn analyze_blast_radius_tool(
        &self,
        Parameters(req): Parameters<AnalyzeBlastRadiusRequest>,
    ) -> Result<Json<AnalyzeBlastRadiusResult>, McpToolError> {
        Ok(Json(
            blast_radius::simulate_failure_blast_radius(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "analyze_spof_risks",
        description = "Ranks top single points of failure (SPOFs) and concentration risks across software, infrastructure, and enterprise data/event layers with coverage indicators.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn analyze_spof_risks_tool(
        &self,
        Parameters(req): Parameters<AnalyzeSpofRisksRequest>,
    ) -> Result<Json<AnalyzeSpofRisksResult>, McpToolError> {
        Ok(Json(spof::rank_common_mode_risks(&self.pool, req).await?))
    }

    #[tool(
        name = "dataflow_upsert_node",
        description = "Idempotently creates or updates an enterprise data asset, hosting platform, callable API/external service, processing/enrichment/action step, schedule, event, or orchestrator node.",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn dataflow_upsert_node_tool(
        &self,
        Parameters(req): Parameters<DataflowUpsertNodeRequest>,
    ) -> Result<Json<DataflowNodeRecord>, McpToolError> {
        Ok(Json(dataflow::upsert_dataflow_node(&self.pool, req).await?))
    }

    #[tool(
        name = "dataflow_link",
        description = "Creates or updates a directed data-flow, API-enrichment (CALLS), trigger/event (TRIGGERS/EMITS), hosting (STORED_IN/STREAMED_VIA/HOSTED_ON), or cross-layer bridge (EXECUTED_BY/RUNS_ON/ROUTES_THROUGH) edge.",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn dataflow_link_tool(
        &self,
        Parameters(req): Parameters<DataflowLinkRequest>,
    ) -> Result<Json<DataflowLinkResult>, McpToolError> {
        Ok(Json(dataflow::link_dataflow_nodes(&self.pool, req).await?))
    }

    #[tool(
        name = "dataflow_register_pipeline",
        description = "Transactionally upserts a complete multi-step enterprise data, API-enrichment, and event pipeline (plus bridges to existing app/deployment/infra canonical keys) in a single idempotent call.",
        annotations(
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn dataflow_register_pipeline_tool(
        &self,
        Parameters(req): Parameters<DataflowRegisterPipelineRequest>,
    ) -> Result<Json<DataflowRegisterPipelineResult>, McpToolError> {
        Ok(Json(dataflow::register_pipeline(&self.pool, req).await?))
    }

    #[tool(
        name = "dataflow_browse",
        description = "Lists enterprise data assets, hosting platforms, callable APIs, processing/enrichment/action steps, schedules, and events matching filters.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn dataflow_browse_tool(
        &self,
        Parameters(req): Parameters<DataflowBrowseRequest>,
    ) -> Result<Json<Vec<DataflowNodeRecord>>, McpToolError> {
        Ok(Json(
            dataflow::browse_dataflow_nodes(&self.pool, req).await?,
        ))
    }

    #[tool(
        name = "dataflow_delete_node",
        description = "Deletes an enterprise data, processing, or event node, blocking with HasDependents if polarity-normalized dependents exist unless force=true.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn dataflow_delete_node_tool(
        &self,
        Parameters(req): Parameters<DataflowDeleteNodeRequest>,
    ) -> Result<Json<DataflowDeleteResult>, McpToolError> {
        Ok(Json(dataflow::delete_dataflow_node(&self.pool, req).await?))
    }

    #[tool(
        name = "node_get",
        description = "Inspects a single node's metadata and immediate incoming/outgoing edges with full stored relationship attributes (criticality, redundancy, redundancy_group, trigger_condition, dependency_scope, dependency_polarity, metadata).",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn node_get_tool(
        &self,
        Parameters(req): Parameters<NodeGetRequest>,
    ) -> Result<Json<NodeGetResult>, McpToolError> {
        Ok(Json(curation::get_node_with_edges(&self.pool, req).await?))
    }

    #[tool(
        name = "edge_get",
        description = "Inspects a single directed edge identified by (source_key, relation, target_key) with all stored attributes and timestamps.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn edge_get_tool(
        &self,
        Parameters(req): Parameters<EdgeGetRequest>,
    ) -> Result<Json<EdgeDetailRecord>, McpToolError> {
        Ok(Json(curation::get_edge(&self.pool, req).await?))
    }

    #[tool(
        name = "edge_delete",
        description = "Deletes a single directed edge (source_key, relation, target_key) without deleting either endpoint node. Fails with EdgeNotFound if the edge does not exist.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn edge_delete_tool(
        &self,
        Parameters(req): Parameters<EdgeDeleteRequest>,
    ) -> Result<Json<EdgeDeleteResult>, McpToolError> {
        Ok(Json(curation::delete_edge(&self.pool, req).await?))
    }

    #[tool(
        name = "analyze_environment_coupling",
        description = "Audits environment isolation across two or more environments (e.g., dev, staging, prod), identifying shared runtime/data/API/scheduler dependencies (and optionally software crates) plus direct or transitive environment boundary crossings.",
        annotations(read_only_hint = true, idempotent_hint = true, open_world_hint = false)
    )]
    async fn analyze_environment_coupling_tool(
        &self,
        Parameters(req): Parameters<AnalyzeEnvironmentCouplingRequest>,
    ) -> Result<Json<AnalyzeEnvironmentCouplingResult>, McpToolError> {
        Ok(Json(
            env_coupling::analyze_environment_coupling(&self.pool, req).await?,
        ))
    }
}

#[tool_handler(router = self.tool_router)]
#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for DependencyGraphMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new(
            self.mcp_config.server_name.clone(),
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(self.mcp_config.instructions.clone())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(
            resources::list_resources(),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        resources::read_resource(&self.pool, &request.uri)
            .await
            .map(Into::into)
    }

    async fn on_custom_request(
        &self,
        request: rmcp::model::CustomRequest,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::CustomResult, ErrorData> {
        match request.method.as_str() {
            "initialize" | "tools/call" | "prompts/get" | "resources/read" => {
                Err(ErrorData::invalid_params(
                    format!(
                        "Invalid params for '{}': missing or malformed required fields",
                        request.method
                    ),
                    None,
                ))
            }
            _ => Err(ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                request.method,
                None,
            )),
        }
    }
}

#[cfg(test)]
pub(crate) async fn test_oneshot_request(
    server: &DependencyGraphMcpServer,
    request: rmcp::model::ClientRequest,
) -> rmcp::model::ServerJsonRpcMessage {
    let (transport, mut rx) = rmcp::transport::OneshotTransport::<RoleServer>::new(
        rmcp::model::ClientJsonRpcMessage::request(request, rmcp::model::RequestId::Number(1)),
    );
    let running = rmcp::service::serve_directly(server.clone(), transport, None);
    let msg = rx
        .recv()
        .await
        .expect("server must emit a JSON-RPC response");
    let _ = running.waiting().await;
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;
    use rmcp::model::{
        CallToolRequest, CallToolRequestParams, ClientRequest, ErrorCode, ListToolsRequest,
        ServerJsonRpcMessage, ServerResult,
    };
    use serde_json::json;
    use std::borrow::Cow;

    #[tokio::test]
    async fn test_server_handler_advertises_capabilities_tools_annotations_and_schemas() {
        let pool = test_support::test_pool().await;
        let server = DependencyGraphMcpServer::new(pool, Arc::new(McpConfig::default()));

        let info = server.get_info();
        assert_eq!(info.server_info.name, "dependency-graph-mcp");
        assert!(info.capabilities.tools.is_some());
        assert!(info.capabilities.prompts.is_some());
        assert!(info.capabilities.resources.is_some());
        assert!(info.instructions.is_some());

        let ServerJsonRpcMessage::Response(list_resp) = test_oneshot_request(
            &server,
            ClientRequest::ListToolsRequest(ListToolsRequest::default()),
        )
        .await
        else {
            panic!("expected ListToolsResponse");
        };
        let ServerResult::ListToolsResult(listed) = list_resp.result else {
            panic!("expected ListToolsResult");
        };
        assert_eq!(listed.tools.len(), 25);

        let hello = listed.tools.iter().find(|t| t.name == "hello").unwrap();
        assert_eq!(
            hello.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true)
        );

        let blast = listed
            .tools
            .iter()
            .find(|t| t.name == "analyze_blast_radius")
            .unwrap();
        assert!(
            blast.output_schema.is_some(),
            "structured object tools must auto-generate outputSchema"
        );
        assert_eq!(
            blast.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true)
        );

        for ro_tool in ["node_get", "edge_get", "analyze_environment_coupling"] {
            let tool = listed
                .tools
                .iter()
                .find(|t| t.name == ro_tool)
                .unwrap_or_else(|| panic!("missing tool {ro_tool}"));
            assert!(
                tool.output_schema.is_some(),
                "{ro_tool} must auto-generate outputSchema"
            );
            assert_eq!(
                tool.annotations.as_ref().and_then(|a| a.read_only_hint),
                Some(true)
            );
        }

        let edge_del = listed
            .tools
            .iter()
            .find(|t| t.name == "edge_delete")
            .unwrap();
        assert!(edge_del.output_schema.is_some());
        assert_eq!(
            edge_del
                .annotations
                .as_ref()
                .and_then(|a| a.destructive_hint),
            Some(true)
        );

        let del = listed
            .tools
            .iter()
            .find(|t| t.name == "app_delete")
            .unwrap();
        assert_eq!(
            del.annotations.as_ref().and_then(|a| a.destructive_hint),
            Some(true)
        );
    }

    #[tokio::test]
    async fn test_tool_handler_dispatches_hello_and_preserves_error_separation() {
        let pool = test_support::test_pool().await;
        let server = DependencyGraphMcpServer::new(pool, Arc::new(McpConfig::default()));

        // Valid hello
        let ServerJsonRpcMessage::Response(ok_msg) = test_oneshot_request(
            &server,
            ClientRequest::CallToolRequest(CallToolRequest::new(
                CallToolRequestParams::new("hello").with_arguments(
                    json!({"name": "  Antigravity  "})
                        .as_object()
                        .unwrap()
                        .clone(),
                ),
            )),
        )
        .await
        else {
            panic!("expected CallToolResponse");
        };
        let ServerResult::CallToolResult(ok_res) = ok_msg.result else {
            panic!("expected CallToolResult");
        };
        assert_eq!(ok_res.is_error, Some(false));
        assert_eq!(
            ok_res.content[0].as_text().unwrap().text,
            "Hello, Antigravity!"
        );

        // Domain validation error -> CallToolResult::error (isError: true)
        let ServerJsonRpcMessage::Response(err_msg) = test_oneshot_request(
            &server,
            ClientRequest::CallToolRequest(CallToolRequest::new(
                CallToolRequestParams::new("hello")
                    .with_arguments(json!({"name": "   "}).as_object().unwrap().clone()),
            )),
        )
        .await
        else {
            panic!("expected CallToolResponse");
        };
        let ServerResult::CallToolResult(err_res) = err_msg.result else {
            panic!("expected CallToolResult");
        };
        assert_eq!(err_res.is_error, Some(true));
        assert!(
            err_res.content[0]
                .as_text()
                .unwrap()
                .text
                .starts_with("Error: ")
        );

        // Invalid tool arguments -> CallToolResult::error (isError: true) via ToolRouter
        let ServerJsonRpcMessage::Response(bad_msg) = test_oneshot_request(
            &server,
            ClientRequest::CallToolRequest(CallToolRequest::new(
                CallToolRequestParams::new("hello")
                    .with_arguments(json!({}).as_object().unwrap().clone()),
            )),
        )
        .await
        else {
            panic!("expected CallToolResponse");
        };
        let ServerResult::CallToolResult(bad_args) = bad_msg.result else {
            panic!("expected CallToolResult");
        };
        assert_eq!(bad_args.is_error, Some(true));

        // Unknown tool -> JSON-RPC INVALID_PARAMS (-32602)
        let ServerJsonRpcMessage::Error(unknown) = test_oneshot_request(
            &server,
            ClientRequest::CallToolRequest(CallToolRequest::new(CallToolRequestParams::new(
                Cow::Borrowed("nonexistent_tool"),
            ))),
        )
        .await
        else {
            panic!("expected JSON-RPC error for unknown tool");
        };
        assert_eq!(unknown.error.code, ErrorCode::INVALID_PARAMS);
    }
}
