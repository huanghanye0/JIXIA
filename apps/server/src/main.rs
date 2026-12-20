use jixia_server::{
    bootstrap_env::run_env_bootstrap, init_tracing, outbox_runtime, serve_with_shutdown,
    shutdown_signal, AppConfig, AppState, ServerError,
};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;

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
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let outbox_task = if config.outbox_config().enabled() {
        match outbox_runtime::spawn_outbox_dispatcher(
            Arc::clone(&pools),
            config.outbox_config(),
            shutdown_rx,
        ) {
            Ok(handle) => Some(handle),
            Err(error) => {
                pools.close().await;
                return Err(error.into());
            }
        }
    } else {
        None
    };
    let state = AppState::new(Arc::clone(&pools), auth);
    let listener = match TcpListener::bind(config.bind_addr()).await {
        Ok(listener) => listener,
        Err(error) => {
            let _ = shutdown_tx.send(true);
            if let Some(handle) = outbox_task {
                let _ = outbox_runtime::join_outbox_dispatcher(handle).await;
            }
            pools.close().await;
            return Err(ServerError::Io(error));
        }
    };
    let local_addr = listener.local_addr()?;
    tracing::info!(address = %local_addr, "jixia server listening");
    let signal_tx = shutdown_tx.clone();
    let server_outcome = serve_with_shutdown(listener, state, async move {
        shutdown_signal().await;
        let _ = signal_tx.send(true);
    })
    .await;
    let _ = shutdown_tx.send(true);
    let outbox_outcome = match outbox_task {
        Some(handle) => outbox_runtime::join_outbox_dispatcher(handle).await,
        None => Ok(()),
    };
    pools.close().await;
    server_outcome?;
    outbox_outcome?;
    Ok(())
}
