use jixia_server::{
    bootstrap_env::run_env_bootstrap, init_tracing, serve, AppConfig, AppState, ServerError,
};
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
    let auth = config.auth_service().await?;
    run_env_bootstrap(&pools, &auth, config.bootstrap_config()).await?;
    let state = AppState::new(Arc::clone(&pools), auth);
    let listener = TcpListener::bind(config.bind_addr()).await?;
    let local_addr = listener.local_addr()?;
    tracing::info!(address = %local_addr, "jixia server listening");
    serve(listener, state).await?;
    pools.close().await;
    Ok(())
}
