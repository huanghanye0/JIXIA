use crate::Slug;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Unauthenticated,
    Forbidden,
    NotFound,
    ValidationFailed,
    Conflict,
    IdempotencyKeyConflict,
    InvalidStateTransition,
    RateLimited,
    PreconditionFailed,
    InternalError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorDetail {
    pub field: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    pub code: ErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ErrorDetail>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub tenant_slug: Slug,
    pub email: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    pub tenant_slug: Slug,
    pub email: String,
    pub password: String,
    pub display_name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialAdmin {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemBootstrapAdminRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

macro_rules! redacted_debug {
    ($ty:ty, $($field:ident),+ $(,)?) => {
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($ty))
                    $(.field(stringify!($field), &self.$field))+
                    .field("password", &"[REDACTED]")
                    .finish()
            }
        }
    };
}
redacted_debug!(LoginRequest, tenant_slug, email);
redacted_debug!(RegisterRequest, tenant_slug, email, display_name);
redacted_debug!(InitialAdmin, email, display_name);
redacted_debug!(SystemBootstrapAdminRequest, email, display_name);

#[derive(Debug, Clone, Serialize)]
pub struct SystemTenantCreateRequest {
    pub slug: Slug,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_admin: Option<InitialAdmin>,
}

struct OptionalField<T>(Option<T>);
impl<T> Default for OptionalField<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for OptionalField<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

impl<'de> Deserialize<'de> for SystemTenantCreateRequest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            slug: Slug,
            name: String,
            #[serde(default)]
            initial_admin: OptionalField<InitialAdmin>,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            slug: raw.slug,
            name: raw.name,
            initial_admin: raw.initial_admin.0,
        })
    }
}
