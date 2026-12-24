# M1-03: Community Domain Model Specification

## Deliverables and scope

This document delivers M1-02 (Domain Model Spec), M1-03 (Aggregate Design) and
M1-04 (ERD) for Task M1-03. It defines the authoritative Rust types, 12
entities and value objects, six state machines, the Topic creation rule and
the complete ERD covering Core and Community tables. All models use Rust and
SQL authority; TypeScript is only a generated client projection.

Related records: [ADR-M1-002](../../decisions/0014-community-space-one-to-one-mapping.md),
[ADR-M1-004](../../decisions/0016-principal-as-unified-community-actor.md),
[ADR-M1-007](../../decisions/0019-separate-topic-post-comment-aggregates.md),
[ADR-M1-008](../../decisions/0020-bounded-community-settings-model.md),
[ADR-M1-009](../../decisions/0021-postgresql-composite-ownership-constraints.md)
and [ADR-M1-006](../../decisions/0018-community-owned-business-data-schema.md).

## Context and type conventions

### RequestContext and TenantContext

Community reuses the Phase 1 authenticated context types. No parallel context
type is introduced. `crates/kernel-boundary/src/lib.rs:78-100` defines:

```rust
pub struct TenantContext {
    tenant_id: TenantId,
    actor_principal_id: PrincipalId,
}

impl TenantContext {
    pub const fn new(tenant_id: TenantId, actor_principal_id: PrincipalId) -> Self;
    pub const fn tenant_id(&self) -> TenantId;
    pub const fn actor_principal_id(&self) -> PrincipalId;
}
```

The fields are private so callers cannot forge it; `compile_fail` doctests in
`crates/kernel-boundary/src/lib.rs:62-77` reject struct-literal construction.
`crates/kernel/src/auth/mod.rs:36-41` wraps it in `AuthenticatedSession`:

```rust
#[derive(Debug, Clone)]
pub struct AuthenticatedSession {
    pub context: TenantContext,
    pub session_id: UuidString,
    pub principal: Principal,
}
```

`RequestContext` for Community use cases is a borrowing view over
`AuthenticatedSession` plus the request-scoped correlation identifier that
M2-00 threads through middleware:

```rust
pub struct RequestContext<'a> {
    pub tenant: &'a TenantContext,
    pub principal: &'a Principal,
    pub correlation_id: UuidString,
}
```

`correlation_id` is not accepted from a client header. Phase 1 generates it
inside write/audit points (`crates/kernel/src/outbox/repository.rs:76`); M2-00
threads one per request into `AuthenticatedSession`, `Problem.trace_id`,
`core.audit_logs.correlation_id` and `core.outbox_events.correlation_id`.

Timestamps use `jiff::Timestamp` / `UtcTimestamp` and PostgreSQL
`TIMESTAMPTZ`; `chrono` is forbidden. No weak `String` identifier crosses a
domain boundary.

### PrincipalId replaces UserId

- The only actor identifier is `PrincipalId` from
  `crates/contracts/src/id.rs:222-262`, covering `usr_` human, `agt_` agent and
  `svc_` service prefixes.
- `UserId` is forbidden in Rust types, SQL columns, JSON fields, events and
  documentation. See [M1-06](M1-06-authorization-design.md#active-community-owner-invariant)
  for owner invariants.
- `delegated_by_principal_id` is derived by the PDP from active
  `core.delegation_grants`, never supplied by a client.

### Community typed identifiers

Phase 1 freezes 17 identifier classes with 19 prefixes
(`crates/contracts/src/id.rs:62-84,186-262`). Community adds 11 planned
strongly typed identifier classes. Each external identifier is exactly 40
characters: a three-character lowercase prefix, an underscore and a canonical
RFC 9562 UUIDv7 with hyphens. Storage uses `core.jixia_uuidv7`. Seeds are
valid UUIDv7 values; the `7` version nibble and RFC variant are enforced by the
domain and `parse` functions.

| Type | Prefix | Length | Entity | Collision with Phase 1 | M2-00 extension target |
|---|---|---|---|---|---|
| `CommunityId` | `com_` | 40 | Community | None | `crates/contracts/src/id.rs` |
| `CategoryId` | `cat_` | 40 | Category | None | `crates/contracts/src/id.rs` |
| `TopicId` | `top_` | 40 | Topic | None | `crates/contracts/src/id.rs` |
| `PostId` | `pst_` | 40 | Post | None | `crates/contracts/src/id.rs` |
| `CommentId` | `cmt_` | 40 | Comment | None | `crates/contracts/src/id.rs` |
| `ReactionId` | `rct_` | 40 | Reaction | None | `crates/contracts/src/id.rs` |
| `FollowId` | `flw_` | 40 | Follow | None | `crates/contracts/src/id.rs` |
| `AttachmentId` | `att_` | 40 | Attachment | None | `crates/contracts/src/id.rs` |
| `ReportId` | `rpt_` | 40 | Report | None | `crates/contracts/src/id.rs` |
| `ModerationActionId` | `mod_` | 40 | ModerationAction | None | `crates/contracts/src/id.rs` |
| `NotificationId` | `ntf_` | 40 | Notification | None | `crates/contracts/src/id.rs` |

The combined prefix set is 19 existing + 11 planned = 30 distinct prefixes.
`scripts/verify_contracts.py` keeps the Phase 1 19-prefix lock unchanged in M1;
M2-00 extends `EXPECTED_PREFIXES`, `AnyEntityId` parsing, JSON Schema identifier
documents and the differential corpus together.

## Aggregates and invariants

Every entity below carries three cross-cutting invariants:

1. **Tenant binding:** `tenant_id` is non-null and every parent FK includes
   `tenant_id`; a row can never reference another tenant's identifier.
2. **Actor binding:** every actor column is a `PrincipalId` with a composite
   FK to `core.principals (tenant_id, id) ON DELETE RESTRICT`.
3. **Optimistic concurrency:** mutable aggregates carry `version: u32` starting
   at 1 and increment on update; a stale version returns `412
   PRECONDITION_FAILED`. SQL stores `version INTEGER NOT NULL DEFAULT 1 CHECK
   (version >= 1)`; SQLx maps `INT4` to `i32`, and the domain/API uses `u32`
   validated to be at least 1, matching Phase 1 DTO conventions.

Status values serialize as lowercase `snake_case` in JSON, matching Phase 1
enum conventions in `crates/contracts/src/state.rs:158-245`.

### Enumerations

These Rust enums map 1:1 to M1-04 SQL CHECK lists and serialize with the
`snake_case` strings shown:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommunityStatus { Draft, Active, Archived, Deleted }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoryStatus { Active, Archived }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicStatus { Draft, Published, Locked, Hidden, Deleted }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus { Published, Edited, Hidden, Deleted }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus { Published, Hidden, Deleted }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus { Open, UnderReview, Resolved, Dismissed }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentFormat { Markdown, PlainText }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentTargetType { Topic, Post, Comment }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationTargetType {
    Community, Category, Topic, Post, Comment, Report, ModerationAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportReasonCode { Spam, Harassment, Illegal, Other }
```

`ReactionTargetType`, `ReactionType`, `FollowTargetType`,
`AttachmentOwnerType`, `AttachmentStatus` and `ModerationActionType` are
defined with their entities below and use the same `snake_case` rule.

### Community

Aggregate root; table `community.communities`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Community {
    pub id: CommunityId,
    pub tenant_id: TenantId,
    pub organization_id: OrganizationId,
    pub space_id: SpaceId,
    pub owner_principal_id: PrincipalId,
    pub slug: Slug,
    pub name: String,
    pub description: Option<String>,
    pub visibility: Visibility,
    pub status: CommunityStatus,
    pub settings: CommunitySettings,
    pub created_by_principal_id: PrincipalId,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub deleted_at: Option<UtcTimestamp>,
    pub deleted_by_principal_id: Option<PrincipalId>,
    pub deletion_reason: Option<String>,
    pub version: u32,
}
```

Invariants:

- `space_id` is immutable after creation and unique per tenant.
- `owner_principal_id` must be an active principal with active membership in
  the bound Space and the `community_owner` role whenever status is `active`.
- `slug` matches `^[a-z0-9]+(?:-[a-z0-9]+)*$`, length 1 to 64, is unique per
  tenant and is never released after deletion.
- `name` is 1 to 200 characters; `description` is at most 2000 characters.
- `visibility` mirrors the bound `core.spaces.visibility`; a change updates
  both rows in one transaction through `SpaceGateway`.
- `deleted_at`, `deleted_by_principal_id` and `deletion_reason` are present iff
  `status == Deleted`; `deletion_reason` is 1 to 1000 characters when present.
- `organization_id` must equal the `organization_id` of the bound `core.spaces`
  row; enforced by SpaceGateway and by the `communities_space_organization_check`
  trigger.
- An `active` Community can never have zero active owners.

### CommunitySettings

Controlled versioned value object; stored in `community.communities.settings`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunitySettings {
    pub schema_version: u16,              // must be 1
    pub allow_public_read: bool,          // default false for private space
    pub allow_member_topic_creation: bool, // default true
    pub allow_comments: bool,             // default true
    pub allow_reactions: bool,            // default true
    pub allow_attachments: bool,          // default true
    pub require_topic_approval: bool,     // default false
    pub max_attachment_size_bytes: u64,   // default 10 MiB; hard cap 64 MiB
    pub max_attachments_per_post: u8,     // default 5; hard cap 20
}
```

Invariants:

- `schema_version` equals 1; unknown versions fail validation.
- `max_attachment_size_bytes` is in `1..=67_108_864`.
- `max_attachments_per_post` is in `1..=20`.
- `max_attachments_per_post > 0` when `allow_attachments` is true.
- Unknown fields fail Rust `#[serde(deny_unknown_fields)]`, strict JSON
  Schema and Zod validation; the database CHECK validates object shape,
  `schema_version = 1`, numeric hard caps when present and public-read
  visibility. Settings are never an arbitrary JSON document.
- `allow_public_read` may be true only when the bound Space visibility is
  `public`; otherwise update returns `400 VALIDATION_FAILED`.

### Category

Aggregate root; table `community.categories`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: CategoryId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub slug: Slug,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub status: CategoryStatus,
    pub created_by_principal_id: PrincipalId,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub version: u32,
}
```

Invariants:

- `slug` is unique per `(tenant_id, community_id)` and immutable after
  creation.
- `name` is 1 to 200 characters.
- An `archived` Category rejects new Topic creation with `409
  INVALID_STATE_TRANSITION`; existing Topics remain readable.
- Category status transitions are independent of Community status except that
  an archived or deleted Community rejects all Category writes.

### Topic

Aggregate root; table `community.topics`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub id: TopicId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub category_id: CategoryId,
    pub author_principal_id: PrincipalId,
    pub title: String,
    pub slug: Slug,
    pub initial_post_id: PostId,
    pub status: TopicStatus,
    pub is_pinned: bool,
    pub is_locked: bool,
    pub reply_count: i64,
    pub last_activity_at: UtcTimestamp,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub deleted_at: Option<UtcTimestamp>,
    pub deleted_by_principal_id: Option<PrincipalId>,
    pub deletion_reason: Option<String>,
    pub version: u32,
}
```

Invariants:

- `title` is 1 to 300 characters; `slug` matches the slug regex and is unique
  per `(tenant_id, community_id)`.
- `initial_post_id` is present at commit; during the three-step creation
  transaction the in-memory value is temporarily `Option<PostId>::None`.
- Exactly one Post per Topic has `is_initial_post = true`
  (`uq_topic_initial_post`).
- `is_locked` equals `status == Locked`; a locked Topic rejects new comments
  and edits from non-moderators with `409 INVALID_STATE_TRANSITION`.
- `is_pinned` is allowed only for published or locked topics.
- `reply_count >= 0`; `last_activity_at` updates on new comments and posts.
- `category_id` must belong to the same Community.
- Soft-delete fields are present iff `status == Deleted`.

### Post

Aggregate root; table `community.posts`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Post {
    pub id: PostId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub topic_id: TopicId,
    pub author_principal_id: PrincipalId,
    pub content: String,
    pub content_format: ContentFormat,
    pub is_initial_post: bool,
    pub status: PostStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub edited_at: Option<UtcTimestamp>,
    pub deleted_at: Option<UtcTimestamp>,
    pub deleted_by_principal_id: Option<PrincipalId>,
    pub deletion_reason: Option<String>,
    pub version: u32,
}
```

Invariants:

- `content` is 1 to 100,000 characters for `Markdown` or `PlainText`.
- `topic_id` must belong to the same Community and exists.
- `is_initial_post` is true only for the Topic's initial Post and is immutable.
- `status == Edited` requires `edited_at IS NOT NULL`. `edited_at` is a
  monotonic audit timestamp: once set it is retained when a Post moves to
  `Hidden` or back to `Published`; only the `Edited` status requires it to be
  non-null. `status == Deleted` requires all three soft-delete fields;
  otherwise all three are null. `deletion_reason` is 1 to 1000 characters
  when present.
- Only the author or a moderator with `community.moderation.execute` may edit
  or delete; edits after a Topic lock are rejected for non-moderators.

### Comment

Aggregate root; table `community.comments`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: CommentId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub topic_id: TopicId,
    pub post_id: PostId,
    pub parent_comment_id: Option<CommentId>,
    pub author_principal_id: PrincipalId,
    pub content: String,
    pub status: CommentStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub deleted_at: Option<UtcTimestamp>,
    pub deleted_by_principal_id: Option<PrincipalId>,
    pub deletion_reason: Option<String>,
    pub version: u32,
}
```

Invariants:

- `content` is 1 to 20,000 characters.
- `parent_comment_id` may reference a Comment only on the same
  `(tenant_id, community_id, topic_id, post_id)`.
- Maximum nesting depth is one level: the parent Comment's
  `parent_comment_id` must be `None`; a reply to a reply returns `400
  VALIDATION_FAILED` with error mapping `COMMENT_REPLY_DEPTH_EXCEEDED`.
- Comments are only allowed on Posts in the same Community; a locked or
  deleted Topic rejects comments for non-moderators.
- Soft-delete fields follow the same iff rule as Post; `deletion_reason` is 1
  to 1000 characters when present.

### Reaction

Lightweight entity; table `community.reactions`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionTargetType { Topic, Post, Comment }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionType { Like } // JSON "like"; v1 exposes only Like

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub id: ReactionId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub target_type: ReactionTargetType,
    pub target_id: AnyEntityId,
    pub principal_id: PrincipalId,
    pub reaction_type: ReactionType,
    pub created_at: UtcTimestamp,
}
```

Invariants:

- `ReactionType` has one variant `Like` in v1; other types require an enum
  extension in a later phase.
- At most one reaction per `(tenant_id, community_id, target_type, target_id,
  principal_id, reaction_type)` (`uq_reaction_unique`).
- `target_id` must resolve to a visible target in the same Community; hidden
  or deleted targets return `404 NOT_FOUND`.
- Removing a reaction deletes the row only if `community.reaction.delete` is
  authorized for the actor; physical delete is limited to `reactions` and
  `follows`.

### Follow

Lightweight entity; table `community.follows`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowTargetType { Community, Topic }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Follow {
    pub id: FollowId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub follower_principal_id: PrincipalId,
    pub target_type: FollowTargetType,
    pub target_id: AnyEntityId,
    pub created_at: UtcTimestamp,
}
```

Invariants:

- One follow per `(tenant_id, community_id, follower_principal_id,
  target_type, target_id)` (`uq_follow_unique`).
- A principal can follow only a visible Community or Topic in the same tenant.
- Unfollow removes the row; no soft delete is needed for follows.

### Attachment

Controlled entity; table `community.attachments`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentOwnerType { Post, Comment }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentStatus { Pending, Ready, Deleted }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub owner_type: AttachmentOwnerType,
    pub owner_id: UuidString,
    pub uploader_principal_id: PrincipalId,
    pub storage_key: String,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256_hex: String,
    pub status: AttachmentStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub deleted_at: Option<UtcTimestamp>,
    pub deleted_by_principal_id: Option<PrincipalId>,
    pub deletion_reason: Option<String>,
    pub version: u32,
}
```

Invariants:

- `owner_id` resolves to a Post or Comment in the same Community according to
  `owner_type`.
- `storage_key` is unique per tenant and never exposed in list responses to
  non-owners.
- `file_name` length 1 to 255; `content_type` matches a strict MIME pattern.
- `size_bytes` is in `1..=67_108_864` and must not exceed the Community's
  `max_attachment_size_bytes`.
- `sha256_hex` matches `^[0-9a-f]{64}$`.
- Upload count per Post must not exceed `max_attachments_per_post`.
- `status == Deleted` iff soft-delete fields are populated; `deletion_reason`
  is 1 to 1000 characters when present.

### Report

Aggregate root; table `community.reports`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub id: ReportId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub reporter_principal_id: PrincipalId,
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub reason_code: ReportReasonCode,
    pub reason_detail: Option<String>,
    pub status: ReportStatus,
    pub reviewed_by_principal_id: Option<PrincipalId>,
    pub resolution_note: Option<String>,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub resolved_at: Option<UtcTimestamp>,
    pub version: u32,
}
```

Invariants:

- `reason_code` is one of `spam`, `harassment`, `illegal`, `other`;
  `target_type` is a `ContentTargetType` (`topic`, `post`, `comment`) and
  `target_id` is a typed `AnyEntityId` whose prefix matches `target_type`.
- `reason_detail` is at most 2000 characters and is redacted from events.
- `target_type` and `target_id` refer to visible content in the same Community
  at creation time; a report does not reveal hidden content existence.
- `status` is `Open`, `UnderReview`, `Resolved` or `Dismissed`; resolved and
  dismissed states require `resolved_at` and `reviewed_by_principal_id`.
  `Open` and `UnderReview` require `resolved_at` to be null;
  `reviewed_by_principal_id` is optional for `UnderReview` (claim/assignment)
  and null for `Open`.
- Reports are never physically deleted.

### ModerationAction

Append-only governance record; table `community.moderation_actions`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModerationActionType {
    Hide, Unhide, Lock, Unlock, Pin, Unpin, Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationAction {
    pub id: ModerationActionId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub report_id: Option<ReportId>,
    pub actor_principal_id: PrincipalId,
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub action_type: ModerationActionType,
    pub reason: String,
    pub created_at: UtcTimestamp,
}
```

Invariants:

- Rows are append-only: database privileges and a trigger reject `UPDATE` and
  `DELETE` with SQLSTATE `42501`.
- `reason` is 1 to 1000 characters; `report_id` is optional and resolves to a
  Report in the same Community.
- `target_id` resolves to a Topic, Post or Comment in the same Community; the
  action is validated before the content command runs.
- Each action emits one `content.moderated` event.

### Notification

Recipient-scoped entity; table `community.notifications`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    pub tenant_id: TenantId,
    pub community_id: CommunityId,
    pub recipient_principal_id: PrincipalId,
    pub actor_principal_id: Option<PrincipalId>,
    pub notification_type: String,
    pub target_type: NotificationTargetType,
    pub target_id: AnyEntityId,
    pub is_read: bool,
    pub read_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}
```

Invariants:

- `recipient_principal_id` is the only principal allowed to list or mark the
  notification read; cross-principal reads return `404 NOT_FOUND` through
  list filtering or direct object lookup. In M1 the rule is `404 NOT_FOUND`
  for direct access by another principal to avoid existence leak.
- `target_type` is a `NotificationTargetType` mapping to the seven SQL CHECK
  values; `target_id` is a typed `AnyEntityId` whose prefix matches
  `target_type`.
- `notification_type` matches `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$`.
- `is_read` is true iff `read_at` is populated.
- Notifications never include message content; `target_id` is resolved through
  an authorized read API.
- Notifications are created from committed outbox events by the `notification`
  submodule after idempotent receipt claim.

## State machines

All six state machines reject illegal transitions with `409
INVALID_STATE_TRANSITION` (domain error `ContractError::InvalidStateTransition`).
Every legal transition is also covered by property-based tests.

### Community state machine

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Active
    Draft --> Deleted
    Active --> Archived
    Active --> Deleted
    Archived --> Active
    Archived --> Deleted
    Deleted --> [*]
```

| Current | Legal next | Illegal next |
|---|---|---|
| `draft` | `active`, `deleted` | `archived`, `draft` |
| `active` | `archived`, `deleted` | `draft`, `active` |
| `archived` | `active`, `deleted` | `draft`, `archived` |
| `deleted` | none (terminal) | `draft`, `active`, `archived`, `deleted` |

### Category state machine

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Archived
    Archived --> Active
```

| Current | Legal next | Illegal next |
|---|---|---|
| `active` | `archived` | `active` |
| `archived` | `active` | `archived` |

### Topic state machine

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Published
    Published --> Locked
    Published --> Hidden
    Published --> Deleted
    Locked --> Published
    Locked --> Hidden
    Locked --> Deleted
    Hidden --> Published
    Hidden --> Deleted
    Deleted --> [*]
```

| Current | Legal next | Illegal next |
|---|---|---|
| `draft` | `published` | `locked`, `hidden`, `deleted`, `draft` |
| `published` | `locked`, `hidden`, `deleted` | `draft`, `published` |
| `locked` | `published`, `hidden`, `deleted` | `draft`, `locked` |
| `hidden` | `published`, `deleted` | `draft`, `locked`, `hidden` |
| `deleted` | none (terminal) | all other states |

Locking also sets `is_locked = true`; unlocking returns to `published` and
sets `is_locked = false`.

### Post state machine

```mermaid
stateDiagram-v2
    [*] --> Published
    Published --> Edited
    Edited --> Edited
    Published --> Hidden
    Edited --> Hidden
    Published --> Deleted
    Edited --> Deleted
    Hidden --> Published
    Hidden --> Deleted
    Deleted --> [*]
```

| Current | Legal next | Illegal next |
|---|---|---|
| `published` | `edited`, `hidden`, `deleted` | `published` |
| `edited` | `edited`, `hidden`, `deleted` | `published` |
| `hidden` | `published`, `deleted` | `edited`, `hidden` |
| `deleted` | none (terminal) | all other states |

A self transition `edited -> edited` represents a subsequent edit with a new
`edited_at`; edits are rejected while the Topic is `locked` for non-moderators.

### Comment state machine

```mermaid
stateDiagram-v2
    [*] --> Published
    Published --> Hidden
    Published --> Deleted
    Hidden --> Published
    Hidden --> Deleted
    Deleted --> [*]
```

| Current | Legal next | Illegal next |
|---|---|---|
| `published` | `hidden`, `deleted` | `published` |
| `hidden` | `published`, `deleted` | `hidden` |
| `deleted` | none (terminal) | all other states |

### Report state machine

```mermaid
stateDiagram-v2
    [*] --> Open
    Open --> UnderReview
    Open --> Dismissed
    UnderReview --> Resolved
    UnderReview --> Dismissed
```

| Current | Legal next | Illegal next |
|---|---|---|
| `open` | `under_review`, `dismissed` | `resolved`, `open` |
| `under_review` | `resolved`, `dismissed` | `open`, `under_review` |
| `resolved` | none (terminal) | all other states |
| `dismissed` | none (terminal) | all other states |

## Topic and initial post creation

Creating a Topic with its initial Post uses one `PgTenantTx` and three ordered
steps to avoid a circular insert dependency. The database adds the Topic to
Post FK as a `DEFERRABLE INITIALLY DEFERRED` constraint and a deferred
constraint trigger, so intermediate state is valid only until commit. A
deferred trigger receives the statement-time `NEW` tuple; the trigger function
must therefore re-query the current `community.topics` row and must not rely
on `NEW.initial_post_id`.

1. `INSERT INTO community.topics (..., initial_post_id) VALUES (..., NULL)`.
   The Topic row gets its UUIDv7 identifier `topic_id`.
2. `INSERT INTO community.posts (..., topic_id, is_initial_post) VALUES
   (..., topic_id, TRUE)`. The Post row gets `post_id`.
3. `UPDATE community.topics SET initial_post_id = post_id WHERE tenant_id =
   $tenant AND id = topic_id`.

At commit PostgreSQL checks:

- the deferrable FK `topics (tenant_id, community_id, id, initial_post_id) ->
  posts (tenant_id, community_id, topic_id, id)` exists and points to the same
  tenant, Community and Topic;
- the deferred constraint trigger re-queries the current Topic row, requires
  `initial_post_id IS NOT NULL`, and requires the referenced Post to have
  `is_initial_post = TRUE`; a Topic pointed at a non-initial Post raises
  SQLSTATE `23514`;
- `posts.is_initial_post` is immutable after insert, so a Post cannot be
  switched to or from the initial role later;
- `uq_topic_initial_post ON community.posts (tenant_id, topic_id) WHERE
  is_initial_post = TRUE` guarantees at most one initial Post.

The same transaction also writes the `core.resources` registration, allow
audit row and `topic.created` / `post.published` outbox events before commit.
A failure at any step rolls back all rows; no Topic without an initial Post
can commit. Tests in M2 verify the constraint rejects a missing initial Post
with SQLSTATE `23514` or `23503`.

## Entity relationship diagram

```mermaid
erDiagram
    core_tenants ||--o{ core_organizations : owns
    core_tenants ||--o{ core_principals : owns
    core_tenants ||--o{ core_spaces : owns
    core_organizations ||--o{ core_spaces : contains
    core_organizations ||--o{ core_space_memberships : contains
    core_spaces ||--o{ core_space_memberships : has
    core_principals ||--o{ core_space_memberships : joins
    core_spaces ||--o{ core_space_policies : has
    core_spaces ||--o{ core_space_configurations : has
    core_tenants ||--o{ core_roles : owns
    core_roles ||--o{ core_principal_role_assignments : assigned
    core_principals ||--o{ core_principal_role_assignments : receives
    core_tenants ||--o{ core_resources : owns
    core_spaces ||--o{ core_resources : registers
    core_tenants ||--o{ core_audit_logs : records
    core_tenants ||--o{ core_outbox_events : emits

    core_spaces ||--|| community_communities : "1:1 binding"
    core_organizations ||--o{ community_communities : contains
    core_principals ||--o{ community_communities : "created_by / owner"
    community_communities ||--o{ community_categories : contains
    community_communities ||--o{ community_topics : contains
    community_communities ||--o{ community_posts : contains
    community_communities ||--o{ community_comments : contains
    community_communities ||--o{ community_reactions : contains
    community_communities ||--o{ community_follows : contains
    community_communities ||--o{ community_attachments : contains
    community_communities ||--o{ community_reports : contains
    community_communities ||--o{ community_moderation_actions : contains
    community_communities ||--o{ community_notifications : contains
    community_categories ||--o{ community_topics : classifies
    community_topics ||--o{ community_posts : has
    community_posts ||--o{ community_comments : has
    community_posts ||--o{ community_attachments : owns
    community_comments ||--o{ community_attachments : owns
    community_comments ||--o{ community_comments : "parent (max 1 level)"
    community_topics ||--o{ community_reactions : receives
    community_posts ||--o{ community_reactions : receives
    community_comments ||--o{ community_reactions : receives
    community_topics ||--o{ community_reports : reported
    community_posts ||--o{ community_reports : reported
    community_comments ||--o{ community_reports : reported
    community_reports ||--o{ community_moderation_actions : resolves
    community_topics ||--o{ community_follows : followed
    community_communities ||--o{ community_follows : followed
    core_principals ||--o{ community_notifications : receives
```

Table and column details, composite foreign keys and indexes are in
[M1-04](M1-04-database-design.md#physical-ddl-draft). Authorization
capabilities for every state transition are in
[M1-06](M1-06-authorization-design.md#capability-catalog).
