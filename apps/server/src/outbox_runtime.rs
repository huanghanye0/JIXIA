use crate::config::OutboxConfig;
use jixia_kernel::outbox::{BackoffPolicy, OutboxDispatcher, TracingTransport};
use jixia_kernel::{DbPools, KernelError};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub fn build_dispatcher(
    pools: Arc<DbPools>,
    config: &OutboxConfig,
) -> Result<OutboxDispatcher, KernelError> {
    let policy = BackoffPolicy::new(
        config.max_attempts(),
        config.base_backoff_ms(),
        config.max_backoff_ms(),
    )
    .map_err(|error| {
        KernelError::InvalidConfiguration(format!("invalid outbox backoff policy: {error}"))
    })?;
    OutboxDispatcher::new(
        pools,
        Arc::new(TracingTransport::new()),
        policy,
        config.batch_size(),
        Duration::from_millis(config.idle_wait_ms()),
        Duration::from_secs(config.retention_interval_secs()),
    )
}

pub fn spawn_outbox_dispatcher(
    pools: Arc<DbPools>,
    config: &OutboxConfig,
    mut shutdown: watch::Receiver<bool>,
) -> Result<JoinHandle<Result<(), KernelError>>, KernelError> {
    let dispatcher = build_dispatcher(pools, config)?;
    let signal = async move {
        loop {
            if *shutdown.borrow() {
                return;
            }
            if shutdown.changed().await.is_err() {
                return;
            }
        }
    };
    Ok(tokio::spawn(
        async move { dispatcher.run_forever(signal).await },
    ))
}

pub async fn join_outbox_dispatcher(
    handle: JoinHandle<Result<(), KernelError>>,
) -> Result<(), KernelError> {
    match handle.await {
        Ok(result) => result,
        Err(error) => Err(KernelError::InvalidConfiguration(format!(
            "outbox dispatcher task join failed: {error}"
        ))),
    }
}
