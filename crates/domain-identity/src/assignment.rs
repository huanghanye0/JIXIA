use crate::role::validate_role_scope;
use crate::IdentityError;
use jixia_contracts::{OrganizationId, ScopeKind, SpaceId};

pub fn validate_assignment_scope(
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> Result<(), IdentityError> {
    validate_role_scope(scope_kind, organization_id, space_id)
}

pub fn validate_assignment_against_role(
    role_scope_kind: ScopeKind,
    role_organization_id: Option<OrganizationId>,
    role_space_id: Option<SpaceId>,
    assignment_scope_kind: ScopeKind,
    assignment_organization_id: Option<OrganizationId>,
    assignment_space_id: Option<SpaceId>,
) -> Result<(), IdentityError> {
    validate_role_scope(role_scope_kind, role_organization_id, role_space_id)?;
    validate_assignment_scope(
        assignment_scope_kind,
        assignment_organization_id,
        assignment_space_id,
    )?;
    if role_scope_kind != assignment_scope_kind
        || role_organization_id != assignment_organization_id
        || role_space_id != assignment_space_id
    {
        return Err(IdentityError::ValidationFailed {
            reason: "role assignment scope does not match role scope",
        });
    }
    Ok(())
}
