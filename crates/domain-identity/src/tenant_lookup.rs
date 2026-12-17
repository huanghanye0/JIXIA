use crate::{BoxFuture, IdentityError};
use jixia_contracts::{Slug, TenantId, TenantStatus, UtcTimestamp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantLookupRecord {
    pub id: TenantId,
    pub slug: Slug,
    pub name: String,
    pub status: TenantStatus,
    pub allow_self_registration: bool,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

pub fn parse_tenant_status(raw: &str) -> Result<TenantStatus, IdentityError> {
    match raw {
        "active" => Ok(TenantStatus::Active),
        "suspended" => Ok(TenantStatus::Suspended),
        "archived" => Ok(TenantStatus::Archived),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown tenant status",
        }),
    }
}

/// Directory port backed by the two least-privilege SECURITY DEFINER lookup
/// functions in `core`.
pub trait TenantLookupRepository: Send + Sync {
    fn lookup_by_slug<'a>(
        &'a self,
        slug: Slug,
    ) -> BoxFuture<'a, Result<Option<TenantLookupRecord>, IdentityError>>;

    fn lookup_by_id<'a>(
        &'a self,
        tenant_id: TenantId,
    ) -> BoxFuture<'a, Result<Option<TenantLookupRecord>, IdentityError>>;
}
