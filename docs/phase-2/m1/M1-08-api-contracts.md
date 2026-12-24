# M1-08: API Contracts

## Deliverables and scope

This document delivers M1-09 (API Contract Draft) for Task M1-08. It defines
the complete REST endpoint catalog using top-level plural resources,
`/transitions` routes and `snake_case` path parameters; request and response
DTO drafts; runtime schema validation rules; keyset pagination and
`Idempotency-Key`; the complete mapping of 19 suggested business error codes
to Phase 1 RFC 9457 `Problem` responses; the cross-tenant non-leak policy and
the OpenAPI 3.1 to Rust to TypeScript client projection pipeline.

Related records: [ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md),
[ADR-M1-006](../../decisions/0018-community-owned-business-data-schema.md),
[ADR-M1-009](../../decisions/0021-postgresql-composite-ownership-constraints.md),
[ADR 0005](../../decisions/0005-openapi-contract-first-and-cross-engine-parity.md)
and [ADR 0004](../../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md).

## Endpoint catalog

All paths use the Phase 1 `/api/v1/<plural-resource>` convention
(`apps/server/src/server.rs:67-230`). All endpoints except the four global
Phase 1 whitelist operations require `Authorization: Bearer <token>`; the
global whitelist (`/healthz`, `/readyz`, `/api/v1/auth/login`,
`/api/v1/auth/register`) is unchanged. Path parameters are lowercase
`snake_case` and validated as prefixed UUIDv7 identifiers.

`Idempotency-Key` is optional but honored on every mutating operation
(`POST`, `PATCH`, `DELETE`). List operations accept only `cursor` and `limit`.

| # | Method and path | Purpose | Capability / authorization | Idempotency-Key | Pagination |
|---|---|---|---|---|---|
| 1 | `GET /api/v1/communities` | List visible Communities | `community.profile.read` (stage 2 trimmed) | No | `cursor`, `limit` |
| 2 | `POST /api/v1/communities` | Create Community + bound Space | Core `space.lifecycle.manage` + organization manager | Yes | No |
| 3 | `GET /api/v1/communities/{community_id}` | Get Community profile | `community.profile.read` | No | No |
| 4 | `PATCH /api/v1/communities/{community_id}` | Update profile/settings | `community.profile.update` | Yes | No |
| 5 | `POST /api/v1/communities/{community_id}/transitions` | Community lifecycle transition | `community.lifecycle.archive` (archive/delete), `community.profile.update` (draft activate/restore) | Yes | No |
| 6 | `POST /api/v1/communities/{community_id}/owner-transfer` | Atomic owner transfer | `community.owner.transfer` (current owner check) | Yes | No |
| 7 | `GET /api/v1/communities/{community_id}/categories` | List categories | `community.profile.read` | No | `cursor`, `limit` |
| 8 | `POST /api/v1/communities/{community_id}/categories` | Create category | `community.category.create` | Yes | No |
| 9 | `PATCH /api/v1/categories/{category_id}` | Update category | `community.category.update` | Yes | No |
| 10 | `POST /api/v1/categories/{category_id}/transitions` | Archive/restore category | `community.category.archive` | Yes | No |
| 11 | `GET /api/v1/communities/{community_id}/topics` | List topics | `community.profile.read` | No | `cursor`, `limit` |
| 12 | `POST /api/v1/communities/{community_id}/topics` | Create topic with initial post | `community.topic.create` | Yes | No |
| 13 | `GET /api/v1/topics/{topic_id}` | Get topic | `community.profile.read` | No | No |
| 14 | `PATCH /api/v1/topics/{topic_id}` | Update topic title/category/pin flag | `community.topic.update` (and `community.topic.pin` for `is_pinned`) | Yes | No |
| 15 | `DELETE /api/v1/topics/{topic_id}` | Soft-delete topic (`SoftDeleteRequest` body) | `community.topic.delete` | Yes | No |
| 16 | `POST /api/v1/topics/{topic_id}/transitions` | Publish/lock/unlock/hide/restore/delete topic | `community.topic.update`, `community.topic.lock`, `community.topic.delete` or `community.moderation.execute` | Yes | No |
| 17 | `GET /api/v1/topics/{topic_id}/posts` | List posts in topic | `community.profile.read` | No | `cursor`, `limit` |
| 18 | `POST /api/v1/topics/{topic_id}/posts` | Create post | `community.post.create` | Yes | No |
| 19 | `GET /api/v1/posts/{post_id}` | Get post | `community.profile.read` | No | No |
| 20 | `PATCH /api/v1/posts/{post_id}` | Edit post | `community.post.update` | Yes | No |
| 21 | `DELETE /api/v1/posts/{post_id}` | Soft-delete post (`SoftDeleteRequest` body) | `community.post.delete` | Yes | No |
| 22 | `GET /api/v1/posts/{post_id}/comments` | List comments | `community.profile.read` | No | `cursor`, `limit` |
| 23 | `POST /api/v1/posts/{post_id}/comments` | Create comment or one-level reply | `community.comment.create` | Yes | No |
| 24 | `DELETE /api/v1/comments/{comment_id}` | Soft-delete comment (`SoftDeleteRequest` body) | `community.comment.delete` | Yes | No |
| 25 | `POST /api/v1/communities/{community_id}/reactions` | Add reaction | `community.reaction.create` | Yes | No |
| 26 | `DELETE /api/v1/communities/{community_id}/reactions` | Remove reaction | `community.reaction.delete` | Yes | No |
| 27 | `POST /api/v1/communities/{community_id}/follows` | Follow community/topic | `community.follow.manage` | Yes | No |
| 28 | `DELETE /api/v1/communities/{community_id}/follows` | Unfollow community/topic | `community.follow.manage` | Yes | No |
| 29 | `GET /api/v1/communities/{community_id}/reports` | List reports for review | `community.report.review` | No | `cursor`, `limit` |
| 30 | `POST /api/v1/communities/{community_id}/reports` | Create report | `community.report.create` | Yes | No |
| 31 | `POST /api/v1/reports/{report_id}/review` | Transition report review | `community.report.review` | Yes | No |
| 32 | `POST /api/v1/communities/{community_id}/moderation-actions` | Execute moderation action | `community.moderation.execute` | Yes | No |
| 33 | `GET /api/v1/notifications` | List recipient notifications | `community.notification.read` (recipient scoped) | No | `cursor`, `limit` |
| 34 | `POST /api/v1/notifications/{notification_id}/read` | Mark notification read | `community.notification.read` (recipient scoped) | Yes | No |

Member administration in v1 uses the frozen Core routes
`GET/POST /api/v1/spaces/{space_id}/memberships` and
`POST /api/v1/spaces/{space_id}/memberships/{membership_id}/transitions`
(`apps/server/src/server.rs:144-147`), authorized by
`membership.space.manage`. They are not duplicated under
`/api/v1/communities/*` in v1; `community.member.manage` classifies the audit
and role vocabulary for member administration, and dedicated Community member
routes may wrap the same `MembershipGateway` in a later milestone. This keeps
the Community catalog at 34 operations and the capability catalog at 25.

Every soft-delete endpoint accepts `SoftDeleteRequest`; `deletion_reason` is
required, 1 to 1000 characters, and must be non-empty so the database
`*_soft_delete_check` constraints cannot be violated. A transition to
`to_status = "deleted"` must carry the same non-empty `deletion_reason`.

Pinning is not a `TopicStatus`: `is_pinned` is a boolean property changed
through `PATCH /api/v1/topics/{topic_id}` requiring `community.topic.pin`, or
through a `pin`/`unpin` moderation action. `/transitions` only accepts status
targets from the Topic state machine.

Catalog summary: 21 distinct paths and 34 operations. `GET /api/v1/communities`
returns only Communities visible to the caller under stage 2 trimming; public
Space Communities are readable by same-tenant principals and private Space
Communities are visible only to active Space members. Request bodies on
`DELETE /reactions` and `DELETE /follows` use strict JSON DTOs identifying the
target so path parameters remain stable.

## Request and response DTO drafts

All DTOs are Rust structs with `#[serde(deny_unknown_fields)]` and strict
field validation; optional fields use `skip_serializing_if` when absent.

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityCreateRequest {
    pub organization_id: OrganizationId,
    pub slug: Slug,
    pub name: String,
    pub description: Option<String>,
    pub visibility: Visibility,
    pub settings: Option<CommunitySettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityUpdateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub visibility: Option<Visibility>,
    pub settings: Option<CommunitySettings>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityResponse {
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
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityStateTransitionRequest {
    pub to_status: String,
    pub version: u32,
    pub deletion_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoftDeleteRequest {
    pub deletion_reason: String,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerTransferRequest {
    pub new_owner_principal_id: PrincipalId,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryCreateRequest {
    pub slug: Slug,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryUpdateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryResponse {
    pub id: CategoryId,
    pub community_id: CommunityId,
    pub slug: Slug,
    pub name: String,
    pub sort_order: i32,
    pub status: CategoryStatus,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicCreateRequest {
    pub category_id: CategoryId,
    pub title: String,
    pub slug: Option<Slug>,
    pub content: String,
    pub content_format: ContentFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicUpdateRequest {
    pub title: Option<String>,
    pub category_id: Option<CategoryId>,
    pub is_pinned: Option<bool>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicResponse {
    pub id: TopicId,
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
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostCreateRequest {
    pub content: String,
    pub content_format: ContentFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostUpdateRequest {
    pub content: String,
    pub content_format: ContentFormat,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostResponse {
    pub id: PostId,
    pub community_id: CommunityId,
    pub topic_id: TopicId,
    pub author_principal_id: PrincipalId,
    pub content: String,
    pub content_format: ContentFormat,
    pub is_initial_post: bool,
    pub status: PostStatus,
    pub created_at: UtcTimestamp,
    pub edited_at: Option<UtcTimestamp>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentCreateRequest {
    pub parent_comment_id: Option<CommentId>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentResponse {
    pub id: CommentId,
    pub post_id: PostId,
    pub parent_comment_id: Option<CommentId>,
    pub author_principal_id: PrincipalId,
    pub content: String,
    pub status: CommentStatus,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionRequest {
    pub target_type: ReactionTargetType,
    pub target_id: AnyEntityId,
    pub reaction_type: ReactionType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowRequest {
    pub target_type: FollowTargetType,
    pub target_id: AnyEntityId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportCreateRequest {
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub reason_code: ReportReasonCode,
    pub reason_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportReviewRequest {
    pub to_status: ReportStatus,
    pub resolution_note: Option<String>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportResponse {
    pub id: ReportId,
    pub community_id: CommunityId,
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub reason_code: ReportReasonCode,
    pub status: ReportStatus,
    pub reviewed_by_principal_id: Option<PrincipalId>,
    pub created_at: UtcTimestamp,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModerationActionCreateRequest {
    pub report_id: Option<ReportId>,
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub action_type: ModerationActionType,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModerationActionResponse {
    pub id: ModerationActionId,
    pub community_id: CommunityId,
    pub report_id: Option<ReportId>,
    pub actor_principal_id: PrincipalId,
    pub target_type: ContentTargetType,
    pub target_id: AnyEntityId,
    pub action_type: ModerationActionType,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationResponse {
    pub id: NotificationId,
    pub community_id: CommunityId,
    pub notification_type: String,
    pub target_type: NotificationTargetType,
    pub target_id: AnyEntityId,
    pub is_read: bool,
    pub read_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}
```

All list endpoints return `ListResponse<T>` from
`crates/contracts/src/pagination.rs:255-261`:

```rust
pub struct ListResponse<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}
```

No `{ "data": ..., "meta": ... }` wrapper and no `has_more` field are allowed
in Community responses; the Phase 1 `Problem` shape is the only error body.

## Runtime schema validation

Every layer enforces strictness so the three-way differential stays at zero
drift:

| Layer | Rule |
|---|---|
| OpenAPI 3.1 | Every request/response schema is an object with `additionalProperties: false`; no free-form maps except `CommunitySettings` which has a strict object schema with `additionalProperties: false`. Status transitions use `to_status` (the Phase 1 `StateTransitionRequest` field name) in a Community-specific DTO, never a second same-named `StateTransitionRequest` |
| JSON Schema Draft 2020-12 | Strict schemas and fixtures under `contracts/schemas/v1/`; valid, invalid and boundary cases cover unknown fields and bounds |
| Rust DTOs | Every struct uses `#[serde(deny_unknown_fields)]`; identifiers use typed newtypes; timestamps use `UtcTimestamp`; unknown enum variants fail deserialization |
| Query extractor | Unknown query parameters return `400 VALIDATION_FAILED`; duplicate `cursor`/`limit` return `400 VALIDATION_FAILED` (`apps/server/src/extract.rs:85-125`) |
| Request body | Unknown JSON fields return `400 VALIDATION_FAILED`; wrong media type returns `400 VALIDATION_FAILED` |
| Generated TypeScript | `@jixia/api-client` generated Zod schemas are wrapped with `.strict()`; no `@ts-ignore`, `any` or UI framework dependencies |
| State input | `to_status` values are validated against the six Community state machines; illegal transitions return `409 INVALID_STATE_TRANSITION`. `to_status = "deleted"` and every `SoftDeleteRequest` require a 1-to-1000-character `deletion_reason` |

Request sizes and lengths must follow M1-03 invariants:
`name` 1 to 200, `description` 0 to 2000, `title` 1 to 300, post content 1 to
100,000, comment content 1 to 20,000, report detail 0 to 2000, moderation
reason 1 to 1000, deletion reasons 1 to 1000, slugs matching the lowercase
hyphen pattern with length 1 to 64.

## Pagination and idempotency

### Keyset pagination

- Query parameters are exactly `cursor` (optional) and `limit` (optional).
- `limit` defaults to 20 and must be in `1..=100`
  (`crates/contracts/src/pagination.rs:5-33`); out-of-range values return
  `400 VALIDATION_FAILED`.
- `cursor` is a base64url string without padding, maximum 256 characters,
  encoding the plain text form `v1:<3-char-tag>:<32-hex-uuidv7>`
  (`crates/contracts/src/pagination.rs:160-253`). Decoding validates canonical
  base64url trailing bits, three segments, version `v1`, the expected entity
  tag, 32 lowercase hex characters and RFC 9562 UUIDv7 version/variant.
- Phase 1 has 13 `CursorEntity` variants
  (`crates/contracts/src/pagination.rs:35-86`). M2-00 adds the 11 Community
  tags from [M1-05](M1-05-core-integration-contracts.md#p2-contract-enum-identifier-and-cursor-extensions):
  `com`, `cat`, `top`, `pst`, `cmt`, `rct`, `flw`, `att`, `rpt`, `mod`, `ntf`.
- Response is `ListResponse<T> { items, next_cursor? }`. `next_cursor` is
  omitted when there is no next visible page and is anchored strictly to the
  last visible item, never to a hidden/filtered row.
- List endpoints supported here: Communities, Categories, Topics, Posts,
  Comments, Reports and Notifications (seven list endpoints). Reactions and
  follows are write/delete operations without list endpoints in v1.

### Idempotency-Key

- Header name is `Idempotency-Key`; optional on all mutating Community
  endpoints. When present it must contain 1 to 128 visible ASCII characters
  matching `^[\x21-\x7E]{1,128}$`; duplicate headers or invalid values return
  `400 VALIDATION_FAILED` (`apps/server/src/extract.rs:157-168`).
- Persistence uses `runtime.idempotency_keys`
  (`migrations/0002_wave0_runtime_support.sql:93-125`) with scope key from the
  tenant identifier, HTTP method, route template and key.
- The canonical digest covers the HTTP method, route template, normalized path
  parameters, implicit identity and raw request body
  (`crates/kernel/src/idempotency.rs:9-144`).
- A replay with the same key and same digest returns the stored status and
  body without re-executing side effects. Reusing the same key with a
  different digest returns `409 IDEMPOTENCY_KEY_CONFLICT` with the frozen
  `IDEMPOTENCY_KEY_CONFLICT` error code.
- Idempotency record persistence occurs in the same `PgTenantTx` as the
  Community write; rollback also rolls back the record.

## Error code mapping

Phase 1 freezes exactly 10 `ErrorCode` values
(`crates/contracts/src/http_dto.rs:14-27`) and the RFC 9457 flat `Problem`
shape `{ type, title, status, code, detail?, instance?, trace_id?, errors? }`
(`crates/contracts/src/http_dto.rs:38-54`). Community never adds an
`ErrorCode` variant. The 19 suggested business error codes map as follows:

| # | Business error code | HTTP status | Frozen `code` | `type` |
|---|---|---|---|---|
| 1 | `COMMUNITY_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:community-not-found` |
| 2 | `COMMUNITY_SLUG_TAKEN` | 409 | `CONFLICT` | `urn:jixia:problem:community-slug-taken` |
| 3 | `COMMUNITY_NOT_ACTIVE` | 409 | `INVALID_STATE_TRANSITION` | `urn:jixia:problem:community-not-active` |
| 4 | `COMMUNITY_ARCHIVED` | 409 | `INVALID_STATE_TRANSITION` | `urn:jixia:problem:community-archived` |
| 5 | `COMMUNITY_SETTINGS_INVALID` | 400 | `VALIDATION_FAILED` | `urn:jixia:problem:community-settings-invalid` |
| 6 | `COMMUNITY_OWNER_INVARIANT_VIOLATION` | 409 | `CONFLICT` | `urn:jixia:problem:community-owner-invariant-violation` |
| 7 | `CATEGORY_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:category-not-found` |
| 8 | `CATEGORY_SLUG_TAKEN` | 409 | `CONFLICT` | `urn:jixia:problem:category-slug-taken` |
| 9 | `CATEGORY_ARCHIVED` | 409 | `INVALID_STATE_TRANSITION` | `urn:jixia:problem:category-archived` |
| 10 | `TOPIC_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:topic-not-found` |
| 11 | `TOPIC_LOCKED` | 409 | `INVALID_STATE_TRANSITION` | `urn:jixia:problem:topic-locked` |
| 12 | `TOPIC_INITIAL_POST_MISSING` | 409 | `CONFLICT` | `urn:jixia:problem:topic-initial-post-missing` |
| 13 | `POST_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:post-not-found` |
| 14 | `COMMENT_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:comment-not-found` |
| 15 | `COMMENT_REPLY_DEPTH_EXCEEDED` | 400 | `VALIDATION_FAILED` | `urn:jixia:problem:comment-reply-depth-exceeded` |
| 16 | `REACTION_ALREADY_EXISTS` | 409 | `CONFLICT` | `urn:jixia:problem:reaction-already-exists` |
| 17 | `FOLLOW_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:follow-not-found` |
| 18 | `REPORT_NOT_FOUND` | 404 | `NOT_FOUND` | `urn:jixia:problem:report-not-found` |
| 19 | `REPORT_ALREADY_RESOLVED` | 409 | `INVALID_STATE_TRANSITION` | `urn:jixia:problem:report-already-resolved` |

Mapping rules:

- `type` is a stable URN `urn:jixia:problem:<slug>`; `title` is the short
  human title for the HTTP status; `detail` is a short fixed message that
  never echoes hidden existence or internal SQL.
- Generic Phase 1 errors continue to use their frozen codes:
  `UNAUTHENTICATED` (401), `FORBIDDEN` (403), `PRECONDITION_FAILED` (412),
  `RATE_LIMITED` (429), `INTERNAL_ERROR` (500) and
  `IDEMPOTENCY_KEY_CONFLICT` (409, key conflict).
- `INVALID_STATE_TRANSITION` responses carry the stable business type slug for
  context while `code` remains the frozen enum value.
- The 19 business codes are documentation/`type` semantics only; clients
  branch on `code` plus `type` and never expect a new `ErrorCode`.
- Strict format validation failures, out-of-range values and unknown fields
  use `VALIDATION_FAILED` with the generic problem type plus `errors` field
  details.

## Cross-tenant non-leak policy

- A cross-tenant identifier, a private Space community accessed by a
  non-member, a `Deny(SpaceDeleted)` decision, and hidden or soft-deleted
  content accessed by a non-moderator all return the same `404 NOT_FOUND`
  family with no detail distinguishing absent from hidden.
- The `detail` for `NOT_FOUND` Community responses is the fixed string
  `resource not found`, matching the Phase 1 Pattern
  (`crates/kernel/src/pdp.rs:571-576`).
- `POST /api/v1/authz/check` stays unchanged and is authoritative for
  capability checks; Community does not add a public existence oracle.
- Lists omit invisible rows entirely and anchor `next_cursor` to visible rows;
  no total count leaks hidden rows.
- `403 FORBIDDEN` is reserved for authenticated actors acting on a visible
  resource without permission or for explicit-deny/approval requirements; it
  is never used to reveal a foreign or hidden resource.

## Contract generation projection

The authoritative pipeline is one-way from Backend contracts to client
artifacts:

1. **OpenAPI 3.1 + JSON Schema Draft 2020-12:** add the 21 Community paths,
   34 operations and strict schemas to the future Community OpenAPI contract;
   every object schema sets `additionalProperties: false`. Update the JSON
   Schema documents under `contracts/schemas/v1/` and fixtures under
   `contracts/fixtures/`.
2. **Rust authority:** DTOs use `#[serde(deny_unknown_fields)]`, typed ID
   newtypes, `UtcTimestamp`, strict enums and shared validation rules in
   `crates/contracts`. The Rust structs and SQL DDL are the backend authority;
   TypeScript never defines a backend model.
3. **`@jixia/api-client` generation:** `pnpm --filter @jixia/api-client run gen`
   produces `packages/api-client/src/generated/openapi.d.ts` and strict Zod v4
   schemas (`schemas.ts` with `.strict()`). `git diff --exit-code` proves
   determinism and `typecheck` runs with strict settings.
4. **Three-way differential:** Ajv 2020-12, Rust serde and Zod evaluate the
   same valid, invalid and boundary corpus with zero accept/reject drift;
   `live_differential.ts` covers every OpenAPI operation 1:1.
5. **Frontend consumption (future M3+):** TanStack Start/Router/Query/Form
   and `@ui-sdk/*` components inside `packages/ui` consume only generated
   `@jixia/api-client` types and validators. No Phase 0/1 frontend dependency
   or UI component is added in M1.
6. **Guardrail parity:** when M2 adds Community endpoints, update
   `scripts/verify_contracts.py` OpenAPI path/operation/mutating counts,
   required path list, live differential coverage and the frozen Phase 1
   checks in the same PR; do not weaken any Phase 1 assertion.

## Related documents

- [M1-03 Domain Model](M1-03-domain-model.md#state-machines)
- [M1-04 Database Design](M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#transaction-boundary)
- [M1-06 Authorization Design](M1-06-authorization-design.md#capability-catalog)
- [M1-07 Domain Events](M1-07-domain-events.md#event-catalog)
- [M1-09 Test Strategy](M1-09-test-strategy.md#contract-tests)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
