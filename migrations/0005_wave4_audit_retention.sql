-- JIXIA OS Phase 1 Wave 4 privileged audit hot-retention objects.

CREATE ROLE jixia_audit_retention NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;

GRANT USAGE ON SCHEMA core, runtime TO jixia_audit_retention;
GRANT SELECT, INSERT, DELETE ON core.audit_logs TO jixia_audit_retention;
GRANT SELECT ON core.tenants TO jixia_audit_retention;

CREATE OR REPLACE FUNCTION core.prevent_audit_log_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog
AS $$
BEGIN
    IF TG_OP = 'DELETE'
       AND current_user = 'jixia_audit_retention'
       AND pg_catalog.current_setting('jixia.audit_retention_purge', true) = 'on'
       AND OLD.occurred_at < (pg_catalog.now() - interval '365 days')
    THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'core.audit_logs is append-only and rejects UPDATE and DELETE'
        USING ERRCODE = '42501';
END;
$$;

CREATE TABLE runtime.audit_archive_batches (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  cutoff_occurred_at TIMESTAMPTZ NOT NULL,
  row_count BIGINT NOT NULL CHECK (row_count > 0),
  min_occurred_at TIMESTAMPTZ NOT NULL,
  min_audit_id core.jixia_uuidv7 NOT NULL,
  max_occurred_at TIMESTAMPTZ NOT NULL,
  max_audit_id core.jixia_uuidv7 NOT NULL,
  sha256_hex TEXT NOT NULL CHECK (sha256_hex ~ '^[0-9a-f]{64}$'),
  archive_uri TEXT NOT NULL CHECK (length(archive_uri) BETWEEN 1 AND 1024),
  status TEXT NOT NULL CHECK (status IN ('exported', 'purged')),
  exported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  purged_at TIMESTAMPTZ,
  purged_rows BIGINT NOT NULL DEFAULT 0 CHECK (purged_rows >= 0),
  CONSTRAINT audit_archive_batches_range_check CHECK (
    (min_occurred_at < max_occurred_at)
    OR (min_occurred_at = max_occurred_at AND min_audit_id <= max_audit_id)
  ),
  CONSTRAINT audit_archive_batches_cutoff_check CHECK (max_occurred_at < cutoff_occurred_at),
  CONSTRAINT audit_archive_batches_lifecycle_check CHECK (
    (status = 'exported' AND purged_at IS NULL)
    OR (status = 'purged' AND purged_at IS NOT NULL)
  ),
  CONSTRAINT audit_archive_batches_purged_bound_check CHECK (purged_rows <= row_count)
);

CREATE INDEX audit_archive_batches_tenant_status_idx
  ON runtime.audit_archive_batches (tenant_id, status, exported_at DESC);

ALTER TABLE runtime.audit_archive_batches ENABLE ROW LEVEL SECURITY;
ALTER TABLE runtime.audit_archive_batches FORCE ROW LEVEL SECURITY;

CREATE POLICY audit_archive_batches_tenant_isolation
  ON runtime.audit_archive_batches
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

REVOKE ALL ON runtime.audit_archive_batches FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE ON runtime.audit_archive_batches TO jixia_audit_retention;

CREATE FUNCTION runtime.audit_retention_tenants(p_cutoff TIMESTAMPTZ)
RETURNS TABLE(tenant_id core.jixia_uuidv7)
LANGUAGE plpgsql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
BEGIN
  IF p_cutoff IS NULL OR p_cutoff > pg_catalog.now() - interval '365 days' THEN
    RAISE EXCEPTION 'audit retention cutoff must be at least 365 days in the past'
      USING ERRCODE = '22023';
  END IF;
  RETURN QUERY
  SELECT t.id
  FROM core.tenants AS t
  WHERE EXISTS (
    SELECT 1
    FROM (
      SELECT 1
      FROM core.audit_logs AS a
      WHERE a.tenant_id = t.id
        AND a.occurred_at < p_cutoff
      ORDER BY a.occurred_at DESC
      LIMIT 1
    ) AS expired
  )
  ORDER BY t.id ASC;
END;
$$;

ALTER FUNCTION runtime.audit_retention_tenants(TIMESTAMPTZ) OWNER TO jixia_audit_retention;
REVOKE ALL ON FUNCTION runtime.audit_retention_tenants(TIMESTAMPTZ) FROM PUBLIC;

CREATE FUNCTION runtime.export_expired_audit_batch(
  p_tenant_id core.jixia_uuidv7,
  p_cutoff TIMESTAMPTZ,
  p_after_occurred_at TIMESTAMPTZ,
  p_after_id core.jixia_uuidv7,
  p_limit INTEGER
)
RETURNS TABLE(
  id core.jixia_uuidv7,
  tenant_id core.jixia_uuidv7,
  occurred_at TIMESTAMPTZ,
  actor_principal_id core.jixia_uuidv7,
  delegated_by_principal_id core.jixia_uuidv7,
  action TEXT,
  resource_kind TEXT,
  resource_id core.jixia_uuidv7,
  decision TEXT,
  reason_code TEXT,
  correlation_id UUID,
  event_id core.jixia_uuidv7
)
LANGUAGE plpgsql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
BEGIN
  IF p_cutoff IS NULL OR p_cutoff > pg_catalog.now() - interval '365 days' THEN
    RAISE EXCEPTION 'audit retention cutoff must be at least 365 days in the past'
      USING ERRCODE = '22023';
  END IF;
  IF p_limit IS NULL OR p_limit < 1 OR p_limit > 5000 THEN
    RAISE EXCEPTION 'audit export limit must be between 1 and 5000'
      USING ERRCODE = '22023';
  END IF;
  IF (p_after_occurred_at IS NULL) <> (p_after_id IS NULL) THEN
    RAISE EXCEPTION 'audit export cursor must provide both occurred_at and id'
      USING ERRCODE = '22023';
  END IF;
  RETURN QUERY
  SELECT a.id,
         a.tenant_id,
         a.occurred_at,
         a.actor_principal_id,
         a.delegated_by_principal_id,
         a.action,
         a.resource_kind,
         a.resource_id,
         a.decision,
         a.reason_code,
         a.correlation_id,
         a.event_id
  FROM core.audit_logs AS a
  WHERE a.tenant_id = p_tenant_id
    AND a.occurred_at < p_cutoff
    AND (
      p_after_occurred_at IS NULL
      OR (a.occurred_at, a.id) > (p_after_occurred_at, p_after_id)
    )
  ORDER BY a.occurred_at ASC, a.id ASC
  LIMIT p_limit;
END;
$$;

ALTER FUNCTION runtime.export_expired_audit_batch(
  core.jixia_uuidv7, TIMESTAMPTZ, TIMESTAMPTZ, core.jixia_uuidv7, INTEGER
) OWNER TO jixia_audit_retention;
REVOKE ALL ON FUNCTION runtime.export_expired_audit_batch(
  core.jixia_uuidv7, TIMESTAMPTZ, TIMESTAMPTZ, core.jixia_uuidv7, INTEGER
) FROM PUBLIC;

CREATE FUNCTION runtime.register_audit_archive_batch(
  p_batch_id core.jixia_uuidv7,
  p_tenant_id core.jixia_uuidv7,
  p_cutoff TIMESTAMPTZ,
  p_row_count BIGINT,
  p_min_occurred_at TIMESTAMPTZ,
  p_min_audit_id core.jixia_uuidv7,
  p_max_occurred_at TIMESTAMPTZ,
  p_max_audit_id core.jixia_uuidv7,
  p_sha256_hex TEXT,
  p_archive_uri TEXT
)
RETURNS core.jixia_uuidv7
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
BEGIN
  IF p_batch_id IS NULL THEN
    RAISE EXCEPTION 'audit archive batch id must not be null'
      USING ERRCODE = '22023';
  END IF;
  IF p_cutoff IS NULL OR p_cutoff > pg_catalog.now() - interval '365 days' THEN
    RAISE EXCEPTION 'audit retention cutoff must be at least 365 days in the past'
      USING ERRCODE = '22023';
  END IF;
  IF p_row_count IS NULL OR p_row_count <= 0 THEN
    RAISE EXCEPTION 'audit archive row count must be positive'
      USING ERRCODE = '22023';
  END IF;
  IF p_min_occurred_at IS NULL
     OR p_min_audit_id IS NULL
     OR p_max_occurred_at IS NULL
     OR p_max_audit_id IS NULL
     OR NOT (
       p_min_occurred_at < p_max_occurred_at
       OR (p_min_occurred_at = p_max_occurred_at AND p_min_audit_id <= p_max_audit_id)
     )
     OR p_max_occurred_at >= p_cutoff
  THEN
    RAISE EXCEPTION 'audit archive batch bounds are invalid'
      USING ERRCODE = '22023';
  END IF;
  IF p_sha256_hex IS NULL OR p_sha256_hex !~ '^[0-9a-f]{64}$' THEN
    RAISE EXCEPTION 'audit archive sha256 must be 64 lowercase hexadecimal characters'
      USING ERRCODE = '22023';
  END IF;
  IF p_archive_uri IS NULL OR length(p_archive_uri) < 1 OR length(p_archive_uri) > 1024 THEN
    RAISE EXCEPTION 'audit archive uri must contain between 1 and 1024 characters'
      USING ERRCODE = '22023';
  END IF;
  INSERT INTO runtime.audit_archive_batches (
    id,
    tenant_id,
    cutoff_occurred_at,
    row_count,
    min_occurred_at,
    min_audit_id,
    max_occurred_at,
    max_audit_id,
    sha256_hex,
    archive_uri,
    status
  )
  VALUES (
    p_batch_id,
    p_tenant_id,
    p_cutoff,
    p_row_count,
    p_min_occurred_at,
    p_min_audit_id,
    p_max_occurred_at,
    p_max_audit_id,
    p_sha256_hex,
    p_archive_uri,
    'exported'
  )
  RETURNING id INTO p_batch_id;
  RETURN p_batch_id;
END;
$$;

ALTER FUNCTION runtime.register_audit_archive_batch(
  core.jixia_uuidv7, core.jixia_uuidv7, TIMESTAMPTZ, BIGINT, TIMESTAMPTZ,
  core.jixia_uuidv7, TIMESTAMPTZ, core.jixia_uuidv7, TEXT, TEXT
) OWNER TO jixia_audit_retention;
REVOKE ALL ON FUNCTION runtime.register_audit_archive_batch(
  core.jixia_uuidv7, core.jixia_uuidv7, TIMESTAMPTZ, BIGINT, TIMESTAMPTZ,
  core.jixia_uuidv7, TIMESTAMPTZ, core.jixia_uuidv7, TEXT, TEXT
) FROM PUBLIC;

CREATE FUNCTION runtime.purge_archived_audit_chunk(
  p_batch_id core.jixia_uuidv7,
  p_tenant_id core.jixia_uuidv7,
  p_chunk_limit INTEGER,
  p_correlation_id UUID
)
RETURNS TABLE(deleted_rows BIGINT, batch_completed BOOLEAN)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
DECLARE
  v_status TEXT;
  v_cutoff_occurred_at TIMESTAMPTZ;
  v_row_count BIGINT;
  v_purged_rows BIGINT;
  v_min_occurred_at TIMESTAMPTZ;
  v_min_audit_id core.jixia_uuidv7;
  v_max_occurred_at TIMESTAMPTZ;
  v_max_audit_id core.jixia_uuidv7;
  v_deleted BIGINT := 0;
  v_remaining BOOLEAN := FALSE;
  v_completed BOOLEAN := FALSE;
BEGIN
  IF p_batch_id IS NULL OR p_tenant_id IS NULL OR p_correlation_id IS NULL THEN
    RAISE EXCEPTION 'audit archive purge identifiers must not be null'
      USING ERRCODE = '22023';
  END IF;

  PERFORM pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('jixia.audit_retention:' || p_tenant_id::text, 0)
  );

  SELECT b.status,
         b.cutoff_occurred_at,
         b.row_count,
         b.purged_rows,
         b.min_occurred_at,
         b.min_audit_id,
         b.max_occurred_at,
         b.max_audit_id
    INTO v_status,
         v_cutoff_occurred_at,
         v_row_count,
         v_purged_rows,
         v_min_occurred_at,
         v_min_audit_id,
         v_max_occurred_at,
         v_max_audit_id
  FROM runtime.audit_archive_batches AS b
  WHERE b.id = p_batch_id
    AND b.tenant_id = p_tenant_id
  FOR UPDATE;

  IF NOT FOUND THEN
    RAISE EXCEPTION 'audit archive batch not found'
      USING ERRCODE = 'P0002';
  END IF;

  IF v_status = 'purged' THEN
    deleted_rows := 0;
    batch_completed := TRUE;
    RETURN NEXT;
    RETURN;
  END IF;

  IF p_chunk_limit IS NULL OR p_chunk_limit < 1 OR p_chunk_limit > 5000 THEN
    RAISE EXCEPTION 'audit archive purge chunk limit must be between 1 and 5000'
      USING ERRCODE = '22023';
  END IF;
  IF v_cutoff_occurred_at > pg_catalog.now() - interval '365 days' THEN
    RAISE EXCEPTION 'audit archive cutoff must be at least 365 days in the past'
      USING ERRCODE = '22023';
  END IF;

  PERFORM pg_catalog.set_config('jixia.audit_retention_purge', 'on', true);

  WITH target AS (
    SELECT a.id
    FROM core.audit_logs AS a
    WHERE a.tenant_id = p_tenant_id
      AND a.occurred_at < v_cutoff_occurred_at
      AND (a.occurred_at, a.id) >= (v_min_occurred_at, v_min_audit_id)
      AND (a.occurred_at, a.id) <= (v_max_occurred_at, v_max_audit_id)
    ORDER BY a.occurred_at ASC, a.id ASC
    LIMIT p_chunk_limit
  ),
  deleted AS (
    DELETE FROM core.audit_logs AS a
    USING target AS t
    WHERE a.id = t.id
      AND a.tenant_id = p_tenant_id
    RETURNING a.id
  )
  SELECT count(*) INTO v_deleted FROM deleted;

  IF v_purged_rows + v_deleted > v_row_count THEN
    RAISE EXCEPTION 'audit archive purge would exceed the registered row count'
      USING ERRCODE = '22023';
  END IF;

  SELECT EXISTS (
    SELECT 1
    FROM core.audit_logs AS a
    WHERE a.tenant_id = p_tenant_id
      AND (a.occurred_at, a.id) >= (v_min_occurred_at, v_min_audit_id)
      AND (a.occurred_at, a.id) <= (v_max_occurred_at, v_max_audit_id)
      AND a.occurred_at < v_cutoff_occurred_at
  )
  INTO v_remaining;

  IF v_remaining THEN
    UPDATE runtime.audit_archive_batches AS b
       SET purged_rows = b.purged_rows + v_deleted
     WHERE b.id = p_batch_id
       AND b.tenant_id = p_tenant_id;
  ELSE
    UPDATE runtime.audit_archive_batches AS b
       SET status = 'purged',
           purged_at = pg_catalog.now(),
           purged_rows = b.purged_rows + v_deleted
     WHERE b.id = p_batch_id
       AND b.tenant_id = p_tenant_id;
    INSERT INTO core.audit_logs (
      tenant_id,
      actor_principal_id,
      delegated_by_principal_id,
      action,
      resource_kind,
      resource_id,
      decision,
      reason_code,
      correlation_id,
      event_id
    )
    VALUES (
      p_tenant_id,
      NULL,
      NULL,
      'audit.retention.purged',
      'audit_log',
      NULL,
      'allow',
      'maintenance.audit_retention_purged',
      p_correlation_id,
      NULL
    );
    v_completed := TRUE;
  END IF;

  deleted_rows := v_deleted;
  batch_completed := v_completed;
  RETURN NEXT;
  RETURN;
END;
$$;

ALTER FUNCTION runtime.purge_archived_audit_chunk(
  core.jixia_uuidv7, core.jixia_uuidv7, INTEGER, UUID
) OWNER TO jixia_audit_retention;
REVOKE ALL ON FUNCTION runtime.purge_archived_audit_chunk(
  core.jixia_uuidv7, core.jixia_uuidv7, INTEGER, UUID
) FROM PUBLIC;
