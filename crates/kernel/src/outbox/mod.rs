use jixia_contracts::{EntityType, EventOperation, PrincipalId, TenantId, UuidString};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Waker};

pub mod consumer;
pub mod dispatcher;
pub mod repository;
pub mod retention;
pub mod transport;

pub use consumer::try_claim_consumer_receipt;
pub use dispatcher::{DispatchReport, OutboxDispatcher};
pub use repository::{
    enqueue_derived_event, insert_outbox_event, record_allowed_write,
    record_allowed_write_attributed,
};
pub use retention::RetentionReport;
pub use transport::{DeliveryError, DeliveryReceipt, EventTransport, TracingTransport};

pub use jixia_domain_events::{BackoffPolicy, DeadLetterReason, DeliveryOutcome, DispatchAction};

pub const EVENT_TENANT_UPDATED: &str = "tenant.updated";
pub const EVENT_ORGANIZATION_CREATED: &str = "organization.created";
pub const EVENT_ORGANIZATION_UPDATED: &str = "organization.updated";
pub const EVENT_ORGANIZATION_TRANSITIONED: &str = "organization.transitioned";
pub const EVENT_PRINCIPAL_CREATED: &str = "principal.created";
pub const EVENT_PRINCIPAL_UPDATED: &str = "principal.updated";
pub const EVENT_PRINCIPAL_TRANSITIONED: &str = "principal.transitioned";
pub const EVENT_CREDENTIAL_CREATED: &str = "credential.created";
pub const EVENT_CREDENTIAL_REVOKED: &str = "credential.revoked";
pub const EVENT_SPACE_CREATED: &str = "space.created";
pub const EVENT_SPACE_UPDATED: &str = "space.updated";
pub const EVENT_SPACE_TRANSITIONED: &str = "space.transitioned";
pub const EVENT_SPACE_POLICY_CREATED: &str = "space_policy.created";
pub const EVENT_SPACE_POLICY_UPDATED: &str = "space_policy.updated";
pub const EVENT_SPACE_CONFIGURATION_UPDATED: &str = "space_configuration.updated";
pub const EVENT_ORGANIZATION_MEMBERSHIP_CREATED: &str = "organization_membership.created";
pub const EVENT_ORGANIZATION_MEMBERSHIP_UPDATED: &str = "organization_membership.updated";
pub const EVENT_ORGANIZATION_MEMBERSHIP_TRANSITIONED: &str = "organization_membership.transitioned";
pub const EVENT_SPACE_MEMBERSHIP_CREATED: &str = "space_membership.created";
pub const EVENT_SPACE_MEMBERSHIP_TRANSITIONED: &str = "space_membership.transitioned";
pub const EVENT_ROLE_CREATED: &str = "role.created";
pub const EVENT_ROLE_UPDATED: &str = "role.updated";
pub const EVENT_PERMISSION_CREATED: &str = "permission.created";
pub const EVENT_ROLE_PERMISSION_CREATED: &str = "role_permission.created";
pub const EVENT_ROLE_PERMISSION_DELETED: &str = "role_permission.deleted";
pub const EVENT_ROLE_ASSIGNMENT_CREATED: &str = "role_assignment.created";
pub const EVENT_DELEGATION_GRANT_CREATED: &str = "delegation_grant.created";
pub const EVENT_DELEGATION_GRANT_REVOKED: &str = "delegation_grant.revoked";
pub const EVENT_RESOURCE_CREATED: &str = "resource.created";
pub const EVENT_APPROVAL_REQUEST_CREATED: &str = "approval_request.created";

pub struct AllowedWrite<D: fmt::Display> {
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: D,
    pub operation: EventOperation,
    pub resource_kind: &'static str,
    pub resource_id: uuid::Uuid,
}

pub struct NewOutboxEvent<'a> {
    pub tenant_id: TenantId,
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: &'a str,
    pub operation: EventOperation,
    pub actor_principal_id: Option<PrincipalId>,
    pub correlation_id: UuidString,
}

pub(crate) struct ShutdownSignal {
    future: Pin<Box<dyn Future<Output = ()> + Send>>,
    complete: bool,
}

impl ShutdownSignal {
    pub(crate) fn new<F>(future: F) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        Self {
            future: Box::pin(future),
            complete: false,
        }
    }

    pub(crate) fn is_complete(&mut self) -> bool {
        if self.complete {
            return true;
        }
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        if self.future.as_mut().poll(&mut context).is_ready() {
            self.complete = true;
        }
        self.complete
    }

    fn poll_complete(&mut self, context: &mut Context<'_>) -> bool {
        if self.complete {
            return true;
        }
        if self.future.as_mut().poll(context).is_ready() {
            self.complete = true;
        }
        self.complete
    }
}
