use crate::config::AppConfig;
use crate::mcp::server::DependencyGraphMcpServer;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<AppConfig>,
    pub mcp_server: Arc<DependencyGraphMcpServer>,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig) -> Self {
        let mcp_server = Arc::new(DependencyGraphMcpServer::new(pool.clone()));
        Self {
            pool,
            config: Arc::new(config),
            mcp_server,
        }
    }
}
