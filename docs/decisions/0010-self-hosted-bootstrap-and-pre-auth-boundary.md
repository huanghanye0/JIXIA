# ADR 0010: Self-Hosted Bootstrap and Pre-Auth Boundary

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as decision D5. Pre-auth and system boundaries are frozen in the
OpenAPI contract and static guardrails.

## Context

Self-hosted deployments need a zero-manual-step first tenant and first
administrator while the platform remains multi-tenant underneath. At the same
time, pre-authentication endpoints are the largest attack surface in a
multi-tenant login flow: accepting a tenant identifier from a header or
revealing whether a tenant exists enables enumeration and cross-tenant probing.

## Decision

- **Default single-tenant auto-bootstrap:** environment variables
  `JIXIA_BOOTSTRAP_TENANT_SLUG`, `JIXIA_BOOTSTRAP_ADMIN_EMAIL` and the admin
  credential initialize a default logical tenant, the first human administrator
  and the administrator's personal organization idempotently. The underlying
  model remains fully multi-tenant with zero-migration expansion.
- **Privileged provisioning API:** `POST /api/v1/system/tenants` (under
  `systemBearerAuth`) creates a tenant and optionally an atomic
  `initial_admin`. Its strict `SystemTenantCreateResponse` carries nullable
  `personal_organization` and optional nullable `initial_admin_principal`,
  populated only when `initial_admin` is supplied.
  `POST /api/v1/system/tenants/{tenant_id}/bootstrap-admin` creates the first
  admin and returns `409 CONFLICT` when an administrator already exists.
- **System authentication boundary:** `/api/v1/system/*` requires
  `systemBearerAuth`; tenant `bearerAuth` tokens are rejected there. Tenant
  endpoints reject system tokens.
- **Pre-auth whitelist:** only four operations have `security: []`:
  `GET /healthz`, `GET /readyz`, `POST /api/v1/auth/login` and
  `POST /api/v1/auth/register`. Every other operation declares explicit
  security.
- **Login boundary:** `POST /api/v1/auth/login` requires `tenant_slug`, `email`
  and `password`. Unknown tenant and wrong password return identical
  `401 UNAUTHENTICATED` responses. Success returns strict
  `AuthSessionResponse` with `access_token`, `token_type: "Bearer"`,
  `expires_at` and `principal`. `X-Tenant-Id` is never trusted.
- **Registration boundary:** `POST /api/v1/auth/register` is available only
  when the tenant policy `allow_self_registration` is `true`; otherwise it
  returns `403 FORBIDDEN`. Registration creates the human, personal organization
  and owner membership atomically and returns strict `AuthSessionResponse`
  including `personal_organization`.

## Consequences

- Self-hosted operators get a working tenant and admin without manual SQL.
- System provisioning tokens must be protected as platform secrets and are
  separate from tenant tokens.
- Bootstrap must be idempotent so restarts do not duplicate tenants or admins.
- Login timing and response shapes must be uniform for unknown tenant and bad
  password to avoid tenant enumeration.

## Evidence

- Tenant isolation across all 17 tables held under 1,000 concurrent
  cross-tenant probes with zero leakage, including requests carrying forged
  tenant headers that are ignored by the kernel (see
  [ADR 0002](0002-multi-tenant-quad-defense-isolation.md)).
- Experiment E established the bounded-context and auth boundary enforcement
  model used for the `/api/v1/system/*` separation (see
  [ADR 0006](0006-bounded-context-enforcement.md)).
- `contracts/openapi/v1/core-api.yaml` and the Rust `openapi_conformance` test
  assert exactly four `security: []` operations and explicit security on every
  other operation.
- `scripts/verify_contracts.py` fails if the pre-auth whitelist changes or an
  operation omits security.

## Alternatives

- **Global open registration endpoint:** rejected; enables unlimited tenant
  creation without authorization.
- **Trusting `X-Tenant-Id` for login:** rejected; enables tenant probing and
  header spoofing.
- **Returning distinct errors for unknown tenant and wrong password:** rejected;
  leaks tenant existence.
- **Manual SQL bootstrap only:** rejected; not idempotent and unsuitable for
  self-hosted deployment.
