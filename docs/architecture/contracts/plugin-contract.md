# Plugin Contract (Reserved)

Phase 1 does not host a live plugin runtime and does not embed Wasmtime. This
document reserves the plugin contract so Phase 1 plugin boundaries and future
sandbox hosts share one vocabulary without changing external identifiers.

## Status

Reserved contract. No Wasmtime dependency, no dynamic loading and no plugin
execution path may be added in Phase 0 or Phase 1.

## Plugin identity

- Every plugin is described by a strict manifest containing `plugin_id`,
  `name`, `version`, `api_version`, `entrypoint` and `capabilities`.
- `plugin_id` matches `^[a-z][a-z0-9_]*$` and is unique inside a tenant.
- `version` follows semantic versioning; `api_version` must match the host's
  supported contract version.
- `capabilities` is a non-empty array of three-segment capability identifiers
  matching the capability pattern used by the PDP.

## Capability and trust boundary

1. A plugin receives only the capabilities declared in its manifest and
   granted by a tenant administrator.
2. Plugin invocations run on behalf of an explicit principal and carry a
   `correlation_id`.
3. Every invocation passes through the PEP and PDP exactly like an agent tool
   call. `Deny` and `RequireApproval` semantics are identical to
   [agent-contract.md](agent-contract.md).
4. Plugins cannot access `core` tables directly; they use declared host
   functions backed by port traits and tenant-bound transactions.
5. Plugins cannot read or write credentials, raw secrets or audit tables.
6. Plugin invocations and decisions are audited with `allow`, `deny` or
   `require_approval` decisions.

## Host API boundary (reserved)

The future host exposes only:

- `storage.read` / `storage.write` scoped to the caller's tenant and resource
  scope;
- `event.emit` which writes to the transactional outbox with
  `hop_count <= 8`;
- `authz.check` which calls the PDP;
- `audit.record` which can only emit decision records through the kernel audit
  channels, never direct table writes.

Network access, filesystem access and process spawning are denied by default
and require explicit future capability and approval policy.

## Lifecycle

Reserved states: `registered`, `enabled`, `disabled`, `revoked`. Disabling or
revoking a plugin invalidates its grants. Physical deletion of plugin records
is forbidden; archival and audit retention follow D4.

## Schema and event contract alignment

- Plugin manifests and invocations will be strict JSON objects with
  `additionalProperties: false`.
- Event payloads produced by plugins use the frozen `EventPayload` shape from
  [event-contract.md](event-contract.md).
- Identifier fields use the prefixed UUIDv7 contract from
  [resource-reference.md](../../domain/resource-reference.md).
