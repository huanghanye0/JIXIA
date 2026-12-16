-- JIXIA OS Phase 0 authoritative PostgreSQL 19 core schema.
-- All 17 core tables live in the `core` schema, enforce FORCE ROW LEVEL SECURITY
-- and fail closed when app.current_tenant_id is unset or empty.

BEGIN;

CREATE SCHEMA core;

CREATE DOMAIN core.jixia_uuidv7 AS uuid
  CONSTRAINT jixia_uuidv7_check CHECK (
    VALUE::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
  );

CREATE ROLE jixia_app NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS LOGIN;

-- 1. core.tenants
CREATE TABLE core.tenants (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  slug TEXT NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended', 'archived')),
  allow_self_registration BOOLEAN NOT NULL DEFAULT FALSE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)
);

-- 2. core.principals
CREATE TABLE core.principals (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  kind TEXT NOT NULL CHECK (kind IN ('human', 'agent', 'service')),
  email TEXT,
  display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 200),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended', 'revoked')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT principals_tenant_id_key UNIQUE (tenant_id, id)
);

CREATE UNIQUE INDEX principals_tenant_email_unique
  ON core.principals (tenant_id, lower(email))
  WHERE email IS NOT NULL;

CREATE INDEX principals_tenant_kind_idx ON core.principals (tenant_id, kind);
CREATE INDEX principals_tenant_status_idx ON core.principals (tenant_id, status);

-- 3. core.organizations
CREATE TABLE core.organizations (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  organization_kind TEXT NOT NULL CHECK (organization_kind IN ('personal', 'standard')),
  owner_principal_id core.jixia_uuidv7,
  slug TEXT NOT NULL CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended', 'archived')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT organizations_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT organizations_tenant_slug_key UNIQUE (tenant_id, slug),
  CONSTRAINT organizations_personal_owner_check CHECK (
    (organization_kind = 'personal' AND owner_principal_id IS NOT NULL)
    OR organization_kind = 'standard'
  ),
  CONSTRAINT organizations_owner_fk FOREIGN KEY (tenant_id, owner_principal_id)
    REFERENCES core.principals (tenant_id, id)
    DEFERRABLE INITIALLY DEFERRED
);

CREATE UNIQUE INDEX organizations_tenant_personal_owner_unique
  ON core.organizations (tenant_id, owner_principal_id)
  WHERE organization_kind = 'personal';

CREATE INDEX organizations_tenant_kind_idx
  ON core.organizations (tenant_id, organization_kind, status);

-- 4. core.principal_credentials
CREATE TABLE core.principal_credentials (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  principal_id core.jixia_uuidv7 NOT NULL,
  credential_kind TEXT NOT NULL CHECK (credential_kind IN ('password', 'api_token', 'service_key')),
  secret_hash TEXT NOT NULL CHECK (length(secret_hash) > 0),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked')),
  expires_at TIMESTAMPTZ,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT principal_credentials_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT principal_credentials_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX principal_credentials_tenant_principal_idx
  ON core.principal_credentials (tenant_id, principal_id, status);

-- 5. core.organization_memberships
CREATE TABLE core.organization_memberships (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  organization_id core.jixia_uuidv7 NOT NULL,
  principal_id core.jixia_uuidv7 NOT NULL,
  member_role TEXT NOT NULL DEFAULT 'member' CHECK (member_role IN ('owner', 'admin', 'member')),
  status TEXT NOT NULL DEFAULT 'invited' CHECK (status IN ('invited', 'active', 'suspended', 'left', 'revoked')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT organization_memberships_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT organization_memberships_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT organization_memberships_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX organization_memberships_tenant_org_principal_idx
  ON core.organization_memberships (tenant_id, organization_id, principal_id);
CREATE INDEX organization_memberships_tenant_principal_idx
  ON core.organization_memberships (tenant_id, principal_id);

-- 6. core.spaces
CREATE TABLE core.spaces (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  organization_id core.jixia_uuidv7 NOT NULL,
  slug TEXT NOT NULL CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  visibility TEXT NOT NULL DEFAULT 'private' CHECK (visibility IN ('private', 'organization', 'public')),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived', 'deleted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  deleted_at TIMESTAMPTZ,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT spaces_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT spaces_tenant_org_slug_key UNIQUE (tenant_id, organization_id, slug),
  CONSTRAINT spaces_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX spaces_tenant_org_status_idx
  ON core.spaces (tenant_id, organization_id, status);
CREATE INDEX spaces_tenant_visibility_idx
  ON core.spaces (tenant_id, visibility, status);

-- 7. core.space_memberships
CREATE TABLE core.space_memberships (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  space_id core.jixia_uuidv7 NOT NULL,
  organization_id core.jixia_uuidv7 NOT NULL,
  principal_id core.jixia_uuidv7 NOT NULL,
  status TEXT NOT NULL DEFAULT 'invited' CHECK (status IN ('invited', 'active', 'suspended', 'left', 'revoked')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT space_memberships_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT space_memberships_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT space_memberships_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT space_memberships_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX space_memberships_tenant_space_principal_idx
  ON core.space_memberships (tenant_id, space_id, principal_id);
CREATE INDEX space_memberships_tenant_principal_idx
  ON core.space_memberships (tenant_id, principal_id);

-- 8. core.space_policies
CREATE TABLE core.space_policies (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  space_id core.jixia_uuidv7 NOT NULL,
  effect TEXT NOT NULL CHECK (effect IN ('allow', 'deny', 'require_approval')),
  principal_id core.jixia_uuidv7,
  principal_kind TEXT CHECK (principal_kind IN ('human', 'agent', 'service')),
  capability_id TEXT NOT NULL CHECK (capability_id ~ '^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$'),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT space_policies_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT space_policies_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT space_policies_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX space_policies_tenant_space_capability_idx
  ON core.space_policies (tenant_id, space_id, capability_id);
CREATE INDEX space_policies_tenant_principal_idx
  ON core.space_policies (tenant_id, principal_id);

-- 9. core.space_configurations
CREATE TABLE core.space_configurations (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  space_id core.jixia_uuidv7 NOT NULL,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  require_approval_for_high_risk BOOLEAN NOT NULL DEFAULT TRUE,
  allow_agent_autonomy BOOLEAN NOT NULL DEFAULT FALSE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT space_configurations_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT space_configurations_tenant_space_key UNIQUE (tenant_id, space_id),
  CONSTRAINT space_configurations_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT
);

-- 10. core.roles
CREATE TABLE core.roles (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  scope_kind TEXT NOT NULL CHECK (scope_kind IN ('tenant', 'organization', 'space')),
  organization_id core.jixia_uuidv7,
  space_id core.jixia_uuidv7,
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  description TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT roles_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT roles_scope_columns_check CHECK (
    (scope_kind = 'tenant' AND organization_id IS NULL AND space_id IS NULL)
    OR (scope_kind = 'organization' AND organization_id IS NOT NULL AND space_id IS NULL)
    OR (scope_kind = 'space' AND organization_id IS NOT NULL AND space_id IS NOT NULL)
  ),
  CONSTRAINT roles_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT roles_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX roles_tenant_scope_idx
  ON core.roles (tenant_id, scope_kind, organization_id, space_id);

-- 11. core.permissions
CREATE TABLE core.permissions (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  capability_id TEXT NOT NULL CHECK (capability_id ~ '^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$'),
  risk_level TEXT NOT NULL CHECK (risk_level IN ('low', 'medium', 'high', 'critical')),
  description TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT permissions_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT permissions_tenant_capability_key UNIQUE (tenant_id, capability_id)
);

CREATE INDEX permissions_tenant_risk_idx ON core.permissions (tenant_id, risk_level);

-- 12. core.role_permissions
CREATE TABLE core.role_permissions (
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  role_id core.jixia_uuidv7 NOT NULL,
  permission_id core.jixia_uuidv7 NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, role_id, permission_id),
  CONSTRAINT role_permissions_role_fk FOREIGN KEY (tenant_id, role_id)
    REFERENCES core.roles (tenant_id, id) ON DELETE CASCADE,
  CONSTRAINT role_permissions_permission_fk FOREIGN KEY (tenant_id, permission_id)
    REFERENCES core.permissions (tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX role_permissions_tenant_permission_idx
  ON core.role_permissions (tenant_id, permission_id);

-- 13. core.principal_role_assignments
CREATE TABLE core.principal_role_assignments (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  principal_id core.jixia_uuidv7 NOT NULL,
  role_id core.jixia_uuidv7 NOT NULL,
  scope_kind TEXT NOT NULL CHECK (scope_kind IN ('tenant', 'organization', 'space')),
  organization_id core.jixia_uuidv7,
  space_id core.jixia_uuidv7,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT principal_role_assignments_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT principal_role_assignments_scope_check CHECK (
    (scope_kind = 'tenant' AND organization_id IS NULL AND space_id IS NULL)
    OR (scope_kind = 'organization' AND organization_id IS NOT NULL AND space_id IS NULL)
    OR (scope_kind = 'space' AND organization_id IS NOT NULL AND space_id IS NOT NULL)
  ),
  CONSTRAINT principal_role_assignments_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT principal_role_assignments_role_fk FOREIGN KEY (tenant_id, role_id)
    REFERENCES core.roles (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT principal_role_assignments_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT principal_role_assignments_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX principal_role_assignments_tenant_principal_idx
  ON core.principal_role_assignments (tenant_id, principal_id);
CREATE INDEX principal_role_assignments_tenant_role_idx
  ON core.principal_role_assignments (tenant_id, role_id);

-- 14. core.delegation_grants
CREATE TABLE core.delegation_grants (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  delegator_principal_id core.jixia_uuidv7 NOT NULL,
  delegate_principal_id core.jixia_uuidv7 NOT NULL,
  capabilities TEXT[] NOT NULL,
  max_depth SMALLINT NOT NULL DEFAULT 1 CHECK (max_depth = 1),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired', 'revoked')),
  expires_at TIMESTAMPTZ NOT NULL,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT delegation_grants_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT delegation_grants_distinct_principals_check CHECK (delegator_principal_id <> delegate_principal_id),
  CONSTRAINT delegation_grants_capabilities_nonempty_check CHECK (cardinality(capabilities) > 0),
  CONSTRAINT delegation_grants_delegator_fk FOREIGN KEY (tenant_id, delegator_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT delegation_grants_delegate_fk FOREIGN KEY (tenant_id, delegate_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX delegation_grants_tenant_delegator_idx
  ON core.delegation_grants (tenant_id, delegator_principal_id);
CREATE INDEX delegation_grants_tenant_delegate_idx
  ON core.delegation_grants (tenant_id, delegate_principal_id);
CREATE INDEX delegation_grants_tenant_status_idx
  ON core.delegation_grants (tenant_id, status);

-- 15. core.resources
CREATE TABLE core.resources (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  resource_kind TEXT NOT NULL CHECK (resource_kind ~ '^[a-z][a-z0-9_]*$' AND length(resource_kind) <= 64),
  resource_scope TEXT NOT NULL CHECK (resource_scope IN ('tenant', 'organization', 'space')),
  organization_id core.jixia_uuidv7,
  space_id core.jixia_uuidv7,
  display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 200),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived', 'deleted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT resources_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT resources_scope_check CHECK (
    (resource_scope = 'tenant' AND organization_id IS NULL AND space_id IS NULL)
    OR (resource_scope = 'organization' AND organization_id IS NOT NULL AND space_id IS NULL)
    OR (resource_scope = 'space' AND organization_id IS NOT NULL AND space_id IS NOT NULL)
  ),
  CONSTRAINT resources_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT resources_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX resources_tenant_kind_scope_idx
  ON core.resources (tenant_id, resource_kind, resource_scope);
CREATE INDEX resources_tenant_organization_idx
  ON core.resources (tenant_id, organization_id);
CREATE INDEX resources_tenant_space_idx
  ON core.resources (tenant_id, space_id);
CREATE INDEX resources_tenant_status_idx
  ON core.resources (tenant_id, status);

-- 16. core.audit_logs (append-only)
CREATE TABLE core.audit_logs (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  actor_principal_id core.jixia_uuidv7,
  delegated_by_principal_id core.jixia_uuidv7,
  action TEXT NOT NULL CHECK (length(action) BETWEEN 1 AND 200),
  resource_kind TEXT NOT NULL CHECK (resource_kind ~ '^[a-z][a-z0-9_]*$' AND length(resource_kind) <= 64),
  resource_id core.jixia_uuidv7,
  decision TEXT NOT NULL CHECK (decision IN ('allow', 'deny', 'require_approval')),
  reason_code TEXT NOT NULL CHECK (reason_code ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$' AND length(reason_code) <= 128),
  correlation_id UUID NOT NULL,
  event_id core.jixia_uuidv7,
  CONSTRAINT audit_logs_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT audit_logs_append_only_shape CHECK (TRUE)
);

CREATE INDEX audit_logs_tenant_occurred_idx
  ON core.audit_logs (tenant_id, occurred_at DESC);
CREATE INDEX audit_logs_tenant_actor_idx
  ON core.audit_logs (tenant_id, actor_principal_id);
CREATE INDEX audit_logs_tenant_resource_idx
  ON core.audit_logs (tenant_id, resource_kind, resource_id);
CREATE INDEX audit_logs_tenant_correlation_idx
  ON core.audit_logs (tenant_id, correlation_id);
CREATE INDEX audit_logs_tenant_decision_idx
  ON core.audit_logs (tenant_id, decision);

CREATE FUNCTION core.prevent_audit_log_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'core.audit_logs is append-only and rejects UPDATE and DELETE'
    USING ERRCODE = '42501';
END;
$$;

CREATE TRIGGER audit_logs_append_only
  BEFORE UPDATE OR DELETE ON core.audit_logs
  FOR EACH ROW EXECUTE FUNCTION core.prevent_audit_log_mutation();

-- 17. core.outbox_events
CREATE TABLE core.outbox_events (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT gen_random_uuid(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  event_type TEXT NOT NULL CHECK (event_type ~ '^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$' AND length(event_type) <= 128),
  event_version INTEGER NOT NULL DEFAULT 1 CHECK (event_version >= 1),
  correlation_id UUID NOT NULL,
  causation_id UUID,
  hop_count SMALLINT NOT NULL DEFAULT 0 CHECK (hop_count >= 0 AND hop_count <= 8),
  actor_principal_id core.jixia_uuidv7,
  payload JSONB NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'dispatched', 'dead_letter')),
  attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  dispatched_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT outbox_events_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT outbox_events_actor_fk FOREIGN KEY (tenant_id, actor_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX outbox_events_tenant_status_available_idx
  ON core.outbox_events (tenant_id, status, available_at);
CREATE INDEX outbox_events_tenant_created_idx
  ON core.outbox_events (tenant_id, created_at DESC);
CREATE INDEX outbox_events_tenant_correlation_idx
  ON core.outbox_events (tenant_id, correlation_id);

-- Least-privilege grants for the application role.
GRANT USAGE ON SCHEMA core TO jixia_app;
GRANT SELECT ON ALL TABLES IN SCHEMA core TO jixia_app;
GRANT INSERT ON ALL TABLES IN SCHEMA core TO jixia_app;
GRANT UPDATE ON
  core.tenants,
  core.organizations,
  core.principals,
  core.principal_credentials,
  core.organization_memberships,
  core.spaces,
  core.space_memberships,
  core.space_policies,
  core.space_configurations,
  core.roles,
  core.permissions,
  core.principal_role_assignments,
  core.delegation_grants,
  core.resources,
  core.outbox_events
TO jixia_app;
GRANT DELETE ON core.role_permissions TO jixia_app;
REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app;

-- Enable and force fail-closed row level security on all 17 core tables.
ALTER TABLE core.tenants ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.tenants FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.tenants
  FOR ALL
  USING (id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.principals ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.principals FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.principals
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.organizations ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.organizations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.organizations
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.principal_credentials ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.principal_credentials FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.principal_credentials
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.organization_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.organization_memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.organization_memberships
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.spaces ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.spaces FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.spaces
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.space_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.space_memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.space_memberships
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.space_policies ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.space_policies FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.space_policies
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.space_configurations ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.space_configurations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.space_configurations
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.roles FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.roles
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.permissions ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.permissions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.permissions
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.role_permissions ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.role_permissions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.role_permissions
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.principal_role_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.principal_role_assignments FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.principal_role_assignments
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.delegation_grants ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.delegation_grants FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.delegation_grants
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.resources ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.resources FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.resources
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.audit_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.audit_logs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.audit_logs
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

ALTER TABLE core.outbox_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE core.outbox_events FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON core.outbox_events
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

COMMIT;
