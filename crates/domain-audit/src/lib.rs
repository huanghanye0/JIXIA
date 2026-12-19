use jixia_contracts::{ApprovalStatus, AuditDecision, ResourceId};
use thiserror::Error;

pub const REASON_ALLOW: &str = "authz.allow";
pub const REASON_REQUIRE_APPROVAL: &str = "authz.require_approval";
pub const REASON_PRINCIPAL_NOT_ACTIVE: &str = "authz.principal_not_active";
pub const REASON_SPACE_DELETED: &str = "authz.space_deleted";
pub const REASON_EXPLICIT_DENY: &str = "authz.explicit_deny";
pub const REASON_CAPABILITY_NOT_GRANTED: &str = "authz.capability_not_granted";
pub const RESOURCE_KIND_RESOURCE: &str = "resource";
pub const RESOURCE_KIND_AUTHORIZATION: &str = "authorization";
pub const RESOURCE_KIND_DELEGATION_GRANT: &str = "delegation_grant";
pub const RESOURCE_KIND_APPROVAL_REQUEST: &str = "approval_request";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AuditError {
    #[error("unknown audit decision: {0}")]
    UnknownAuditDecision(String),
    #[error("unknown approval status: {0}")]
    UnknownApprovalStatus(String),
    #[error("audit projection requires a valid resource identifier for resource rows")]
    InvalidResourceIdentifier,
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] jixia_kernel_boundary::BoundaryError),
}

impl AuditError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownAuditDecision(_)
            | Self::UnknownApprovalStatus(_)
            | Self::InvalidResourceIdentifier
            | Self::Boundary(_) => "INTERNAL_ERROR",
        }
    }
}

pub fn parse_audit_decision(raw: &str) -> Result<AuditDecision, AuditError> {
    match raw {
        "allow" => Ok(AuditDecision::Allow),
        "deny" => Ok(AuditDecision::Deny),
        "require_approval" => Ok(AuditDecision::RequireApproval),
        other => Err(AuditError::UnknownAuditDecision(other.to_owned())),
    }
}

pub const fn audit_decision_as_str(decision: AuditDecision) -> &'static str {
    match decision {
        AuditDecision::Allow => "allow",
        AuditDecision::Deny => "deny",
        AuditDecision::RequireApproval => "require_approval",
    }
}

pub fn parse_approval_status(raw: &str) -> Result<ApprovalStatus, AuditError> {
    match raw {
        "pending" => Ok(ApprovalStatus::Pending),
        "approved" => Ok(ApprovalStatus::Approved),
        "rejected" => Ok(ApprovalStatus::Rejected),
        "expired" => Ok(ApprovalStatus::Expired),
        other => Err(AuditError::UnknownApprovalStatus(other.to_owned())),
    }
}

pub const fn approval_status_as_str(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Rejected => "rejected",
        ApprovalStatus::Expired => "expired",
    }
}

/// W2-D1A locked projection: `core.audit_logs.resource_id` only maps to the
/// typed `ResourceId` DTO when `resource_kind == "resource"`.
pub fn project_resource_id(
    resource_kind: &str,
    resource_uuid_text: Option<&str>,
) -> Result<Option<ResourceId>, AuditError> {
    if resource_kind != RESOURCE_KIND_RESOURCE {
        return Ok(None);
    }
    match resource_uuid_text {
        None => Ok(None),
        Some(raw) => ResourceId::parse(&format!("res_{raw}"))
            .map(Some)
            .map_err(|_| AuditError::InvalidResourceIdentifier),
    }
}
