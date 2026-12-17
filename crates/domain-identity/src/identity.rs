use crate::{BoxFuture, IdentityError};
use jixia_contracts::{
    CredentialId, CredentialKind, CredentialStatus, PrincipalId, PrincipalKind, PrincipalStatus,
    TenantId, UtcTimestamp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrincipalSummary {
    pub id: PrincipalId,
    pub tenant_id: TenantId,
    pub kind: PrincipalKind,
    pub email: Option<String>,
    pub display_name: String,
    pub status: PrincipalStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialMaterial {
    pub id: CredentialId,
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub credential_kind: CredentialKind,
    pub secret_hash: String,
    pub status: CredentialStatus,
    pub expires_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPrincipalRegistration {
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub display_name: String,
    pub email: String,
    pub credential_id: CredentialId,
    pub credential_kind: CredentialKind,
    pub credential_secret_hash: String,
}

/// Persistence port for principals and password credentials used by login and
/// self-registration in PR-2.
pub trait IdentityRepository: Send + Sync {
    fn find_principal_by_email<'a>(
        &'a self,
        tenant_id: TenantId,
        normalized_email: String,
    ) -> BoxFuture<'a, Result<Option<PrincipalSummary>, IdentityError>>;

    fn find_active_credential<'a>(
        &'a self,
        tenant_id: TenantId,
        principal_id: PrincipalId,
    ) -> BoxFuture<'a, Result<Option<CredentialMaterial>, IdentityError>>;

    fn create_human_with_credential<'a>(
        &'a self,
        registration: NewPrincipalRegistration,
    ) -> BoxFuture<'a, Result<PrincipalSummary, IdentityError>>;
}
