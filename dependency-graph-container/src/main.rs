pub mod analysis;
mod cli;
mod config;
mod db;
pub mod graph;
mod hams_tools;
pub mod logging;
pub mod mcp;
mod routes;
mod state;

use clap::Parser;
use cli::{Cli, Commands, version_string};
use config::AppConfig;
use hams_tools::HamsHarness;
use state::AppState;
use std::net::{IpAddr, SocketAddr};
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

async fn run() -> Result<(), BootError> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Version => {
            println!("{}", version_string());
            Ok(())
        }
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
