use jixia_contracts::{
    validate_scope_fields, OrganizationId, ResourceId, ResourceScope, ResourceStatus, ScopeKind,
    SpaceId, SpaceStatus, TenantId, Visibility,
};
use std::collections::BTreeSet;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ResourceError {
    #[error("validation failed: {reason}")]
    ValidationFailed { reason: &'static str },
    #[error("invalid resource state: {reason}")]
    InvalidState { reason: &'static str },
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] jixia_kernel_boundary::BoundaryError),
}

impl ResourceError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::ValidationFailed { .. } => "VALIDATION_FAILED",
            Self::InvalidState { .. } => "INVALID_STATE_TRANSITION",
            Self::Boundary(_) => "INTERNAL_ERROR",
        }
    }

    pub const fn reason(&self) -> &'static str {
        match self {
            Self::ValidationFailed { reason } | Self::InvalidState { reason } => reason,
            Self::Boundary(_) => "kernel boundary violation",
        }
    }
}

pub fn parse_scope_kind(raw: &str) -> Result<ScopeKind, ResourceError> {
    match raw {
        "tenant" => Ok(ScopeKind::Tenant),
        "organization" => Ok(ScopeKind::Organization),
        "space" => Ok(ScopeKind::Space),
        _ => Err(ResourceError::ValidationFailed {
            reason: "unknown resource scope kind",
        }),
    }
}

pub const fn scope_kind_as_str(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Tenant => "tenant",
        ScopeKind::Organization => "organization",
        ScopeKind::Space => "space",
    }
}

pub fn parse_resource_status(raw: &str) -> Result<ResourceStatus, ResourceError> {
    match raw {
        "active" => Ok(ResourceStatus::Active),
        "archived" => Ok(ResourceStatus::Archived),
        "deleted" => Ok(ResourceStatus::Deleted),
        _ => Err(ResourceError::InvalidState {
            reason: "unknown resource status",
        }),
    }
}

pub const fn resource_status_as_str(status: ResourceStatus) -> &'static str {
    match status {
        ResourceStatus::Active => "active",
        ResourceStatus::Archived => "archived",
        ResourceStatus::Deleted => "deleted",
    }
}

pub fn validate_resource_scope_fields(
    kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> Result<(), ResourceError> {
    validate_scope_fields(kind, organization_id, space_id).map_err(|_| {
        ResourceError::ValidationFailed {
            reason: "resource_scope does not match organization_id and space_id",
        }
    })
}

pub fn resource_scope_from_parts(
    tenant_id: TenantId,
    kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> Result<ResourceScope, ResourceError> {
    validate_resource_scope_fields(kind, organization_id, space_id)?;
    match kind {
        ScopeKind::Tenant => Ok(ResourceScope::Tenant { tenant_id }),
        ScopeKind::Organization => Ok(ResourceScope::Organization {
            tenant_id,
            organization_id: organization_id.ok_or(ResourceError::ValidationFailed {
                reason: "organization scope requires organization_id",
            })?,
        }),
        ScopeKind::Space => Ok(ResourceScope::Space {
            tenant_id,
            organization_id: organization_id.ok_or(ResourceError::ValidationFailed {
                reason: "space scope requires organization_id",
            })?,
            space_id: space_id.ok_or(ResourceError::ValidationFailed {
                reason: "space scope requires space_id",
            })?,
        }),
    }
}

pub fn validate_display_name(raw: &str) -> Result<(), ResourceError> {
    let count = raw.chars().count();
    if count == 0 || count > 200 || raw.trim().is_empty() {
        return Err(ResourceError::ValidationFailed {
            reason: "display_name must be non-blank and between 1 and 200 characters",
        });
    }
    Ok(())
}

/// Hidden resource rule: deleted resources and resources owned by a deleted
/// space are uniformly invisible as 404.
pub fn is_resource_hidden(
    resource_status: ResourceStatus,
    owning_space_status: Option<SpaceStatus>,
) -> bool {
    resource_status == ResourceStatus::Deleted || owning_space_status == Some(SpaceStatus::Deleted)
}

pub fn space_is_consistent(
    requested_organization_id: Option<OrganizationId>,
    space_organization_id: OrganizationId,
) -> bool {
    requested_organization_id == Some(space_organization_id)
}

pub fn is_space_readable_by_visibility(visibility: Visibility, is_public_reader: bool) -> bool {
    visibility == Visibility::Public && is_public_reader
}

/// Pure model of the chunked Stage-1/Stage-2 keyset pagination algorithm.
/// Candidates arrive in descending identifier order; the returned cursor always
/// anchors the last visible item of the returned page.
pub fn paginate_visible_resource_ids(
    candidates_desc: &[ResourceId],
    limit: usize,
    chunk_size: usize,
    visible: &BTreeSet<ResourceId>,
) -> (Vec<ResourceId>, Option<ResourceId>) {
    if limit == 0 || chunk_size == 0 {
        return (Vec::new(), None);
    }
    let mut page = Vec::new();
    let mut offset = 0usize;
    let mut has_more_visible = false;
    while offset < candidates_desc.len() {
        let end = (offset + chunk_size).min(candidates_desc.len());
        for candidate in &candidates_desc[offset..end] {
            if !visible.contains(candidate) {
                continue;
            }
            if page.len() == limit {
                has_more_visible = true;
                break;
            }
            page.push(*candidate);
        }
        if has_more_visible {
            break;
        }
        offset = end;
    }
    let cursor = if has_more_visible {
        page.last().copied()
    } else {
        None
    };
    (page, cursor)
}
