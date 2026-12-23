# ADR 0020: Bounded Community Settings Model

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-008

## Status

Accepted as owner-approved M1 domain design. Related ADRs:
[ADR 0018](0018-community-owned-business-data-schema.md),
[ADR 0019](0019-separate-topic-post-comment-aggregates.md) and
[ADR 0021](0021-postgresql-composite-ownership-constraints.md).

## Context

Communities need per-community behavior switches: whether public reads are
allowed, whether members may create topics, whether comments, reactions and
attachments are enabled, whether topic creation requires approval, and bounds
for attachment size and count. Storing settings as an arbitrary JSON document
invites unvalidated fields, silent schema drift and inconsistent defaults
across Rust, SQL, JSON Schema and Zod.

Phase 1 uses strict typed DTOs with `#[serde(deny_unknown_fields)]`
(`crates/contracts/src/http_dto.rs:29-54`) and a strict JSON Schema contract
(`additionalProperties: false`), enforced by the three-way differential gate.
`core.space_configurations` (`contracts/database/v1/core-schema.sql:197-210`)
already stores per-space boolean switches with `version` and
`require_approval_for_high_risk`. Community settings must follow the same
bounded, versioned approach while allowing controlled evolution.

## Decision

- `CommunitySettings` is a controlled Rust value object and a strict JSON
  Schema with `additionalProperties: false`, never an arbitrary JSON container.
- The v1 fields are exactly:
  - `schema_version: u16` fixed to `1`
  - `allow_public_read: bool`
  - `allow_member_topic_creation: bool`
  - `allow_comments: bool`
  - `allow_reactions: bool`
  - `allow_attachments: bool`
  - `require_topic_approval: bool`
  - `max_attachment_size_bytes: u64` with hard cap `64 * 1024 * 1024` bytes
  - `max_attachments_per_post: u8` with hard cap `20`
- `community.communities.settings` is `JSONB NOT NULL` validated by a SQL
  CHECK that requires an object containing `schema_version` equal to `1` and
  `jsonb_typeof(settings) = 'object'`, plus application-level deserialization
  into `CommunitySettings` with unknown-field rejection.
- Additive evolution keeps `schema_version = 1` only for strictly optional
  fields with defaults; any breaking change increments `schema_version` and
  requires a new typed parser variant and migration. Rows with an unknown
  `schema_version` fail validation and are rejected on read/write rather than
  silently downgraded.
- Defaults: public read equals the bound Space visibility rules; member topic
  creation, comments, reactions and attachments default to `true`; topic
  approval defaults to `false`; attachment limits default to `10 * 1024 * 1024`
  bytes and `5` attachments per post.
- Updating settings requires `community.profile.update` and optimistic locking
  through `community.communities.version`; a stale `version` returns
  `412 PRECONDITION_FAILED`.
- Hard cap violations return `400 VALIDATION_FAILED` with a stable field error;
  no clamping occurs.

## Consequences

- Settings can be validated identically in Rust, JSON Schema and Zod because
  the shape is fixed and strict.
- JSONB keeps schema evolution possible without table rewrites, while the SQL
  CHECK and strict parser prevent unvalidated keys.
- Attachment limits are bounded so an attacker cannot request arbitrary limits
  that exhaust storage or moderation capacity.
- Adding a field requires updating the Rust struct, JSON Schema, Zod
  generation, OpenAPI schema, SQL CHECK if needed and the differential corpus
  in one change, consistent with `ADR 0005`.
- `schema_version` mismatch is detectable and explicit in logs and validation
  errors.

## Evidence

- `crates/contracts/src/http_dto.rs:29-54` shows strict `#[serde(deny_unknown_fields)]`
  DTO patterns.
- `docs/architecture/api-v1.md` records that all request and response schemas
  set `additionalProperties: false` and Zod schemas are `.strict()`.
- `contracts/database/v1/core-schema.sql:197-210` shows bounded per-space
  configuration fields with a version counter.
- `docs/plan/phase-1-evidence.md` records `THREE_WAY_DIFFERENTIAL_OK` with zero
  mismatches across 48 schemas and 1,862 cases.
- The M1 Rust struct and DDL draft appear in
  `docs/phase-2/m1/M1-03-domain-model.md` and
  `docs/phase-2/m1/M1-04-database-design.md`.

## Alternatives

- **Unconstrained JSONB settings:** rejected because it accepts typo keys,
  allows unbounded values and breaks differential schema parity.
- **One column per setting with no JSONB:** rejected because settings are
  presented and updated as one strict object and each new setting would add a
  migration; JSONB plus a strict schema balances both.
- **Clamping over-limit values to hard caps:** rejected because silent
  mutation hides caller errors; explicit validation failure is required.
- **Allowing arbitrary `schema_version` values:** rejected because unknown
  schemas could be misinterpreted by older readers.
