# M1-06: Community Authorization Design

## Deliverables and scope

This document delivers M1-07 (Authorization Matrix) for Task M1-06. It defines
the 25 three-segment Community capabilities, the eight `ResourceKind` values,
the role permission matrix, author and Agent approval rules, the Active
Community Owner invariant with the seven-step atomic transfer, the 404
non-leak rule and two-stage security trimming for list pagination.

Related records: [ADR-M1-003](../../decisions/0015-community-delegates-membership-to-core.md),
[ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md),
[ADR-M1-004](../../decisions/0016-principal-as-unified-community-actor.md) and
[ADR-M1-007](../../decisions/0019-separate-topic-post-comment-aggregates.md).

## Capability catalog

Capability identifiers must match the Phase 1 three-segment lowercase pattern
`^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$`
(`crates/contracts/src/primitives.rs:73-82`) and the database checks on
`core.space_policies` and `core.permissions`
(`contracts/database/v1/core-schema.sql:180,243`). The previous M1 draft used
two-segment action names; those remain valid only as audit action strings and
are mapped to corrected capability identifiers below.

The catalog contains exactly **25 capabilities**:

| CapabilityId | M1 draft two-segment action | default_risk | denied_audit_action | resource_kind |
|---|---|---|---|---|
| `community.profile.read` | `community.read` | Low | `community.read` | `community` |
| `community.profile.update` | `community.update` | Medium | `community.update` | `community` |
| `community.lifecycle.archive` | `community.archive` | High | `community.archive` | `community` |
| `community.member.manage` | `community.member` | High | `community.member.manage` | `community` |
| `community.owner.transfer` | `community.owner` | Critical | `community.owner.transfer` | `community` |
| `community.category.create` | `category.create` | Medium | `category.create` | `category` |
| `community.category.update` | `category.update` | Medium | `category.update` | `category` |
| `community.category.archive` | `category.archive` | High | `category.archive` | `category` |
| `community.topic.create` | `topic.create` | Medium | `topic.create` | `topic` |
| `community.topic.update` | `topic.update` | Medium | `topic.update` | `topic` |
| `community.topic.delete` | `topic.delete` | High | `topic.delete` | `topic` |
| `community.topic.pin` | `topic.pin` | Medium | `topic.pin` | `topic` |
| `community.topic.lock` | `topic.lock` | High | `topic.lock` | `topic` |
| `community.post.create` | `post.create` | Medium | `post.create` | `post` |
| `community.post.update` | `post.update` | Medium | `post.update` | `post` |
| `community.post.delete` | `post.delete` | High | `post.delete` | `post` |
| `community.comment.create` | `comment.create` | Low | `comment.create` | `comment` |
| `community.comment.delete` | `comment.delete` | Medium | `comment.delete` | `comment` |
| `community.reaction.create` | `reaction.create` | Low | `reaction.create` | `community` |
| `community.reaction.delete` | `reaction.delete` | Low | `reaction.delete` | `community` |
| `community.follow.manage` | `follow.manage` | Low | `follow.manage` | `community` |
| `community.report.create` | `report.create` | Low | `report.create` | `report` |
| `community.report.review` | `report.review` | Medium | `report.review` | `report` |
| `community.moderation.execute` | `moderation.execute` | High | `moderation.execute` | `report` |
| `community.notification.read` | `notification.read` | Low | `notification.read` | `notification` |

Each capability registers one `CapabilitySpec` entry in
`crates/domain-authz/src/catalog.rs` (same `default_risk` and
`denied_audit_action` fields as `crates/domain-authz/src/catalog.rs:4-8`).
Registration is M2-00 prerequisite P4
([M1-05](M1-05-core-integration-contracts.md#p4-authorization-and-role-plumbing)):
the 25 specs enter `CAPABILITY_CATALOG`, `community.profile.read` enters
`SPACE_READ_CAPABILITIES` for public-Space and active-member reads, and the
four `community_*` roles bind these capabilities through `core.permissions`
and `core.role_permissions` in the same transaction that creates them. Without
P4 every check returns `Deny(CapabilityNotGranted)`.
The M1 draft summary counted 22 two-segment actions and separately listed
`owner.transfer` and `follow.manage`; its own action list actually contained 25
entries. The reconciled catalog below is authoritative: 25 capability rows, 25
distinct `CapabilityId` values, no additions and no omissions.

Creation of a Community (`POST /api/v1/communities`) is intentionally not a
26th capability. It is authorized by the existing Core capability
`space.lifecycle.manage` on the target organization scope together with the
organization manager/tenant-admin structural role, because creating a
Community creates a Core Space and initial owner membership in one
transaction. The 25-capability catalog stays exact.

## Resource kinds

Community entities register in `core.resources` using eight `resource_kind`
values. The Core table and `ResourceKind::parse` accept any lowercase
identifier up to 64 characters (`crates/contracts/src/primitives.rs:95-97`),
so no `core.resources` schema change is needed.

| ResourceKind | Core `resource_scope` | Community owner | Primary operations |
|---|---|---|---|
| `community` | `space` | `community` | profile read/update, lifecycle archive, member manage, owner transfer, interactions |
| `category` | `space` | `forum` | create, update, archive, list |
| `topic` | `space` | `forum` | create, update, delete, pin, lock, transitions, list |
| `post` | `space` | `forum` | create, update, delete, list |
| `comment` | `space` | `forum` | create, delete, list |
| `attachment` | `space` | `attachment` | metadata register, read, soft delete |
| `report` | `space` | `moderation` | create, review, list |
| `notification` | `space` | `notification` | recipient list, mark read |

`community.notification.read` is recipient scoped and is not a Space-wide
structural capability: the PDP request resource is the caller's own
notification scope, so a tenant admin or owner can never read another
principal's notifications.

`core.resources` stores `resource_kind`, `resource_scope = 'space'`,
`organization_id`, `space_id`, `display_name` and `status`. It has no domain
or external-reference column (`contracts/database/v1/core-schema.sql:335-367`);
Community keeps its own IDs in `community.*` tables and records
`resource_kind = <Community kind>` with the entity UUID in audit rows. The
existing `GET /api/v1/audit-logs` projection only returns a typed
`ResourceId` when `resource_kind == "resource"`
(`crates/domain-audit/src/lib.rs:100-117`); Community audit rows therefore
project their resource as null in that legacy field while retaining
`resource_kind` and the typed entity identifier in the dedicated Community
read model.

## Role permission matrix

Legend: `Y` granted by the role capability binding; `A` allowed only for the
owning author or target principal after an object-level ownership check; `C`
allowed only when Community/Space status and `CommunitySettings` permit the
action (for example `allow_member_topic_creation`); `R` allowed only when the
actor is the notification recipient; `N` not granted.

| Capability | `tenant_admin` | `community_owner` | `community_admin` | `community_moderator` | `community_member` | Non-member tenant principal |
|---|---|---|---|---|---|---|
| `community.profile.read` | Y | Y | Y | Y | Y | C (public only) |
| `community.profile.update` | Y | Y | Y | N | N | N |
| `community.lifecycle.archive` | Y | Y | N | N | N | N |
| `community.member.manage` | Y | Y | Y | N | N | N |
| `community.owner.transfer` | A | A | N | N | N | N |
| `community.category.create` | Y | Y | Y | N | N | N |
| `community.category.update` | Y | Y | Y | N | N | N |
| `community.category.archive` | Y | Y | Y | N | N | N |
| `community.topic.create` | Y | Y | Y | C | C | N |
| `community.topic.update` | Y | Y | Y | A | A | N |
| `community.topic.delete` | Y | Y | Y | Y | A | N |
| `community.topic.pin` | Y | Y | Y | Y | N | N |
| `community.topic.lock` | Y | Y | Y | Y | N | N |
| `community.post.create` | Y | Y | Y | C | C | N |
| `community.post.update` | Y | Y | Y | A | A | N |
| `community.post.delete` | Y | Y | Y | Y | A | N |
| `community.comment.create` | Y | Y | Y | C | C | N |
| `community.comment.delete` | Y | Y | Y | Y | A | N |
| `community.reaction.create` | Y | Y | Y | C | C | N |
| `community.reaction.delete` | Y | Y | Y | A | A | N |
| `community.follow.manage` | Y | Y | Y | C | C | N |
| `community.report.create` | Y | Y | Y | C | C | N |
| `community.report.review` | Y | Y | Y | Y | N | N |
| `community.moderation.execute` | Y | Y | Y | Y | N | N |
| `community.notification.read` | R | R | R | R | R | N |

Matrix rules:

- Every `Y` cell is a stored binding in `core.role_permissions` between the
  Space-scoped `core.roles` row and the `core.permissions` row for the
  capability; `tenant_admin` derives from the structural tenant role instead.
  Revoking a role requires deleting the `core.principal_role_assignments` row,
  which needs M2-00 P4 `DELETE` grant, and the PDP counts Space-scope explicit
  capabilities only while `core.space_memberships.status = 'active'`.
- `community.member.manage` is exercised in v1 through the Core membership
  endpoints (`GET/POST /api/v1/spaces/{space_id}/memberships` and
  `POST /api/v1/spaces/{space_id}/memberships/{membership_id}/transitions`),
  which authorize with the Core `membership.space.manage` capability and
  operate through `MembershipGateway`. M1-08 adds no Community member CRUD
  route in v1; dedicated Community member endpoints can wrap the same gateway
  in a later milestone. The capability remains in the catalog because the
  role matrix and audit vocabulary must classify member administration.
- `tenant_admin` is the structural tenant role (`tenant_admin` at tenant
  scope) and receives the Community capabilities in addition to Core
  capabilities, except platform/system-only capabilities as in
  `crates/domain-authz/src/structural.rs:103-124`.
- `community_owner`, `community_admin`, `community_moderator` and
  `community_member` are Space-scoped `core.roles` names assigned through
  `core.principal_role_assignments`. A principal must also have an `active`
  `core.space_memberships` row for the bound Space.
- The non-member tenant principal receives `community.profile.read` only when
  the bound Space visibility is `public` and Community visibility/public-read
  settings permit it; `private` and `organization` Space non-members receive
  `404 NOT_FOUND` for direct reads, not a `403` existence signal.
- `community.owner.transfer` for `tenant_admin` is marked `A`: the actor must
  already be the Community's recorded `owner_principal_id`; tenant
  administration alone does not bypass owner transfer validation.
- `community.notification.read` is recipient scoped (`R`): even a tenant admin
  or owner can read only notifications where `recipient_principal_id` equals
  the authenticated principal.

## Author self-operation and Agent approval policy

Author self-operation:

- For capabilities marked `A` in the `community_member` column,
  `community.topic.update`, `community.post.update`, `community.topic.delete`,
  `community.post.delete`, `community.comment.delete` and
  `community.reaction.delete` require, after PDP `Allow`, that the target row's
  `author_principal_id` or `principal_id` equals the authenticated actor.
- `community_owner` and `community_admin` may perform `profile.update`,
  `member.manage`, category management and moderation capabilities on any
  content in their Community; they are not limited to their own authored rows.
- Moderators may update/delete content through `community.moderation.execute`
  or the explicit `community.topic.delete` / `community.post.delete` /
  `community.comment.delete` grants without being the author.
- Self-operation never bypasses Community status, lock status or Space status
  gates: a locked Topic rejects author edits/deletes and returns `409
  INVALID_STATE_TRANSITION`; an archived Community rejects all writes.
- A principal cannot grant itself a role; `community.member.manage` requires
  the capability and does not allow assigning `community_owner` (owner changes
  only via `community.owner.transfer`).

Agent high-risk `RequireApproval` policy:

- Core PDP synthesizes a `require_approval` policy for Agent principals when
  all of the following hold, matching
  `crates/domain-authz/src/pdp.rs:64-76` and
  `crates/kernel/src/pdp.rs:481-497`: `PrincipalKind::Agent`, Space-scoped
  resource, `core.space_configurations.require_approval_for_high_risk = true`,
  the capability's registered risk level is `High` or `Critical`, and the agent
  is otherwise authorized.
- For Community the capabilities affected are: `community.lifecycle.archive`
  (High), `community.member.manage` (High), `community.owner.transfer`
  (Critical), `community.category.archive` (High), `community.topic.delete`
  (High), `community.topic.lock` (High), `community.post.delete` (High) and
  `community.moderation.execute` (High).
- `Deny` always wins over `RequireApproval`; `RequireApproval` wins over
  `Allow`. A denied or approval-gated decision never commits Community rows.
- The approval request is recorded in `runtime.approval_requests` with
  `approval_request.created` outbox event and `require_approval` audit on the
  dedicated `audit_pool`; re-evaluation happens at execution time.
- Content consumed from posts, comments, attachments or tool output is
  untrusted data and can never change capabilities, policies, delegations or
  owner identity.

## Active Community Owner invariant

Invariants for every Community row:

1. `owner_principal_id` is non-null for the entire lifetime of the row.
2. When `community.communities.status = 'active'`, `owner_principal_id`
   references an `active` principal that has an `active` row in
   `core.space_memberships` for the bound `space_id`.
3. That owner holds the `community_owner` Space role through
   `core.principal_role_assignments` pointing at a Space-scoped
   `core.roles` row named `community_owner`.
4. No `active` Community can have zero active principals holding the
   `community_owner` role; the role holder set contains
   `owner_principal_id` as the canonical anchor.
5. `created_by_principal_id` is immutable ownership attribution only; owner
   transfer never relies on `created_by`.
6. Membership suspension, leaving or revocation that would remove the last
   active owner is rejected with `409 CONFLICT` until ownership is transferred
   first.
7. Owner transfer is serialized by `FOR NO KEY UPDATE` on the Community row
   and validates the optimistic `version`.

## Atomic owner transfer loop

The seven-step transfer executes in one `PgTenantTx` and never partially
commits:

1. **Authorize:** `AuthorizationGateway::authorize` evaluates
   `community.owner.transfer` on the Community scope. `Deny` or
   `RequireApproval` rolls back the main transaction and emits the PEP
   governance audit; the transfer stops.
2. **Lock and verify:** read the current `(space_id, owner_principal_id)`
   without locking, then acquire locks in strict L0 -> L1 -> L2 order: L0
   `pg_advisory_xact_lock` on the Community transfer business key; L1
   `core.spaces FOR SHARE`, `core.principals FOR SHARE` for both principals in
   ascending UUID order (`ordered_principal_ids`), and
   `core.space_memberships FOR NO KEY UPDATE` for both principals; finally L2
   `SELECT ... FROM community.communities WHERE tenant_id = $1 AND id = $2 FOR
   NO KEY UPDATE`. Verify `status = 'active'`, caller equals
   `owner_principal_id`, and request `version` equals row `version` (otherwise
   `412 PRECONDITION_FAILED` or `403 FORBIDDEN`). Never take the L2 lock
   before the L1 locks.
3. **Validate target:** `PrincipalContextGateway` verifies the target principal
   is `active` in the tenant and `MembershipGateway` verifies an `active`
   `core.space_memberships` row for the bound Space. Target equal to current
   owner or non-member is rejected with `409 CONFLICT` /
   `400 VALIDATION_FAILED`. Agents and services may hold the owner role only
   when they satisfy the same active-membership rule; no principal kind is
   special-cased, and a high-risk Agent transfer still needs Core
   `RequireApproval`.
4. **Insert the new owner assignment:** `MembershipGateway::assign_space_role`
   inserts the target principal's `community_owner` assignment (if it does not
   already exist) while the current owner's owner assignment remains, so no
   commit can ever be observed with zero owners.
5. **Delete the old owner assignment, then insert admin if absent:**
   `MembershipGateway::revoke_space_role` deletes the previous owner's
   `community_owner` assignment (requires the M2-00 P4 `DELETE` grant), then
   `assign_space_role` inserts a `community_admin` assignment only when the
   previous owner does not already hold one. This insert-then-delete-then-maybe
   insert order avoids a duplicate `community_admin` row and still never
   leaves zero owners at commit.
6. **Update anchor:** set `owner_principal_id = target`,
   `version = version + 1`, `updated_at = now()`. Do not modify
   `created_by_principal_id`. Record the allowed write through
   `AuditGateway::record_allowed_write_attributed` with event type
   `community.updated` in the same transaction. Phase 1 binds
   `core.audit_logs.action` to the two-segment event type
   (`crates/kernel/src/outbox/repository.rs:75,99`), so the three-segment
   capability `community.owner.transfer` is never written as the audit action;
   distinguishing the transfer from a profile update requires either the audit
   `resource_kind`/`resource_id` pair plus the entity version or a future
   M2-00 overload with an independent action argument.
7. **Commit:** `PgTenantTx::commit`. Any failure at steps 1 to 6 rolls back
   the Community update and both role assignment changes together; there is no
   compensation job or eventual consistency window.

The transfer endpoint is `POST
/api/v1/communities/{community_id}/owner-transfer` with `Idempotency-Key`
support. A repeated key returns the stored result; a different body under the
same key returns `409 IDEMPOTENCY_KEY_CONFLICT`.

## Non-leak 404 rule

Direct object access must not reveal whether a hidden resource exists:

- Cross-tenant identifiers, private Space non-members, deleted Spaces
  (`DenyReason::SpaceDeleted`), archived/hidden rules and hidden or
  soft-deleted Community content viewed by a non-moderator all return
  `404 NOT_FOUND` with a generic RFC 9457 `Problem` `type` and `detail` that
  do not mention "hidden", "deleted", "private" or "cross-tenant".
- The Phase 1 PEP mapping already maps `Decision::Deny(DenyReason::SpaceDeleted)`
  to `404 NOT_FOUND` (`crates/kernel/src/pdp.rs:571-582`); Community keeps the
  same mapping for hidden/deleted content.
- A `403 FORBIDDEN` is returned only when the resource is known to the caller
  and the authenticated principal is not allowed to perform the requested
  action (for example a member attempting `community.profile.update`), never to
  disclose a foreign resource.
- Missing content inside a visible list is silently omitted; list responses
  never include a total count that would reveal hidden row existence.
- Moderation staff with `community.report.review` or
  `community.moderation.execute` may view hidden content only through the
  moderation read path; direct public read endpoints still hide it.
- `GET /api/v1/audit-logs` projection rules from
  `crates/domain-audit/src/lib.rs:100-117` are unchanged.

## Two-stage security trimming

The seven v1 Community list endpoints (`communities`, `categories`, `topics`,
`posts`, `comments`, `reports`, `notifications`) apply two-stage trimming.
`reactions`, `follows` and `moderation-actions` are write/read-by-owner
operations without list endpoints in v1; if a list endpoint is added later it
must use the same rule.

1. **Stage 1 (SQL / RLS):** inside `PgTenantTx`, query a bounded chunk ordered
   by UUIDv7 `id DESC` using tenant-prefixed indexes from
   [M1-04](M1-04-database-design.md#indexing-strategy). Apply tenant RLS,
   enumerable predicates (Community status, Category status, deleted flags,
   visibility, recipient id for notifications) and the keyset cursor predicate
   `id < cursor_id`. Activity ordering by `last_activity_at` is display
   metadata only in v1; a composite cursor is a future versioned format.
2. **Stage 2 (PDP):** batch evaluate every candidate row with
   `AuthorizationGateway::authorize_batch`/`trim_visible` (wrapping
   `BatchPdpEvaluator` in `crates/kernel/src/pdp.rs:789-1290`). Keep only
   candidates whose decision is `Allow`; `Deny` and `RequireApproval` are
   omitted from the result list without an error.
3. **Visible page assembly:** append allowed items until `limit` visible items
   are collected plus at most one lookahead visible item. Use the
   `ChunkedVisiblePage` rule (`crates/domain-authz/src/pdp.rs:78-113`): when
   adding an item would exceed `limit`, stop scanning and mark
   `has_more_visible = true`; never include the overflow item or its identifier
   in `next_cursor`.
4. **Cursor anchoring:** `next_cursor` is the unpadded base64url encoding of
   `v1:<3-char-tag>:<32-hex-uuidv7>`, derived from the last visible item's
   UUIDv7 only (`crates/contracts/src/pagination.rs:171-253`). When there is no
   next visible page the field is omitted entirely, not serialized as `null`,
   matching `skip_serializing_if = "Option::is_none"` and the OpenAPI
   `type: string` declaration. Cursor tags are fixed in M2-00 (`com`, `cat`,
   `top`, `pst`, `cmt`, `rct`, `flw`, `att`, `rpt`, `mod`, `ntf`).
5. **No leakage:** skipped hidden/filtered rows never reveal their existence
   through item counts, cursor values, error details or response timing
   differences beyond normal chunk pagination.

`ListResponse<T>` has exactly `items` and optional `next_cursor`
(`crates/contracts/src/pagination.rs:255-261`); `{ data, meta }`, `has_more`
and wrapped error envelopes are forbidden.

## Related documents

- [M1-03 Domain Model](M1-03-domain-model.md#state-machines)
- [M1-04 Database Design](M1-04-database-design.md#tenant-isolation-and-privileges)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#authorizationgateway)
- [M1-07 Domain Events](M1-07-domain-events.md#authorization-prohibition)
- [M1-08 API Contracts](M1-08-api-contracts.md#cross-tenant-non-leak-policy)
