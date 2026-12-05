use crate::db::{DatabaseConfig, DatabaseError};
use crate::logging::{LoggingConfig, LoggingError};
use crate::mcp::{McpConfig, McpError};
use figment::{
    Figment,
    providers::{Env, Format, Yaml},
};
use figment_file_provider_adapter::FileAdapter;
use hams::hams::config::HamsConfig;
use serde::Deserialize;
use std::net::IpAddr;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("server_host must be a valid IP address: {0}")]
    InvalidServerHost(String),
    #[error("server_port must be a valid port number")]
    ZeroServerPort,
    #[error("api_prefix must start with '/' and not end with '/': {0}")]
    InvalidApiPrefix(String),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Mcp(#[from] McpError),
    #[error(transparent)]
    Logging(#[from] LoggingError),
}

#[derive(Debug, Deserialize)]
pub struct AppConfig {
    pub api_prefix: String,
    pub database: DatabaseConfig,
    pub server_host: String,
    pub server_port: u16,
    #[allow(dead_code)]
    pub hams: HamsConfig,
    pub mcp: McpConfig,
    pub logging: LoggingConfig,
}

impl AppConfig {
    #[allow(clippy::result_large_err)]
    pub fn load(config_path: &Path, secrets_dir: Option<&Path>) -> Result<Self, figment::Error> {
        let mut figment = Figment::new();

        if let Some(s_dir) = secrets_dir {
            let adapter = FileAdapter::wrap(Yaml::file(config_path)).relative_to_dir(s_dir);
            figment = figment.merge(adapter);
        } else {
            figment = figment.merge(Yaml::file(config_path));
        }

        figment = figment.merge(Env::prefixed("DEPGRAPH_BE__").split("__"));

        figment.extract()
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if !self.api_prefix.starts_with('/')
            || (self.api_prefix.len() > 1 && self.api_prefix.ends_with('/'))
        {
            return Err(ConfigError::InvalidApiPrefix(self.api_prefix.clone()));
        }

        if self.server_host.parse::<IpAddr>().is_err() {
            return Err(ConfigError::InvalidServerHost(self.server_host.clone()));
        }

        if self.server_port == 0 {
            return Err(ConfigError::ZeroServerPort);
        }

        self.database.validate()?;
        self.mcp.validate()?;
        self.logging.validate()?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::sync::Mutex;
    use tempfile::{NamedTempFile, TempDir};

    static ENV_MUTEX: Mutex<()> = Mutex::new(());

    const VALID_YAML: &str = r#"database:
  url: "postgres://postgres:secret@localhost:5432/dependency_graph"
  pool_size: 10
  timeout_seconds: 30
api_prefix: "/api/dependency-graph/v1"
server_host: "127.0.0.1"
server_port: 8080
hams:
  address: "127.0.0.1:8079"
  name: "dependency-graph-mcp"
  version: "0.1.0"
  logging: true
mcp:
  enabled: true
  server_name: "dependency-graph-mcp"
  instructions: "Dependency Graph MCP Server"
  allowed_hosts:
    - "localhost"
    - "127.0.0.1"
logging:
  level: "info"
"#;

    #[test]
    fn test_load_and_validate_valid_yaml() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(VALID_YAML.as_bytes()).unwrap();

        let cfg = AppConfig::load(file.path(), None).unwrap();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.api_prefix, "/api/dependency-graph/v1");
        assert_eq!(cfg.server_port, 8080);
    }

    #[test]
    fn test_env_override_takes_precedence() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(VALID_YAML.as_bytes()).unwrap();

        unsafe {
            std::env::set_var("DEPGRAPH_BE__SERVER_PORT", "9090");
            std::env::set_var("DEPGRAPH_BE__LOGGING__LEVEL", "debug");
        }

        let result = AppConfig::load(file.path(), None);

        unsafe {
            std::env::remove_var("DEPGRAPH_BE__SERVER_PORT");
            std::env::remove_var("DEPGRAPH_BE__LOGGING__LEVEL");
        }

        let cfg = result.unwrap();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.server_port, 9090);
        assert_eq!(cfg.logging.level, "debug");
    }

    #[test]
    fn test_file_based_secrets_resolution() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("db_user"), "secret_user").unwrap();
        fs::write(dir.path().join("db_pass"), "secret_pass").unwrap();

        let yaml = r#"database:
  url:
    url: "postgres://localhost:5432/dependency_graph"
    username_file: "db_user"
    password_file: "db_pass"
  pool_size: 10
  timeout_seconds: 30
api_prefix: "/api/dependency-graph/v1"
server_host: "127.0.0.1"
server_port: 8080
hams:
  address: "127.0.0.1:8079"
  name: "dependency-graph-mcp"
  version: "0.1.0"
  logging: true
mcp:
  enabled: true
  server_name: "dependency-graph-mcp"
  instructions: "Dependency Graph MCP Server"
  allowed_hosts:
    - "localhost"
    - "127.0.0.1"
logging:
  level: "info"
"#;
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(yaml.as_bytes()).unwrap();

        let cfg = AppConfig::load(file.path(), Some(dir.path())).unwrap();
        assert!(cfg.validate().is_ok());
        assert_eq!(
            cfg.database.url.connection_url().unwrap().as_str(),
            "postgres://secret_user:secret_pass@localhost:5432/dependency_graph"
        );
    }

    #[test]
    fn test_invalid_api_prefix_rejected() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(VALID_YAML.as_bytes()).unwrap();

        let mut cfg = AppConfig::load(file.path(), None).unwrap();
        cfg.api_prefix = "api/v1".to_string();
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::InvalidApiPrefix(_))
        ));

        cfg.api_prefix = "/api/v1/".to_string();
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::InvalidApiPrefix(_))
        ));
    }

    #[test]
    fn test_zero_server_port_and_invalid_host_rejected() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(VALID_YAML.as_bytes()).unwrap();

        let mut cfg = AppConfig::load(file.path(), None).unwrap();
        cfg.server_port = 0;
        assert!(matches!(cfg.validate(), Err(ConfigError::ZeroServerPort)));

        cfg.server_port = 8080;
        cfg.server_host = "not-an-ip".to_string();
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::InvalidServerHost(_))
        ));
    }

    #[test]
    fn test_delegated_domain_validation_errors() {
        let _guard = ENV_MUTEX.lock().unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(VALID_YAML.as_bytes()).unwrap();

        let mut cfg = AppConfig::load(file.path(), None).unwrap();
        cfg.database.pool_size = 0;
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::Database(DatabaseError::ZeroPoolSize))
        ));

        let mut cfg = AppConfig::load(file.path(), None).unwrap();
        cfg.mcp.server_name = " ".to_string();
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::Mcp(McpError::EmptyServerName))
        ));

        let mut cfg = AppConfig::load(file.path(), None).unwrap();
        cfg.logging.level = "bogus".to_string();
        assert!(matches!(
            cfg.validate(),
            Err(ConfigError::Logging(LoggingError::InvalidLogLevel(_)))
        ));
    }
}
