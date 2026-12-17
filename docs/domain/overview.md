# Domain Overview

This document is the conceptual ER overview for the 17 core tables. The
authoritative DDL is `contracts/database/v1/core-schema.sql`; the architecture
rationale is in
[ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md) and
[ADR 0006](../decisions/0006-bounded-context-enforcement.md).

## ER diagram

```mermaid
erDiagram
    TENANTS ||--o{ PRINCIPALS : scopes
    TENANTS ||--o{ ORGANIZATIONS : scopes
    TENANTS ||--o{ PRINCIPAL_CREDENTIALS : scopes
    TENANTS ||--o{ ORGANIZATION_MEMBERSHIPS : scopes
    TENANTS ||--o{ SPACES : scopes
    TENANTS ||--o{ SPACE_MEMBERSHIPS : scopes
    TENANTS ||--o{ SPACE_POLICIES : scopes
    TENANTS ||--o{ SPACE_CONFIGURATIONS : scopes
    TENANTS ||--o{ ROLES : scopes
    TENANTS ||--o{ PERMISSIONS : scopes
    TENANTS ||--o{ ROLE_PERMISSIONS : scopes
    TENANTS ||--o{ PRINCIPAL_ROLE_ASSIGNMENTS : scopes
    TENANTS ||--o{ DELEGATION_GRANTS : scopes
    TENANTS ||--o{ RESOURCES : scopes
    TENANTS ||--o{ AUDIT_LOGS : scopes
    TENANTS ||--o{ OUTBOX_EVENTS : scopes

    PRINCIPALS ||--o| ORGANIZATIONS : "personal owner"
    PRINCIPALS ||--o{ PRINCIPAL_CREDENTIALS : has
    PRINCIPALS ||--o{ ORGANIZATION_MEMBERSHIPS : joins
    PRINCIPALS ||--o{ SPACE_MEMBERSHIPS : joins
    PRINCIPALS ||--o{ PRINCIPAL_ROLE_ASSIGNMENTS : receives
    PRINCIPALS ||--o{ DELEGATION_GRANTS : delegates

    ORGANIZATIONS ||--o{ SPACES : contains
    ORGANIZATIONS ||--o{ ORGANIZATION_MEMBERSHIPS : contains
    ORGANIZATIONS ||--o{ SPACES : scopes
    SPACES ||--o{ SPACE_MEMBERSHIPS : contains
    SPACES ||--o{ SPACE_POLICIES : governs
    SPACES ||--o| SPACE_CONFIGURATIONS : configures
    SPACES ||--o{ ROLES : scopes
    SPACES ||--o{ PRINCIPAL_ROLE_ASSIGNMENTS : scopes
    SPACES ||--o{ RESOURCES : indexes

    ROLES ||--o{ ROLE_PERMISSIONS : binds
    PERMISSIONS ||--o{ ROLE_PERMISSIONS : grants
    ROLES ||--o{ PRINCIPAL_ROLE_ASSIGNMENTS : assigned
```

## Ownership chain

```text
Tenant (tnt_)
  -> Organization (org_) [tenant_id NOT NULL]
       -> Space (spc_) [organization_id NOT NULL]
            -> SpacePolicy (pol_)
            -> SpaceConfiguration (cfg_)
            -> SpaceMembership (mbr_)
            -> Resource (res_)
  -> Principal (usr_ | agt_ | svc_)
       -> Credential (crd_)
       -> OrganizationMembership (mbr_)
       -> RoleAssignment (asn_)
       -> DelegationGrant (del_)
       -> Role (rol_)
            -> Permission (prm_) through role_permissions
  -> AuditLog (aud_) [append-only]
  -> OutboxEvent (evt_) [transactional outbox]
  -> ApprovalRequest (apr_) [reserved contract]
  -> AgentRun (run_) [reserved contract]
```

## Cardinalities

| Parent | Child | Cardinality | Required link |
|---|---|---|---|
| Tenant | Principal | 1 to many | `principals.tenant_id` |
| Tenant | Organization | 1 to many | `organizations.tenant_id` |
| Principal (human) | Personal Organization | 1 to 0..1 | partial unique `(tenant_id, owner_principal_id)` |
| Organization | Space | 1 to many | `spaces.organization_id NOT NULL` |
| Space | SpacePolicy | 1 to many | `space_policies.space_id` |
| Space | SpaceConfiguration | 1 to 0..1 | unique `(tenant_id, space_id)` |
| Principal | Credential | 1 to many | `principal_credentials.principal_id` |
| Organization | OrganizationMembership | 1 to many | `organization_memberships.organization_id` |
| Space | SpaceMembership | 1 to many | `space_memberships.space_id` |
| Role | Permission | many to many | `role_permissions` |
| Principal | RoleAssignment | 1 to many | `principal_role_assignments.principal_id` |
| Principal | DelegationGrant | 1 to many as delegator or delegate | `delegator_principal_id`, `delegate_principal_id` |

## Cross-table invariants

1. **Tenant binding:** every tenant-scoped table stores `tenant_id NOT NULL`
   and every foreign key to a tenant-scoped parent is composite
   `(tenant_id, parent_id)`. Cross-tenant references are impossible even for a
   superuser mistake.
2. **Personal organization uniqueness (D1):** a personal organization requires
   `owner_principal_id IS NOT NULL`; at most one personal organization exists
   per `(tenant_id, owner_principal_id)`. The owner foreign key is deferrable so
   human and personal organization can be inserted in one transaction.
3. **Space organization (D1):** `spaces.organization_id` is never nullable.
4. **Scope columns:** roles, role assignments and resources must satisfy the
   three-branch `scope_kind`/`resource_scope` check; `space` scope requires both
   organization and space.
5. **Delegation:** `max_depth = 1`, distinct delegator and delegate, non-empty
   capability array.
6. **State machines:** status values are closed enumerations enforced by SQL
   checks, Rust enums and JSON Schema enums. Illegal transitions return
   `INVALID_STATE_TRANSITION`.
7. **Audit immutability:** `core.audit_logs` is append-only. `jixia_app` has
   only `SELECT` and `INSERT`; `UPDATE` and `DELETE` are revoked and a trigger
   rejects them with SQLSTATE `42501`.
8. **Outbox hop limit:** `outbox_events.hop_count` is between `0` and `8`.
9. **RLS fail-closed:** all 17 tables have `ENABLE` and `FORCE ROW LEVEL
   SECURITY`, with `USING` and `WITH CHECK` bound to
   `NULLIF(current_setting('app.current_tenant_id', true), '')::uuid`.
10. **No domain payload in resource registry:** `core.resources` stores only
    identity, kind, scope, display name, status and timestamps.

## Bounded context placement

All seventeen core tables live in the `core` schema in Phase 0. Phase 1 keeps
`core` for shared foundational entities and adds bounded-context schemas only
through migration-controlled ports; cross-schema views are forbidden by
[ADR 0006](../decisions/0006-bounded-context-enforcement.md).
