# ADR 0007: Typed Prefixed UUIDv7 and ResourceRef

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as decision D3 and implemented across Rust, JSON Schema, OpenAPI and
PostgreSQL DDL.

## Context

External APIs, events and fixtures must distinguish entity identifiers without
ambiguity, preserve time-ordered primary keys in PostgreSQL 19 and prevent
callers from passing a space identifier where a tenant identifier is expected.
Stringly typed identifiers allow prefix confusion, uppercase drift and invalid
UUID versions across language boundaries.

## Decision

- **PostgreSQL storage:** every core primary key uses the domain
  `core.jixia_uuidv7` defined as `uuid` with a check requiring RFC 9562 UUIDv7
  text (version nibble `7`, variant in `8`, `9`, `a`, `b`, lowercase
  hexadecimal).
- **External typed identifiers:** every external identifier uses a frozen
  three-letter prefix plus underscore plus canonical UUIDv7, for 17 typed
  identifier classes covering 19 prefixes (`tnt_`, `org_`, `usr_`, `agt_`,
  `svc_`, `crd_`, `spc_`, `mbr_`, `pol_`, `cfg_`, `rol_`, `prm_`, `asn_`,
  `del_`, `res_`, `aud_`, `evt_`, `apr_`, `run_`).
- **PrincipalId encoding:** `usr_`, `agt_` and `svc_` share `PrincipalId` and
  encode `PrincipalKind::Human`, `Agent` and `Service`; mismatch between the
  identifier prefix and the `kind` field is rejected everywhere.
- **Rust newtypes:** each identifier class has strict `parse`, `Display`,
  `Serialize` and `Deserialize`; no raw strings cross domain boundaries.
- **Error code:** invalid identifiers fail with `INVALID_IDENTIFIER` in Rust and
  `VALIDATION_FAILED` over HTTP.
- **ResourceRef:** the reference shape is
  `{ resource_id, scope: ResourceScope }`, where `ResourceScope` is the
  exhaustive tagged union `tenant | organization | space` with strict variants
  and `deny_unknown_fields`.

## Consequences

- Wrong identifier kinds fail at compile time in Rust and validation time in
  JSON Schema, Zod and HTTP.
- Lexicographic UUIDv7 ordering supports keyset pagination.
- Prefix strings and regular expressions are frozen in 17 JSON Schema files,
  Rust types and documentation.
- Storage uses 16-byte UUID values while external representation remains
  human-readable and type-tagged.

## Evidence

- Experiment D demonstrated cross-engine validation drift for loosely typed
  boundary values; the strict identifier and timestamp contract plus the
  three-way differential gate eliminates that drift.
- The committed boundary corpus contains identifier cases for every prefix
  covering UUID v4, UUID v6, non-RFC variants, wrong prefixes, uppercase
  hexadecimal, whitespace and length violations; Rust, Ajv and Zod agree on all
  of them.
- PostgreSQL `verify-rls.sql` and `core-schema.sql` confirm the
  `core.jixia_uuidv7` domain rejects non-v7 values while verifying 17 core
  tables.

## Alternatives

- **Plain strings at boundaries:** rejected; prefix confusion and format drift.
- **Bare UUIDs without prefixes:** rejected; logs, URLs and events lose entity
  type context.
- **UUIDv4 identifiers:** rejected; lost time ordering and harder index
  locality for keyset pagination.
- **Separate Rust newtypes for `usr_`, `agt_` and `svc_`:** rejected because
  `PrincipalId` must encode `PrincipalKind` consistently in DTOs and events.
