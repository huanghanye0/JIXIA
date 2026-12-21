use jixia_contracts::UtcTimestamp;
use jixia_kernel::audit_retention::{run_audit_retention, AuditRetentionOptions};
use jixia_server::{
    bootstrap_env::run_env_bootstrap, init_tracing, outbox_runtime, serve_with_shutdown,
    shutdown_signal, AppConfig, AppState, ServerError,
};
use secrecy::{ExposeSecret, SecretString};
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;

#[tokio::main]
async fn main() -> Result<(), ServerError> {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        if args.first().map(String::as_str) == Some("maintenance")
            && args.get(1).map(String::as_str) == Some("audit-retention")
        {
            return run_audit_retention_command(&args[2..]).await;
        }
        return Err(ServerError::Maintenance(
            "unsupported arguments; expected maintenance audit-retention".to_owned(),
        ));
    }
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

async fn run_audit_retention_command(args: &[String]) -> Result<(), ServerError> {
    let options = parse_audit_retention_options(args)?;
    let log_filter = env::var("JIXIA_LOG")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "info".to_owned());
    init_tracing(&log_filter);
    let database_url = maintenance_database_url()?;
    tracing::debug!("audit_retention_maintenance_started");
    let report = run_audit_retention(database_url.expose_secret(), &options)
        .await
        .map_err(ServerError::from)?;
    let serialized = serde_json::to_string(&report).map_err(|error| {
        ServerError::Maintenance(format!(
            "failed to serialize audit retention report: {error}"
        ))
    })?;
    println!("AUDIT_RETENTION_REPORT {serialized}");
    Ok(())
}

fn parse_audit_retention_options(args: &[String]) -> Result<AuditRetentionOptions, ServerError> {
    let mut export_dir: Option<PathBuf> = None;
    let mut batch_size: Option<u32> = None;
    let mut cutoff: Option<UtcTimestamp> = None;
    let mut dry_run = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--export-dir" => {
                if export_dir.is_some() {
                    return Err(ServerError::Maintenance(
                        "--export-dir may only be provided once".to_owned(),
                    ));
                }
                let value = args.get(index + 1).ok_or_else(|| {
                    ServerError::Maintenance("--export-dir requires a path value".to_owned())
                })?;
                if value.is_empty() {
                    return Err(ServerError::Maintenance(
                        "--export-dir must not be empty".to_owned(),
                    ));
                }
                export_dir = Some(PathBuf::from(value));
                index += 2;
            }
            "--batch-size" => {
                if batch_size.is_some() {
                    return Err(ServerError::Maintenance(
                        "--batch-size may only be provided once".to_owned(),
                    ));
                }
                let value = args.get(index + 1).ok_or_else(|| {
                    ServerError::Maintenance("--batch-size requires an integer value".to_owned())
                })?;
                let parsed = value.parse::<u32>().map_err(|_| {
                    ServerError::Maintenance(
                        "--batch-size must be an integer between 1 and 5000".to_owned(),
                    )
                })?;
                batch_size = Some(parsed);
                index += 2;
            }
            "--cutoff" => {
                if cutoff.is_some() {
                    return Err(ServerError::Maintenance(
                        "--cutoff may only be provided once".to_owned(),
                    ));
                }
                let value = args.get(index + 1).ok_or_else(|| {
                    ServerError::Maintenance(
                        "--cutoff requires an RFC 3339 UTC timestamp".to_owned(),
                    )
                })?;
                let parsed = UtcTimestamp::parse(value).map_err(|_| {
                    ServerError::Maintenance(
                        "--cutoff must be a canonical RFC 3339 UTC timestamp".to_owned(),
                    )
                })?;
                cutoff = Some(parsed);
                index += 2;
            }
            "--dry-run" => {
                if dry_run {
                    return Err(ServerError::Maintenance(
                        "--dry-run may only be provided once".to_owned(),
                    ));
                }
                dry_run = true;
                index += 1;
            }
            _ => {
                return Err(ServerError::Maintenance(
                    "unsupported maintenance audit-retention argument".to_owned(),
                ));
            }
        }
    }
    let export_dir = export_dir.ok_or_else(|| {
        ServerError::Maintenance("maintenance audit-retention requires --export-dir".to_owned())
    })?;
    let mut options = AuditRetentionOptions::new(export_dir);
    if let Some(size) = batch_size {
        options.batch_size = size;
    }
    options.cutoff = cutoff;
    options.dry_run = dry_run;
    Ok(options)
}

fn maintenance_database_url() -> Result<SecretString, ServerError> {
    for name in ["AUDIT_MAINTENANCE_DATABASE_URL", "MIGRATOR_DATABASE_URL"] {
        match env::var(name) {
            Ok(value) if !value.is_empty() => return Ok(SecretString::from(value)),
            Ok(_) => {
                return Err(ServerError::Maintenance(format!(
                    "{name} must not be empty when set"
                )));
            }
            Err(env::VarError::NotPresent) => {}
            Err(env::VarError::NotUnicode(_)) => {
                return Err(ServerError::Maintenance(format!(
                    "{name} is not valid Unicode"
                )));
            }
        }
    }
    Err(ServerError::Maintenance(
        "missing required environment variable AUDIT_MAINTENANCE_DATABASE_URL or MIGRATOR_DATABASE_URL"
            .to_owned(),
    ))
}
