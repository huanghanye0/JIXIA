use crate::bootstrap_env::BootstrapEnvConfig;
use jixia_kernel::{AuthService, KernelError};
use secrecy::{ExposeSecret, SecretString};
use std::env;
use std::net::SocketAddr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    main_database_url: SecretString,
    audit_database_url: SecretString,
    migrator_database_url: Option<SecretString>,
    bind_addr: SocketAddr,
    log_filter: String,
    system_token: SecretString,
    token_pepper: SecretString,
    session_ttl: u64,
    idempotency_ttl: u64,
    bootstrap: BootstrapEnvConfig,
    outbox: OutboxConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboxConfig {
    enabled: bool,
    batch_size: u32,
    max_attempts: u32,
    base_backoff_ms: u64,
    max_backoff_secs: u64,
    idle_wait_ms: u64,
    retention_interval_secs: u64,
}

impl OutboxConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let enabled = parse_bool("JIXIA_OUTBOX_DISPATCHER_ENABLED", true)?;
        let batch_size = parse_bounded_u32("JIXIA_OUTBOX_BATCH_SIZE", 50, 1, 500)?;
        let max_attempts = parse_bounded_u32("JIXIA_OUTBOX_MAX_ATTEMPTS", 5, 1, 20)?;
        let base_backoff_ms =
            parse_bounded_u64("JIXIA_OUTBOX_BASE_BACKOFF_MS", 1_000, 100, 60_000)?;
        let max_backoff_secs =
            parse_bounded_u64("JIXIA_OUTBOX_MAX_BACKOFF_SECS", 3_600, 1, 86_400)?;
        if max_backoff_secs.saturating_mul(1_000) < base_backoff_ms {
            return Err(ConfigError::Invalid {
                name: "JIXIA_OUTBOX_MAX_BACKOFF_SECS",
                reason: format!(
                    "must be at least JIXIA_OUTBOX_BASE_BACKOFF_MS ({base_backoff_ms} ms)"
                ),
            });
        }
        let idle_wait_ms = parse_bounded_u64("JIXIA_OUTBOX_IDLE_WAIT_MS", 1_000, 50, 60_000)?;
        let retention_interval_secs =
            parse_bounded_u64("JIXIA_OUTBOX_RETENTION_INTERVAL_SECS", 3_600, 60, 86_400)?;
        Ok(Self {
            enabled,
            batch_size,
            max_attempts,
            base_backoff_ms,
            max_backoff_secs,
            idle_wait_ms,
            retention_interval_secs,
        })
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    pub const fn batch_size(&self) -> u32 {
        self.batch_size
    }

    pub const fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    pub const fn base_backoff_ms(&self) -> u64 {
        self.base_backoff_ms
    }

    pub const fn max_backoff_secs(&self) -> u64 {
        self.max_backoff_secs
    }

    pub const fn max_backoff_ms(&self) -> u64 {
        self.max_backoff_secs * 1_000
    }

    pub const fn idle_wait_ms(&self) -> u64 {
        self.idle_wait_ms
    }

    pub const fn retention_interval_secs(&self) -> u64 {
        self.retention_interval_secs
    }
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let main_database_url = required_secret("DATABASE_URL")?;
        let audit_database_url = match optional_secret("JIXIA_AUDIT_DATABASE_URL")? {
            Some(secret) => secret,
            None => main_database_url.clone(),
        };
        let migrator_database_url = optional_secret("MIGRATOR_DATABASE_URL")?;
        let bind_addr_raw = match optional_string("JIXIA_SERVER_ADDR") {
            Some(value) => value,
            None => "127.0.0.1:8080".to_owned(),
        };
        let bind_addr =
            bind_addr_raw
                .parse::<SocketAddr>()
                .map_err(|error| ConfigError::Invalid {
                    name: "JIXIA_SERVER_ADDR",
                    reason: error.to_string(),
                })?;
        let log_filter = match optional_string("JIXIA_LOG") {
            Some(value) => value,
            None => "info".to_owned(),
        };
        if log_filter.is_empty() {
            return Err(ConfigError::Invalid {
                name: "JIXIA_LOG",
                reason: "value must not be empty".to_owned(),
            });
        }
        let system_token = required_secret("JIXIA_SYSTEM_TOKEN")?;
        let raw = system_token.expose_secret();
        if raw.len() < 16
            || raw.starts_with("jxk_")
            || raw.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(ConfigError::Invalid {
                name: "JIXIA_SYSTEM_TOKEN",
                reason: "invalid system token".to_owned(),
            });
        }
        let token_pepper = required_secret("JIXIA_TOKEN_PEPPER")?;
        if token_pepper.expose_secret().len() < 32 {
            return Err(ConfigError::Invalid {
                name: "JIXIA_TOKEN_PEPPER",
                reason: "pepper must be at least 32 bytes".to_owned(),
            });
        }
        let session_ttl = ttl("JIXIA_SESSION_TTL_SECS", 2_592_000)?;
        let idempotency_ttl = ttl("JIXIA_IDEMPOTENCY_TTL_SECS", 604_800)?;
        let bootstrap = BootstrapEnvConfig::from_env()?;
        let outbox = OutboxConfig::from_env()?;
        Ok(Self {
            system_token,
            token_pepper,
            session_ttl,
            idempotency_ttl,
            bootstrap,
            outbox,
            main_database_url,
            audit_database_url,
            migrator_database_url,
            bind_addr,
            log_filter,
        })
    }

    pub const fn bootstrap_config(&self) -> &BootstrapEnvConfig {
        &self.bootstrap
    }

    pub const fn outbox_config(&self) -> &OutboxConfig {
        &self.outbox
    }

    pub async fn auth_service(&self) -> Result<AuthService, KernelError> {
        let system_token = self.system_token.clone();
        let token_pepper = self.token_pepper.clone();
        let session_ttl = self.session_ttl;
        let idempotency_ttl = self.idempotency_ttl;
        tokio::task::spawn_blocking(move || {
            AuthService::new(system_token, token_pepper, session_ttl, idempotency_ttl)
        })
        .await
        .map_err(|_| KernelError::Crypto)?
    }

    pub fn main_database_url(&self) -> &str {
        self.main_database_url.expose_secret()
    }

    pub fn audit_database_url(&self) -> &str {
        self.audit_database_url.expose_secret()
    }

    pub fn migrator_database_url(&self) -> Option<&str> {
        self.migrator_database_url
            .as_ref()
            .map(|secret| secret.expose_secret())
    }

    pub const fn bind_addr(&self) -> SocketAddr {
        self.bind_addr
    }

    pub fn log_filter(&self) -> &str {
        &self.log_filter
    }
}

fn required_secret(name: &'static str) -> Result<SecretString, ConfigError> {
    match env::var(name) {
        Ok(value) if !value.is_empty() => Ok(SecretString::from(value)),
        Ok(_) => Err(ConfigError::Invalid {
            name,
            reason: "value must not be empty".to_owned(),
        }),
        Err(env::VarError::NotPresent) => Err(ConfigError::Missing(name)),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::Invalid {
            name,
            reason: "value is not valid Unicode".to_owned(),
        }),
    }
}

pub(crate) fn optional_secret(name: &'static str) -> Result<Option<SecretString>, ConfigError> {
    match env::var(name) {
        Ok(value) if !value.is_empty() => Ok(Some(SecretString::from(value))),
        Ok(_) => Err(ConfigError::Invalid {
            name,
            reason: "value must not be empty when set".to_owned(),
        }),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::Invalid {
            name,
            reason: "value is not valid Unicode".to_owned(),
        }),
    }
}

fn ttl(name: &'static str, maximum: u64) -> Result<u64, ConfigError> {
    let raw = optional_secret(name)?;
    let value = match raw {
        None => 86400,
        Some(v) => v
            .expose_secret()
            .parse::<u64>()
            .map_err(|_| ConfigError::Invalid {
                name,
                reason: "invalid duration".to_owned(),
            })?,
    };
    if !(60..=maximum).contains(&value) {
        return Err(ConfigError::Invalid {
            name,
            reason: "duration is out of range".to_owned(),
        });
    }
    Ok(value)
}

fn optional_string(name: &'static str) -> Option<String> {
    match env::var(name) {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn strict_env(name: &'static str) -> Result<Option<String>, ConfigError> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::Invalid {
            name,
            reason: "value is not valid Unicode".to_owned(),
        }),
    }
}

fn parse_bool(name: &'static str, default: bool) -> Result<bool, ConfigError> {
    match strict_env(name)? {
        None => Ok(default),
        Some(raw) => match raw.as_str() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(ConfigError::Invalid {
                name,
                reason: "expected one of true, false, 1, 0".to_owned(),
            }),
        },
    }
}

fn parse_bounded_u32(
    name: &'static str,
    default: u32,
    minimum: u32,
    maximum: u32,
) -> Result<u32, ConfigError> {
    match strict_env(name)? {
        None => Ok(default),
        Some(raw) => {
            let value = raw.parse::<u32>().map_err(|_| ConfigError::Invalid {
                name,
                reason: "invalid integer".to_owned(),
            })?;
            if !(minimum..=maximum).contains(&value) {
                return Err(ConfigError::Invalid {
                    name,
                    reason: format!("value must be between {minimum} and {maximum}"),
                });
            }
            Ok(value)
        }
    }
}

fn parse_bounded_u64(
    name: &'static str,
    default: u64,
    minimum: u64,
    maximum: u64,
) -> Result<u64, ConfigError> {
    match strict_env(name)? {
        None => Ok(default),
        Some(raw) => {
            let value = raw.parse::<u64>().map_err(|_| ConfigError::Invalid {
                name,
                reason: "invalid integer".to_owned(),
            })?;
            if !(minimum..=maximum).contains(&value) {
                return Err(ConfigError::Invalid {
                    name,
                    reason: format!("value must be between {minimum} and {maximum}"),
                });
            }
            Ok(value)
        }
    }
}
