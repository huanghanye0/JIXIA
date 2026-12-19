#![forbid(unsafe_code)]

pub mod authz;
pub mod dto;
pub mod error;
pub mod events;
pub mod http_dto;
pub mod id;
pub use http_dto::{
    AuthzCheckRequest, AuthzDecisionResponse, CredentialCreateRequest,
    DelegationGrantCreateRequest, ErrorCode, ErrorDetail, InitialAdmin, LoginRequest,
    OrganizationCreateRequest, OrganizationMembershipCreateRequest,
    OrganizationMembershipUpdateRequest, OrganizationUpdateRequest, PatchField,
    PermissionCreateRequest, PrincipalCreateRequest, PrincipalUpdateRequest, Problem,
    RegisterRequest, ResourceCreateRequest, ResourceResolveRequest, RoleAssignmentCreateRequest,
    RoleCreateRequest, RolePermissionBindRequest, RoleUpdateRequest, SpaceConfigurationPutRequest,
    SpaceCreateRequest, SpaceMembershipCreateRequest, SpacePolicyCreateRequest,
    SpacePolicyUpdateRequest, SpaceUpdateRequest, StateTransitionRequest,
    SystemBootstrapAdminRequest, SystemTenantCreateRequest, TenantUpdateRequest,
};
pub mod pagination;
pub use pagination::{
    CursorEntity, KeysetCursor, ListResponse, PageLimit, DEFAULT_PAGE_LIMIT, MAX_CURSOR_LEN,
    MAX_PAGE_LIMIT, MIN_PAGE_LIMIT,
};
pub mod primitives;
pub mod resource;
pub mod state;
pub mod timestamp;

pub use authz::{
    effective_delegated_capabilities, enforce, evaluate, security_trim_list_stage1,
    security_trim_object_stage2, AuthorizationRequest, Decision, DelegationEvaluation, DenyReason,
    PeppedEvaluation, PolicyRule,
};
pub use dto::{
    validate_scope_fields, AgentRun, ApprovalRequest, AuditLog, AuthSessionResponse, Credential,
    DelegationGrant, Organization, OrganizationMembership, OutboxEvent, Permission, Principal,
    PrincipalRoleAssignment, Resource, Role, Space, SpaceConfiguration, SpaceMembership,
    SpacePolicy, SystemTenantCreateResponse, Tenant, TokenType,
};
pub use error::{ContractError, CODE_INVALID_STATE_TRANSITION};
pub use events::{EntityType, EventEnvelope, EventOperation, EventPayload, MAX_EVENT_HOP_COUNT};
pub use id::{
    AgentRunId, AnyEntityId, ApprovalRequestId, AuditLogId, CredentialId, DelegationGrantId,
    EventId, MembershipId, OrganizationId, PermissionId, PrincipalId, PrincipalKind, ResourceId,
    RoleAssignmentId, RoleId, SpaceConfigId, SpaceId, SpacePolicyId, TenantId, UuidString,
};
pub use primitives::{CapabilityId, EventType, ReasonCode, ResourceKind, Slug};
pub use resource::{ResourceRef, ResourceScope};
pub use state::{
    transition_agent_run, transition_credential, transition_delegation_grant,
    transition_membership, transition_organization, transition_principal, transition_space,
    transition_tenant, AgentRunStatus, ApprovalStatus, AuditDecision, CredentialKind,
    CredentialStatus, DelegationGrantStatus, MemberRole, MembershipStatus, OrganizationKind,
    OrganizationStatus, OutboxStatus, PolicyEffect, PrincipalStatus, ResourceStatus, RiskLevel,
    ScopeKind, SpaceStatus, TenantStatus, Visibility,
};
pub use timestamp::{parse_utc_timestamp, UtcTimestamp};
