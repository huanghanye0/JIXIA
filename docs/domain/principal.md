# Principal

A principal is any actor that can authenticate and be authorized: a human, an
AI agent or a service. Decision D3 types the identifier so an agent or service
cannot be confused with a human at compile time.

## Principal kinds and identifier prefixes

| Kind | External prefix | External type | Encoding rule |
|---|---|---|---|
| `human` | `usr_` | `PrincipalId` | prefix must match kind |
| `agent` | `agt_` | `PrincipalId` | prefix must match kind |
| `service` | `svc_` | `PrincipalId` | prefix must match kind |

All three prefixes map to the single Rust type `PrincipalId`, which stores the
UUIDv7 plus the derived `PrincipalKind`. Parsing a `usr_` identifier yields
`PrincipalKind::Human`; the `Principal` DTO deserializer rejects a document
whose `id` prefix and `kind` disagree. The same rule is expressed in
`contracts/schemas/v1/principal.schema.json` through conditional rules and in
the generated Zod schema.

## Principal entity

- Table: `core.principals`
- Fields: `id`, `tenant_id`, `kind`, `email`, `display_name`, `status`,
  `created_at`, `updated_at`, `version`.
- `UNIQUE (tenant_id, id)` enables tenant-qualified composite foreign keys.
- A partial unique index `(tenant_id, lower(email)) WHERE email IS NOT NULL`
  prevents duplicate emails inside a tenant without blocking different tenants.
- Email is optional for agents and services.

### Principal state machine

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `suspended`, `revoked` | no |
| `suspended` | `active`, `revoked` | no |
| `revoked` | none | yes |

Revocation of a human also archives the associated personal organization in the
same transaction. A revoked principal can never authenticate and the PDP
rejects it with `Deny(PrincipalNotActive)` before evaluating policies.

## Credentials

A credential authenticates a principal. The DTO never exposes secret material;
only `core.principal_credentials.secret_hash` stores a one-way hash.

- Table: `core.principal_credentials`
- Identifier type: `CredentialId` with prefix `crd_`.
- Kinds: `password`, `api_token`, `service_key`.
- Fields: `id`, `tenant_id`, `principal_id`, `credential_kind`, `secret_hash`,
  `status`, `expires_at`, `revoked_at`, `created_at`, `updated_at`, `version`.

### Credential state machine

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `revoked` | no |
| `revoked` | none | yes |

The credential DTO omits `secret_hash` and any plaintext secret. Creating a
credential accepts a write-only `secret` request field; Phase 1 hashes it and
returns only the `Credential` DTO.

## Authentication boundary

- `POST /api/v1/auth/login` takes `tenant_slug`, `email` and `password` and
  always returns `401 UNAUTHENTICATED` for both unknown tenant and wrong
  password, preventing tenant enumeration. Success returns strict
  `AuthSessionResponse` with `access_token`, `token_type: "Bearer"`,
  `expires_at` and `principal`.
- The `X-Tenant-Id` request header is never trusted. Tenant identity is derived
  from the token after authentication; the pre-auth login request uses only the
  explicitly validated `tenant_slug`.
- `POST /api/v1/auth/register` requires an active tenant with
  `allow_self_registration = true`, otherwise it returns `403 FORBIDDEN`.
- Self registration atomically creates the human principal, the personal
  organization and the owner organization membership, and returns strict
  `AuthSessionResponse` including `personal_organization`.
- `POST /api/v1/auth/logout` revokes the current session credential.

## Constraints and tests

- DTO schema: `contracts/schemas/v1/principal.schema.json`,
  `credential.schema.json`, `principal-id.schema.json`.
- State transition tests: `crates/contracts/tests/pbt.rs` property
  `pbt_02_state_machine_principal` and
  `pbt_02_state_machine_credential`.
- RLS verification: all principal and credential rows are tenant-isolated in
  `contracts/database/v1/verify-rls.sql`.
- Related ADRs:
  [ADR 0007](../decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md),
  [ADR 0010](../decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md).
