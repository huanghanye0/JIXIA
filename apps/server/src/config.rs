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
        Ok(Self {
            main_database_url,
            audit_database_url,
            migrator_database_url,
            bind_addr,
            log_filter,
        })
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

fn optional_secret(name: &'static str) -> Result<Option<SecretString>, ConfigError> {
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

fn optional_string(name: &'static str) -> Option<String> {
    match env::var(name) {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}
