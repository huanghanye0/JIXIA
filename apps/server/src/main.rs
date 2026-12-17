use jixia_server::{init_tracing, serve, AppConfig, ServerError};
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), ServerError> {
    let config = AppConfig::from_env()?;
    init_tracing(config.log_filter());
    if let Some(migrator_url) = config.migrator_database_url() {
        jixia_kernel::run_migrations(migrator_url).await?;
    }
    let pools = Arc::new(
        jixia_kernel::DbPools::connect(config.main_database_url(), config.audit_database_url())
            .await?,
    );
    let listener = TcpListener::bind(config.bind_addr()).await?;
    let local_addr = listener.local_addr()?;
    tracing::info!(address = %local_addr, "jixia server listening");
    serve(listener, Arc::clone(&pools)).await?;
    pools.close().await;
    Ok(())
}
