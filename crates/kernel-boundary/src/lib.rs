#![forbid(unsafe_code)]

//! Compile-time boundary typestates for the JIXIA kernel.
//!
//! The crate deliberately contains no runtime IO dependencies. PostgreSQL, HTTP
//! and transport implementations arrive in Phase 1 behind the port traits that
//! live here.

use core::fmt;
use core::marker::PhantomData;
use jixia_contracts::authz::{AuthorizationRequest, Decision};
use jixia_contracts::{EventEnvelope, PrincipalId, TenantId, UuidString};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundaryError {
    ConnectionNotBound,
    TenantMismatch,
    InvalidContext,
}

impl fmt::Display for BoundaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConnectionNotBound => f.write_str("connection is not bound to a tenant"),
            Self::TenantMismatch => f.write_str("connection tenant does not match context tenant"),
            Self::InvalidContext => f.write_str("invalid kernel context"),
        }
    }
}

impl std::error::Error for BoundaryError {}

/// Port implemented by tenant-aware database connections in Phase 1.
pub trait TenantConnection {
    fn bind_tenant(&mut self, tenant_id: TenantId) -> Result<(), BoundaryError>;
    fn bound_tenant(&self) -> Option<TenantId>;
}

/// Minimal reference connection used by tests and doctests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RawConnection {
    bound_tenant: Option<TenantId>,
}

impl RawConnection {
    pub const fn new() -> Self {
        Self { bound_tenant: None }
    }
}

impl TenantConnection for RawConnection {
    fn bind_tenant(&mut self, tenant_id: TenantId) -> Result<(), BoundaryError> {
        self.bound_tenant = Some(tenant_id);
        Ok(())
    }

    fn bound_tenant(&self) -> Option<TenantId> {
        self.bound_tenant
    }
}

/// Forging a context or guard through a struct literal is rejected:
///
/// ```compile_fail
/// use jixia_contracts::{PrincipalId, PrincipalKind, TenantId};
/// use jixia_kernel_boundary::{RawConnection, TenantContext, TenantTxGuard};
///
/// let context = TenantContext {
///     tenant_id: TenantId::new_v7(),
///     actor_principal_id: PrincipalId::new_v7(PrincipalKind::Human),
/// };
/// let mut connection = RawConnection::new();
/// let _guard = TenantTxGuard {
///     connection: &mut connection,
///     context,
/// };
/// ```
/// Authenticated tenant context. Fields are private so callers cannot forge it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantContext {
    tenant_id: TenantId,
    actor_principal_id: PrincipalId,
}

impl TenantContext {
    pub const fn new(tenant_id: TenantId, actor_principal_id: PrincipalId) -> Self {
        Self {
            tenant_id,
            actor_principal_id,
        }
    }

    pub const fn tenant_id(&self) -> TenantId {
        self.tenant_id
    }

    pub const fn actor_principal_id(&self) -> PrincipalId {
        self.actor_principal_id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemPurpose {
    Bootstrap,
    TenantProvisioning,
    OutboxDispatch,
}

/// Platform context used only by `systemBearerAuth` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemContext {
    purpose: SystemPurpose,
    correlation_id: Option<UuidString>,
}

impl SystemContext {
    pub const fn new(purpose: SystemPurpose) -> Self {
        Self {
            purpose,
            correlation_id: None,
        }
    }

    pub const fn purpose(&self) -> SystemPurpose {
        self.purpose
    }

    pub const fn correlation_id(&self) -> Option<UuidString> {
        self.correlation_id
    }
}

/// Typestate proving that a transaction is bound to exactly one tenant.
///
/// Fields are private and the only constructor is [`TenantTxGuard::begin`].
///
/// ```
/// use jixia_contracts::{PrincipalId, PrincipalKind, TenantId};
/// use jixia_kernel_boundary::{RawConnection, TenantContext, TenantTxGuard};
///
/// let context = TenantContext::new(
///     TenantId::new_v7(),
///     PrincipalId::new_v7(PrincipalKind::Human),
/// );
/// let mut connection = RawConnection::new();
/// let guard = TenantTxGuard::begin(context, &mut connection);
/// assert!(guard.is_ok());
/// ```
///
/// Passing a raw connection into a tenant-scoped repository is rejected:
///
/// ```compile_fail
/// use jixia_kernel_boundary::{BoundaryError, RawConnection, SpaceRepository, TenantTxGuard};
///
/// struct Repo;
/// impl SpaceRepository for Repo {
///     fn count_spaces(&self, _tx: &TenantTxGuard<'_>) -> Result<u64, BoundaryError> {
///         Ok(0)
///     }
/// }
///
/// let repo = Repo;
/// let raw = RawConnection::new();
/// let _ = repo.count_spaces(&raw);
/// ```
pub struct TenantTxGuard<'conn> {
    connection: &'conn mut dyn TenantConnection,
    context: TenantContext,
}

impl<'conn> TenantTxGuard<'conn> {
    pub fn begin(
        context: TenantContext,
        connection: &'conn mut dyn TenantConnection,
    ) -> Result<Self, BoundaryError> {
        connection.bind_tenant(context.tenant_id())?;
        if connection.bound_tenant() != Some(context.tenant_id()) {
            return Err(BoundaryError::TenantMismatch);
        }
        Ok(Self {
            connection,
            context,
        })
    }

    pub const fn tenant_id(&self) -> TenantId {
        self.context.tenant_id()
    }

    pub const fn context(&self) -> &TenantContext {
        &self.context
    }

    pub fn connection(&mut self) -> &mut dyn TenantConnection {
        self.connection
    }
}

/// Tenant-scoped repository contract used by port-level examples.
pub trait SpaceRepository {
    fn count_spaces(&self, tx: &TenantTxGuard<'_>) -> Result<u64, BoundaryError>;
}

/// Denied audit records cannot enter the allowed transaction path:
///
/// ```compile_fail
/// use jixia_contracts::UuidString;
/// use jixia_kernel_boundary::{
///     AllowedAudit, AuditChannel, AuditRecord, BoundaryError, DeniedAudit, TenantTxGuard,
/// };
///
/// fn only_allowed(
///     _tx: &TenantTxGuard<'_>,
///     _audit: AuditChannel<AllowedAudit>,
/// ) -> Result<(), BoundaryError> {
///     Ok(())
/// }
///
/// fn misuse(tx: &TenantTxGuard<'_>) -> Result<(), BoundaryError> {
///     let record = AuditRecord {
///         action: "space.updated".to_owned(),
///         reason_code: "authz.explicit_deny".to_owned(),
///         correlation_id: UuidString::new_v7(),
///     };
///     let denied: AuditChannel<DeniedAudit> = AuditChannel::denied(record);
///     only_allowed(tx, denied)
/// }
/// ```
pub struct AllowedAudit;
pub struct DeniedAudit;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub action: String,
    pub reason_code: String,
    pub correlation_id: UuidString,
}

/// Audit payload tagged by its decision channel.
pub struct AuditChannel<State> {
    record: AuditRecord,
    _state: PhantomData<State>,
}

impl<State> AuditChannel<State> {
    pub const fn record(&self) -> &AuditRecord {
        &self.record
    }
}

impl AuditChannel<AllowedAudit> {
    pub const fn allowed(record: AuditRecord) -> Self {
        Self {
            record,
            _state: PhantomData,
        }
    }

    /// Allowed decisions commit atomically in the business transaction.
    pub fn commit_in_tx(self, _tx: &TenantTxGuard<'_>) -> Result<(), BoundaryError> {
        Ok(())
    }
}

impl AuditChannel<DeniedAudit> {
    pub const fn denied(record: AuditRecord) -> Self {
        Self {
            record,
            _state: PhantomData,
        }
    }

    /// Denied and approval-gated decisions leave the main pool via a sink.
    pub fn send_to_sink(self, sink: &mut dyn DeniedAuditSink) -> Result<(), BoundaryError> {
        sink.persist(self.record)
    }
}

/// Sink backed by the dedicated audit pool in Phase 1.
pub trait DeniedAuditSink {
    fn persist(&mut self, record: AuditRecord) -> Result<(), BoundaryError>;
}

/// Port to the authorization policy decision point.
pub trait Authorizer {
    fn decide(&self, request: &AuthorizationRequest<'_>) -> Decision;
}

/// Port for transactional outbox writes.
pub trait OutboxWriter {
    fn enqueue(
        &mut self,
        tx: &TenantTxGuard<'_>,
        event: &EventEnvelope,
    ) -> Result<(), BoundaryError>;
}
