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
        Ok(Self {
            system_token,
            token_pepper,
            session_ttl,
            idempotency_ttl,
            bootstrap,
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
