#![forbid(unsafe_code)]

//! Pure domain ports and models for Phase 1 Wave 0 identity flows.
//!
//! The crate has no runtime IO dependencies. SQLx implementations live in
//! `crates/kernel` and depend on the ports defined here.

pub mod bootstrap;
pub mod credential;
pub mod error;
pub mod idempotency;
pub mod identity;
pub mod organization;
pub mod principal;
pub mod session;
pub mod tenant;
pub mod tenant_lookup;
pub mod validation;
pub use credential::{
    credential_kind_as_str, credential_status_as_str, parse_credential_kind,
    parse_credential_status,
};
pub use organization::{
    organization_status_as_str, parse_organization_kind, parse_organization_status,
};
pub use principal::{parse_principal_kind, parse_principal_status, principal_status_as_str};
pub use tenant::validate_tenant_update;
pub use validation::{
    normalize_email, personal_org_name, validate_credential_secret, validate_name,
    validate_password,
};

use std::future::Future;
use std::pin::Pin;

pub use bootstrap::{BootstrapOutcome, BootstrapRepository, NewBootstrapAdmin, NewTenantBootstrap};
pub use error::IdentityError;
pub use idempotency::{
    is_valid_idempotency_key, is_valid_route_template, IdempotencyKey, IdempotencyMethod,
    IdempotencyRecord, IdempotencyRepository, IdempotencyScope, RequestDigest,
    IDEMPOTENCY_KEY_MAX_LEN, PREAUTH_SCOPE_KEY, ROUTE_TEMPLATE_MAX_LEN, SCOPE_KEY_MAX_LEN,
    SYSTEM_SCOPE_KEY, TENANT_SCOPE_PREFIX,
};
pub use identity::{
    CredentialMaterial, IdentityRepository, NewPrincipalRegistration, PrincipalSummary,
};
pub use session::{
    parse_session_status, AuthSession, NewAuthSession, SessionRepository, SessionStatus,
    SessionToken, SessionTokenDigest, SESSION_TOKEN_HASH_LEN, SESSION_TOKEN_LEN,
    SESSION_TOKEN_PREFIX, SESSION_TOKEN_RANDOM_B64_LEN, SESSION_TOKEN_TENANT_HEX_LEN,
};
pub use tenant_lookup::{parse_tenant_status, TenantLookupRecord, TenantLookupRepository};

/// Boxed sendable future used by domain port traits.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
