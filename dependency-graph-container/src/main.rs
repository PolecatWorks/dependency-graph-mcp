pub mod analysis;
mod cli;
mod config;
mod db;
pub mod graph;
mod hams_tools;
pub mod logging;
pub mod mcp;
mod routes;
pub mod scenario;
mod state;

use clap::Parser;
use cli::{Cli, Commands, ScenarioAction, version_string};
use config::AppConfig;
use hams_tools::HamsHarness;
use scenario::{
    assertions::{ScenarioAssertionsFile, evaluate_assertions_over_http},
    error::ScenarioError,
    model::ScenarioDocument,
    prompts::generate_prompt_pack,
    snapshot::{SnapshotDiffResult, SnapshotImportResult},
};
use state::AppState;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

#[derive(Debug, Error)]
enum BootError {
    #[error("Failed to load configuration: {0}")]
    ConfigLoad(#[from] Box<figment::Error>),
    #[error("Configuration validation failed: {0}")]
    ConfigValidation(#[from] config::ConfigError),
    #[error("Logging initialization failed: {0}")]
    Logging(#[from] logging::LoggingError),
    #[error("Database initialization failed: {0}")]
    Database(#[from] db::DatabaseError),
    #[error("HaMS sidecar failed: {0}")]
    Hams(#[from] hams_tools::HamsError),
    #[error("Scenario command failed: {0}")]
    Scenario(#[from] ScenarioError),
    #[error("Scenario validation failed (see scorecard above)")]
    ScenarioValidationFailed,
    #[error("HTTP listener bind/serve failed: {0}")]
    Io(#[from] std::io::Error),
}

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        error!("{err}");
        eprintln!("{err}");
        process::exit(1);
    }
}

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("json") => "application/json",
        _ => "application/yaml",
    }
}

async fn run_scenario_command(action: ScenarioAction) -> Result<(), BootError> {
    match action {
        ScenarioAction::GeneratePrompts(args) => {
            let env_raw = std::fs::read_to_string(&args.scenario)?;
            let doc: ScenarioDocument =
                serde_yaml::from_str(&env_raw).map_err(ScenarioError::from)?;
            let assertions = match args.assertions {
                Some(ref p) => {
                    let raw = std::fs::read_to_string(p)?;
                    Some(ScenarioAssertionsFile::parse_yaml(&raw)?)
                }
                None => None,
            };
            let markdown = generate_prompt_pack(&doc, assertions.as_ref());
            if let Some(out_path) = args.output {
                if let Some(parent) = out_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&out_path, markdown)?;
                println!("Generated prompt pack: {}", out_path.display());
            } else {
                print!("{markdown}");
            }
            Ok(())
        }
        ScenarioAction::Import(args) => {
            let raw = std::fs::read_to_string(&args.file)?;
            let ct = content_type_for_path(&args.file);
            let url = format!(
                "{}/snapshot/import?replace={}",
                args.url.trim_end_matches('/'),
                args.replace
            );
            let client = reqwest::Client::new();
            let resp = client
                .post(&url)
                .header("content-type", ct)
                .header("accept", "application/json")
                .body(raw)
                .send()
                .await
                .map_err(ScenarioError::from)?;
            let status = resp.status();
            let body = resp.text().await.map_err(ScenarioError::from)?;
            if !status.is_success() {
                return Err(ScenarioError::RemoteApi {
                    status: status.as_u16(),
                    body,
                }
                .into());
            }
            let res: SnapshotImportResult =
                serde_json::from_str(&body).map_err(ScenarioError::from)?;
            println!(
                "Imported ({}, replace={}): {} nodes, {} edges upserted",
                res.mode, res.replaced_existing, res.nodes_upserted, res.edges_upserted
            );
            Ok(())
        }
        ScenarioAction::Export(args) => {
            let mut url = format!(
                "{}/snapshot?format={}",
                args.url.trim_end_matches('/'),
                args.format.trim().to_lowercase()
            );
            if let Some(ref e) = args.environment {
                url.push_str(&format!("&environment={e}"));
            }
            if let Some(ref l) = args.layer {
                url.push_str(&format!("&layer={l}"));
            }
            if let Some(ref d) = args.domain {
                url.push_str(&format!("&domain={d}"));
            }
            let client = reqwest::Client::new();
            let resp = client.get(&url).send().await.map_err(ScenarioError::from)?;
            let status = resp.status();
            let body = resp.text().await.map_err(ScenarioError::from)?;
            if !status.is_success() {
                return Err(ScenarioError::RemoteApi {
                    status: status.as_u16(),
                    body,
                }
                .into());
            }
            if let Some(out_path) = args.output {
                if let Some(parent) = out_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&out_path, body)?;
                println!("Exported snapshot to {}", out_path.display());
            } else {
                print!("{body}");
            }
            Ok(())
        }
        ScenarioAction::Check(args) => {
            let client = reqwest::Client::new();
            let mut all_passed = true;

            // Layer 1: Structural Snapshot Diff
            if !args.behavioral_only {
                let raw = std::fs::read_to_string(&args.scenario)?;
                let ct = content_type_for_path(&args.scenario);
                let diff_url = format!("{}/snapshot/diff", args.url.trim_end_matches('/'));
                let resp = client
                    .post(&diff_url)
                    .header("content-type", ct)
                    .header("accept", "application/json")
                    .body(raw)
                    .send()
                    .await
                    .map_err(ScenarioError::from)?;
                let status = resp.status();
                let body = resp.text().await.map_err(ScenarioError::from)?;
                if !status.is_success() {
                    return Err(ScenarioError::RemoteApi {
                        status: status.as_u16(),
                        body,
                    }
                    .into());
                }
                let diff: SnapshotDiffResult =
                    serde_json::from_str(&body).map_err(ScenarioError::from)?;
                if diff.matches {
                    println!(
                        "[PASS] Layer 1 (Structural Diff): {}/{} nodes, {}/{} edges exact match",
                        diff.actual_node_count,
                        diff.expected_node_count,
                        diff.actual_edge_count,
                        diff.expected_edge_count
                    );
                } else {
                    all_passed = false;
                    println!(
                        "[FAIL] Layer 1 (Structural Diff): nodes {}/{}, edges {}/{}",
                        diff.actual_node_count,
                        diff.expected_node_count,
                        diff.actual_edge_count,
                        diff.expected_edge_count
                    );
                    if !diff.missing_nodes.is_empty() {
                        println!(
                            "  Missing nodes ({}): {:?}",
                            diff.missing_nodes.len(),
                            diff.missing_nodes
                        );
                    }
                    if !diff.extra_nodes.is_empty() {
                        println!(
                            "  Extra nodes ({}): {:?}",
                            diff.extra_nodes.len(),
                            diff.extra_nodes
                        );
                    }
                    if !diff.node_attribute_mismatches.is_empty() {
                        println!(
                            "  Node attribute mismatches: {:?}",
                            diff.node_attribute_mismatches
                        );
                    }
                    if !diff.missing_edges.is_empty() {
                        println!(
                            "  Missing edges ({}): {:?}",
                            diff.missing_edges.len(),
                            diff.missing_edges
                        );
                    }
                    if !diff.extra_edges.is_empty() {
                        println!(
                            "  Extra edges ({}): {:?}",
                            diff.extra_edges.len(),
                            diff.extra_edges
                        );
                    }
                    if !diff.reversed_edges.is_empty() {
                        println!(
                            "  Reversed edges ({}): {:?}",
                            diff.reversed_edges.len(),
                            diff.reversed_edges
                        );
                    }
                    if !diff.edge_attribute_mismatches.is_empty() {
                        println!(
                            "  Edge attribute mismatches: {:?}",
                            diff.edge_attribute_mismatches
                        );
                    }
                }
            }

            // Layer 2: Behavioral Analytical Assertions
            if !args.structural_only
                && let Some(ref assert_path) = args.assertions
            {
                let assert_raw = std::fs::read_to_string(assert_path)?;
                let assertions = ScenarioAssertionsFile::parse_yaml(&assert_raw)?;
                let report = evaluate_assertions_over_http(&client, &args.url, &assertions).await?;
                if report.passed {
                    println!(
                        "[PASS] Layer 2 (Behavioral Assertions): {}/{} passed",
                        report.passed_count, report.total
                    );
                } else {
                    all_passed = false;
                    println!(
                        "[FAIL] Layer 2 (Behavioral Assertions): {}/{} passed, {} failed",
                        report.passed_count, report.total, report.failed_count
                    );
                }
                for outcome in &report.outcomes {
                    let tag = if outcome.passed { "PASS" } else { "FAIL" };
                    println!("  [{tag}] {}: {}", outcome.category, outcome.name);
                    for fail in &outcome.failures {
                        println!("         - {fail}");
                    }
                }
            } else if args.behavioral_only && args.assertions.is_none() {
                return Err(ScenarioError::InvalidScenario(
                    "--behavioral-only requires --assertions <FILE>".to_string(),
                )
                .into());
            }

            if all_passed {
                Ok(())
            } else {
                Err(BootError::ScenarioValidationFailed)
            }
        }
    }
}

async fn run() -> Result<(), BootError> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Version => {
            println!("{}", version_string());
            Ok(())
        }
        Commands::Scenario(args) => run_scenario_command(args.action).await,
        Commands::Serve(args) => {
            // 1. Load & validate configuration (fail-fast)
            let config =
                AppConfig::load(&args.config, args.secrets_dir.as_deref()).map_err(Box::new)?;
            config.validate()?;

            // 2. Initialize tracing
            let filter_directive = config.logging.filter_directive();
            let filter = config.logging.build_env_filter()?;
            tracing_subscriber::fmt().with_env_filter(filter).init();

            info!(
                "Configuration loaded (host={}, port={}, api_prefix={}, log_filter={})",
                config.server_host, config.server_port, config.api_prefix, filter_directive
            );

            // 3. Connect PostgreSQL & execute embedded migrations
            let pool = db::init_db(&config.database, args.secrets_dir.as_deref()).await?;
            info!("PostgreSQL connected and migrations applied");

            // 4. Build AppState, Axum Router, and bind TCP listener
            let host_ip: IpAddr = config
                .server_host
                .parse()
                .expect("server_host already validated as IpAddr");
            let bind_addr = SocketAddr::new(host_ip, config.server_port);
            let hams_config = config.hams.clone();
            let ct = CancellationToken::new();

            let state = AppState::new(pool.clone(), config, ct.clone());
            let router = routes::build_router(state);
            let listener = TcpListener::bind(bind_addr).await?;
            info!("Primary Axum HTTP listener bound on http://{bind_addr}");

            // 5. Start HaMS sidecar (:8079) with graceful shutdown token
            let mut hams = HamsHarness::start(hams_config, pool, ct.clone()).await?;
            info!("HaMS health sidecar started");

            // 6. Serve Axum until shutdown signal or /hams/shutdown
            let ct_signal = ct.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    info!("Received Ctrl-C signal, initiating graceful shutdown");
                    ct_signal.cancel();
                }
            });

            axum::serve(listener, router)
                .with_graceful_shutdown(ct.cancelled_owned())
                .await?;

            if let Err(err) = hams.stop().await {
                error!("Error stopping HaMS sidecar: {err}");
            }
            info!("Server shutdown complete");
            Ok(())
        }
    }
}
