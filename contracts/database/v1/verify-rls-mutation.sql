-- JIXIA OS PostgreSQL 19 RLS mutation gate.
-- Proves that weakening core.spaces WITH CHECK to (true) is detected, then
-- restores the policy and re-verifies the fail-closed boundary.
-- Run as the database superuser (postgres) with ON_ERROR_STOP=1.

BEGIN;

INSERT INTO core.tenants (id, slug, name, status) VALUES
  ('01900000-0000-7000-8000-000000009a01', 'mutant-tenant-a', 'Mutant Tenant A', 'active'),
  ('01900000-0000-7000-8000-000000009a02', 'mutant-tenant-b', 'Mutant Tenant B', 'active')
ON CONFLICT (id) DO NOTHING;

INSERT INTO core.principals (id, tenant_id, kind, email, display_name) VALUES
  ('01900000-0000-7000-8000-000000009a03', '01900000-0000-7000-8000-000000009a02', 'human', 'mutant-b@example.com', 'Mutant B')
ON CONFLICT (id) DO NOTHING;

INSERT INTO core.organizations (id, tenant_id, organization_kind, owner_principal_id, slug, name) VALUES
  ('01900000-0000-7000-8000-000000009a04', '01900000-0000-7000-8000-000000009a02', 'personal', '01900000-0000-7000-8000-000000009a03', 'mutant-org-b', 'Mutant Org B')
ON CONFLICT (id) DO NOTHING;

COMMIT;

SET ROLE jixia_app;
SET app.current_tenant_id = '01900000-0000-7000-8000-000000009a01';

DO $$
DECLARE rejected BOOLEAN := FALSE;
BEGIN
  BEGIN
    INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009a10', '01900000-0000-7000-8000-000000009a02', '01900000-0000-7000-8000-000000009a04', 'mutant-probe-baseline', 'Baseline Probe');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'baseline failure: cross-tenant INSERT was not rejected before mutation';
  END IF;
  RAISE NOTICE 'baseline confirmed: cross-tenant INSERT rejected by FORCE RLS WITH CHECK (SQLSTATE 42501)';
END $$;

RESET ROLE;

ALTER POLICY tenant_isolation ON core.spaces
  WITH CHECK (true);

DO $$
DECLARE policy_check TEXT;
BEGIN
  SELECT with_check INTO policy_check
  FROM pg_policies
  WHERE schemaname = 'core' AND tablename = 'spaces' AND policyname = 'tenant_isolation';
  IF policy_check IS NULL OR policy_check <> 'true' THEN
    RAISE EXCEPTION 'mutation setup failed: core.spaces WITH CHECK is not true';
  END IF;
  RAISE NOTICE 'mutation applied: core.spaces WITH CHECK (true)';
END $$;

SET ROLE jixia_app;
SET app.current_tenant_id = '01900000-0000-7000-8000-000000009a01';

DO $$
DECLARE mutation_detected BOOLEAN := FALSE;
BEGIN
  BEGIN
    INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009a11', '01900000-0000-7000-8000-000000009a02', '01900000-0000-7000-8000-000000009a04', 'mutant-probe-detected', 'Detected Probe');
    mutation_detected := TRUE;
  EXCEPTION WHEN insufficient_privilege THEN
    mutation_detected := FALSE;
  END;
  IF NOT mutation_detected THEN
    RAISE EXCEPTION 'mutation gate failed: weakened WITH CHECK (true) was not detected';
  END IF;
  RAISE NOTICE 'mutation_detected = true: weakened WITH CHECK (true) accepted a cross-tenant INSERT';
END $$;

RESET ROLE;

ALTER POLICY tenant_isolation ON core.spaces
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

DO $$
DECLARE policy_check TEXT;
BEGIN
  SELECT with_check INTO policy_check
  FROM pg_policies
  WHERE schemaname = 'core' AND tablename = 'spaces' AND policyname = 'tenant_isolation';
  IF policy_check IS NULL OR position('app.current_tenant_id' IN policy_check) = 0 THEN
    RAISE EXCEPTION 'policy restoration failed for core.spaces';
  END IF;
  RAISE NOTICE 'policy restored: core.spaces WITH CHECK binds app.current_tenant_id';
END $$;

SET ROLE jixia_app;
SET app.current_tenant_id = '01900000-0000-7000-8000-000000009a01';

DO $$
DECLARE rejected BOOLEAN := FALSE;
BEGIN
  BEGIN
    INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name)
    VALUES ('01900000-0000-7000-8000-000000009a12', '01900000-0000-7000-8000-000000009a02', '01900000-0000-7000-8000-000000009a04', 'mutant-probe-restored', 'Restored Probe');
  EXCEPTION WHEN insufficient_privilege THEN
    rejected := TRUE;
  END;
  IF NOT rejected THEN
    RAISE EXCEPTION 'restored policy failed: cross-tenant INSERT was not rejected';
  END IF;
  RAISE NOTICE 'restored policy confirmed: cross-tenant INSERT rejected again (SQLSTATE 42501)';
END $$;

RESET ROLE;
RESET app.current_tenant_id;

DELETE FROM core.spaces
WHERE id = '01900000-0000-7000-8000-000000009a11';

DO $$
BEGIN
  RAISE NOTICE 'ALL RLS MUTATION GATE CHECKS PASSED';
END $$;
