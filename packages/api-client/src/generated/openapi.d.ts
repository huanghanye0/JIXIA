export interface paths {
    "/healthz": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Liveness probe. */
        get: operations["getHealthz"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/readyz": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Readiness probe. */
        get: operations["getReadyz"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/auth/login": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Authenticate a principal in a tenant and issue a bearer session. */
        post: operations["login"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/auth/register": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Self-register when tenant policy allows and return a bearer session with the personal organization. */
        post: operations["register"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/auth/logout": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Revoke the current session credential. */
        post: operations["logout"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/auth/me": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Return the authenticated principal. */
        get: operations["getMe"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/system/tenants": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Provision a tenant with optional initial admin. */
        post: operations["createSystemTenant"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/system/tenants/{tenant_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Fetch a tenant as platform operator. */
        get: operations["getSystemTenant"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/system/tenants/{tenant_id}/bootstrap-admin": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Create the first admin of an uninitialized tenant. */
        post: operations["bootstrapSystemTenantAdmin"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/tenant": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Return the current tenant. */
        get: operations["getSelfTenant"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update the current tenant. */
        patch: operations["updateSelfTenant"];
        trace?: never;
    };
    "/api/v1/organizations": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List organizations. */
        get: operations["listOrganizations"];
        put?: never;
        /** Create a standard organization. */
        post: operations["createOrganization"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/organizations/{organization_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get an organization. */
        get: operations["getOrganization"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update an organization. */
        patch: operations["updateOrganization"];
        trace?: never;
    };
    "/api/v1/organizations/{organization_id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Apply a lifecycle transition. */
        post: operations["transitionOrganization"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/principals": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List principals. */
        get: operations["listPrincipals"];
        put?: never;
        /** Create a principal. */
        post: operations["createPrincipal"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/principals/{principal_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a principal. */
        get: operations["getPrincipal"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update a principal. */
        patch: operations["updatePrincipal"];
        trace?: never;
    };
    "/api/v1/principals/{principal_id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Apply a principal lifecycle transition. */
        post: operations["transitionPrincipal"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/principals/{principal_id}/credentials": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List credentials of a principal. */
        get: operations["listCredentials"];
        put?: never;
        /** Create a credential for a principal. */
        post: operations["createCredential"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Revoke a credential. */
        post: operations["revokeCredential"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/organizations/{organization_id}/memberships": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List organization memberships. */
        get: operations["listOrganizationMemberships"];
        put?: never;
        /** Invite a principal to an organization. */
        post: operations["createOrganizationMembership"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/organizations/{organization_id}/memberships/{membership_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update an organization membership. */
        patch: operations["updateOrganizationMembership"];
        trace?: never;
    };
    "/api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Apply a membership transition. */
        post: operations["transitionOrganizationMembership"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List spaces visible to the caller. */
        get: operations["listSpaces"];
        put?: never;
        /** Create a space. */
        post: operations["createSpace"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces/{space_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a space. */
        get: operations["getSpace"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update a space. */
        patch: operations["updateSpace"];
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Apply a space lifecycle transition. */
        post: operations["transitionSpace"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/policies": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List policies of a space. */
        get: operations["listSpacePolicies"];
        put?: never;
        /** Create a space policy. */
        post: operations["createSpacePolicy"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/policies/{policy_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update a space policy. */
        patch: operations["updateSpacePolicy"];
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/configuration": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get the space configuration. */
        get: operations["getSpaceConfiguration"];
        /** Replace the space configuration with optimistic locking. */
        put: operations["putSpaceConfiguration"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/memberships": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List space memberships. */
        get: operations["listSpaceMemberships"];
        put?: never;
        /** Add a principal to a space. */
        post: operations["createSpaceMembership"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/spaces/{space_id}/memberships/{membership_id}/transitions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Apply a space membership transition. */
        post: operations["transitionSpaceMembership"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/roles": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List roles. */
        get: operations["listRoles"];
        put?: never;
        /** Create a role. */
        post: operations["createRole"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/roles/{role_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a role. */
        get: operations["getRole"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Update a role. */
        patch: operations["updateRole"];
        trace?: never;
    };
    "/api/v1/permissions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List permissions. */
        get: operations["listPermissions"];
        put?: never;
        /** Create a permission. */
        post: operations["createPermission"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/roles/{role_id}/permissions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List permissions bound to a role. */
        get: operations["listRolePermissions"];
        put?: never;
        /** Bind a permission to a role. */
        post: operations["bindRolePermission"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/roles/{role_id}/permissions/{permission_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Unbind a permission from a role. */
        delete: operations["unbindRolePermission"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/role-assignments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List role assignments. */
        get: operations["listRoleAssignments"];
        put?: never;
        /** Assign a role to a principal. */
        post: operations["createRoleAssignment"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/delegation-grants": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List delegation grants. */
        get: operations["listDelegationGrants"];
        put?: never;
        /** Create a single-hop delegation grant. */
        post: operations["createDelegationGrant"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/delegation-grants/{grant_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a delegation grant. */
        get: operations["getDelegationGrant"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/delegation-grants/{grant_id}/revoke": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Revoke a delegation grant. */
        post: operations["revokeDelegationGrant"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/authz/check": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Evaluate the three-state PDP decision. */
        post: operations["checkAuthorization"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/resources": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List resource registry entries. */
        get: operations["listResources"];
        put?: never;
        /** Register a resource index entry. */
        post: operations["createResource"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/resources/{resource_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get a resource index entry. */
        get: operations["getResource"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/resources/resolve": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Resolve a resource reference within the caller tenant. */
        post: operations["resolveResource"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/v1/audit-logs": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List immutable audit log entries. */
        get: operations["listAuditLogs"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @enum {string} */
        ErrorCode: "UNAUTHENTICATED" | "FORBIDDEN" | "NOT_FOUND" | "VALIDATION_FAILED" | "CONFLICT" | "IDEMPOTENCY_KEY_CONFLICT" | "INVALID_STATE_TRANSITION" | "RATE_LIMITED" | "PRECONDITION_FAILED" | "INTERNAL_ERROR";
        ErrorDetail: {
            field: string;
            message: string;
            code?: components["schemas"]["ErrorCode"];
        };
        Problem: {
            type: string;
            title: string;
            status: number;
            detail?: string;
            instance?: string;
            code: components["schemas"]["ErrorCode"];
            trace_id?: string;
            errors?: components["schemas"]["ErrorDetail"][];
        };
        /** AgentRunId */
        AgentRunId: string;
        /** AgentRun */
        AgentRun: {
            id: components["schemas"]["AgentRunId"];
            tenant_id: components["schemas"]["TenantId"];
            space_id: components["schemas"]["SpaceId"];
            agent_principal_id: components["schemas"]["PrincipalId"];
            /** @enum {string} */
            status: "created" | "queued" | "running" | "waiting_for_tool" | "waiting_for_approval" | "paused" | "completed" | "failed" | "cancelled" | "timed_out";
            correlation_id: components["schemas"]["UuidString"];
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
            completed_at?: components["schemas"]["UtcTimestamp"] | null;
        };
        /** ApprovalRequestId */
        ApprovalRequestId: string;
        /** ApprovalRequest */
        ApprovalRequest: {
            id: components["schemas"]["ApprovalRequestId"];
            tenant_id: components["schemas"]["TenantId"];
            space_id?: components["schemas"]["SpaceId"] | null;
            requester_principal_id: components["schemas"]["PrincipalId"];
            capability_id: components["schemas"]["CapabilityId"];
            resource_id?: components["schemas"]["ResourceId"] | null;
            /** @enum {string} */
            status: "pending" | "approved" | "rejected" | "expired";
            reason_code: components["schemas"]["ReasonCode"];
            correlation_id: components["schemas"]["UuidString"];
            created_at: components["schemas"]["UtcTimestamp"];
            decided_at?: components["schemas"]["UtcTimestamp"] | null;
            decided_by_principal_id?: components["schemas"]["PrincipalId"] | null;
        };
        /** AuditLogId */
        AuditLogId: string;
        /** AuditLog */
        AuditLog: {
            id: components["schemas"]["AuditLogId"];
            tenant_id: components["schemas"]["TenantId"];
            occurred_at: components["schemas"]["UtcTimestamp"];
            actor_principal_id?: components["schemas"]["PrincipalId"] | null;
            delegated_by_principal_id?: components["schemas"]["PrincipalId"] | null;
            action: string;
            resource_kind: components["schemas"]["ResourceKind"];
            resource_id?: components["schemas"]["ResourceId"] | null;
            /** @enum {string} */
            decision: "allow" | "deny" | "require_approval";
            reason_code: components["schemas"]["ReasonCode"];
            correlation_id: components["schemas"]["UuidString"];
            event_id?: components["schemas"]["EventId"] | null;
        };
        /**
         * AuthSessionResponse
         * @description Strict login and registration session response with bearer credential metadata.
         */
        AuthSessionResponse: {
            access_token: string;
            /** @constant */
            token_type: "Bearer";
            expires_at: components["schemas"]["UtcTimestamp"];
            principal: components["schemas"]["Principal"];
            /** @description Included when registration atomically creates the personal organization. */
            personal_organization?: components["schemas"]["Organization"];
        };
        /** CapabilityId */
        CapabilityId: string;
        /** CredentialId */
        CredentialId: string;
        /** Credential */
        Credential: {
            id: components["schemas"]["CredentialId"];
            tenant_id: components["schemas"]["TenantId"];
            principal_id: components["schemas"]["PrincipalId"];
            /** @enum {string} */
            credential_kind: "password" | "api_token" | "service_key";
            /** @enum {string} */
            status: "active" | "revoked";
            expires_at?: components["schemas"]["UtcTimestamp"] | null;
            revoked_at?: components["schemas"]["UtcTimestamp"] | null;
            created_at: components["schemas"]["UtcTimestamp"];
        };
        /** DelegationGrantId */
        DelegationGrantId: string;
        /** DelegationGrant */
        DelegationGrant: {
            id: components["schemas"]["DelegationGrantId"];
            tenant_id: components["schemas"]["TenantId"];
            delegator_principal_id: components["schemas"]["PrincipalId"];
            delegate_principal_id: components["schemas"]["PrincipalId"];
            capabilities: components["schemas"]["CapabilityId"][];
            /** @constant */
            max_depth: 1;
            /** @enum {string} */
            status: "active" | "expired" | "revoked";
            expires_at: components["schemas"]["UtcTimestamp"];
            created_at: components["schemas"]["UtcTimestamp"];
            revoked_at?: components["schemas"]["UtcTimestamp"] | null;
        };
        /** EventEnvelope */
        EventEnvelope: {
            event_id: components["schemas"]["EventId"];
            event_type: components["schemas"]["EventType"];
            event_version: number;
            tenant_id: components["schemas"]["TenantId"];
            correlation_id: components["schemas"]["UuidString"];
            causation_id?: components["schemas"]["UuidString"] | null;
            hop_count: number;
            actor_principal_id?: components["schemas"]["PrincipalId"] | null;
            payload: components["schemas"]["EventPayload"];
            occurred_at: components["schemas"]["UtcTimestamp"];
        };
        /** EventId */
        EventId: string;
        /** EventPayload */
        EventPayload: {
            /** @enum {string} */
            entity_type: "tenant" | "organization" | "principal" | "credential" | "space" | "membership" | "space_policy" | "space_configuration" | "role" | "permission" | "role_assignment" | "delegation_grant" | "resource" | "approval_request" | "agent_run";
            entity_id: string;
            /** @enum {string} */
            operation: "created" | "updated" | "deleted" | "transitioned" | "revoked";
        };
        /** EventType */
        EventType: string;
        /** MembershipId */
        MembershipId: string;
        /** OrganizationId */
        OrganizationId: string;
        /** OrganizationMembership */
        OrganizationMembership: {
            id: components["schemas"]["MembershipId"];
            tenant_id: components["schemas"]["TenantId"];
            organization_id: components["schemas"]["OrganizationId"];
            principal_id: components["schemas"]["PrincipalId"];
            /** @enum {string} */
            member_role: "owner" | "admin" | "member";
            /** @enum {string} */
            status: "invited" | "active" | "suspended" | "left" | "revoked";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /** Organization */
        Organization: {
            id: components["schemas"]["OrganizationId"];
            tenant_id: components["schemas"]["TenantId"];
            /** @enum {string} */
            organization_kind: "personal" | "standard";
            owner_principal_id?: components["schemas"]["PrincipalId"] | null;
            slug: components["schemas"]["Slug"];
            name: string;
            /** @enum {string} */
            status: "active" | "suspended" | "archived";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        } & unknown;
        /** OutboxEvent */
        OutboxEvent: {
            id: components["schemas"]["EventId"];
            tenant_id: components["schemas"]["TenantId"];
            event_type: components["schemas"]["EventType"];
            event_version: number;
            correlation_id: components["schemas"]["UuidString"];
            causation_id?: components["schemas"]["UuidString"] | null;
            hop_count: number;
            actor_principal_id?: components["schemas"]["PrincipalId"] | null;
            payload: components["schemas"]["EventPayload"];
            /** @enum {string} */
            status: "pending" | "dispatched" | "dead_letter";
            attempts: number;
            available_at: components["schemas"]["UtcTimestamp"];
            dispatched_at?: components["schemas"]["UtcTimestamp"] | null;
            created_at: components["schemas"]["UtcTimestamp"];
        };
        /** PermissionId */
        PermissionId: string;
        /** Permission */
        Permission: {
            id: components["schemas"]["PermissionId"];
            tenant_id: components["schemas"]["TenantId"];
            capability_id: components["schemas"]["CapabilityId"];
            /** @enum {string} */
            risk_level: "low" | "medium" | "high" | "critical";
            description: string;
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /** PrincipalId */
        PrincipalId: string;
        /** PrincipalRoleAssignment */
        PrincipalRoleAssignment: {
            id: components["schemas"]["RoleAssignmentId"];
            tenant_id: components["schemas"]["TenantId"];
            principal_id: components["schemas"]["PrincipalId"];
            role_id: components["schemas"]["RoleId"];
            /** @enum {string} */
            scope_kind: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
            created_at: components["schemas"]["UtcTimestamp"];
        } & (unknown & unknown & unknown);
        /** Principal */
        Principal: {
            id: components["schemas"]["PrincipalId"];
            tenant_id: components["schemas"]["TenantId"];
            /** @enum {string} */
            kind: "human" | "agent" | "service";
            email?: string | null;
            display_name: string;
            /** @enum {string} */
            status: "active" | "suspended" | "revoked";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        } & (unknown & unknown & unknown);
        /** ReasonCode */
        ReasonCode: string;
        /** ResourceId */
        ResourceId: string;
        /** ResourceKind */
        ResourceKind: string;
        /** ResourceRef */
        ResourceRef: {
            resource_id: components["schemas"]["ResourceId"];
            scope: components["schemas"]["ResourceScope"];
        };
        /** ResourceScope */
        ResourceScope: {
            /** @constant */
            kind: "tenant";
            tenant_id: components["schemas"]["TenantId"];
        } | {
            /** @constant */
            kind: "organization";
            tenant_id: components["schemas"]["TenantId"];
            organization_id: components["schemas"]["OrganizationId"];
        } | {
            /** @constant */
            kind: "space";
            tenant_id: components["schemas"]["TenantId"];
            organization_id: components["schemas"]["OrganizationId"];
            space_id: components["schemas"]["SpaceId"];
        };
        /** Resource */
        Resource: {
            id: components["schemas"]["ResourceId"];
            tenant_id: components["schemas"]["TenantId"];
            resource_kind: components["schemas"]["ResourceKind"];
            /** @enum {string} */
            resource_scope: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
            display_name: string;
            /** @enum {string} */
            status: "active" | "archived" | "deleted";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        } & (unknown & unknown & unknown);
        /** RoleAssignmentId */
        RoleAssignmentId: string;
        /** RoleId */
        RoleId: string;
        /** Role */
        Role: {
            id: components["schemas"]["RoleId"];
            tenant_id: components["schemas"]["TenantId"];
            /** @enum {string} */
            scope_kind: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
            name: string;
            description?: string | null;
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        } & (unknown & unknown & unknown);
        /** Slug */
        Slug: string;
        /** SpaceConfigId */
        SpaceConfigId: string;
        /** SpaceConfiguration */
        SpaceConfiguration: {
            id: components["schemas"]["SpaceConfigId"];
            tenant_id: components["schemas"]["TenantId"];
            space_id: components["schemas"]["SpaceId"];
            version: number;
            require_approval_for_high_risk: boolean;
            allow_agent_autonomy: boolean;
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /** SpaceId */
        SpaceId: string;
        /** SpaceMembership */
        SpaceMembership: {
            id: components["schemas"]["MembershipId"];
            tenant_id: components["schemas"]["TenantId"];
            space_id: components["schemas"]["SpaceId"];
            organization_id: components["schemas"]["OrganizationId"];
            principal_id: components["schemas"]["PrincipalId"];
            /** @enum {string} */
            status: "invited" | "active" | "suspended" | "left" | "revoked";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /** SpacePolicyId */
        SpacePolicyId: string;
        /** SpacePolicy */
        SpacePolicy: {
            id: components["schemas"]["SpacePolicyId"];
            tenant_id: components["schemas"]["TenantId"];
            space_id: components["schemas"]["SpaceId"];
            /** @enum {string} */
            effect: "allow" | "deny" | "require_approval";
            principal_id?: components["schemas"]["PrincipalId"] | null;
            principal_kind?: ("human" | "agent" | "service") | null;
            capability_id: components["schemas"]["CapabilityId"];
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /** Space */
        Space: {
            id: components["schemas"]["SpaceId"];
            tenant_id: components["schemas"]["TenantId"];
            organization_id: components["schemas"]["OrganizationId"];
            slug: components["schemas"]["Slug"];
            name: string;
            /** @enum {string} */
            visibility: "private" | "organization" | "public";
            /** @enum {string} */
            status: "active" | "archived" | "deleted";
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
            deleted_at?: components["schemas"]["UtcTimestamp"] | null;
        };
        /**
         * SystemTenantCreateResponse
         * @description Strict system tenant provisioning response with optional admin and personal organization.
         */
        SystemTenantCreateResponse: {
            tenant: components["schemas"]["Tenant"];
            /** @description Returned only when initial_admin is supplied; otherwise null. */
            personal_organization: components["schemas"]["Organization"] | null;
            /** @description Returned only when initial_admin is supplied; otherwise null or omitted. */
            initial_admin_principal?: components["schemas"]["Principal"] | null;
        };
        /** TenantId */
        TenantId: string;
        /** Tenant */
        Tenant: {
            id: components["schemas"]["TenantId"];
            slug: components["schemas"]["Slug"];
            name: string;
            /** @enum {string} */
            status: "active" | "suspended" | "archived";
            allow_self_registration: boolean;
            created_at: components["schemas"]["UtcTimestamp"];
            updated_at: components["schemas"]["UtcTimestamp"];
        };
        /**
         * UtcTimestamp
         * Format: date-time
         * @description Canonical RFC 3339 UTC timestamp ending in Z within the jiff representable range.
         */
        UtcTimestamp: string;
        /** UuidString */
        UuidString: string;
        LoginRequest: {
            tenant_slug: string;
            email: string;
            password: string;
        };
        RegisterRequest: {
            tenant_slug: string;
            email: string;
            password: string;
            display_name: string;
        };
        InitialAdmin: {
            email: string;
            display_name: string;
            password: string;
        };
        SystemTenantCreateRequest: {
            slug: string;
            name: string;
            initial_admin?: components["schemas"]["InitialAdmin"];
        };
        SystemBootstrapAdminRequest: {
            email: string;
            display_name: string;
            password: string;
        };
        TenantUpdateRequest: {
            name?: string;
            allow_self_registration?: boolean;
        };
        OrganizationCreateRequest: {
            slug: string;
            name: string;
        };
        OrganizationUpdateRequest: {
            slug?: string;
            name?: string;
        };
        StateTransitionRequest: {
            to_status: string;
        };
        PrincipalCreateRequest: {
            /** @enum {string} */
            kind: "human" | "agent" | "service";
            email?: string | null;
            display_name: string;
        };
        PrincipalUpdateRequest: {
            email?: string | null;
            display_name?: string;
        };
        CredentialCreateRequest: {
            /** @enum {string} */
            credential_kind: "password" | "api_token" | "service_key";
            secret: string;
            expires_at?: components["schemas"]["UtcTimestamp"] | null;
        };
        OrganizationMembershipCreateRequest: {
            principal_id: components["schemas"]["PrincipalId"];
            /** @enum {string} */
            member_role: "owner" | "admin" | "member";
        };
        OrganizationMembershipUpdateRequest: {
            /** @enum {string} */
            member_role: "owner" | "admin" | "member";
        };
        SpaceCreateRequest: {
            organization_id: components["schemas"]["OrganizationId"];
            slug: string;
            name: string;
            /** @enum {string} */
            visibility: "private" | "organization" | "public";
        };
        SpaceUpdateRequest: {
            slug?: string;
            name?: string;
            /** @enum {string} */
            visibility?: "private" | "organization" | "public";
        };
        SpacePolicyCreateRequest: {
            /** @enum {string} */
            effect: "allow" | "deny" | "require_approval";
            principal_id?: components["schemas"]["PrincipalId"] | null;
            principal_kind?: ("human" | "agent" | "service") | null;
            capability_id: components["schemas"]["CapabilityId"];
        };
        SpacePolicyUpdateRequest: {
            /** @enum {string} */
            effect?: "allow" | "deny" | "require_approval";
            principal_id?: components["schemas"]["PrincipalId"] | null;
            principal_kind?: ("human" | "agent" | "service") | null;
            capability_id?: components["schemas"]["CapabilityId"];
        };
        SpaceConfigurationPutRequest: {
            version: number;
            require_approval_for_high_risk: boolean;
            allow_agent_autonomy: boolean;
        };
        SpaceMembershipCreateRequest: {
            principal_id: components["schemas"]["PrincipalId"];
        };
        RoleCreateRequest: {
            /** @enum {string} */
            scope_kind: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
            name: string;
            description?: string | null;
        };
        RoleUpdateRequest: {
            name?: string;
            description?: string | null;
        };
        PermissionCreateRequest: {
            capability_id: components["schemas"]["CapabilityId"];
            /** @enum {string} */
            risk_level: "low" | "medium" | "high" | "critical";
            description: string;
        };
        RolePermissionBindRequest: {
            permission_id: components["schemas"]["PermissionId"];
        };
        RoleAssignmentCreateRequest: {
            principal_id: components["schemas"]["PrincipalId"];
            role_id: components["schemas"]["RoleId"];
            /** @enum {string} */
            scope_kind: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
        };
        DelegationGrantCreateRequest: {
            delegator_principal_id: components["schemas"]["PrincipalId"];
            delegate_principal_id: components["schemas"]["PrincipalId"];
            capabilities: components["schemas"]["CapabilityId"][];
            /** @constant */
            max_depth: 1;
            expires_at: components["schemas"]["UtcTimestamp"];
        };
        AuthzCheckRequest: {
            principal_id: components["schemas"]["PrincipalId"];
            capability_id: components["schemas"]["CapabilityId"];
            scope: components["schemas"]["ResourceScope"];
        };
        AuthzDecisionResponse: {
            /** @enum {string} */
            decision: "allow" | "deny" | "require_approval";
            reason_code: string;
        };
        ResourceCreateRequest: {
            resource_kind: string;
            /** @enum {string} */
            resource_scope: "tenant" | "organization" | "space";
            organization_id?: components["schemas"]["OrganizationId"] | null;
            space_id?: components["schemas"]["SpaceId"] | null;
            display_name: string;
        };
        ResourceResolveRequest: {
            resource_id: components["schemas"]["ResourceId"];
            scope: components["schemas"]["ResourceScope"];
        };
        OrganizationList: {
            items: components["schemas"]["Organization"][];
            next_cursor?: string | null;
        };
        PrincipalList: {
            items: components["schemas"]["Principal"][];
            next_cursor?: string | null;
        };
        CredentialList: {
            items: components["schemas"]["Credential"][];
            next_cursor?: string | null;
        };
        OrganizationMembershipList: {
            items: components["schemas"]["OrganizationMembership"][];
            next_cursor?: string | null;
        };
        SpaceList: {
            items: components["schemas"]["Space"][];
            next_cursor?: string | null;
        };
        SpaceMembershipList: {
            items: components["schemas"]["SpaceMembership"][];
            next_cursor?: string | null;
        };
        SpacePolicyList: {
            items: components["schemas"]["SpacePolicy"][];
            next_cursor?: string | null;
        };
        RoleList: {
            items: components["schemas"]["Role"][];
            next_cursor?: string | null;
        };
        PermissionList: {
            items: components["schemas"]["Permission"][];
            next_cursor?: string | null;
        };
        PrincipalRoleAssignmentList: {
            items: components["schemas"]["PrincipalRoleAssignment"][];
            next_cursor?: string | null;
        };
        DelegationGrantList: {
            items: components["schemas"]["DelegationGrant"][];
            next_cursor?: string | null;
        };
        ResourceList: {
            items: components["schemas"]["Resource"][];
            next_cursor?: string | null;
        };
        AuditLogList: {
            items: components["schemas"]["AuditLog"][];
            next_cursor?: string | null;
        };
    };
    responses: {
        /** @description Validation failed (RFC 9457 problem+json). */
        BadRequest: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Authentication failed. */
        Unauthorized: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Authorization denied. */
        Forbidden: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Resource not found. */
        NotFound: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description State or uniqueness conflict. */
        Conflict: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Optimistic lock precondition failed. */
        PreconditionFailed: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Rate limit exceeded. */
        RateLimited: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
        /** @description Unexpected server error. */
        InternalError: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/problem+json": components["schemas"]["Problem"];
            };
        };
    };
    parameters: {
        /** @description Client supplied idempotency key (1..=128 visible ASCII). */
        IdempotencyKey: string;
        /** @description Opaque UUIDv7 keyset cursor. */
        Cursor: string;
        /** @description Page size. */
        Limit: number;
    };
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    getHealthz: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getReadyz: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    login: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["LoginRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuthSessionResponse"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    register: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RegisterRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuthSessionResponse"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    logout: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getMe: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createSystemTenant: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SystemTenantCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SystemTenantCreateResponse"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getSystemTenant: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                tenant_id: components["schemas"]["TenantId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tenant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    bootstrapSystemTenantAdmin: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                tenant_id: components["schemas"]["TenantId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SystemBootstrapAdminRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getSelfTenant: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tenant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateSelfTenant: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["TenantUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tenant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listOrganizations: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OrganizationList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createOrganization: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OrganizationCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getOrganization: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                organization_id: components["schemas"]["OrganizationId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateOrganization: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                organization_id: components["schemas"]["OrganizationId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OrganizationUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    transitionOrganization: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                organization_id: components["schemas"]["OrganizationId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StateTransitionRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listPrincipals: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PrincipalList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createPrincipal: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PrincipalCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getPrincipal: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                principal_id: components["schemas"]["PrincipalId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updatePrincipal: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                principal_id: components["schemas"]["PrincipalId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PrincipalUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    transitionPrincipal: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                principal_id: components["schemas"]["PrincipalId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StateTransitionRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Principal"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listCredentials: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path: {
                principal_id: components["schemas"]["PrincipalId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CredentialList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createCredential: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                principal_id: components["schemas"]["PrincipalId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CredentialCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Credential"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    revokeCredential: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                principal_id: components["schemas"]["PrincipalId"];
                credential_id: components["schemas"]["CredentialId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Credential"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listOrganizationMemberships: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path: {
                organization_id: components["schemas"]["OrganizationId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OrganizationMembershipList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createOrganizationMembership: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                organization_id: components["schemas"]["OrganizationId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OrganizationMembershipCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OrganizationMembership"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateOrganizationMembership: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                organization_id: components["schemas"]["OrganizationId"];
                membership_id: components["schemas"]["MembershipId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OrganizationMembershipUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OrganizationMembership"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    transitionOrganizationMembership: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                organization_id: components["schemas"]["OrganizationId"];
                membership_id: components["schemas"]["MembershipId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StateTransitionRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OrganizationMembership"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listSpaces: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createSpace: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpaceCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Space"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getSpace: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Space"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateSpace: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpaceUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Space"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    transitionSpace: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StateTransitionRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Space"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listSpacePolicies: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpacePolicyList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createSpacePolicy: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpacePolicyCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpacePolicy"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateSpacePolicy: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
                policy_id: components["schemas"]["SpacePolicyId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpacePolicyUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpacePolicy"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getSpaceConfiguration: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceConfiguration"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    putSpaceConfiguration: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpaceConfigurationPutRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceConfiguration"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listSpaceMemberships: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceMembershipList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createSpaceMembership: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SpaceMembershipCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceMembership"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    transitionSpaceMembership: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                space_id: components["schemas"]["SpaceId"];
                membership_id: components["schemas"]["MembershipId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StateTransitionRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SpaceMembership"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listRoles: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RoleList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createRole: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RoleCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Role"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getRole: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                role_id: components["schemas"]["RoleId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Role"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    updateRole: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                role_id: components["schemas"]["RoleId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RoleUpdateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Role"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listPermissions: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PermissionList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createPermission: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PermissionCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Permission"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listRolePermissions: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                role_id: components["schemas"]["RoleId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PermissionList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    bindRolePermission: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                role_id: components["schemas"]["RoleId"];
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RolePermissionBindRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Permission"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    unbindRolePermission: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                role_id: components["schemas"]["RoleId"];
                permission_id: components["schemas"]["PermissionId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listRoleAssignments: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PrincipalRoleAssignmentList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createRoleAssignment: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RoleAssignmentCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PrincipalRoleAssignment"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listDelegationGrants: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DelegationGrantList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createDelegationGrant: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DelegationGrantCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DelegationGrant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getDelegationGrant: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                grant_id: components["schemas"]["DelegationGrantId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DelegationGrant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    revokeDelegationGrant: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path: {
                grant_id: components["schemas"]["DelegationGrantId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DelegationGrant"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    checkAuthorization: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AuthzCheckRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuthzDecisionResponse"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listResources: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ResourceList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    createResource: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ResourceCreateRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Resource"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    getResource: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                resource_id: components["schemas"]["ResourceId"];
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Resource"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    resolveResource: {
        parameters: {
            query?: never;
            header?: {
                /** @description Client supplied idempotency key (1..=128 visible ASCII). */
                "Idempotency-Key"?: components["parameters"]["IdempotencyKey"];
            };
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ResourceResolveRequest"];
            };
        };
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Resource"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
    listAuditLogs: {
        parameters: {
            query?: {
                /** @description Opaque UUIDv7 keyset cursor. */
                cursor?: components["parameters"]["Cursor"];
                /** @description Page size. */
                limit?: components["parameters"]["Limit"];
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful operation. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuditLogList"];
                };
            };
            400: components["responses"]["BadRequest"];
            401: components["responses"]["Unauthorized"];
            403: components["responses"]["Forbidden"];
            404: components["responses"]["NotFound"];
            409: components["responses"]["Conflict"];
            412: components["responses"]["PreconditionFailed"];
            429: components["responses"]["RateLimited"];
            500: components["responses"]["InternalError"];
        };
    };
}
