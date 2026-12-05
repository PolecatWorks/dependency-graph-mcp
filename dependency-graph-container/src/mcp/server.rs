use crate::analysis::{
    blast_radius::{self, AnalyzeBlastRadiusRequest},
    commonality::{self, AnalyzeCommonModeRequest},
    lineage::{self, AnalyzeLineageRequest},
    spof::{self, AnalyzeSpofRisksRequest},
};
use crate::graph::{
    dataflow::{
        self, DataflowBrowseRequest, DataflowDeleteNodeRequest, DataflowLinkRequest,
        DataflowRegisterPipelineRequest, DataflowUpsertNodeRequest,
    },
    software::{
        self, AppBrowseRequest, AppDeleteRequest, AppGetDependenciesRequest,
        AppRegisterDependenciesRequest, DependencyRegisterTransitiveRequest,
        FindCommonDependenciesRequest,
    },
    topology::{
        self, DeploymentRegisterRequest, InfraDeleteNodeRequest, InfraUpsertNodeRequest,
        TopologyBrowseRequest, TopologyLinkRequest,
    },
};
use crate::mcp::McpError;
use rmcp::{
    handler::server::{tool::ToolRouter, wrapper::Parameters},
    model::Tool,
    schemars, tool, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HelloRequest {
    /// Name to greet for MCP connectivity smoke testing.
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct HelloResponse {
    pub greeting: String,
}

#[derive(Clone)]
pub struct DependencyGraphMcpServer {
    pool: PgPool,
    tool_router: ToolRouter<Self>,
}

fn serialize_tool_output<T: Serialize>(result: Result<T, McpError>) -> String {
    match result {
        Ok(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|e| format!("Error: {e}")),
        Err(err) => format!("Error: {err}"),
    }
}

#[tool_router]
impl DependencyGraphMcpServer {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            tool_router: Self::tool_router(),
        }
    }

    pub fn list_tools(&self) -> Vec<Tool> {
        self.tool_router.list_all()
    }

    #[tool(
        name = "hello",
        description = "Connectivity smoke test that greets the supplied name."
    )]
    async fn hello_tool(&self, Parameters(req): Parameters<HelloRequest>) -> String {
        match self.execute_hello(req) {
            Ok(resp) => resp.greeting,
            Err(err) => format!("Error: {err}"),
        }
    }

    #[tool(
        name = "app_register_dependencies",
        description = "Registers an application, version, and its versioned dependencies (default ecosystem crates.io; supports replace_existing or additive upsert)."
    )]
    async fn app_register_dependencies_tool(
        &self,
        Parameters(req): Parameters<AppRegisterDependenciesRequest>,
    ) -> String {
        serialize_tool_output(
            software::register_application_dependencies(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dependency_register_transitive",
        description = "Records dependencies of a crate or component itself to build multi-hop transitive dependency graphs."
    )]
    async fn dependency_register_transitive_tool(
        &self,
        Parameters(req): Parameters<DependencyRegisterTransitiveRequest>,
    ) -> String {
        serialize_tool_output(
            software::register_dependency_dependencies(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "app_browse",
        description = "Lists registered applications and their versions with optional search and pagination."
    )]
    async fn app_browse_tool(&self, Parameters(req): Parameters<AppBrowseRequest>) -> String {
        serialize_tool_output(
            software::list_applications(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "app_get_dependencies",
        description = "Traverses direct and transitive dependencies for a specific (app_name, app_version) with hop depth and paths."
    )]
    async fn app_get_dependencies_tool(
        &self,
        Parameters(req): Parameters<AppGetDependenciesRequest>,
    ) -> String {
        serialize_tool_output(
            software::get_application_dependencies(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dependencies_find_common",
        description = "Finds dependencies shared across two or more applications, highlighting exact matches and version fragmentation."
    )]
    async fn dependencies_find_common_tool(
        &self,
        Parameters(req): Parameters<FindCommonDependenciesRequest>,
    ) -> String {
        serialize_tool_output(
            software::find_shared_dependencies(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "app_delete",
        description = "Deletes a specific application version (or an entire application) and its outgoing dependency links."
    )]
    async fn app_delete_tool(&self, Parameters(req): Parameters<AppDeleteRequest>) -> String {
        serialize_tool_output(
            software::delete_application(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "deployment_register",
        description = "Registers a deployment instance for an (app_name, app_version) and optionally links it to infrastructure nodes in one call."
    )]
    async fn deployment_register_tool(
        &self,
        Parameters(req): Parameters<DeploymentRegisterRequest>,
    ) -> String {
        serialize_tool_output(
            topology::register_deployment(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "infra_upsert_node",
        description = "Idempotently creates or updates an infrastructure node (pod, host, cluster, zone, region, cloud_provider, network, waf, filter, firewall, load_balancer, dns, custom)."
    )]
    async fn infra_upsert_node_tool(
        &self,
        Parameters(req): Parameters<InfraUpsertNodeRequest>,
    ) -> String {
        serialize_tool_output(
            topology::upsert_infra_node(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "topology_link",
        description = "Connects two topology nodes with a typed relation and optional criticality (required/optional/redundant) or redundancy (single/active-active/active-passive)."
    )]
    async fn topology_link_tool(&self, Parameters(req): Parameters<TopologyLinkRequest>) -> String {
        serialize_tool_output(
            topology::link_topology_nodes(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "topology_browse",
        description = "Lists deployment and infrastructure nodes filtered by layer, node_kind, environment, or search query."
    )]
    async fn topology_browse_tool(
        &self,
        Parameters(req): Parameters<TopologyBrowseRequest>,
    ) -> String {
        serialize_tool_output(
            topology::browse_topology_nodes(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "infra_delete_node",
        description = "Deletes an infrastructure node (blocks with HasDependents if active dependents exist unless force=true)."
    )]
    async fn infra_delete_node_tool(
        &self,
        Parameters(req): Parameters<InfraDeleteNodeRequest>,
    ) -> String {
        serialize_tool_output(
            topology::delete_infra_node(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "analyze_lineage",
        description = "Traces polarity-normalized dependency/provenance sources and/or dependent impact across software, infrastructure, data, processing, and event layers, flagging feedback loops."
    )]
    async fn analyze_lineage_tool(
        &self,
        Parameters(req): Parameters<AnalyzeLineageRequest>,
    ) -> String {
        serialize_tool_output(
            lineage::trace_lineage(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "analyze_common_mode_failures",
        description = "Finds shared software, infrastructure, data-platform, API, and scheduler dependencies across applications or arbitrary target keys with provenance paths."
    )]
    async fn analyze_common_mode_failures_tool(
        &self,
        Parameters(req): Parameters<AnalyzeCommonModeRequest>,
    ) -> String {
        serialize_tool_output(
            commonality::analyze_common_dependencies(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "analyze_blast_radius",
        description = "Simulates failure of one or more nodes across any layer and classifies impacted entities (total_outage vs degraded) using AND/OR/optional semantics, isolating on_failure handlers."
    )]
    async fn analyze_blast_radius_tool(
        &self,
        Parameters(req): Parameters<AnalyzeBlastRadiusRequest>,
    ) -> String {
        serialize_tool_output(
            blast_radius::simulate_failure_blast_radius(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "analyze_spof_risks",
        description = "Ranks top single points of failure (SPOFs) and concentration risks across software, infrastructure, and enterprise data/event layers with coverage indicators."
    )]
    async fn analyze_spof_risks_tool(
        &self,
        Parameters(req): Parameters<AnalyzeSpofRisksRequest>,
    ) -> String {
        serialize_tool_output(
            spof::rank_common_mode_risks(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dataflow_upsert_node",
        description = "Idempotently creates or updates an enterprise data asset, hosting platform, callable API/external service, processing/enrichment/action step, schedule, event, or orchestrator node."
    )]
    async fn dataflow_upsert_node_tool(
        &self,
        Parameters(req): Parameters<DataflowUpsertNodeRequest>,
    ) -> String {
        serialize_tool_output(
            dataflow::upsert_dataflow_node(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dataflow_link",
        description = "Creates or updates a directed data-flow, API-enrichment (CALLS), trigger/event (TRIGGERS/EMITS), hosting (STORED_IN/STREAMED_VIA/HOSTED_ON), or cross-layer bridge (EXECUTED_BY/RUNS_ON/ROUTES_THROUGH) edge."
    )]
    async fn dataflow_link_tool(&self, Parameters(req): Parameters<DataflowLinkRequest>) -> String {
        serialize_tool_output(
            dataflow::link_dataflow_nodes(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dataflow_register_pipeline",
        description = "Transactionally upserts a complete multi-step enterprise data, API-enrichment, and event pipeline (plus bridges to existing app/deployment/infra canonical keys) in a single idempotent call."
    )]
    async fn dataflow_register_pipeline_tool(
        &self,
        Parameters(req): Parameters<DataflowRegisterPipelineRequest>,
    ) -> String {
        serialize_tool_output(
            dataflow::register_pipeline(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dataflow_browse",
        description = "Lists enterprise data assets, hosting platforms, callable APIs, processing/enrichment/action steps, schedules, and events matching filters."
    )]
    async fn dataflow_browse_tool(
        &self,
        Parameters(req): Parameters<DataflowBrowseRequest>,
    ) -> String {
        serialize_tool_output(
            dataflow::browse_dataflow_nodes(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    #[tool(
        name = "dataflow_delete_node",
        description = "Deletes an enterprise data, processing, or event node, blocking with HasDependents if polarity-normalized dependents exist unless force=true."
    )]
    async fn dataflow_delete_node_tool(
        &self,
        Parameters(req): Parameters<DataflowDeleteNodeRequest>,
    ) -> String {
        serialize_tool_output(
            dataflow::delete_dataflow_node(&self.pool, req)
                .await
                .map_err(McpError::from),
        )
    }

    fn execute_hello(&self, req: HelloRequest) -> Result<HelloResponse, McpError> {
        let trimmed = req.name.trim();
        if trimmed.is_empty() {
            return Err(McpError::EmptyGreetingName);
        }
        Ok(HelloResponse {
            greeting: format!("Hello, {trimmed}!"),
        })
    }

    pub async fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        match name {
            "hello" => {
                let req: HelloRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                let resp = self.execute_hello(req)?;
                Ok(json!(resp.greeting))
            }
            "app_register_dependencies" => {
                let req: AppRegisterDependenciesRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::register_application_dependencies(&self.pool, req).await?,
                )?)
            }
            "dependency_register_transitive" => {
                let req: DependencyRegisterTransitiveRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::register_dependency_dependencies(&self.pool, req).await?,
                )?)
            }
            "app_browse" => {
                let req: AppBrowseRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::list_applications(&self.pool, req).await?,
                )?)
            }
            "app_get_dependencies" => {
                let req: AppGetDependenciesRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::get_application_dependencies(&self.pool, req).await?,
                )?)
            }
            "dependencies_find_common" => {
                let req: FindCommonDependenciesRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::find_shared_dependencies(&self.pool, req).await?,
                )?)
            }
            "app_delete" => {
                let req: AppDeleteRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    software::delete_application(&self.pool, req).await?,
                )?)
            }
            "deployment_register" => {
                let req: DeploymentRegisterRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    topology::register_deployment(&self.pool, req).await?,
                )?)
            }
            "infra_upsert_node" => {
                let req: InfraUpsertNodeRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    topology::upsert_infra_node(&self.pool, req).await?,
                )?)
            }
            "topology_link" => {
                let req: TopologyLinkRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    topology::link_topology_nodes(&self.pool, req).await?,
                )?)
            }
            "topology_browse" => {
                let req: TopologyBrowseRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    topology::browse_topology_nodes(&self.pool, req).await?,
                )?)
            }
            "infra_delete_node" => {
                let req: InfraDeleteNodeRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    topology::delete_infra_node(&self.pool, req).await?,
                )?)
            }
            "analyze_lineage" => {
                let req: AnalyzeLineageRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    lineage::trace_lineage(&self.pool, req).await?,
                )?)
            }
            "analyze_common_mode_failures" => {
                let req: AnalyzeCommonModeRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    commonality::analyze_common_dependencies(&self.pool, req).await?,
                )?)
            }
            "analyze_blast_radius" => {
                let req: AnalyzeBlastRadiusRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    blast_radius::simulate_failure_blast_radius(&self.pool, req).await?,
                )?)
            }
            "analyze_spof_risks" => {
                let req: AnalyzeSpofRisksRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    spof::rank_common_mode_risks(&self.pool, req).await?,
                )?)
            }
            "dataflow_upsert_node" => {
                let req: DataflowUpsertNodeRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    dataflow::upsert_dataflow_node(&self.pool, req).await?,
                )?)
            }
            "dataflow_link" => {
                let req: DataflowLinkRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    dataflow::link_dataflow_nodes(&self.pool, req).await?,
                )?)
            }
            "dataflow_register_pipeline" => {
                let req: DataflowRegisterPipelineRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    dataflow::register_pipeline(&self.pool, req).await?,
                )?)
            }
            "dataflow_browse" => {
                let req: DataflowBrowseRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    dataflow::browse_dataflow_nodes(&self.pool, req).await?,
                )?)
            }
            "dataflow_delete_node" => {
                let req: DataflowDeleteNodeRequest = serde_json::from_value(arguments)
                    .map_err(|err| McpError::InvalidArguments(err.to_string()))?;
                Ok(serde_json::to_value(
                    dataflow::delete_dataflow_node(&self.pool, req).await?,
                )?)
            }
            unknown => Err(McpError::ToolNotFound(unknown.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;

    #[tokio::test]
    async fn test_all_21_mcp_tools_registered_with_valid_schemas() {
        let pool = test_support::test_pool().await;
        let server = DependencyGraphMcpServer::new(pool);
        let tools = server.list_tools();
        assert_eq!(tools.len(), 21);

        let names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
        for expected in [
            "hello",
            "app_register_dependencies",
            "dependency_register_transitive",
            "app_browse",
            "app_get_dependencies",
            "dependencies_find_common",
            "app_delete",
            "deployment_register",
            "infra_upsert_node",
            "topology_link",
            "topology_browse",
            "infra_delete_node",
            "analyze_lineage",
            "analyze_common_mode_failures",
            "analyze_blast_radius",
            "analyze_spof_risks",
            "dataflow_upsert_node",
            "dataflow_link",
            "dataflow_register_pipeline",
            "dataflow_browse",
            "dataflow_delete_node",
        ] {
            assert!(names.contains(&expected), "Missing MCP tool '{expected}'");
        }

        for tool in &tools {
            let schema = serde_json::to_value(&tool.input_schema).unwrap();
            assert_eq!(
                schema["type"], "object",
                "Tool '{}' schema must be object",
                tool.name
            );
        }
    }
}
