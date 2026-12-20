# API Contract v1

The authoritative HTTP contract is `contracts/openapi/v1/core-api.yaml`
(OpenAPI 3.1.0). All request and response schemas are strict: every object sets
`additionalProperties: false`, Rust DTOs use `#[serde(deny_unknown_fields)]` and
generated Zod schemas are wrapped with `.strict()`. See
[ADR 0005](../decisions/0005-openapi-contract-first-and-cross-engine-parity.md).

## Authentication and security boundaries

Two bearer schemes are defined:

| Scheme | Usage |
|---|---|
| `bearerAuth` | Tenant-scoped principal access token; binds tenant and actor |
| `systemBearerAuth` | Platform bootstrap token restricted to `/api/v1/system/*` |

Exactly four operations are unauthenticated (`security: []`):

1. `GET /healthz`
2. `GET /readyz`
3. `POST /api/v1/auth/login`
4. `POST /api/v1/auth/register`

Every other operation declares an explicit non-empty `security` array
referencing `bearerAuth` or `systemBearerAuth`. `scripts/verify_contracts.py`
and the Rust `openapi_conformance` test fail if the whitelist differs or if an
operation omits `security`.

### Pre-auth boundary (D5)

- `POST /api/v1/auth/login` requires `tenant_slug`, `email` and `password`.
  Unknown tenant and wrong password produce the same `401 UNAUTHENTICATED`
  problem response to prevent tenant enumeration. Success returns the strict
  `AuthSessionResponse` with `access_token`, `token_type: "Bearer"`,
  `expires_at` and `principal`; login omits `personal_organization`.
- `POST /api/v1/auth/register` requires a tenant whose
  `allow_self_registration` is `true`; otherwise it returns `403 FORBIDDEN`.
  Success returns the same strict `AuthSessionResponse` and includes the
  atomically created `personal_organization`.
- `X-Tenant-Id` is never trusted for tenant selection. Pre-auth requests use
  only `tenant_slug`; authenticated requests derive tenant identity from the
  token.
- `POST /api/v1/system/tenants` uses `systemBearerAuth` and supports an atomic
  optional `initial_admin` object. Its strict `SystemTenantCreateResponse`
  returns nullable `personal_organization` and optional nullable
  `initial_admin_principal`; both are populated only when `initial_admin` is
  supplied and are `null` otherwise.
- `POST /api/v1/system/tenants/{tenant_id}/bootstrap-admin` creates the first
  admin of an uninitialized tenant and returns `409 CONFLICT` when an admin
  already exists. Self-hosted deployments can also bootstrap from
  `JIXIA_BOOTSTRAP_TENANT_SLUG` and `JIXIA_BOOTSTRAP_ADMIN_EMAIL` with the same
  idempotent service logic.

## Cross-cutting conventions

### Request headers

- `Authorization: Bearer <token>` except for the four whitelisted operations.
- `Idempotency-Key`: optional header on all 36 mutating operations, 1 to 128
  visible ASCII characters matching `^[\x21-\x7E]{1,128}$`. Every mutating
  operation validates the header syntax and rejects malformed values with
  `400 VALIDATION_FAILED`. Persisted mutating operations store the key with the
  response and return `409 IDEMPOTENCY_KEY_CONFLICT` when the same key is
  reused with a different request payload. Three non-persistent POST operations
  validate header syntax without storing idempotency state:
  - `POST /api/v1/auth/login` does not cache sessions or tokens; every
    successful login issues a fresh access token and writes no idempotency
    record.
  - `POST /api/v1/authz/check` does not cache live authorization decisions;
    repeated checks with the same key evaluate current policy and grant state.
  - `POST /api/v1/resources/resolve` is read-only resolution and does not write
    the idempotency table; repeated requests return fresh resolution results.

### Pagination

- UUIDv7 keyset pagination with query parameters `cursor` and `limit`.
- `limit` defaults to 20, minimum 1, maximum 100.
- List responses contain `items` and an optional `next_cursor` string.

### Error format (RFC 9457)

Errors use `application/problem+json` with the strict `Problem` schema:
`type`, `title`, `status`, `code`, optional `detail`, `instance`, `trace_id`
and `errors`. Frozen `ErrorCode` values:

| ErrorCode | Typical status | Meaning |
|---|---|---|
| `UNAUTHENTICATED` | 401 | Missing, invalid or expired credentials |
| `FORBIDDEN` | 403 | Authenticated but not allowed |
| `NOT_FOUND` | 404 | Missing or hidden resource |
| `VALIDATION_FAILED` | 400 | Request schema or value validation failed |
| `CONFLICT` | 409 | Uniqueness or state conflict |
| `IDEMPOTENCY_KEY_CONFLICT` | 409 | Idempotency key reused with a different payload |
| `INVALID_STATE_TRANSITION` | 409 | State machine rejected a transition |
| `RATE_LIMITED` | 429 | Rate limit exceeded |
| `PRECONDITION_FAILED` | 412 | Optimistic lock version mismatch |
| `INTERNAL_ERROR` | 500 | Unexpected server error |

### Serialization and strictness

- Timestamps use canonical RFC 3339 UTC `Z` format with year range 0001 to
  9999 and jiff representable upper bound
  `9999-12-30T22:00:00.999999999Z`; offsets, lowercase `z`, leap seconds,
  invalid calendar dates and surrounding whitespace are rejected.
- External identifiers use the 17 typed prefixed UUIDv7 classes from
  [resource-reference.md](../domain/resource-reference.md).
- Unknown JSON fields are rejected everywhere.
- `ResourceScope` is an exhaustive tagged union with strict variants.

## Endpoint map

The contract has 43 paths and 62 operations. The complete OpenAPI document is
`contracts/openapi/v1/core-api.yaml`.

| Area | Method and path | Security |
|---|---|---|
| System | `GET /healthz`, `GET /readyz` | none (whitelist) |
| Auth | `POST /api/v1/auth/login`, `POST /api/v1/auth/register` | none (whitelist) |
| Auth | `POST /api/v1/auth/logout`, `GET /api/v1/auth/me` | `bearerAuth` |
| System bootstrap | `POST /api/v1/system/tenants`, `GET /api/v1/system/tenants/{tenant_id}`, `POST /api/v1/system/tenants/{tenant_id}/bootstrap-admin` | `systemBearerAuth` |
| Self tenant | `GET /api/v1/tenant`, `PATCH /api/v1/tenant` | `bearerAuth` |
| Organizations | `GET/POST /api/v1/organizations`, `GET/PATCH /api/v1/organizations/{organization_id}`, `POST /api/v1/organizations/{organization_id}/transitions` | `bearerAuth` |
| Principals | `GET/POST /api/v1/principals`, `GET/PATCH /api/v1/principals/{principal_id}`, `POST /api/v1/principals/{principal_id}/transitions` | `bearerAuth` |
| Credentials | `GET/POST /api/v1/principals/{principal_id}/credentials`, `POST /api/v1/principals/{principal_id}/credentials/{credential_id}/revoke` | `bearerAuth` |
| Organization memberships | `GET/POST /api/v1/organizations/{organization_id}/memberships`, `PATCH /api/v1/organizations/{organization_id}/memberships/{membership_id}`, `POST /api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions` | `bearerAuth` |
| Spaces | `GET/POST /api/v1/spaces`, `GET/PATCH /api/v1/spaces/{space_id}`, `POST /api/v1/spaces/{space_id}/transitions` | `bearerAuth` |
| Space policies | `GET/POST /api/v1/spaces/{space_id}/policies`, `PATCH /api/v1/spaces/{space_id}/policies/{policy_id}` | `bearerAuth` |
| Space configuration | `GET/PUT /api/v1/spaces/{space_id}/configuration` | `bearerAuth` |
| Space memberships | `GET/POST /api/v1/spaces/{space_id}/memberships`, `POST /api/v1/spaces/{space_id}/memberships/{membership_id}/transitions` | `bearerAuth` |
| Roles | `GET/POST /api/v1/roles`, `GET/PATCH /api/v1/roles/{role_id}` | `bearerAuth` |
| Permissions | `GET/POST /api/v1/permissions`, `GET/POST /api/v1/roles/{role_id}/permissions`, `DELETE /api/v1/roles/{role_id}/permissions/{permission_id}` | `bearerAuth` |
| Role assignments | `GET/POST /api/v1/role-assignments` | `bearerAuth` |
| Delegation grants | `GET/POST /api/v1/delegation-grants`, `GET /api/v1/delegation-grants/{grant_id}`, `POST /api/v1/delegation-grants/{grant_id}/revoke` | `bearerAuth` |
| Authorization | `POST /api/v1/authz/check` | `bearerAuth` |
| Resources | `GET/POST /api/v1/resources`, `GET /api/v1/resources/{resource_id}`, `POST /api/v1/resources/resolve` | `bearerAuth` |
| Audit logs | `GET /api/v1/audit-logs` | `bearerAuth` |

## Contract generation and verification

- `packages/api-client/scripts/generate.mjs` generates
  `packages/api-client/src/generated/openapi.d.ts` from the OpenAPI document
  and `packages/api-client/src/generated/schemas.ts` (strict Zod schemas) from
  the canonical JSON Schemas in `contracts/schemas/v1`.
- `pnpm --filter @jixia/api-client run gen` must be deterministic;
  `git diff --exit-code packages/api-client/src/generated` proves zero drift.
- `pnpm --filter @jixia/api-client run typecheck` runs `tsc --noEmit` in strict
  mode.
- `pnpm --filter @jixia/api-client run test:differential` compares Rust serde,
  Ajv 2020-12 JSON Schema and Zod over every committed boundary case (1,862
  cases across 48 schemas) and requires zero accept/reject drift.
- Rust `openapi_conformance` tests validate the OpenAPI version, security
  whitelist, strict object schemas, error codes, parameters and path coverage.
