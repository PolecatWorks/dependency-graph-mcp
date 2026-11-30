use serde::{Deserialize, Deserializer, Serialize};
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
    #[error("database.pool_size must be greater than 0")]
    ZeroPoolSize,
    #[error("database.timeout_seconds must be greater than 0")]
    ZeroTimeout,
}

/// A structured database URL configuration supporting file-based secret resolution via FileAdapter.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct DatabaseUrlConfig {
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DatabaseUrlHelper {
    Structured {
        url: String,
        username: Option<String>,
        password: Option<String>,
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
            } => Ok(Self {
                url,
                username,
                password,
            }),
            DatabaseUrlHelper::Simple(url) => Ok(Self {
                url,
                username: None,
                password: None,
            }),
        }
    }
}

impl DatabaseUrlConfig {
    #[cfg(test)]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            username: None,
            password: None,
        }
    }

    /// Assembles and parses the final connection URL, incorporating username and password if set.
    pub fn connection_url(&self) -> Result<Url, DatabaseError> {
        let trimmed = self.url.trim();
        if trimmed.is_empty() {
            return Err(DatabaseError::EmptyUrl);
        }

        let mut parsed = Url::parse(trimmed)?;
        if let Some(user) = &self.username {
            parsed
                .set_username(user.trim())
                .map_err(|()| DatabaseError::SetUsernameFailed)?;
        }
        if let Some(pass) = &self.password {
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
        self.url.connection_url()?;
        if self.pool_size == 0 {
            return Err(DatabaseError::ZeroPoolSize);
        }
        if self.timeout_seconds == 0 {
            return Err(DatabaseError::ZeroTimeout);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
