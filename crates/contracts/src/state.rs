use crate::error::ContractError;
use serde::{Deserialize, Serialize};

macro_rules! entity_state {
    ($status:ident, $entity:literal, $transition:ident, [$($terminal:ident),+ $(,)?], [$($variant:ident),+ $(,)?], [$($from:ident => $to:ident),+ $(,)?]) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $status {
            $($variant),+
        }

        impl $status {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant)),+
                }
            }

            pub const fn is_terminal(self) -> bool {
                matches!(self, $(Self::$terminal)|+)
            }

            pub const fn can_transition_to(self, next: Self) -> bool {
                matches!((self, next), $( (Self::$from, Self::$to) )|+)
            }
        }

        pub fn $transition(current: $status, next: $status) -> Result<$status, ContractError> {
            if current.can_transition_to(next) {
                Ok(next)
            } else {
                Err(ContractError::InvalidStateTransition {
                    entity: $entity,
                    from: current.as_str(),
                    to: next.as_str(),
                })
            }
        }
    };
}

entity_state!(
    TenantStatus,
    "tenant",
    transition_tenant,
    [Archived],
    [Active, Suspended, Archived],
    [Active => Suspended, Suspended => Active, Active => Archived, Suspended => Archived]
);

entity_state!(
    OrganizationStatus,
    "organization",
    transition_organization,
    [Archived],
    [Active, Suspended, Archived],
    [Active => Suspended, Suspended => Active, Active => Archived, Suspended => Archived]
);

entity_state!(
    PrincipalStatus,
    "principal",
    transition_principal,
    [Revoked],
    [Active, Suspended, Revoked],
    [Active => Suspended, Suspended => Active, Active => Revoked, Suspended => Revoked]
);

entity_state!(
    CredentialStatus,
    "credential",
    transition_credential,
    [Revoked],
    [Active, Revoked],
    [Active => Revoked]
);

entity_state!(
    SpaceStatus,
    "space",
    transition_space,
    [Deleted],
    [Active, Archived, Deleted],
    [Active => Archived, Archived => Active, Active => Deleted, Archived => Deleted]
);

entity_state!(
    MembershipStatus,
    "membership",
    transition_membership,
    [Left, Revoked],
    [Invited, Active, Suspended, Left, Revoked],
    [
        Invited => Active,
        Invited => Revoked,
        Active => Suspended,
        Active => Left,
        Active => Revoked,
        Suspended => Active,
        Suspended => Left,
        Suspended => Revoked
    ]
);

entity_state!(
    DelegationGrantStatus,
    "delegation_grant",
    transition_delegation_grant,
    [Expired, Revoked],
    [Active, Expired, Revoked],
    [Active => Expired, Active => Revoked]
);

entity_state!(
    AgentRunStatus,
    "agent_run",
    transition_agent_run,
    [Completed, Failed, Cancelled, TimedOut],
    [
        Created,
        Queued,
        Running,
        WaitingForTool,
        WaitingForApproval,
        Paused,
        Completed,
        Failed,
        Cancelled,
        TimedOut
    ],
    [
        Created => Queued,
        Created => Cancelled,
        Queued => Running,
        Queued => Cancelled,
        Queued => TimedOut,
        Running => WaitingForTool,
        Running => WaitingForApproval,
        Running => Paused,
        Running => Completed,
        Running => Failed,
        Running => Cancelled,
        Running => TimedOut,
        WaitingForTool => Running,
        WaitingForTool => Failed,
        WaitingForTool => Cancelled,
        WaitingForTool => TimedOut,
        WaitingForApproval => Running,
        WaitingForApproval => Failed,
        WaitingForApproval => Cancelled,
        WaitingForApproval => TimedOut,
        Paused => Running,
        Paused => Cancelled,
        Paused => TimedOut
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Private,
    Organization,
    Public,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizationKind {
    Personal,
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialKind {
    Password,
    ApiToken,
    ServiceKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberRole {
    Owner,
    Admin,
    Member,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    Tenant,
    Organization,
    Space,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyEffect {
    Allow,
    Deny,
    RequireApproval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditDecision {
    Allow,
    Deny,
    RequireApproval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceStatus {
    Active,
    Archived,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Dispatched,
    DeadLetter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Expired,
}
