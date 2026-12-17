use crate::{BoxFuture, IdentityError};
use jixia_contracts::{CredentialId, OrganizationId, PrincipalId, Slug, TenantId};
use jixia_kernel_boundary::SystemContext;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTenantBootstrap {
    pub tenant_id: TenantId,
    pub tenant_slug: Slug,
    pub tenant_name: String,
    pub admin_principal_id: PrincipalId,
    pub admin_email: String,
    pub admin_display_name: String,
    pub credential_id: CredentialId,
    pub credential_secret_hash: String,
    pub organization_id: OrganizationId,
    pub organization_slug: Slug,
    pub organization_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBootstrapAdmin {
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub email: String,
    pub display_name: String,
    pub credential_id: CredentialId,
    pub credential_secret_hash: String,
    pub organization_id: OrganizationId,
    pub organization_slug: Slug,
    pub organization_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapOutcome {
    pub tenant_id: TenantId,
    pub initial_admin_principal_id: PrincipalId,
    pub personal_organization_id: OrganizationId,
    pub created: bool,
}

/// Provisioning port used by `systemBearerAuth` operations and the self-hosted
/// bootstrap path in PR-2.
pub trait BootstrapRepository: Send + Sync {
    fn provision_tenant<'a>(
        &'a self,
        system: SystemContext,
        request: NewTenantBootstrap,
    ) -> BoxFuture<'a, Result<BootstrapOutcome, IdentityError>>;

    fn bootstrap_admin<'a>(
        &'a self,
        system: SystemContext,
        request: NewBootstrapAdmin,
    ) -> BoxFuture<'a, Result<BootstrapOutcome, IdentityError>>;
}
