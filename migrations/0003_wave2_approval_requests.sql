CREATE TABLE runtime.approval_requests (
    id core.jixia_uuidv7 PRIMARY KEY,
    tenant_id core.jixia_uuidv7 NOT NULL,
    requester_principal_id core.jixia_uuidv7 NOT NULL,
    capability_id TEXT NOT NULL CHECK (
        capability_id ~ '^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$'
        AND char_length(capability_id) BETWEEN 5 AND 128
    ),
    space_id core.jixia_uuidv7,
    resource_id core.jixia_uuidv7,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN ('pending', 'approved', 'rejected', 'expired')
    ),
    reason_code TEXT NOT NULL CHECK (
        reason_code ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$'
        AND char_length(reason_code) BETWEEN 1 AND 128
    ),
    correlation_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at TIMESTAMPTZ,
    decided_by_principal_id core.jixia_uuidv7,
    CONSTRAINT approval_requests_tenant_id_key UNIQUE (tenant_id, id),
    CONSTRAINT approval_requests_decision_consistency_check CHECK (
        (status = 'pending' AND decided_at IS NULL AND decided_by_principal_id IS NULL)
        OR (status IN ('approved', 'rejected') AND decided_at IS NOT NULL AND decided_by_principal_id IS NOT NULL)
        OR (status = 'expired' AND decided_at IS NOT NULL)
    ),
    CONSTRAINT approval_requests_tenant_fkey
        FOREIGN KEY (tenant_id) REFERENCES core.tenants(id),
    CONSTRAINT approval_requests_requester_fkey
        FOREIGN KEY (tenant_id, requester_principal_id) REFERENCES core.principals(tenant_id, id),
    CONSTRAINT approval_requests_space_fkey
        FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces(tenant_id, id),
    CONSTRAINT approval_requests_resource_fkey
        FOREIGN KEY (tenant_id, resource_id) REFERENCES core.resources(tenant_id, id),
    CONSTRAINT approval_requests_decided_by_fkey
        FOREIGN KEY (tenant_id, decided_by_principal_id) REFERENCES core.principals(tenant_id, id)
);

CREATE INDEX approval_requests_tenant_status_id_idx
    ON runtime.approval_requests (tenant_id, status, id DESC);
CREATE INDEX approval_requests_tenant_requester_id_idx
    ON runtime.approval_requests (tenant_id, requester_principal_id, id DESC);
CREATE INDEX approval_requests_tenant_correlation_idx
    ON runtime.approval_requests (tenant_id, correlation_id);

ALTER TABLE runtime.approval_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE runtime.approval_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY approval_requests_tenant_isolation ON runtime.approval_requests
    USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);

REVOKE ALL ON runtime.approval_requests FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE ON runtime.approval_requests TO jixia_app;
