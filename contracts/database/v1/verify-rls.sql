-- JIXIA OS PostgreSQL 19 fail-closed FORCE RLS verification.
-- Run as the database superuser (postgres) with ON_ERROR_STOP=1.

DO $$
BEGIN
  IF current_setting('server_version_num')::int < 190000 THEN
    RAISE EXCEPTION 'PostgreSQL 19 or newer is required, found server_version_num=%',
      current_setting('server_version_num');
  END IF;
  RAISE NOTICE 'server_version_num=% satisfies PostgreSQL 19 requirement',
    current_setting('server_version_num');
END $$;

BEGIN;

INSERT INTO core.tenants (id, slug, name, status, allow_self_registration) VALUES
  ('01900000-0000-7000-8000-000000000101', 'tenant-a', 'Tenant A', 'active', FALSE),
  ('01900000-0000-7000-8000-000000000201', 'tenant-b', 'Tenant B', 'active', FALSE);

INSERT INTO core.principals (id, tenant_id, kind, email, display_name, status) VALUES
  ('01900000-0000-7000-8000-000000001101', '01900000-0000-7000-8000-000000000101', 'human', 'alice@tenant-a.example', 'Alice', 'active'),
  ('01900000-0000-7000-8000-000000001111', '01900000-0000-7000-8000-000000000101', 'agent', 'agent-a@tenant-a.example', 'Agent A', 'active'),
  ('01900000-0000-7000-8000-000000001201', '01900000-0000-7000-8000-000000000201', 'human', 'bob@tenant-b.example', 'Bob', 'active'),
  ('01900000-0000-7000-8000-000000001211', '01900000-0000-7000-8000-000000000201', 'agent', 'agent-b@tenant-b.example', 'Agent B', 'active');

INSERT INTO core.organizations (id, tenant_id, organization_kind, owner_principal_id, slug, name, status) VALUES
  ('01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000000101', 'personal', '01900000-0000-7000-8000-000000001101', 'personal-alice', 'Alice Personal', 'active'),
  ('01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000000201', 'personal', '01900000-0000-7000-8000-000000001201', 'personal-bob', 'Bob Personal', 'active');

INSERT INTO core.principal_credentials (id, tenant_id, principal_id, credential_kind, secret_hash, status) VALUES
  ('01900000-0000-7000-8000-000000003101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000001101', 'password', '$argon2id$fixture-a', 'active'),
  ('01900000-0000-7000-8000-000000003201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000001201', 'password', '$argon2id$fixture-b', 'active');

INSERT INTO core.organization_memberships (id, tenant_id, organization_id, principal_id, member_role, status) VALUES
  ('01900000-0000-7000-8000-000000004101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000001101', 'owner', 'active'),
  ('01900000-0000-7000-8000-000000004201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000001201', 'owner', 'active');

INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name, visibility, status) VALUES
  ('01900000-0000-7000-8000-000000005101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000002101', 'space-a', 'Space A', 'organization', 'active'),
  ('01900000-0000-7000-8000-000000005201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000002201', 'space-b', 'Space B', 'private', 'active');

INSERT INTO core.space_memberships (id, tenant_id, space_id, organization_id, principal_id, status) VALUES
  ('01900000-0000-7000-8000-000000006101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000005101', '01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000001101', 'active'),
  ('01900000-0000-7000-8000-000000006201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000005201', '01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000001201', 'active');

INSERT INTO core.space_policies (id, tenant_id, space_id, effect, principal_id, principal_kind, capability_id) VALUES
  ('01900000-0000-7000-8000-000000007101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000005101', 'deny', '01900000-0000-7000-8000-000000001111', 'agent', 'space.content.read'),
  ('01900000-0000-7000-8000-000000007201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000005201', 'allow', '01900000-0000-7000-8000-000000001201', 'human', 'space.content.read');

INSERT INTO core.space_configurations (id, tenant_id, space_id, version, require_approval_for_high_risk, allow_agent_autonomy) VALUES
  ('01900000-0000-7000-8000-000000008101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000005101', 1, TRUE, FALSE),
  ('01900000-0000-7000-8000-000000008201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000005201', 1, TRUE, FALSE);

INSERT INTO core.roles (id, tenant_id, scope_kind, organization_id, space_id, name, description) VALUES
  ('01900000-0000-7000-8000-000000009101', '01900000-0000-7000-8000-000000000101', 'space', '01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000005101', 'Space Reader', 'Read-only role'),
  ('01900000-0000-7000-8000-000000009201', '01900000-0000-7000-8000-000000000201', 'space', '01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000005201', 'Space Reader', 'Read-only role');

INSERT INTO core.permissions (id, tenant_id, capability_id, risk_level, description) VALUES
  ('01900000-0000-7000-8000-00000000a101', '01900000-0000-7000-8000-000000000101', 'space.content.read', 'low', 'Read space content'),
  ('01900000-0000-7000-8000-00000000a201', '01900000-0000-7000-8000-000000000201', 'space.content.read', 'low', 'Read space content');

INSERT INTO core.role_permissions (tenant_id, role_id, permission_id) VALUES
  ('01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000009101', '01900000-0000-7000-8000-00000000a101'),
  ('01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000009201', '01900000-0000-7000-8000-00000000a201');

INSERT INTO core.principal_role_assignments (id, tenant_id, principal_id, role_id, scope_kind, organization_id, space_id) VALUES
  ('01900000-0000-7000-8000-00000000b101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000001101', '01900000-0000-7000-8000-000000009101', 'space', '01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000005101'),
  ('01900000-0000-7000-8000-00000000b201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000001201', '01900000-0000-7000-8000-000000009201', 'space', '01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000005201');

INSERT INTO core.delegation_grants (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) VALUES
  ('01900000-0000-7000-8000-00000000c101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000001101', '01900000-0000-7000-8000-000000001111', ARRAY['space.content.read'], 1, 'active', now() + interval '30 days'),
  ('01900000-0000-7000-8000-00000000c201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000001201', '01900000-0000-7000-8000-000000001211', ARRAY['space.content.read'], 1, 'active', now() + interval '30 days');

INSERT INTO core.resources (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name, status) VALUES
  ('01900000-0000-7000-8000-00000000d101', '01900000-0000-7000-8000-000000000101', 'document', 'space', '01900000-0000-7000-8000-000000002101', '01900000-0000-7000-8000-000000005101', 'Document A', 'active'),
  ('01900000-0000-7000-8000-00000000d201', '01900000-0000-7000-8000-000000000201', 'document', 'space', '01900000-0000-7000-8000-000000002201', '01900000-0000-7000-8000-000000005201', 'Document B', 'active');

INSERT INTO core.audit_logs (id, tenant_id, actor_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id, event_id) VALUES
  ('01900000-0000-7000-8000-00000000e101', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000001101', 'space.updated', 'document', '01900000-0000-7000-8000-00000000d101', 'allow', 'authz.allow', '01900000-0000-7000-8000-00000000a1f1', '01900000-0000-7000-8000-00000000f101'),
  ('01900000-0000-7000-8000-00000000e201', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000001201', 'space.updated', 'document', '01900000-0000-7000-8000-00000000d201', 'allow', 'authz.allow', '01900000-0000-7000-8000-00000000b1f1', '01900000-0000-7000-8000-00000000f201');

INSERT INTO core.outbox_events (id, tenant_id, event_type, event_version, correlation_id, hop_count, actor_principal_id, payload, status, attempts) VALUES
  ('01900000-0000-7000-8000-00000000f101', '01900000-0000-7000-8000-000000000101', 'space.updated', 1, '01900000-0000-7000-8000-00000000a1f1', 0, '01900000-0000-7000-8000-000000001101', '{"entity_type":"space","entity_id":"spc_01900000-0000-7000-8000-000000005101","operation":"updated"}'::jsonb, 'pending', 0),
  ('01900000-0000-7000-8000-00000000f201', '01900000-0000-7000-8000-000000000201', 'space.updated', 1, '01900000-0000-7000-8000-00000000b1f1', 0, '01900000-0000-7000-8000-000000001201', '{"entity_type":"space","entity_id":"spc_01900000-0000-7000-8000-000000005201","operation":"updated"}'::jsonb, 'pending', 0);

COMMIT;

DO $$
DECLARE
  generated_id uuid;
  generated_id_text text;
BEGIN
  INSERT INTO core.tenants (slug, name)
  VALUES ('default-uuidv7-probe', 'Default UUIDv7 Probe')
  RETURNING id::text INTO generated_id_text;
  generated_id := generated_id_text::uuid;
  IF generated_id_text !~ '^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$' THEN
    RAISE EXCEPTION 'DEFAULT uuidv7() produced invalid UUIDv7: %', generated_id_text;
  END IF;
  DELETE FROM core.tenants WHERE id = generated_id;
  RAISE NOTICE 'DEFAULT uuidv7() insert passed core.jixia_uuidv7 domain validation: %', generated_id_text;
END $$;

DO $$
DECLARE
  expected_tables TEXT[] := ARRAY[
    'tenants', 'principals', 'organizations', 'principal_credentials',
    'organization_memberships', 'spaces', 'space_memberships', 'space_policies',
    'space_configurations', 'roles', 'permissions', 'role_permissions',
    'principal_role_assignments', 'delegation_grants', 'resources',
    'audit_logs', 'outbox_events'
  ];
  table_name TEXT;
  rls_enabled BOOLEAN;
  rls_forced BOOLEAN;
  policy_count INTEGER;
  policy_qual TEXT;
  policy_check TEXT;
  table_count INTEGER;
  trigger_count INTEGER;
  default_count INTEGER;
  role_super BOOLEAN;
  role_bypass BOOLEAN;
  role_createdb BOOLEAN;
  role_createrole BOOLEAN;
BEGIN
  SELECT count(*) INTO table_count FROM pg_tables WHERE schemaname = 'core';
  IF table_count <> 17 THEN
    RAISE EXCEPTION 'expected 17 core tables, found %', table_count;
  END IF;
  SELECT count(*) INTO table_count FROM pg_tables WHERE schemaname = 'public';
  IF table_count <> 0 THEN
    RAISE EXCEPTION 'public schema must contain no business tables, found %', table_count;
  END IF;
  SELECT count(*) INTO default_count
  FROM pg_attrdef d
  JOIN pg_class c ON c.oid = d.adrelid
  JOIN pg_namespace n ON n.oid = c.relnamespace
  JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.adnum
  WHERE n.nspname = 'core'
    AND c.relkind = 'r'
    AND a.attname = 'id'
    AND pg_get_expr(d.adbin, d.adrelid) ILIKE '%uuidv7()%';
  IF default_count <> 16 THEN
    RAISE EXCEPTION 'expected 16 core id defaults to use uuidv7(), found %', default_count;
  END IF;
  SELECT count(*) INTO default_count
  FROM pg_attrdef d
  JOIN pg_class c ON c.oid = d.adrelid
  JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE n.nspname = 'core'
    AND pg_get_expr(d.adbin, d.adrelid) ILIKE '%gen_random_uuid%';
  IF default_count <> 0 THEN
    RAISE EXCEPTION 'core schema must not use gen_random_uuid(), found % defaults', default_count;
  END IF;
  FOREACH table_name IN ARRAY expected_tables LOOP
    SELECT c.relrowsecurity, c.relforcerowsecurity INTO rls_enabled, rls_forced
    FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'core' AND c.relname = table_name AND c.relkind = 'r';
    IF NOT FOUND THEN
      RAISE EXCEPTION 'missing table core.%', table_name;
    END IF;
    IF NOT rls_enabled OR NOT rls_forced THEN
      RAISE EXCEPTION 'core.% must have ENABLE and FORCE ROW LEVEL SECURITY', table_name;
    END IF;
    SELECT count(*) INTO policy_count
    FROM pg_policies
    WHERE schemaname = 'core' AND tablename = table_name;
    IF policy_count <> 1 THEN
      RAISE EXCEPTION 'core.% must have exactly one policy, found %', table_name, policy_count;
    END IF;
    SELECT qual, with_check INTO policy_qual, policy_check
    FROM pg_policies
    WHERE schemaname = 'core' AND tablename = table_name AND policyname = 'tenant_isolation';
    IF NOT FOUND THEN
      RAISE EXCEPTION 'core.% missing tenant_isolation policy', table_name;
    END IF;
    IF policy_qual IS NULL OR position('app.current_tenant_id' IN policy_qual) = 0 THEN
      RAISE EXCEPTION 'core.% policy USING does not bind app.current_tenant_id', table_name;
    END IF;
    IF policy_check IS NULL OR position('app.current_tenant_id' IN policy_check) = 0 THEN
      RAISE EXCEPTION 'core.% policy WITH CHECK does not bind app.current_tenant_id', table_name;
    END IF;
    IF EXISTS (
      SELECT 1 FROM pg_tables
      WHERE schemaname = 'core' AND tablename = table_name AND tableowner = 'jixia_app'
    ) THEN
      RAISE EXCEPTION 'core.% must not be owned by jixia_app', table_name;
    END IF;
  END LOOP;

  SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole
  INTO role_super, role_bypass, role_createdb, role_createrole
  FROM pg_roles WHERE rolname = 'jixia_app';
  IF NOT FOUND THEN
    RAISE EXCEPTION 'role jixia_app is missing';
  END IF;
  IF role_super OR role_bypass OR role_createdb OR role_createrole THEN
    RAISE EXCEPTION 'role jixia_app must be NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS';
  END IF;

  SELECT count(*) INTO trigger_count
  FROM pg_trigger t
  JOIN pg_class c ON c.oid = t.tgrelid
  JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE n.nspname = 'core' AND c.relname = 'audit_logs'
    AND t.tgname = 'audit_logs_append_only' AND NOT t.tgisinternal;
  IF trigger_count <> 1 THEN
    RAISE EXCEPTION 'core.audit_logs append-only trigger is missing';
  END IF;
  IF has_table_privilege('jixia_app', 'core.audit_logs', 'UPDATE') THEN
    RAISE EXCEPTION 'jixia_app must not have UPDATE privilege on core.audit_logs';
  END IF;
  IF has_table_privilege('jixia_app', 'core.audit_logs', 'DELETE') THEN
    RAISE EXCEPTION 'jixia_app must not have DELETE privilege on core.audit_logs';
  END IF;
  IF has_table_privilege('jixia_app', 'core.audit_logs', 'TRUNCATE') THEN
    RAISE EXCEPTION 'jixia_app must not have TRUNCATE privilege on core.audit_logs';
  END IF;
  IF NOT has_table_privilege('jixia_app', 'core.audit_logs', 'INSERT') THEN
    RAISE EXCEPTION 'jixia_app must have INSERT privilege on core.audit_logs';
  END IF;
  IF NOT has_table_privilege('jixia_app', 'core.audit_logs', 'SELECT') THEN
    RAISE EXCEPTION 'jixia_app must have SELECT privilege on core.audit_logs';
  END IF;

  RAISE NOTICE 'catalog checks passed: 17 core tables with ENABLE+FORCE RLS, single fail-closed policy each';
END $$;

SET ROLE jixia_app;
SET app.current_tenant_id = '01900000-0000-7000-8000-000000000101';

DO $$
DECLARE
  expected_tables TEXT[] := ARRAY[
    'tenants', 'principals', 'organizations', 'principal_credentials',
    'organization_memberships', 'spaces', 'space_memberships', 'space_policies',
    'space_configurations', 'roles', 'permissions', 'role_permissions',
    'principal_role_assignments', 'delegation_grants', 'resources',
    'audit_logs', 'outbox_events'
  ];
  table_name TEXT;
  actual BIGINT;
  expected BIGINT;
  leaked BIGINT;
BEGIN
  IF current_user <> 'jixia_app' THEN
    RAISE EXCEPTION 'expected current_user jixia_app, got %', current_user;
  END IF;
  FOREACH table_name IN ARRAY expected_tables LOOP
    IF table_name = 'principals' THEN
      expected := 2;
    ELSE
      expected := 1;
    END IF;
    EXECUTE format('SELECT count(*) FROM core.%I', table_name) INTO actual;
    IF actual <> expected THEN
      RAISE EXCEPTION 'tenant isolation failure on core.%: expected %, got %', table_name, expected, actual;
    END IF;
  END LOOP;

  SELECT count(*) INTO leaked FROM core.spaces WHERE tenant_id = '01900000-0000-7000-8000-000000000201';
  IF leaked <> 0 THEN
    RAISE EXCEPTION 'tenant B space rows leaked into tenant A context';
  END IF;
  SELECT count(*) INTO leaked FROM core.tenants WHERE id = '01900000-0000-7000-8000-000000000201';
  IF leaked <> 0 THEN
    RAISE EXCEPTION 'tenant B tenant row leaked into tenant A context';
  END IF;
  RAISE NOTICE 'tenant A visibility checks passed for all 17 tables';
END $$;

DO $$
DECLARE rejected BOOLEAN;
BEGIN
  rejected := FALSE;
  BEGIN
    INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009901', '01900000-0000-7000-8000-000000000201', '01900000-0000-7000-8000-000000002201', 'cross-tenant-space', 'Cross Tenant Space');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'cross-tenant INSERT into core.spaces was not rejected';
  END IF;

  rejected := FALSE;
  BEGIN
    INSERT INTO core.principals (id, tenant_id, kind, email, display_name)
    VALUES ('01900000-0000-7000-8000-000000009902', '01900000-0000-7000-8000-000000000201', 'human', 'inject@tenant-b.example', 'Inject');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'cross-tenant INSERT into core.principals was not rejected';
  END IF;

  rejected := FALSE;
  BEGIN
    INSERT INTO core.tenants (id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009903', 'injected-tenant', 'Injected Tenant');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'cross-tenant INSERT into core.tenants was not rejected';
  END IF;

  rejected := FALSE;
  BEGIN
    UPDATE core.spaces
    SET tenant_id = '01900000-0000-7000-8000-000000000201',
        organization_id = '01900000-0000-7000-8000-000000002201',
        slug = 'hijack-space'
    WHERE id = '01900000-0000-7000-8000-000000005101';
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'cross-tenant UPDATE WITH CHECK on core.spaces was not rejected';
  END IF;
  RAISE NOTICE 'cross-tenant INSERT and UPDATE WITH CHECK rejections passed';
END $$;

RESET app.current_tenant_id;

DO $$
DECLARE
  expected_tables TEXT[] := ARRAY[
    'tenants', 'principals', 'organizations', 'principal_credentials',
    'organization_memberships', 'spaces', 'space_memberships', 'space_policies',
    'space_configurations', 'roles', 'permissions', 'role_permissions',
    'principal_role_assignments', 'delegation_grants', 'resources',
    'audit_logs', 'outbox_events'
  ];
  table_name TEXT;
  actual BIGINT;
BEGIN
  IF NULLIF(current_setting('app.current_tenant_id', true), '') IS NOT NULL THEN
    RAISE EXCEPTION 'app.current_tenant_id should be unset';
  END IF;
  FOREACH table_name IN ARRAY expected_tables LOOP
    EXECUTE format('SELECT count(*) FROM core.%I', table_name) INTO actual;
    IF actual <> 0 THEN
      RAISE EXCEPTION 'fail-open SELECT on core.% with unset context returned % rows', table_name, actual;
    END IF;
  END LOOP;
  RAISE NOTICE 'fail-closed SELECT checks passed with unset tenant context';
END $$;

DO $$
DECLARE rejected BOOLEAN;
BEGIN
  rejected := FALSE;
  BEGIN
    INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009904', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000002101', 'unset-context-space', 'Unset Context Space');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'write with unset tenant context was not rejected';
  END IF;
END $$;

SET app.current_tenant_id = '';

DO $$
DECLARE
  expected_tables TEXT[] := ARRAY[
    'tenants', 'principals', 'organizations', 'principal_credentials',
    'organization_memberships', 'spaces', 'space_memberships', 'space_policies',
    'space_configurations', 'roles', 'permissions', 'role_permissions',
    'principal_role_assignments', 'delegation_grants', 'resources',
    'audit_logs', 'outbox_events'
  ];
  table_name TEXT;
  actual BIGINT;
BEGIN
  FOREACH table_name IN ARRAY expected_tables LOOP
    EXECUTE format('SELECT count(*) FROM core.%I', table_name) INTO actual;
    IF actual <> 0 THEN
      RAISE EXCEPTION 'fail-open SELECT on core.% with empty context returned % rows', table_name, actual;
    END IF;
  END LOOP;
END $$;

SET app.current_tenant_id = '01900000-0000-7000-8000-000000000101';

DO $$
DECLARE rejected BOOLEAN;
BEGIN
  rejected := FALSE;
  BEGIN
    UPDATE core.audit_logs
    SET reason_code = 'authz.deny'
    WHERE id = '01900000-0000-7000-8000-00000000e101';
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'jixia_app UPDATE on core.audit_logs was not rejected';
  END IF;

  rejected := FALSE;
  BEGIN
    DELETE FROM core.audit_logs
    WHERE id = '01900000-0000-7000-8000-00000000e101';
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'jixia_app DELETE on core.audit_logs was not rejected';
  END IF;

  INSERT INTO core.audit_logs (id, tenant_id, actor_principal_id, action, resource_kind, decision, reason_code, correlation_id)
  VALUES ('01900000-0000-7000-8000-000000009906', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000001101', 'space.read', 'document', 'allow', 'authz.allow', '01900000-0000-7000-8000-0000000099f1');

  rejected := FALSE;
  BEGIN
    INSERT INTO core.audit_logs (id, tenant_id, action, resource_kind, decision, reason_code, correlation_id)
    VALUES ('01900000-0000-7000-8000-000000009907', '01900000-0000-7000-8000-000000000201', 'space.read', 'document', 'allow', 'authz.allow', '01900000-0000-7000-8000-0000000099f2');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'cross-tenant INSERT into core.audit_logs was not rejected';
  END IF;
  RAISE NOTICE 'audit_logs append-only UPDATE/DELETE rejection and INSERT checks passed';
END $$;

DO $$
BEGIN
  INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
  VALUES ('01900000-0000-7000-8000-000000009905', '01900000-0000-7000-8000-000000000101', '01900000-0000-7000-8000-000000002101', 'valid-extra-space', 'Valid Extra Space');
END $$;

DO $$
DECLARE spaces_count BIGINT;
BEGIN
  SELECT count(*) INTO spaces_count FROM core.spaces;
  IF spaces_count <> 2 THEN
    RAISE EXCEPTION 'matching-tenant INSERT expected 2 visible spaces, got %', spaces_count;
  END IF;
END $$;

SET app.current_tenant_id = '01900000-0000-7000-8000-000000000201';

DO $$
DECLARE
  expected_tables TEXT[] := ARRAY[
    'tenants', 'principals', 'organizations', 'principal_credentials',
    'organization_memberships', 'spaces', 'space_memberships', 'space_policies',
    'space_configurations', 'roles', 'permissions', 'role_permissions',
    'principal_role_assignments', 'delegation_grants', 'resources',
    'audit_logs', 'outbox_events'
  ];
  table_name TEXT;
  actual BIGINT;
  expected BIGINT;
  wrong_tenant BIGINT;
BEGIN
  FOREACH table_name IN ARRAY expected_tables LOOP
    IF table_name = 'principals' THEN
      expected := 2;
    ELSE
      expected := 1;
    END IF;
    EXECUTE format('SELECT count(*) FROM core.%I', table_name) INTO actual;
    IF actual <> expected THEN
      RAISE EXCEPTION 'tenant B isolation failure on core.%: expected %, got %', table_name, expected, actual;
    END IF;
  END LOOP;
  SELECT count(*) INTO wrong_tenant FROM core.tenants WHERE id <> '01900000-0000-7000-8000-000000000201';
  IF wrong_tenant <> 0 THEN
    RAISE EXCEPTION 'tenant A row visible from tenant B context';
  END IF;
  RAISE NOTICE 'tenant B visibility checks passed for all 17 tables';
END $$;

RESET app.current_tenant_id;
RESET ROLE;

DO $$
BEGIN
  RAISE NOTICE 'ALL RLS CHECKS PASSED';
END $$;
