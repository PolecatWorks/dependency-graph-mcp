use crate::config::AppConfig;
use crate::mcp::server::DependencyGraphMcpServer;
use sqlx::PgPool;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<AppConfig>,
    pub mcp_server: DependencyGraphMcpServer,
    pub shutdown_token: CancellationToken,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig, shutdown_token: CancellationToken) -> Self {
        let mcp_config = Arc::new(config.mcp.clone());
        let mcp_server = DependencyGraphMcpServer::new(pool.clone(), mcp_config);
        Self {
            pool,
            config: Arc::new(config),
            mcp_server,
            shutdown_token,
        }
    }
}
