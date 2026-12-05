use async_trait::async_trait;
use hams::{
    hams::{Hams, config::HamsConfig},
    probe::{AsyncHealthProbe, FFIProbe, manual::Manual},
};
use sqlx::PgPool;
use std::time::SystemTime;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum HamsError {
    #[error("HaMS lifecycle error: {0}")]
    Inner(#[from] hams::error::HamsError),
    #[error("HaMS worker task join error: {0}")]
    Join(#[from] tokio::task::JoinError),
}

#[derive(Debug, Clone)]
struct PostgresReadyProbe {
    pool: PgPool,
}

#[async_trait]
impl AsyncHealthProbe for PostgresReadyProbe {
    fn name(&self) -> Result<String, hams::error::HamsError> {
        Ok("postgres".to_string())
    }

    async fn check(&self, _time: SystemTime) -> Result<bool, hams::error::HamsError> {
        Ok(sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .is_ok())
    }
}

pub struct HamsHarness {
    hams: Option<Hams>,
}

impl HamsHarness {
    pub async fn start(
        config: HamsConfig,
        pool: PgPool,
        ct: CancellationToken,
    ) -> Result<Self, HamsError> {
        let hams = tokio::task::spawn_blocking(move || -> Result<Hams, hams::error::HamsError> {
            let mut hams = Hams::new(config);

            let alive_probe = Manual::new("alive", true);
            let startup_probe = Manual::new("startup", true);
            hams.alive_insert(Box::new(FFIProbe::from(alive_probe)));
            hams.startup_insert(Box::new(FFIProbe::from(startup_probe)));
            hams.ready_insert(Box::new(PostgresReadyProbe { pool }));

            hams.register_shutdown_closure(move || {
                ct.cancel();
            })?;

            hams.register_prometheus_closure(|| {
                "# HELP dependency_graph_mcp_up Service liveness gauge\n\
                 # TYPE dependency_graph_mcp_up gauge\n\
                 dependency_graph_mcp_up 1\n"
                    .to_string()
            })?;

            hams.start()?;
            Ok(hams)
        })
        .await??;

        Ok(Self { hams: Some(hams) })
    }

    pub async fn stop(&mut self) -> Result<(), HamsError> {
        if let Some(mut hams) = self.hams.take() {
            tokio::task::spawn_blocking(move || hams.stop()).await??;
        }
        Ok(())
    }
}
