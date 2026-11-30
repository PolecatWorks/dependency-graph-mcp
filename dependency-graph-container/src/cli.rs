use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone, PartialEq, Eq)]
#[command(
    name = "dependency-graph-mcp",
    version,
    about = "Dependency Graph MCP HTTP Server",
    long_about = None
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum Commands {
    /// Print application name and version and exit
    Version,

    /// Start the HTTP MCP server and HaMS health sidecar
    Serve(ServeArgs),
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ServeArgs {
    /// Sets the configuration file path
    #[arg(short, long, value_name = "FILE")]
    pub config: PathBuf,

    /// Sets directory where file-based secrets are mounted (e.g. /app/secrets)
    #[arg(short, long, value_name = "DIR")]
    pub secrets_dir: Option<PathBuf>,
}

pub fn version_string() -> String {
    format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_missing_subcommand_fails() {
        let result = Cli::try_parse_from(["app"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_cli_version_subcommand() {
        let cli = Cli::try_parse_from(["app", "version"]).unwrap();
        assert_eq!(
            cli,
            Cli {
                command: Commands::Version,
            }
        );
        assert_eq!(version_string(), "dependency-graph-mcp 0.1.0");
    }

    #[test]
    fn test_cli_serve_missing_config_fails() {
        let result = Cli::try_parse_from(["app", "serve"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_cli_serve_short_config_flag() {
        let cli = Cli::try_parse_from(["app", "serve", "-c", "config.yaml"]).unwrap();
        assert_eq!(
            cli,
            Cli {
                command: Commands::Serve(ServeArgs {
                    config: PathBuf::from("config.yaml"),
                    secrets_dir: None,
                }),
            }
        );
    }

    #[test]
    fn test_cli_serve_long_config_and_secrets_dir_flags() {
        let cli = Cli::try_parse_from([
            "app",
            "serve",
            "--config",
            "custom.yaml",
            "--secrets-dir",
            "/app/secrets",
        ])
        .unwrap();
        assert_eq!(
            cli,
            Cli {
                command: Commands::Serve(ServeArgs {
                    config: PathBuf::from("custom.yaml"),
                    secrets_dir: Some(PathBuf::from("/app/secrets")),
                }),
            }
        );
    }

    #[test]
    fn test_cli_unknown_flag_fails() {
        let result = Cli::try_parse_from(["app", "serve", "-c", "config.yaml", "--unknown-flag"]);
        assert!(result.is_err());
    }
}
