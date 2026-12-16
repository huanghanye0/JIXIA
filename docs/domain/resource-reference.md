# Resource References, Identifiers and Reservation States

## External identifier mapping (D3)

PostgreSQL stores UUIDv7 values in the domain type `core.jixia_uuidv7`. External
boundaries use typed prefixed identifiers so a tenant identifier cannot be
passed where a space identifier is expected.

The external identifier format is:

```text
^<prefix>_[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$
```

Rules: lowercase hexadecimal, exact hyphen placement, UUID version nibble `7`,
RFC 9562 variant nibble `8`, `9`, `a` or `b`, no leading or trailing
whitespace and exactly 40 characters.

### Identifier types and prefixes

| Prefix | Rust type | PostgreSQL storage |
|---|---|---|
| `tnt_` | `TenantId` | `core.jixia_uuidv7` |
| `org_` | `OrganizationId` | `core.jixia_uuidv7` |
| `usr_` | `PrincipalId` (`PrincipalKind::Human`) | `core.jixia_uuidv7` plus `kind` |
| `agt_` | `PrincipalId` (`PrincipalKind::Agent`) | `core.jixia_uuidv7` plus `kind` |
| `svc_` | `PrincipalId` (`PrincipalKind::Service`) | `core.jixia_uuidv7` plus `kind` |
| `crd_` | `CredentialId` | `core.jixia_uuidv7` |
| `spc_` | `SpaceId` | `core.jixia_uuidv7` |
| `mbr_` | `MembershipId` | `core.jixia_uuidv7` |
| `pol_` | `SpacePolicyId` | `core.jixia_uuidv7` |
| `cfg_` | `SpaceConfigId` | `core.jixia_uuidv7` |
| `rol_` | `RoleId` | `core.jixia_uuidv7` |
| `prm_` | `PermissionId` | `core.jixia_uuidv7` |
| `asn_` | `RoleAssignmentId` | `core.jixia_uuidv7` |
| `del_` | `DelegationGrantId` | `core.jixia_uuidv7` |
| `res_` | `ResourceId` | `core.jixia_uuidv7` |
| `aud_` | `AuditLogId` | `core.jixia_uuidv7` |
| `evt_` | `EventId` | `core.jixia_uuidv7` |
| `apr_` | `ApprovalRequestId` | `core.jixia_uuidv7` |
| `run_` | `AgentRunId` | `core.jixia_uuidv7` |

There are seventeen typed identifier classes covering nineteen concrete
prefixes; the three principal prefixes share `PrincipalId` and encode
`PrincipalKind`. All other classes are independent newtypes so mismatches are
unrepresentable at compile time. Each class provides `parse`, `Display`,
strict `Serialize`/`Deserialize` and `new_v7()`.

The PostgreSQL domain is:

```sql
CREATE DOMAIN core.jixia_uuidv7 AS uuid
  CHECK (VALUE::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$');
```

## ResourceScope union

`ResourceScope` is an exhaustive discriminated union tagged by `kind`. No
variant allows extra fields.

```text
Tenant        { "kind": "tenant", "tenant_id": "tnt_..." }
Organization  { "kind": "organization", "tenant_id": "tnt_...", "organization_id": "org_..." }
Space         { "kind": "space", "tenant_id": "tnt_...", "organization_id": "org_...", "space_id": "spc_..." }
```

Missing fields, cross-variant fields, unknown `kind` values and extra fields
are rejected by Rust, JSON Schema and Zod. The JSON Schema is
`contracts/schemas/v1/resource-scope.schema.json`; fixtures in
`contracts/fixtures/boundary/cases.jsonl` cover all negative variants.

## ResourceRef

```json
{
  "resource_id": "res_01900000-0000-7000-8000-00000000010f",
  "scope": {
    "kind": "space",
    "tenant_id": "tnt_01900000-0000-7000-8000-000000000101",
    "organization_id": "org_01900000-0000-7000-8000-000000000102",
    "space_id": "spc_01900000-0000-7000-8000-000000000107"
  }
}
```

`ResourceRef` is the stable reference shape used by APIs, events and the
resource registry. Both Rust and JSON Schema reject unknown fields.

## Resource registry

`core.resources` is a cross-module index that never stores domain business
data. It records only identity, kind, scope, display name, status and timestamps:

- Identifier type: `ResourceId` with prefix `res_`.
- `resource_kind` matches `^[a-z][a-z0-9_]*$`.
- `resource_scope` is `tenant`, `organization` or `space` with the same
  scope-column check used by roles and assignments.
- `status` is `active`, `archived` or `deleted`.
- Indexes: `(tenant_id, resource_kind, resource_scope)`,
  `(tenant_id, organization_id)`, `(tenant_id, space_id)` and
  `(tenant_id, status)`.

## DelegationGrant state machine

`DelegationGrant` is a reserved core contract entity and a Phase 1 runtime
entity.

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `expired`, `revoked` | no |
| `expired` | none | yes |
| `revoked` | none | yes |

Additional frozen constraints:

- `max_depth = 1` is enforced by the SQL check `max_depth = 1`, the JSON Schema
  `const: 1`, the Rust DTO and the delegation evaluator.
- `delegator_principal_id <> delegate_principal_id` is enforced by SQL and by
  the delegation evaluator.
- `cardinality(capabilities) > 0` is enforced by SQL, JSON Schema `minItems: 1`
  and Rust.
- Expired means `status = 'expired'` or `expires_at <= now`.
- Any violation returns `ContractError::InvalidDelegation` with code
  `INVALID_DELEGATION`; capability requests that exceed the attenuated set are
  denied with `authz.capability_not_granted`.

## AgentRun state machine (reserved contract)

`AgentRun` uses prefix `run_` and reserves the full lifecycle for Phase 1 agent
execution. The transition table is frozen:

| Current | Allowed next |
|---|---|
| `created` | `queued`, `cancelled` |
| `queued` | `running`, `cancelled`, `timed_out` |
| `running` | `waiting_for_tool`, `waiting_for_approval`, `paused`, `completed`, `failed`, `cancelled`, `timed_out` |
| `waiting_for_tool` | `running`, `failed`, `cancelled`, `timed_out` |
| `waiting_for_approval` | `running`, `failed`, `cancelled`, `timed_out` |
| `paused` | `running`, `cancelled`, `timed_out` |
| `completed` | none (terminal) |
| `failed` | none (terminal) |
| `cancelled` | none (terminal) |
| `timed_out` | none (terminal) |

All illegal transitions return `INVALID_STATE_TRANSITION`.

## Contract artifacts

- ID schemas: `contracts/schemas/v1/*-id.schema.json` (17 files).
- Union schemas: `contracts/schemas/v1/resource-scope.schema.json`,
  `resource-ref.schema.json`, `resource.schema.json`.
- Delegation schema: `contracts/schemas/v1/delegation-grant.schema.json`.
- Agent run schema: `contracts/schemas/v1/agent-run.schema.json`.
- Rust implementation: `crates/contracts/src/id.rs`,
  `src/resource.rs`, `src/dto.rs`, `src/authz.rs`, `src/state.rs`.
- ADR:
  [ADR 0007](../decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md).
