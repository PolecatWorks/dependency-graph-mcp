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

    /// Reference scenario seeding, snapshot export, prompt pack generation, and two-layer validation
    Scenario(ScenarioCliArgs),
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

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ScenarioCliArgs {
    #[command(subcommand)]
    pub action: ScenarioAction,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum ScenarioAction {
    /// Generate a multi-turn stakeholder Markdown prompt pack from a domain scenario YAML
    GeneratePrompts(GeneratePromptsArgs),

    /// Import a domain scenario YAML/JSON or canonical snapshot into a running server
    Import(ScenarioImportArgs),

    /// Export a canonical snapshot (YAML or JSON) from a running server
    Export(ScenarioExportArgs),

    /// Validate a running server against a scenario YAML (Layer 1 structural diff) and/or assertions YAML (Layer 2 behavioral checks)
    Check(ScenarioCheckArgs),
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct GeneratePromptsArgs {
    /// Path to domain-style scenario YAML file
    #[arg(long, value_name = "FILE")]
    pub scenario: PathBuf,

    /// Optional path to expected behavioral assertions YAML file
    #[arg(long, value_name = "FILE")]
    pub assertions: Option<PathBuf>,

    /// Optional output Markdown file path (writes to stdout if omitted)
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ScenarioImportArgs {
    /// Base API URL of the running server (e.g. http://127.0.0.1:8080/api/dependency-graph/v1)
    #[arg(long, value_name = "URL")]
    pub url: String,

    /// Path to scenario YAML/JSON or canonical snapshot file
    #[arg(short, long, value_name = "FILE")]
    pub file: PathBuf,

    /// Replace existing graph contents atomically before importing
    #[arg(long, default_value_t = false)]
    pub replace: bool,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ScenarioExportArgs {
    /// Base API URL of the running server (e.g. http://127.0.0.1:8080/api/dependency-graph/v1)
    #[arg(long, value_name = "URL")]
    pub url: String,

    /// Output format: yaml or json
    #[arg(long, default_value = "yaml")]
    pub format: String,

    /// Optional environment filter
    #[arg(long)]
    pub environment: Option<String>,

    /// Optional layer filter
    #[arg(long)]
    pub layer: Option<String>,

    /// Optional domain filter
    #[arg(long)]
    pub domain: Option<String>,

    /// Optional output file path (writes to stdout if omitted)
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ScenarioCheckArgs {
    /// Base API URL of the running server (e.g. http://127.0.0.1:8080/api/dependency-graph/v1)
    #[arg(long, value_name = "URL")]
    pub url: String,

    /// Path to domain-style scenario YAML or canonical snapshot for Layer 1 structural diff
    #[arg(long, value_name = "FILE")]
    pub scenario: PathBuf,

    /// Optional path to expected behavioral assertions YAML for Layer 2 MCP analysis checks
    #[arg(long, value_name = "FILE")]
    pub assertions: Option<PathBuf>,

    /// Run only Layer 1 structural diff (skip behavioral assertions)
    #[arg(long, default_value_t = false, conflicts_with = "behavioral_only")]
    pub structural_only: bool,

    /// Run only Layer 2 behavioral assertions (skip structural diff; ideal for grading LLM-authored graphs)
    #[arg(long, default_value_t = false, conflicts_with = "structural_only")]
    pub behavioral_only: bool,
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

    #[test]
    fn test_cli_scenario_subcommands_parse_and_validate_conflicts() {
        let gp = Cli::try_parse_from([
            "app",
            "scenario",
            "generate-prompts",
            "--scenario",
            "examples/acme-finops/environment.yaml",
            "--assertions",
            "examples/acme-finops/assertions.yaml",
            "--output",
            "examples/acme-finops/PROMPTS.md",
        ])
        .unwrap();
        assert!(matches!(
            gp.command,
            Commands::Scenario(ScenarioCliArgs {
                action: ScenarioAction::GeneratePrompts(_)
            })
        ));

        let imp = Cli::try_parse_from([
            "app",
            "scenario",
            "import",
            "--url",
            "http://127.0.0.1:8080/api/dependency-graph/v1",
            "--file",
            "examples/acme-finops/environment.yaml",
            "--replace",
        ])
        .unwrap();
        assert!(matches!(
            imp.command,
            Commands::Scenario(ScenarioCliArgs {
                action: ScenarioAction::Import(ScenarioImportArgs { replace: true, .. })
            })
        ));

        let exp = Cli::try_parse_from([
            "app",
            "scenario",
            "export",
            "--url",
            "http://127.0.0.1:8080/api/dependency-graph/v1",
            "--format",
            "json",
            "--environment",
            "prod",
        ])
        .unwrap();
        assert!(matches!(
            exp.command,
            Commands::Scenario(ScenarioCliArgs {
                action: ScenarioAction::Export(_)
            })
        ));

        let chk = Cli::try_parse_from([
            "app",
            "scenario",
            "check",
            "--url",
            "http://127.0.0.1:8080/api/dependency-graph/v1",
            "--scenario",
            "examples/acme-finops/environment.yaml",
            "--assertions",
            "examples/acme-finops/assertions.yaml",
            "--behavioral-only",
        ])
        .unwrap();
        assert!(matches!(
            chk.command,
            Commands::Scenario(ScenarioCliArgs {
                action: ScenarioAction::Check(ScenarioCheckArgs {
                    behavioral_only: true,
                    structural_only: false,
                    ..
                })
            })
        ));

        // Conflicting --structural-only and --behavioral-only must fail
        let conflict = Cli::try_parse_from([
            "app",
            "scenario",
            "check",
            "--url",
            "http://127.0.0.1:8080/api/dependency-graph/v1",
            "--scenario",
            "env.yaml",
            "--structural-only",
            "--behavioral-only",
        ]);
        assert!(conflict.is_err());
    }
}
