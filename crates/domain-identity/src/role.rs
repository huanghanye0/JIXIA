use crate::IdentityError;
use jixia_contracts::{validate_scope_fields, OrganizationId, ScopeKind, SpaceId};

pub fn parse_scope_kind(raw: &str) -> Result<ScopeKind, IdentityError> {
    match raw {
        "tenant" => Ok(ScopeKind::Tenant),
        "organization" => Ok(ScopeKind::Organization),
        "space" => Ok(ScopeKind::Space),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown scope kind",
        }),
    }
}

pub const fn scope_kind_as_str(scope_kind: ScopeKind) -> &'static str {
    match scope_kind {
        ScopeKind::Tenant => "tenant",
        ScopeKind::Organization => "organization",
        ScopeKind::Space => "space",
    }
}

pub fn validate_role_scope(
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> Result<(), IdentityError> {
    validate_scope_fields(scope_kind, organization_id, space_id).map_err(|_| {
        IdentityError::ValidationFailed {
            reason: "scope_kind does not match organization_id and space_id presence",
        }
    })
}

pub fn is_reserved_tenant_admin_role(scope_kind: ScopeKind, name: &str) -> bool {
    scope_kind == ScopeKind::Tenant && name == "tenant_admin"
}
