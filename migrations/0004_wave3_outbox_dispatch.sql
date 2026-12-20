-- JIXIA OS Phase 1 Wave 3 runtime outbox dispatch and retention objects.

CREATE ROLE jixia_outbox_worker NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;

GRANT USAGE ON SCHEMA core TO jixia_outbox_worker;
GRANT USAGE ON SCHEMA runtime TO jixia_outbox_worker;
GRANT SELECT, DELETE ON core.outbox_events TO jixia_outbox_worker;

CREATE TABLE runtime.outbox_consumer_receipts (
  tenant_id core.jixia_uuidv7 NOT NULL,
  consumer_name TEXT NOT NULL CHECK (
    consumer_name ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$'
    AND char_length(consumer_name) BETWEEN 1 AND 128
  ),
  event_id core.jixia_uuidv7 NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, consumer_name, event_id),
  CONSTRAINT outbox_consumer_receipts_tenant_fkey
    FOREIGN KEY (tenant_id) REFERENCES core.tenants(id) ON DELETE RESTRICT,
  CONSTRAINT outbox_consumer_receipts_event_fkey
    FOREIGN KEY (tenant_id, event_id) REFERENCES core.outbox_events(tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX outbox_consumer_receipts_tenant_processed_idx
  ON runtime.outbox_consumer_receipts (tenant_id, processed_at);

ALTER TABLE runtime.outbox_consumer_receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE runtime.outbox_consumer_receipts FORCE ROW LEVEL SECURITY;

CREATE POLICY outbox_consumer_receipts_tenant_isolation
  ON runtime.outbox_consumer_receipts
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

REVOKE ALL ON runtime.outbox_consumer_receipts FROM PUBLIC;
GRANT SELECT, INSERT ON runtime.outbox_consumer_receipts TO jixia_app;
GRANT SELECT, DELETE ON runtime.outbox_consumer_receipts TO jixia_outbox_worker;

CREATE FUNCTION runtime.outbox_dispatch_tenants()
RETURNS TABLE(tenant_id core.jixia_uuidv7)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  SELECT o.tenant_id
  FROM core.outbox_events AS o
  WHERE o.status = 'pending' AND o.available_at <= now()
  GROUP BY o.tenant_id
  ORDER BY min(o.available_at) ASC, o.tenant_id ASC;
$$;

ALTER FUNCTION runtime.outbox_dispatch_tenants() OWNER TO jixia_outbox_worker;
REVOKE ALL ON FUNCTION runtime.outbox_dispatch_tenants() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION runtime.outbox_dispatch_tenants() TO jixia_app;

CREATE FUNCTION runtime.outbox_next_due_at()
RETURNS TIMESTAMPTZ
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  SELECT min(o.available_at)
  FROM core.outbox_events AS o
  WHERE o.status = 'pending';
$$;

ALTER FUNCTION runtime.outbox_next_due_at() OWNER TO jixia_outbox_worker;
REVOKE ALL ON FUNCTION runtime.outbox_next_due_at() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION runtime.outbox_next_due_at() TO jixia_app;

CREATE FUNCTION runtime.outbox_retention_tenants(p_dispatched_before TIMESTAMPTZ)
RETURNS TABLE(tenant_id core.jixia_uuidv7)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  SELECT DISTINCT o.tenant_id
  FROM core.outbox_events AS o
  WHERE o.status = 'dispatched'
    AND o.dispatched_at IS NOT NULL
    AND o.dispatched_at < p_dispatched_before
  ORDER BY o.tenant_id;
$$;

ALTER FUNCTION runtime.outbox_retention_tenants(TIMESTAMPTZ) OWNER TO jixia_outbox_worker;
REVOKE ALL ON FUNCTION runtime.outbox_retention_tenants(TIMESTAMPTZ) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION runtime.outbox_retention_tenants(TIMESTAMPTZ) TO jixia_app;

CREATE FUNCTION runtime.prune_dispatched_outbox(
  p_tenant_id core.jixia_uuidv7,
  p_dispatched_before TIMESTAMPTZ
)
RETURNS BIGINT
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  WITH eligible AS (
    SELECT o.id
    FROM core.outbox_events AS o
    WHERE NULLIF(current_setting('app.current_tenant_id', true), '')::uuid = p_tenant_id
      AND o.tenant_id = p_tenant_id
      AND o.status = 'dispatched'
      AND o.dispatched_at IS NOT NULL
      AND o.dispatched_at < p_dispatched_before
  ),
  deleted_receipts AS (
    DELETE FROM runtime.outbox_consumer_receipts AS r
    USING eligible AS e
    WHERE r.tenant_id = p_tenant_id
      AND r.event_id = e.id
    RETURNING r.event_id
  ),
  deleted AS (
    DELETE FROM core.outbox_events AS o
    USING eligible AS e
    WHERE o.tenant_id = p_tenant_id
      AND o.id = e.id
      AND o.status = 'dispatched'
      AND o.dispatched_at IS NOT NULL
      AND o.dispatched_at < p_dispatched_before
    RETURNING o.id
  )
  SELECT count(*)::bigint FROM deleted;
$$;

ALTER FUNCTION runtime.prune_dispatched_outbox(core.jixia_uuidv7, TIMESTAMPTZ) OWNER TO jixia_outbox_worker;
REVOKE ALL ON FUNCTION runtime.prune_dispatched_outbox(core.jixia_uuidv7, TIMESTAMPTZ) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION runtime.prune_dispatched_outbox(core.jixia_uuidv7, TIMESTAMPTZ) TO jixia_app;
