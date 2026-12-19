use crate::audit::DeniedActionAudit;
use crate::{DbPools, KernelError, PgTenantTx};
use jixia_contracts::{
    ErrorCode, OrganizationId, PrincipalId, Space, SpaceId, SpaceStatus, TenantId, UuidString,
};
use jixia_domain_space::can_read_space_pure;

pub const REASON_TENANT_ADMIN_REQUIRED: &str = "authz.tenant_admin_required";
pub const REASON_ORG_ACTIVE_MEMBER_REQUIRED: &str = "authz.organization_active_member_required";
pub const REASON_ORG_MANAGER_REQUIRED: &str = "authz.organization_manager_required";
pub const REASON_SELF_OR_TENANT_ADMIN_REQUIRED: &str = "authz.self_or_tenant_admin_required";
pub const REASON_SPACE_NOT_VISIBLE: &str = "authz.space_not_visible";
pub const REASON_TENANT_ADMIN_OR_ORG_ACTIVE_MEMBER_REQUIRED: &str =
    "authz.tenant_admin_or_organization_active_member_required";
pub const REASON_TENANT_ADMIN_OR_ORG_MANAGER_REQUIRED: &str =
    "authz.tenant_admin_or_organization_manager_required";
pub const REASON_MEMBERSHIP_TRANSITION_FORBIDDEN: &str = "authz.membership_transition_forbidden";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardDecision {
    Allowed,
    Denied { reason_code: &'static str },
}

impl GuardDecision {
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

pub struct DeniedContext {
    pub action: &'static str,
    pub resource_kind: &'static str,
    pub resource_id: Option<uuid::Uuid>,
    pub reason_code: &'static str,
}

pub struct Wave1Guard;

impl Wave1Guard {
    pub async fn is_tenant_admin(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        actor: PrincipalId,
    ) -> Result<bool, KernelError> {
        let admin: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM core.principal_role_assignments a \
             JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
             WHERE a.tenant_id=$1 AND a.principal_id=$2 \
               AND a.scope_kind='tenant' AND a.organization_id IS NULL AND a.space_id IS NULL \
               AND r.scope_kind='tenant' AND r.organization_id IS NULL AND r.space_id IS NULL \
               AND r.name='tenant_admin')",
        )
        .bind(tenant_id.as_uuid())
        .bind(actor.as_uuid())
        .fetch_one(&mut *conn)
        .await?;
        Ok(admin)
    }

    pub async fn require_tenant_admin(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        actor: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if Self::is_tenant_admin(conn, tenant_id, actor).await? {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_TENANT_ADMIN_REQUIRED,
            })
        }
    }

    pub async fn is_org_active_member(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<bool, KernelError> {
        let member: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM core.organization_memberships \
             WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3 AND status='active')",
        )
        .bind(tenant_id.as_uuid())
        .bind(organization_id.as_uuid())
        .bind(actor.as_uuid())
        .fetch_one(&mut *conn)
        .await?;
        Ok(member)
    }

    pub async fn require_org_active_member(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if Self::is_org_active_member(conn, tenant_id, organization_id, actor).await? {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_ORG_ACTIVE_MEMBER_REQUIRED,
            })
        }
    }

    pub async fn is_org_manager(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<bool, KernelError> {
        let manager: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM core.organization_memberships \
             WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3 \
               AND status='active' AND member_role IN ('owner','admin'))",
        )
        .bind(tenant_id.as_uuid())
        .bind(organization_id.as_uuid())
        .bind(actor.as_uuid())
        .fetch_one(&mut *conn)
        .await?;
        Ok(manager)
    }

    pub async fn require_org_manager(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if Self::is_org_manager(conn, tenant_id, organization_id, actor).await? {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_ORG_MANAGER_REQUIRED,
            })
        }
    }

    pub async fn require_tenant_admin_or_org_active_member(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if Self::is_tenant_admin(conn, tenant_id, actor).await?
            || Self::is_org_active_member(conn, tenant_id, organization_id, actor).await?
        {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_TENANT_ADMIN_OR_ORG_ACTIVE_MEMBER_REQUIRED,
            })
        }
    }

    pub async fn require_tenant_admin_or_org_manager(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        organization_id: OrganizationId,
        actor: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if Self::is_tenant_admin(conn, tenant_id, actor).await?
            || Self::is_org_manager(conn, tenant_id, organization_id, actor).await?
        {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_TENANT_ADMIN_OR_ORG_MANAGER_REQUIRED,
            })
        }
    }

    pub async fn require_self_or_tenant_admin(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        actor: PrincipalId,
        target: PrincipalId,
    ) -> Result<GuardDecision, KernelError> {
        if actor == target || Self::is_tenant_admin(conn, tenant_id, actor).await? {
            Ok(GuardDecision::Allowed)
        } else {
            Ok(GuardDecision::Denied {
                reason_code: REASON_SELF_OR_TENANT_ADMIN_REQUIRED,
            })
        }
    }

    pub async fn is_space_active_member(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        space_id: SpaceId,
        actor: PrincipalId,
    ) -> Result<bool, KernelError> {
        let member: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM core.space_memberships \
             WHERE tenant_id=$1 AND space_id=$2 AND principal_id=$3 AND status='active')",
        )
        .bind(tenant_id.as_uuid())
        .bind(space_id.as_uuid())
        .bind(actor.as_uuid())
        .fetch_one(&mut *conn)
        .await?;
        Ok(member)
    }

    pub async fn can_read_space(
        conn: &mut sqlx::PgConnection,
        tenant_id: TenantId,
        actor: PrincipalId,
        space: &Space,
    ) -> Result<bool, KernelError> {
        if space.status == SpaceStatus::Deleted {
            return Ok(false);
        }
        let is_admin = Self::is_tenant_admin(conn, tenant_id, actor).await?;
        let is_org_member =
            Self::is_org_active_member(conn, tenant_id, space.organization_id, actor).await?;
        let is_org_manager =
            Self::is_org_manager(conn, tenant_id, space.organization_id, actor).await?;
        let is_space_member =
            Self::is_space_active_member(conn, tenant_id, space.id, actor).await?;
        Ok(can_read_space_pure(
            is_admin,
            space.visibility,
            space.status,
            is_org_member,
            is_space_member,
            is_org_manager,
        ))
    }
}

pub async fn deny_request(
    pools: &DbPools,
    tx: PgTenantTx<'_>,
    actor: PrincipalId,
    context: DeniedContext,
) -> Result<KernelError, KernelError> {
    let tenant_id = tx.tenant_id();
    tx.rollback().await?;
    pools
        .denied_audit_sink()
        .persist_denied_action(
            tenant_id,
            Some(actor),
            DeniedActionAudit {
                action: context.action,
                resource_kind: context.resource_kind,
                resource_id: context.resource_id,
                reason_code: context.reason_code,
            },
            UuidString::new_v7(),
        )
        .await?;
    Ok(KernelError::Request {
        code: ErrorCode::Forbidden,
        detail: "forbidden",
    })
}
