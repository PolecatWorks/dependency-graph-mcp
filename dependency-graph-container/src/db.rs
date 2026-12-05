use serde::{Deserialize, Deserializer, Serialize};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("database.url must not be empty")]
    EmptyUrl,
    #[error("database.url is not a valid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("failed to set database username on database.url")]
    SetUsernameFailed,
    #[error("failed to set database password on database.url")]
    SetPasswordFailed,
    #[error("failed to read database secret file '{path}': {source}")]
    SecretReadError {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("database.pool_size must be greater than 0")]
    ZeroPoolSize,
    #[error("database.timeout_seconds must be greater than 0")]
    ZeroTimeout,
    #[error("failed to connect to PostgreSQL: {0}")]
    ConnectionFailed(#[source] sqlx::Error),
    #[error("failed to run PostgreSQL migrations: {0}")]
    MigrationFailed(#[from] sqlx::migrate::MigrateError),
}

/// A structured database URL configuration supporting file-based secret resolution
/// via `figment_file_provider_adapter::FileAdapter` or explicit `username_file`/`password_file`.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct DatabaseUrlConfig {
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub username_file: Option<PathBuf>,
    pub password_file: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DatabaseUrlHelper {
    Structured {
        url: String,
        username: Option<String>,
        password: Option<String>,
        username_file: Option<PathBuf>,
        password_file: Option<PathBuf>,
    },
    Simple(String),
}

impl<'de> Deserialize<'de> for DatabaseUrlConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let helper = DatabaseUrlHelper::deserialize(deserializer)?;
        match helper {
            DatabaseUrlHelper::Structured {
                url,
                username,
                password,
                username_file,
                password_file,
            } => Ok(Self {
                url,
                username,
                password,
                username_file,
                password_file,
            }),
            DatabaseUrlHelper::Simple(url) => Ok(Self {
                url,
                username: None,
                password: None,
                username_file: None,
                password_file: None,
            }),
        }
    }
}

fn read_secret_file(file_path: &Path, secrets_dir: Option<&Path>) -> Result<String, DatabaseError> {
    let resolved = if file_path.is_absolute() {
        file_path.to_path_buf()
    } else if let Some(dir) = secrets_dir {
        dir.join(file_path)
    } else {
        file_path.to_path_buf()
    };
    fs::read_to_string(&resolved).map_err(|source| DatabaseError::SecretReadError {
        path: resolved,
        source,
    })
}

impl DatabaseUrlConfig {
    #[cfg(test)]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            username: None,
            password: None,
            username_file: None,
            password_file: None,
        }
    }

    /// Assembles and parses the final connection URL using already-loaded username/password fields.
    #[cfg(test)]
    pub fn connection_url(&self) -> Result<Url, DatabaseError> {
        self.resolve_connection_url(None)
    }

    /// Assembles and parses the final connection URL, reading `username_file` / `password_file`
    /// relative to `secrets_dir` if inline `username` / `password` values are not already populated.
    pub fn resolve_connection_url(&self, secrets_dir: Option<&Path>) -> Result<Url, DatabaseError> {
        let trimmed = self.url.trim();
        if trimmed.is_empty() {
            return Err(DatabaseError::EmptyUrl);
        }

        let mut parsed = Url::parse(trimmed)?;

        let resolved_username = match (&self.username, &self.username_file) {
            (Some(u), _) => Some(u.clone()),
            (None, Some(path)) => Some(read_secret_file(path, secrets_dir)?),
            (None, None) => None,
        };
        let resolved_password = match (&self.password, &self.password_file) {
            (Some(p), _) => Some(p.clone()),
            (None, Some(path)) => Some(read_secret_file(path, secrets_dir)?),
            (None, None) => None,
        };

        if let Some(user) = resolved_username {
            parsed
                .set_username(user.trim())
                .map_err(|()| DatabaseError::SetUsernameFailed)?;
        }
        if let Some(pass) = resolved_password {
            parsed
                .set_password(Some(pass.trim()))
                .map_err(|()| DatabaseError::SetPasswordFailed)?;
        }
        Ok(parsed)
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq, Clone)]
pub struct DatabaseConfig {
    pub url: DatabaseUrlConfig,
    pub pool_size: u32,
    pub timeout_seconds: u64,
}

impl DatabaseConfig {
    pub fn validate(&self) -> Result<(), DatabaseError> {
        // Validate URL structure; file-backed secrets are resolved in init_db when secrets_dir is available.
        let trimmed = self.url.url.trim();
        if trimmed.is_empty() {
            return Err(DatabaseError::EmptyUrl);
        }
        let mut parsed = Url::parse(trimmed)?;
        if let Some(ref user) = self.url.username {
            parsed
                .set_username(user.trim())
                .map_err(|()| DatabaseError::SetUsernameFailed)?;
        }
        if let Some(ref pass) = self.url.password {
            parsed
                .set_password(Some(pass.trim()))
                .map_err(|()| DatabaseError::SetPasswordFailed)?;
        }
        if self.pool_size == 0 {
            return Err(DatabaseError::ZeroPoolSize);
        }
        if self.timeout_seconds == 0 {
            return Err(DatabaseError::ZeroTimeout);
        }
        Ok(())
    }
}

/// Connects to PostgreSQL with configured pool bounds and executes embedded SQLx migrations.
pub async fn init_db(
    config: &DatabaseConfig,
    secrets_dir: Option<&Path>,
) -> Result<PgPool, DatabaseError> {
    config.validate()?;
    let url = config.url.resolve_connection_url(secrets_dir)?;
    let pool = PgPoolOptions::new()
        .max_connections(config.pool_size)
        .acquire_timeout(Duration::from_secs(config.timeout_seconds))
        .connect(url.as_str())
        .await
        .map_err(DatabaseError::ConnectionFailed)?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
pub mod test_support {
    use super::*;

    pub fn test_database_url() -> String {
        std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://postgres:mysecretpassword@localhost:5432/dependency_graph".to_string()
        })
    }

    pub async fn test_pool() -> PgPool {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new(test_database_url()),
            pool_size: 5,
            timeout_seconds: 10,
        };
        init_db(&cfg, None)
            .await
            .expect("PostgreSQL must be reachable for integration tests")
    }

    pub async fn truncate_graph(pool: &PgPool) {
        sqlx::query("TRUNCATE TABLE graph_edges, graph_nodes CASCADE")
            .execute(pool)
            .await
            .expect("Failed to truncate graph tables");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Row;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[test]
    fn test_valid_simple_database_config() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new("postgres://postgres:secret@localhost:5432/depgraph"),
            pool_size: 10,
            timeout_seconds: 30,
        };
        assert!(cfg.validate().is_ok());
        assert_eq!(
            cfg.url.connection_url().unwrap().as_str(),
            "postgres://postgres:secret@localhost:5432/depgraph"
        );
    }

    #[test]
    fn test_structured_database_url_merges_credentials() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig {
                url: "postgres://localhost:5432/depgraph".to_string(),
                username: Some("dbuser\n".to_string()),
                password: Some("dbpass\n".to_string()),
                username_file: None,
                password_file: None,
            },
            pool_size: 5,
            timeout_seconds: 15,
        };
        assert!(cfg.validate().is_ok());
        assert_eq!(
            cfg.url.connection_url().unwrap().as_str(),
            "postgres://dbuser:dbpass@localhost:5432/depgraph"
        );
    }

    #[test]
    fn test_file_based_secret_resolution_relative_to_secrets_dir() {
        let dir = TempDir::new().unwrap();
        let db_dir = dir.path().join("db");
        fs::create_dir_all(&db_dir).unwrap();
        fs::write(db_dir.join("username"), "file_user\n").unwrap();
        fs::write(db_dir.join("password"), "file_pass\n").unwrap();

        let url_cfg = DatabaseUrlConfig {
            url: "postgres://localhost:5432/dependency_graph".to_string(),
            username: None,
            password: None,
            username_file: Some(PathBuf::from("db/username")),
            password_file: Some(PathBuf::from("db/password")),
        };
        let resolved = url_cfg.resolve_connection_url(Some(dir.path())).unwrap();
        assert_eq!(
            resolved.as_str(),
            "postgres://file_user:file_pass@localhost:5432/dependency_graph"
        );
    }

    #[test]
    fn test_missing_secret_file_returns_secret_read_error() {
        let dir = TempDir::new().unwrap();
        let url_cfg = DatabaseUrlConfig {
            url: "postgres://localhost:5432/dependency_graph".to_string(),
            username: None,
            password: None,
            username_file: Some(PathBuf::from("db/missing_user")),
            password_file: None,
        };
        assert!(matches!(
            url_cfg.resolve_connection_url(Some(dir.path())),
            Err(DatabaseError::SecretReadError { .. })
        ));
    }

    #[test]
    fn test_empty_database_url_rejected() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new("   "),
            pool_size: 10,
            timeout_seconds: 30,
        };
        assert!(matches!(cfg.validate(), Err(DatabaseError::EmptyUrl)));
    }

    #[test]
    fn test_invalid_database_url_rejected() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new("not-a-valid-url"),
            pool_size: 10,
            timeout_seconds: 30,
        };
        assert!(matches!(cfg.validate(), Err(DatabaseError::InvalidUrl(_))));
    }

    #[test]
    fn test_zero_pool_size_rejected() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new("postgres://localhost:5432/depgraph"),
            pool_size: 0,
            timeout_seconds: 30,
        };
        assert!(matches!(cfg.validate(), Err(DatabaseError::ZeroPoolSize)));
    }

    #[test]
    fn test_zero_timeout_rejected() {
        let cfg = DatabaseConfig {
            url: DatabaseUrlConfig::new("postgres://localhost:5432/depgraph"),
            pool_size: 10,
            timeout_seconds: 0,
        };
        assert!(matches!(cfg.validate(), Err(DatabaseError::ZeroTimeout)));
    }

    #[tokio::test]
    async fn test_init_db_migrations_and_schema_constraints() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        // Verify idempotent upsert on canonical_key with enterprise domain & 6 layers
        let key_a = format!("data:table:billing:prod:invoices-{}", Uuid::new_v4());
        let key_b = format!(
            "processing:batch_export:billing:prod:export-{}",
            Uuid::new_v4()
        );

        let node_a: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, environment) \
             VALUES ($1, 'data', 'table', 'invoices', 'billing', 'prod') \
             ON CONFLICT (canonical_key) DO UPDATE SET updated_at = NOW() \
             RETURNING id",
        )
        .bind(&key_a)
        .fetch_one(&pool)
        .await
        .unwrap();

        let node_a_again: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, environment) \
             VALUES ($1, 'data', 'table', 'invoices', 'billing', 'prod') \
             ON CONFLICT (canonical_key) DO UPDATE SET updated_at = NOW() \
             RETURNING id",
        )
        .bind(&key_a)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(node_a, node_a_again);

        let node_b: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, domain, environment) \
             VALUES ($1, 'processing', 'batch_export', 'export', 'billing', 'prod') \
             RETURNING id",
        )
        .bind(&key_b)
        .fetch_one(&pool)
        .await
        .unwrap();

        // Reject invalid layer
        let invalid_layer = sqlx::query(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name) \
             VALUES ('bad:key', 'nonexistent_layer', 'custom', 'bad')",
        )
        .execute(&pool)
        .await;
        assert!(invalid_layer.is_err());

        // Insert valid edge & verify unique constraint + default criticality
        let criticality: String = sqlx::query_scalar(
            "INSERT INTO graph_edges (source_id, target_id, relation) \
             VALUES ($1, $2, 'READS') RETURNING criticality",
        )
        .bind(node_b)
        .bind(node_a)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(criticality, "required");

        let dup_edge = sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation) \
             VALUES ($1, $2, 'READS')",
        )
        .bind(node_b)
        .bind(node_a)
        .execute(&pool)
        .await;
        assert!(dup_edge.is_err());

        // Reject self-loop
        let self_loop = sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation) \
             VALUES ($1, $1, 'DEPENDS_ON')",
        )
        .bind(node_a)
        .execute(&pool)
        .await;
        assert!(self_loop.is_err());

        // Reject invalid criticality & trigger_condition
        let bad_crit = sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, criticality) \
             VALUES ($1, $2, 'CALLS', 'bogus')",
        )
        .bind(node_b)
        .bind(node_a)
        .execute(&pool)
        .await;
        assert!(bad_crit.is_err());

        let bad_trig = sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, trigger_condition) \
             VALUES ($1, $2, 'TRIGGERS', 'on_magic')",
        )
        .bind(node_a)
        .bind(node_b)
        .execute(&pool)
        .await;
        assert!(bad_trig.is_err());

        // Verify .down.sql and .up.sql are cleanly reversible inside a rolled-back transaction
        let down_sql = include_str!("../migrations/20261130000000_initial_graph_schema.down.sql");
        let up_sql = include_str!("../migrations/20261130000000_initial_graph_schema.up.sql");
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(down_sql).execute(&mut *tx).await.unwrap();
        let tables_after_down: i64 = sqlx::query(
            "SELECT COUNT(*) AS cnt FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name IN ('graph_nodes', 'graph_edges')",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap()
        .get("cnt");
        assert_eq!(tables_after_down, 0);

        sqlx::raw_sql(up_sql).execute(&mut *tx).await.unwrap();
        let tables_after_up: i64 = sqlx::query(
            "SELECT COUNT(*) AS cnt FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name IN ('graph_nodes', 'graph_edges')",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap()
        .get("cnt");
        assert_eq!(tables_after_up, 2);
        tx.rollback().await.unwrap();

        test_support::truncate_graph(&pool).await;
    }
}
