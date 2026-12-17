# MVP Scope

This document freezes what Phase 1 must deliver and what it must not deliver.
Product decisions D1-D6 are final and are expanded in the ADR index at
[../decisions/README.md](../decisions/README.md).

## Target users

- **Human administrators** who bootstrap a tenant, invite members and manage
  spaces, roles, policies and delegations.
- **Human members** who read and collaborate in spaces according to policy.
- **AI agents** acting on behalf of a human or service through bounded,
  auditable capability grants.
- **Service principals** integrating external systems through API tokens.

## Phase 1 in scope

### Tenancy and identity

- Tenant-scoped login and registration with pre-auth `tenant_slug`; login
  responses never reveal whether the tenant or the password was wrong.
- Atomic creation of a non-deletable personal organization whenever a human
  principal is created.
- System-authenticated tenant provisioning (`POST /api/v1/system/tenants`) and
  bootstrap-admin endpoint (`POST /api/v1/system/tenants/{tenant_id}/bootstrap-admin`).
- Organizations, principals, credentials, organization memberships and space
  memberships with the frozen state machines.
- Tenant-scoped public visibility for spaces.

### Spaces and configuration

- Spaces always belong to an organization (`organization_id NOT NULL`).
- Visibility values are `private`, `organization` and `public`.
- Space lifecycle uses `active`, `archived` and `deleted`; deletion is logical
  and never releases the slug, preventing link hijacking.
- Space policies with `allow`, `deny` and `require_approval` effects.
- Space configurations with optimistic locking (`version >= 1`).

### Authorization

- Hybrid authorization combining capability assignments with structured space
  policies.
- Three-state decisions with explicit-deny precedence.
- Single-hop delegation (`max_depth = 1`) with attenuation:
  `Effective(Grant) subset of Effective(Delegator) intersect Grant.capabilities`.
- Two-stage security trimming: list-level SQL filtering under RLS and
  object-level PDP checks.
- `RequireApproval` gate for high-risk agent actions, protecting against
  indirect prompt injection.
- Authorization check endpoint `POST /api/v1/authz/check`.

### Resources, audit and events

- Unified resource registry with an exhaustive `ResourceScope` union
  (`tenant`, `organization`, `space`).
- Append-only audit logs with `allow`, `deny` and `require_approval` decisions.
- Transactional outbox events with `correlation_id`, `causation_id` and
  `hop_count <= 8`.
- Audit retention: hot audit logs retained for 365 days; dispatched outbox
  events retained for 30 days; dead-letter events retained permanently.

### HTTP and contracts

- OpenAPI 3.1.0 contract for all Phase 1 endpoints, with exactly four
  unauthenticated operations: `GET /healthz`, `GET /readyz`,
  `POST /api/v1/auth/login` and `POST /api/v1/auth/register`.
- `bearerAuth` for tenant-scoped operations and `systemBearerAuth` for
  `/api/v1/system/*`.
- `Idempotency-Key` support, UUIDv7 keyset pagination and RFC 9457
  `application/problem+json` errors with the ten frozen error codes.
- Strict DTO contracts validated identically by Rust, JSON Schema and
  TypeScript/Zod.

## Phase 1 out of scope

- Anonymous read access, even for `public` spaces.
- Multi-hop or transitive delegation.
- Wasmtime or a live plugin runtime.
- JIXIA Studio, UI pages, routes or frontend components.
- Redis, Kafka, NATS, RabbitMQ, Elasticsearch and pgvector implementations.
- Commerce, marketplace or other domain business tables.
- Physical deletion of tenants, organizations, principals or spaces.

## MVP acceptance summary

Phase 1 is accepted only when every Layer B gate in
[../plan/acceptance-criteria.md](../plan/acceptance-criteria.md) passes against
real PostgreSQL 19 and real HTTP requests. Work is broken into fourteen atomic
tasks in [../plan/phase-1-task-breakdown.md](../plan/phase-1-task-breakdown.md).
