mod cli;
mod config;
mod db;
pub mod logging;
pub mod mcp;

use clap::Parser;
use cli::{Cli, Commands, version_string};
use config::AppConfig;
use std::process;
use thiserror::Error;
use tracing::{error, info};

#[derive(Debug, Error)]
enum BootError {
    #[error("Failed to load configuration: {0}")]
    ConfigLoad(#[from] Box<figment::Error>),
    #[error("Configuration validation failed: {0}")]
    ConfigValidation(#[from] config::ConfigError),
    #[error("Logging initialization failed: {0}")]
    Logging(#[from] logging::LoggingError),
}

fn main() {
    if let Err(err) = run() {
        error!("{err}");
        eprintln!("{err}");
        process::exit(1);
    }
}

fn run() -> Result<(), BootError> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Version => {
            println!("{}", version_string());
            Ok(())
        }
        Commands::Serve(args) => {
            let config =
                AppConfig::load(&args.config, args.secrets_dir.as_deref()).map_err(Box::new)?;
            config.validate()?;

            let filter_directive = config.logging.filter_directive();
            let filter = config.logging.build_env_filter()?;
            tracing_subscriber::fmt().with_env_filter(filter).init();

            info!(
                "Configuration loaded successfully (host={}, port={}, api_prefix={}, log_filter={}).",
                config.server_host, config.server_port, config.api_prefix, filter_directive
            );
            Ok(())
        }
    }
}
