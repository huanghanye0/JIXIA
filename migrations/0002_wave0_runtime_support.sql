-- JIXIA OS Phase 1 Wave 0 runtime support objects.

CREATE ROLE jixia_auth_lookup NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;

GRANT USAGE ON SCHEMA core TO jixia_auth_lookup;
GRANT SELECT ON core.tenants TO jixia_auth_lookup;

CREATE FUNCTION core.lookup_tenant_by_slug(p_slug TEXT)
RETURNS TABLE(
  id core.jixia_uuidv7,
  slug TEXT,
  name TEXT,
  status TEXT,
  allow_self_registration BOOLEAN,
  created_at TIMESTAMPTZ,
  updated_at TIMESTAMPTZ
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  SELECT t.id, t.slug, t.name, t.status, t.allow_self_registration, t.created_at, t.updated_at
  FROM core.tenants AS t
  WHERE t.slug = p_slug;
$$;

ALTER FUNCTION core.lookup_tenant_by_slug(TEXT) OWNER TO jixia_auth_lookup;
REVOKE ALL ON FUNCTION core.lookup_tenant_by_slug(TEXT) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION core.lookup_tenant_by_slug(TEXT) TO jixia_app;

CREATE FUNCTION core.lookup_tenant_by_id(p_tenant_id core.jixia_uuidv7)
RETURNS TABLE(
  id core.jixia_uuidv7,
  slug TEXT,
  name TEXT,
  status TEXT,
  allow_self_registration BOOLEAN,
  created_at TIMESTAMPTZ,
  updated_at TIMESTAMPTZ
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog
AS $$
  SELECT t.id, t.slug, t.name, t.status, t.allow_self_registration, t.created_at, t.updated_at
  FROM core.tenants AS t
  WHERE t.id = p_tenant_id;
$$;

ALTER FUNCTION core.lookup_tenant_by_id(core.jixia_uuidv7) OWNER TO jixia_auth_lookup;
REVOKE ALL ON FUNCTION core.lookup_tenant_by_id(core.jixia_uuidv7) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION core.lookup_tenant_by_id(core.jixia_uuidv7) TO jixia_app;

CREATE SCHEMA runtime;
GRANT USAGE ON SCHEMA runtime TO jixia_app;

CREATE TABLE runtime.auth_sessions (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  principal_id core.jixia_uuidv7 NOT NULL,
  token_hash BYTEA NOT NULL CHECK (octet_length(token_hash) = 32),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked')),
  expires_at TIMESTAMPTZ NOT NULL,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT auth_sessions_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT auth_sessions_tenant_token_hash_key UNIQUE (tenant_id, token_hash),
  CONSTRAINT auth_sessions_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT auth_sessions_revocation_check CHECK (
    (status = 'active' AND revoked_at IS NULL)
    OR (status = 'revoked' AND revoked_at IS NOT NULL)
  )
);

CREATE INDEX auth_sessions_tenant_principal_status_idx
  ON runtime.auth_sessions (tenant_id, principal_id, status);
CREATE INDEX auth_sessions_tenant_expires_idx
  ON runtime.auth_sessions (tenant_id, expires_at);

ALTER TABLE runtime.auth_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE runtime.auth_sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON runtime.auth_sessions
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON runtime.auth_sessions TO jixia_app;

CREATE TABLE runtime.idempotency_keys (
  scope_key TEXT NOT NULL CHECK (length(scope_key) BETWEEN 1 AND 64),
  http_method TEXT NOT NULL CHECK (http_method IN ('POST', 'PUT', 'PATCH', 'DELETE')),
  route_template TEXT NOT NULL CHECK (length(route_template) BETWEEN 1 AND 200),
  idempotency_key TEXT NOT NULL CHECK (idempotency_key ~ '^[\x21-\x7E]{1,128}$'),
  tenant_id core.jixia_uuidv7 REFERENCES core.tenants (id) ON DELETE RESTRICT,
  request_sha256 BYTEA NOT NULL CHECK (octet_length(request_sha256) = 32),
  status_code SMALLINT NOT NULL CHECK (status_code BETWEEN 100 AND 599),
  response_body JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (scope_key, http_method, route_template, idempotency_key),
  CONSTRAINT idempotency_keys_scope_tenant_check CHECK (
    (tenant_id IS NULL AND scope_key IN ('system', 'preauth'))
    OR (tenant_id IS NOT NULL AND scope_key = 'tnt_' || tenant_id::text)
  )
);

CREATE INDEX idempotency_keys_expires_idx
  ON runtime.idempotency_keys (expires_at);
CREATE INDEX idempotency_keys_tenant_created_idx
  ON runtime.idempotency_keys (tenant_id, created_at DESC)
  WHERE tenant_id IS NOT NULL;

ALTER TABLE runtime.idempotency_keys ENABLE ROW LEVEL SECURITY;
ALTER TABLE runtime.idempotency_keys FORCE ROW LEVEL SECURITY;
CREATE POLICY idempotency_scope_isolation ON runtime.idempotency_keys
  FOR ALL
  USING (
    (tenant_id IS NOT NULL AND tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    OR (tenant_id IS NULL AND NULLIF(current_setting('app.current_tenant_id', true), '') IS NULL)
  )
  WITH CHECK (
    (tenant_id IS NOT NULL AND tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    OR (tenant_id IS NULL AND NULLIF(current_setting('app.current_tenant_id', true), '') IS NULL)
  );

GRANT SELECT, INSERT, DELETE ON runtime.idempotency_keys TO jixia_app;
