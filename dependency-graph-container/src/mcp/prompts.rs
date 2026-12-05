use crate::mcp::McpError;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize)]
pub struct PromptArgument {
    pub name: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptDescriptor {
    pub name: String,
    pub description: String,
    pub arguments: Vec<PromptArgument>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptMessageContent {
    #[serde(rename = "type")]
    pub content_type: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptMessage {
    pub role: String,
    pub content: PromptMessageContent,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptGetResult {
    pub description: String,
    pub messages: Vec<PromptMessage>,
}

pub fn list_prompts() -> Vec<PromptDescriptor> {
    vec![
        PromptDescriptor {
            name: "model_enterprise_pipeline".to_string(),
            description: "Guided workflow for modeling a multi-step enterprise data, API-enrichment, and event-driven pipeline and bridging it to deployments and infrastructure.".to_string(),
            arguments: vec![
                PromptArgument {
                    name: "domain".to_string(),
                    description: "Optional primary business domain namespace (e.g., billing, sales, finance).".to_string(),
                    required: false,
                },
                PromptArgument {
                    name: "environment".to_string(),
                    description: "Optional target environment (e.g., prod, staging).".to_string(),
                    required: false,
                },
            ],
        },
        PromptDescriptor {
            name: "investigate_outage_blast_radius".to_string(),
            description: "Guided incident/what-if workflow to resolve a failed component and trace total_outage vs. degraded impact, activated on_failure handlers, and provenance paths.".to_string(),
            arguments: vec![
                PromptArgument {
                    name: "failed_component".to_string(),
                    description: "Name or canonical key of the failed library, infrastructure node, storage platform, callable API, scheduler, table, or job.".to_string(),
                    required: true,
                },
                PromptArgument {
                    name: "environment".to_string(),
                    description: "Optional environment scope filter (e.g., prod).".to_string(),
                    required: false,
                },
            ],
        },
        PromptDescriptor {
            name: "audit_spof_and_common_mode_risks".to_string(),
            description: "Guided architecture review workflow to uncover shared common-mode failure risks, rank non-redundant SPOFs, and report unmodeled coverage gaps.".to_string(),
            arguments: vec![
                PromptArgument {
                    name: "environment".to_string(),
                    description: "Optional environment filter (e.g., prod).".to_string(),
                    required: false,
                },
                PromptArgument {
                    name: "domain".to_string(),
                    description: "Optional enterprise domain filter (e.g., billing, finance).".to_string(),
                    required: false,
                },
                PromptArgument {
                    name: "targets".to_string(),
                    description: "Optional comma-separated list of application names or canonical keys to compare directly.".to_string(),
                    required: false,
                },
            ],
        },
        PromptDescriptor {
            name: "register_application_and_topology".to_string(),
            description: "Guided workflow to register an application's versioned dependencies (e.g., Cargo.toml crates) and link its deployments to shared infrastructure topology.".to_string(),
            arguments: vec![
                PromptArgument {
                    name: "app_name".to_string(),
                    description: "Application name to register.".to_string(),
                    required: true,
                },
                PromptArgument {
                    name: "app_version".to_string(),
                    description: "Optional application version (e.g., 0.1.0).".to_string(),
                    required: false,
                },
                PromptArgument {
                    name: "environment".to_string(),
                    description: "Optional deployment environment (e.g., prod, staging).".to_string(),
                    required: false,
                },
            ],
        },
    ]
}

fn opt_arg<'a>(arguments: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn require_arg<'a>(
    prompt: &str,
    arguments: &'a Map<String, Value>,
    key: &str,
) -> Result<&'a str, McpError> {
    opt_arg(arguments, key).ok_or_else(|| McpError::MissingPromptArgument {
        prompt: prompt.to_string(),
        argument: key.to_string(),
    })
}

pub fn get_prompt(name: &str, arguments: &Map<String, Value>) -> Result<PromptGetResult, McpError> {
    match name {
        "model_enterprise_pipeline" => {
            let domain =
                opt_arg(arguments, "domain").unwrap_or("unspecified (ask or infer per node)");
            let environment = opt_arg(arguments, "environment").unwrap_or("prod");
            let text = format!(
                "You are modeling an enterprise data, API-enrichment, and event-driven pipeline in Dependency Graph MCP.\n\
                 Target domain: {domain}\n\
                 Target environment: {environment}\n\n\
                 Follow these steps:\n\
                 1. Consult `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy` (and `depgraph://docs/examples/enterprise-pipeline` if you need a template).\n\
                 2. Browse existing nodes first (`dataflow_browse`, `topology_browse`, `app_browse`) so shared SFTP servers, object stores, Kafka brokers, schedulers, APIs, deployments, and firewalls are reused instead of duplicated.\n\
                 3. Separate logical data assets (`table`, `report`, `file_drop`, `record_stream`, `topic`) from hosting platforms (`sftp_server`, `object_store`, `message_broker`, `database`) via `STORED_IN` / `STREAMED_VIA`.\n\
                 4. Model processing & action steps (`batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `action`, `notification`) with optional `operations` tags and `delivery_mode`.\n\
                 5. For API-driven enrichment steps, use `CALLS` to `api_endpoint` / `external_service` (or existing `deployment:*`) with explicit `criticality` (`required` for AND-blocking lookups, `optional` for graceful degradation, `redundant` for primary/fallback failover).\n\
                 6. Model timed schedules (`schedule`/`timer` -> `HOSTED_ON` `scheduler`) and action-triggered events (`EMITS` / `TRIGGERS`), marking error/alert paths with `trigger_condition: \"on_failure\"`.\n\
                 7. Persist the pipeline transactionally in one call via `dataflow_register_pipeline` using local aliases and canonical keys for cross-layer bridges (`EXECUTED_BY`, `RUNS_ON`, `ROUTES_THROUGH`), then verify with `analyze_lineage`."
            );
            Ok(PromptGetResult {
                description:
                    "Guided enterprise data, API-enrichment, and event pipeline modeling workflow."
                        .to_string(),
                messages: vec![PromptMessage {
                    role: "user".to_string(),
                    content: PromptMessageContent {
                        content_type: "text".to_string(),
                        text,
                    },
                }],
            })
        }
        "investigate_outage_blast_radius" => {
            let failed_component = require_arg(name, arguments, "failed_component")?;
            let env_clause = match opt_arg(arguments, "environment") {
                Some(env) => format!("Scope analysis to environment '{env}'."),
                None => {
                    "Analyze across all environments unless the user narrows scope.".to_string()
                }
            };
            let text = format!(
                "Investigate the blast radius if `{failed_component}` fails.\n\
                 {env_clause}\n\n\
                 Follow these steps:\n\
                 1. If `{failed_component}` is not already a canonical key, resolve its exact `canonical_key` using `dataflow_browse`, `topology_browse`, or `app_browse`.\n\
                 2. Run `analyze_blast_radius` with `failed_node_keys: [\"<canonical_key>\"]` and inspect `analyze_lineage` (direction: `dependents`) for full reachability.\n\
                 3. Present findings separated into:\n\
                    - **Total Outage** (`total_outage`: broken required/AND dependencies, broken joins, failed required enrichment APIs, or exhausted redundant groups)\n\
                    - **Degraded** (`degraded`: surviving redundant AZ/failover paths or failed optional enrichment lookups)\n\
                    - **Activated Failure Handlers** (`activated_failure_handlers`: `on_failure` alerting/remediation actions that fire rather than break)\n\
                    - **Feedback Loops** (`feedback_loops`, if any)\n\
                 4. Cite exact provenance paths explaining why each application, report, stream, or triggered action is affected."
            );
            Ok(PromptGetResult {
                description: format!(
                    "Blast-radius investigation workflow for '{failed_component}'."
                ),
                messages: vec![PromptMessage {
                    role: "user".to_string(),
                    content: PromptMessageContent {
                        content_type: "text".to_string(),
                        text,
                    },
                }],
            })
        }
        "audit_spof_and_common_mode_risks" => {
            let env_line = opt_arg(arguments, "environment").unwrap_or("all");
            let domain_line = opt_arg(arguments, "domain").unwrap_or("all");
            let targets_line =
                opt_arg(arguments, "targets").unwrap_or("all registered applications/targets");
            let text = format!(
                "Run a cross-layer common-mode failure and single-point-of-failure (SPOF) audit.\n\
                 Environment: {env_line}\n\
                 Domain: {domain_line}\n\
                 Targets: {targets_line}\n\n\
                 Follow these steps:\n\
                 1. Read `depgraph://graph/summary` to understand current inventory across layers and domains.\n\
                 2. Run `analyze_spof_risks` (applying environment/domain filters if specified) to rank the highest-concentration non-redundant bottlenecks across crates, infrastructure (WAF/DNS/AZ/firewalls), storage/streaming platforms (SFTP/S3/Kafka), callable APIs, and schedulers.\n\
                 3. Run `analyze_common_mode_failures` on the target applications or data/action keys to retrieve concrete shared provenance paths.\n\
                 4. Explicitly report coverage gaps from `coverage.apps_without_deployments` and `coverage.data_nodes_without_runtime_or_infra_bridge` so unmodeled layers are never mistaken for zero risk.\n\
                 5. Summarize top risks with concrete mitigation recommendations (e.g., active-active redundancy, failover APIs, or decoupling shared schedulers)."
            );
            Ok(PromptGetResult {
                description: "Cross-layer common-mode failure and SPOF audit workflow.".to_string(),
                messages: vec![PromptMessage {
                    role: "user".to_string(),
                    content: PromptMessageContent {
                        content_type: "text".to_string(),
                        text,
                    },
                }],
            })
        }
        "register_application_and_topology" => {
            let app_name = require_arg(name, arguments, "app_name")?;
            let app_version = opt_arg(arguments, "app_version").unwrap_or("<specify version>");
            let environment = opt_arg(arguments, "environment").unwrap_or("prod");
            let text = format!(
                "Register application `{app_name}` (version `{app_version}`) and its deployment topology in environment `{environment}`.\n\n\
                 Follow these steps:\n\
                 1. Register direct software dependencies via `app_register_dependencies` (default ecosystem `crates.io`; specify `ecosystem` for `npm`, `pypi`, `go`, or `internal-service`) and any known transitive dependencies via `dependency_register_transitive`.\n\
                 2. Call `topology_browse` first to reuse existing shared clusters, availability zones, regions, WAFs, firewalls, load balancers, and DNS nodes.\n\
                 3. Register each deployment instance with `deployment_register` and connect multi-hop infrastructure hierarchy edges via `topology_link` (setting `redundancy` / `criticality` accurately).\n\
                 4. Verify the connected graph with `app_get_dependencies` and `analyze_lineage` on `app:{app_name}`."
            );
            Ok(PromptGetResult {
                description: format!(
                    "Application and deployment topology registration workflow for '{app_name}'."
                ),
                messages: vec![PromptMessage {
                    role: "user".to_string(),
                    content: PromptMessageContent {
                        content_type: "text".to_string(),
                        text,
                    },
                }],
            })
        }
        unknown => Err(McpError::PromptNotFound(unknown.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_list_prompts_returns_all_four_prompts() {
        let prompts = list_prompts();
        assert_eq!(prompts.len(), 4);
        let names: Vec<&str> = prompts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "model_enterprise_pipeline",
                "investigate_outage_blast_radius",
                "audit_spof_and_common_mode_risks",
                "register_application_and_topology",
            ]
        );
    }

    #[test]
    fn test_get_prompt_renders_arguments_and_validates_required_fields() {
        let mut args = Map::new();
        args.insert("domain".to_string(), json!("billing"));
        args.insert("environment".to_string(), json!("prod"));
        let res = get_prompt("model_enterprise_pipeline", &args).unwrap();
        assert_eq!(res.messages.len(), 1);
        assert!(res.messages[0].content.text.contains("billing"));
        assert!(
            res.messages[0]
                .content
                .text
                .contains("dataflow_register_pipeline")
        );

        // Missing required argument fails cleanly
        let empty = Map::new();
        assert!(matches!(
            get_prompt("investigate_outage_blast_radius", &empty),
            Err(McpError::MissingPromptArgument { .. })
        ));
        assert!(matches!(
            get_prompt("register_application_and_topology", &empty),
            Err(McpError::MissingPromptArgument { .. })
        ));

        // Providing required argument succeeds
        let mut blast_args = Map::new();
        blast_args.insert("failed_component".to_string(), json!("sftp-partner-eu"));
        let blast_prompt = get_prompt("investigate_outage_blast_radius", &blast_args).unwrap();
        assert!(
            blast_prompt.messages[0]
                .content
                .text
                .contains("sftp-partner-eu")
        );

        // Unknown prompt fails
        assert!(matches!(
            get_prompt("does_not_exist", &empty),
            Err(McpError::PromptNotFound(_))
        ));
    }
}
