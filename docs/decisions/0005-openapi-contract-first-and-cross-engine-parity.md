# ADR 0005: OpenAPI Contract-First and Cross-Engine Parity

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted. Implemented by `contracts/openapi/v1/core-api.yaml`,
`contracts/schemas/v1`, `crates/contracts` and `packages/api-client`.

## Context

The HTTP contract, JSON validation, Rust DTOs and browser/server TypeScript
Zod schemas must agree exactly. Code-first Rust generation with `utoipa` was
evaluated and rejected after five measured hard flaws made it unsuitable for
strict, deterministic cross-engine contracts. Even with generated schemas,
experiment D showed drift between engines: Zod objects default to `.strip()`
and silently accept unknown fields, while timestamp handling drifted on UTC
`Z` offsets and precision.

## Decision

- **Contract-first OpenAPI 3.1.0:** `contracts/openapi/v1/core-api.yaml` is the
  authoritative HTTP contract with exactly four unauthenticated operations:
  `GET /healthz`, `GET /readyz`, `POST /api/v1/auth/login` and
  `POST /api/v1/auth/register`.
- **Explicit per-operation security:** every other operation declares
  `bearerAuth` or `systemBearerAuth`; omission fails conformance tests.
- **Strict JSON Schema Draft 2020-12:** every DTO has a schema in
  `contracts/schemas/v1` with `additionalProperties: false`; the canonical
  schemas are embedded into the OpenAPI components.
- **Strict Rust DTOs:** every DTO uses `#[serde(deny_unknown_fields)]` and
  constrained newtypes for identifiers, timestamps, slugs and capabilities.
- **Strict Zod generation:** `packages/api-client/scripts/generate.mjs`
  generates TypeScript types from OpenAPI and Zod schemas from the canonical
  JSON Schema files, wrapping every object with `.strict()` and implementing a
  strict RFC 3339 UTC `Z` timestamp validator matching Rust and JSON Schema.
- **Three-way differential gate:** Rust serde verdicts, Ajv 2020-12 JSON Schema
  verdicts and Zod verdicts are compared over the committed boundary corpus;
  any difference fails the build.
- **RFC 9457 errors:** `application/problem+json` with ten frozen `ErrorCode`
  values.
- **Idempotency and pagination:** `Idempotency-Key` (1 to 128 visible ASCII)
  and UUIDv7 keyset pagination (`cursor`, `limit` default 20 maximum 100).

## Consequences

- Contract changes require synchronized updates across OpenAPI, JSON Schema,
  Rust and fixtures, enforced by tests and `scripts/verify_contracts.py`.
- Code generation is deterministic and verified by
  `git diff --exit-code packages/api-client/src/generated`.
- The boundary corpus currently contains 1,768 cases across 46 schemas and must
  stay at or above 500 cases.
- Frontend and backend value validation behave identically, including unknown
  fields and timestamp semantics.

## Evidence

- `utoipa` showed five measured hard flaws in strictness, deterministic output
  and cross-engine schema control, leading to its rejection.
- Experiment D demonstrated Zod `.strip()` accepting unknown fields and UTC `Z`
  timestamp drift; the repository now enforces `.strict()`, `deny_unknown_fields`,
  `additionalProperties: false` and identical timestamp rules.
- `pnpm --filter @jixia/api-client run test:differential` compares all 1,768
  boundary cases across Rust, Ajv and Zod with zero mismatches.
- Rust `openapi_conformance` tests assert `openapi: 3.1.0`, the exact four
  endpoint whitelist, explicit security on all other 58 operations and strict
  object schemas.

## Alternatives

- **`utoipa` code-first generation:** rejected after five measured hard flaws.
- **OpenAPI without separate JSON Schema:** rejected because runtime Zod
  generation from OpenAPI alone did not preserve strict object and timestamp
  parity.
- **Default Zod objects:** rejected because `.strip()` silently drops unknown
  fields and causes drift.
- **Loose timestamps accepting offsets:** rejected because wire contracts
  require canonical UTC `Z` only.
