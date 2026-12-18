use crate::config::{optional_secret, ConfigError};
use jixia_contracts::{InitialAdmin, Slug, SystemTenantCreateRequest};
use jixia_domain_identity::{normalize_email, validate_name, validate_password};
use jixia_kernel::{AuthService, DbPools, KernelError};
use secrecy::{ExposeSecret, SecretString};

#[derive(Debug, Clone)]
pub enum BootstrapEnvConfig {
    Disabled,
    Enabled {
        slug: Slug,
        name: String,
        email: String,
        display_name: String,
        password: SecretString,
    },
}

impl BootstrapEnvConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let slug = optional_secret("JIXIA_BOOTSTRAP_TENANT_SLUG")?;
        let email = optional_secret("JIXIA_BOOTSTRAP_ADMIN_EMAIL")?;
        let password = optional_secret("JIXIA_BOOTSTRAP_ADMIN_PASSWORD")?;
        let name = optional_secret("JIXIA_BOOTSTRAP_TENANT_NAME")?;
        let display_name = optional_secret("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME")?;
        let all_absent = slug.is_none()
            && email.is_none()
            && password.is_none()
            && name.is_none()
            && display_name.is_none();
        if all_absent {
            return Ok(Self::Disabled);
        }
        let invalid = |name: &'static str, reason: &str| ConfigError::Invalid {
            name,
            reason: reason.to_owned(),
        };
        let (Some(slug), Some(email), Some(password)) = (slug, email, password) else {
            return Err(invalid(
                "JIXIA_BOOTSTRAP_TENANT_SLUG",
                "bootstrap requires tenant slug, administrator email and password together",
            ));
        };
        let slug = Slug::parse(slug.expose_secret())
            .map_err(|_| invalid("JIXIA_BOOTSTRAP_TENANT_SLUG", "invalid tenant slug"))?;
        let email = normalize_email(email.expose_secret())
            .map_err(|_| invalid("JIXIA_BOOTSTRAP_ADMIN_EMAIL", "invalid administrator email"))?;
        validate_password(password.expose_secret()).map_err(|_| {
            invalid(
                "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
                "invalid administrator password",
            )
        })?;
        let name = name.map_or_else(
            || slug.as_str().to_owned(),
            |v| v.expose_secret().to_owned(),
        );
        let display_name = display_name.map_or_else(
            || "Administrator".to_owned(),
            |v| v.expose_secret().to_owned(),
        );
        validate_name(&name)
            .map_err(|_| invalid("JIXIA_BOOTSTRAP_TENANT_NAME", "invalid tenant name"))?;
        validate_name(&display_name).map_err(|_| {
            invalid(
                "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
                "invalid administrator display name",
            )
        })?;
        Ok(Self::Enabled {
            slug,
            name,
            email,
            display_name,
            password,
        })
    }
}

pub async fn run_env_bootstrap(
    pools: &DbPools,
    auth: &AuthService,
    config: &BootstrapEnvConfig,
) -> Result<(), KernelError> {
    match config {
        BootstrapEnvConfig::Disabled => Ok(()),
        BootstrapEnvConfig::Enabled {
            slug,
            name,
            email,
            display_name,
            password,
        } => {
            auth.bootstrap_environment(
                pools,
                SystemTenantCreateRequest {
                    slug: slug.clone(),
                    name: name.clone(),
                    initial_admin: Some(InitialAdmin {
                        email: email.clone(),
                        display_name: display_name.clone(),
                        password: password.expose_secret().to_owned(),
                    }),
                },
            )
            .await
        }
    }
}
