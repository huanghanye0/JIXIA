# M1-04: Community Database Design

## Deliverables and scope

This document delivers M1-05 (Database Design) for Task M1-04. It provides the
PostgreSQL 19 `community` schema, full logical and physical DDL draft for 11
tables, composite foreign keys, unique indexes, settings constraints,
soft-delete checks, four-layer tenant isolation, append-only moderation
triggers, lock ordering and indexing strategy. No migration file is created in
M1; the DDL below is the M2 implementation reference.

Related records: [ADR-M1-002](../../decisions/0014-community-space-one-to-one-mapping.md),
[ADR-M1-006](../../decisions/0018-community-owned-business-data-schema.md),
[ADR-M1-007](../../decisions/0019-separate-topic-post-comment-aggregates.md),
[ADR-M1-008](../../decisions/0020-bounded-community-settings-model.md) and
[ADR-M1-009](../../decisions/0021-postgresql-composite-ownership-constraints.md).

## Schema and logical mapping

The schema is `community`. All 11 tables live in it; `public` receives zero
tables and the 17 `core` tables remain untouched. The logical names from the
M1 draft map one-to-one to physical table names:

| Logical name | Physical table | Owner submodule | Primary identifier |
|---|---|---|---|
| `community_communities` | `community.communities` | `community` | `com_` |
| `community_categories` | `community.categories` | `forum` | `cat_` |
| `community_topics` | `community.topics` | `forum` | `top_` |
| `community_posts` | `community.posts` | `forum` | `pst_` |
| `community_comments` | `community.comments` | `forum` | `cmt_` |
| `community_reactions` | `community.reactions` | `interaction` | `rct_` |
| `community_follows` | `community.follows` | `interaction` | `flw_` |
| `community_attachments` | `community.attachments` | `attachment` | `att_` |
| `community_reports` | `community.reports` | `moderation` | `rpt_` |
| `community_moderation_actions` | `community.moderation_actions` | `moderation` | `mod_` |
| `community_notifications` | `community.notifications` | `notification` | `ntf_` |

Every table uses `id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()` (the
domain is defined in `contracts/database/v1/core-schema.sql:9-12`) and every
timestamp column uses `TIMESTAMPTZ NOT NULL DEFAULT now()` unless nullable by
lifecycle. Every table declares `UNIQUE (tenant_id, id)` to support composite
foreign keys and deterministic keyset ordering by UUIDv7.

## Physical DDL draft

The future migration `migrations/0006_community_schema.sql` is expected to
contain the following statements. It runs after `0001` through `0005` and
requires the `core` schema, `core.jixia_uuidv7` and role `jixia_app` to exist.
M1 does not add this migration.

```sql
CREATE SCHEMA community;

-- 1. community.communities
CREATE TABLE community.communities (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  organization_id core.jixia_uuidv7 NOT NULL,
  space_id core.jixia_uuidv7 NOT NULL,
  owner_principal_id core.jixia_uuidv7 NOT NULL,
  slug TEXT NOT NULL CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  description TEXT CHECK (description IS NULL OR length(description) <= 2000),
  visibility TEXT NOT NULL CHECK (visibility IN ('private', 'organization', 'public')),
  status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft', 'active', 'archived', 'deleted')),
  settings JSONB NOT NULL DEFAULT '{"schema_version":1,"allow_public_read":false,"allow_member_topic_creation":true,"allow_comments":true,"allow_reactions":true,"allow_attachments":true,"require_topic_approval":false,"max_attachment_size_bytes":10485760,"max_attachments_per_post":5}'::jsonb,
  created_by_principal_id core.jixia_uuidv7 NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  deleted_at TIMESTAMPTZ,
  deleted_by_principal_id core.jixia_uuidv7,
  deletion_reason TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT communities_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT communities_tenant_space_key UNIQUE (tenant_id, space_id),
  CONSTRAINT communities_organization_fk FOREIGN KEY (tenant_id, organization_id)
    REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT communities_space_fk FOREIGN KEY (tenant_id, space_id)
    REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT communities_owner_fk FOREIGN KEY (tenant_id, owner_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT communities_creator_fk FOREIGN KEY (tenant_id, created_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT communities_deleted_by_fk FOREIGN KEY (tenant_id, deleted_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT communities_settings_controlled_check CHECK (
    jsonb_typeof(settings) = 'object'
    AND settings ? 'schema_version'
    AND settings->>'schema_version' = '1'
  ),
  CONSTRAINT communities_soft_delete_check CHECK (
    (status = 'deleted'
      AND deleted_at IS NOT NULL
      AND deleted_by_principal_id IS NOT NULL
      AND deletion_reason IS NOT NULL)
    OR (status <> 'deleted'
      AND deleted_at IS NULL
      AND deleted_by_principal_id IS NULL
      AND deletion_reason IS NULL)
  )
);

CREATE UNIQUE INDEX uq_community_slug
  ON community.communities (tenant_id, slug);
CREATE INDEX communities_tenant_org_status_idx
  ON community.communities (tenant_id, organization_id, status);
CREATE INDEX communities_tenant_space_idx
  ON community.communities (tenant_id, space_id);
CREATE INDEX communities_tenant_status_idx
  ON community.communities (tenant_id, status);

-- 2. community.categories
CREATE TABLE community.categories (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  slug TEXT NOT NULL CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  description TEXT CHECK (description IS NULL OR length(description) <= 2000),
  sort_order INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
  created_by_principal_id core.jixia_uuidv7 NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT categories_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT categories_tenant_community_id_key UNIQUE (tenant_id, community_id, id),
  CONSTRAINT categories_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT categories_creator_fk FOREIGN KEY (tenant_id, created_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX uq_category_slug
  ON community.categories (tenant_id, community_id, slug);
CREATE INDEX categories_tenant_community_status_idx
  ON community.categories (tenant_id, community_id, status, sort_order, id);

-- 3. community.topics
CREATE TABLE community.topics (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  category_id core.jixia_uuidv7 NOT NULL,
  author_principal_id core.jixia_uuidv7 NOT NULL,
  title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 300),
  slug TEXT NOT NULL CHECK (slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND length(slug) <= 64),
  initial_post_id core.jixia_uuidv7,
  status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft', 'published', 'locked', 'hidden', 'deleted')),
  is_pinned BOOLEAN NOT NULL DEFAULT FALSE,
  is_locked BOOLEAN NOT NULL DEFAULT FALSE,
  reply_count BIGINT NOT NULL DEFAULT 0 CHECK (reply_count >= 0),
  last_activity_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  deleted_at TIMESTAMPTZ,
  deleted_by_principal_id core.jixia_uuidv7,
  deletion_reason TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT topics_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT topics_tenant_community_id_key UNIQUE (tenant_id, community_id, id),
  CONSTRAINT topics_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT topics_category_fk FOREIGN KEY (tenant_id, community_id, category_id)
    REFERENCES community.categories (tenant_id, community_id, id) ON DELETE RESTRICT,
  CONSTRAINT topics_author_fk FOREIGN KEY (tenant_id, author_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT topics_deleted_by_fk FOREIGN KEY (tenant_id, deleted_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT topics_locked_status_check CHECK (is_locked = (status = 'locked')),
  CONSTRAINT topics_soft_delete_check CHECK (
    (status = 'deleted'
      AND deleted_at IS NOT NULL
      AND deleted_by_principal_id IS NOT NULL
      AND deletion_reason IS NOT NULL)
    OR (status <> 'deleted'
      AND deleted_at IS NULL
      AND deleted_by_principal_id IS NULL
      AND deletion_reason IS NULL)
  )
);

CREATE UNIQUE INDEX uq_topic_slug
  ON community.topics (tenant_id, community_id, slug);
CREATE INDEX topics_tenant_category_status_idx
  ON community.topics (tenant_id, community_id, category_id, status, last_activity_at DESC, id DESC);
CREATE INDEX topics_tenant_community_status_idx
  ON community.topics (tenant_id, community_id, status, last_activity_at DESC, id DESC);
CREATE INDEX topics_tenant_author_idx
  ON community.topics (tenant_id, author_principal_id, created_at DESC);

CREATE FUNCTION community.require_topic_initial_post() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.initial_post_id IS NULL THEN
    RAISE EXCEPTION 'topic % must reference an initial post at commit', NEW.id
      USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END;
$$;

CREATE CONSTRAINT TRIGGER topics_initial_post_required
  AFTER INSERT OR UPDATE ON community.topics
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION community.require_topic_initial_post();

-- 4. community.posts
CREATE TABLE community.posts (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  topic_id core.jixia_uuidv7 NOT NULL,
  author_principal_id core.jixia_uuidv7 NOT NULL,
  content TEXT NOT NULL CHECK (length(content) BETWEEN 1 AND 100000),
  content_format TEXT NOT NULL DEFAULT 'markdown'
    CHECK (content_format IN ('markdown', 'plain_text')),
  is_initial_post BOOLEAN NOT NULL DEFAULT FALSE,
  status TEXT NOT NULL DEFAULT 'published'
    CHECK (status IN ('published', 'edited', 'hidden', 'deleted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  edited_at TIMESTAMPTZ,
  deleted_at TIMESTAMPTZ,
  deleted_by_principal_id core.jixia_uuidv7,
  deletion_reason TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT posts_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT posts_tenant_community_topic_id_key UNIQUE (tenant_id, community_id, topic_id, id),
  CONSTRAINT posts_topic_fk FOREIGN KEY (tenant_id, community_id, topic_id)
    REFERENCES community.topics (tenant_id, community_id, id) ON DELETE RESTRICT,
  CONSTRAINT posts_author_fk FOREIGN KEY (tenant_id, author_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT posts_deleted_by_fk FOREIGN KEY (tenant_id, deleted_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT posts_edited_at_check CHECK (status <> 'edited' OR edited_at IS NOT NULL),
  CONSTRAINT posts_soft_delete_check CHECK (
    (status = 'deleted'
      AND deleted_at IS NOT NULL
      AND deleted_by_principal_id IS NOT NULL
      AND deletion_reason IS NOT NULL)
    OR (status <> 'deleted'
      AND deleted_at IS NULL
      AND deleted_by_principal_id IS NULL
      AND deletion_reason IS NULL)
  )
);

CREATE UNIQUE INDEX uq_topic_initial_post
  ON community.posts (tenant_id, topic_id)
  WHERE is_initial_post = TRUE;
CREATE INDEX posts_tenant_topic_status_idx
  ON community.posts (tenant_id, community_id, topic_id, status, created_at, id);
CREATE INDEX posts_tenant_author_idx
  ON community.posts (tenant_id, author_principal_id, created_at DESC);

-- Deferred circular ownership: topics.initial_post_id references posts, so
-- the foreign key is added after both tables exist.
ALTER TABLE community.topics
  ADD CONSTRAINT topics_initial_post_fk
  FOREIGN KEY (tenant_id, community_id, id, initial_post_id)
  REFERENCES community.posts (tenant_id, community_id, topic_id, id)
  ON DELETE RESTRICT
  DEFERRABLE INITIALLY DEFERRED;

-- 5. community.comments
CREATE TABLE community.comments (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  topic_id core.jixia_uuidv7 NOT NULL,
  post_id core.jixia_uuidv7 NOT NULL,
  parent_comment_id core.jixia_uuidv7,
  author_principal_id core.jixia_uuidv7 NOT NULL,
  content TEXT NOT NULL CHECK (length(content) BETWEEN 1 AND 20000),
  status TEXT NOT NULL DEFAULT 'published'
    CHECK (status IN ('published', 'hidden', 'deleted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  deleted_at TIMESTAMPTZ,
  deleted_by_principal_id core.jixia_uuidv7,
  deletion_reason TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT comments_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT comments_tenant_community_post_id_key UNIQUE (tenant_id, community_id, post_id, id),
  CONSTRAINT comments_post_fk FOREIGN KEY (tenant_id, community_id, topic_id, post_id)
    REFERENCES community.posts (tenant_id, community_id, topic_id, id) ON DELETE RESTRICT,
  CONSTRAINT comments_parent_fk
    FOREIGN KEY (tenant_id, community_id, post_id, parent_comment_id)
    REFERENCES community.comments (tenant_id, community_id, post_id, id) ON DELETE RESTRICT,
  CONSTRAINT comments_author_fk FOREIGN KEY (tenant_id, author_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT comments_deleted_by_fk FOREIGN KEY (tenant_id, deleted_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT comments_parent_not_self_check
    CHECK (parent_comment_id IS NULL OR parent_comment_id <> id),
  CONSTRAINT comments_soft_delete_check CHECK (
    (status = 'deleted'
      AND deleted_at IS NOT NULL
      AND deleted_by_principal_id IS NOT NULL
      AND deletion_reason IS NOT NULL)
    OR (status <> 'deleted'
      AND deleted_at IS NULL
      AND deleted_by_principal_id IS NULL
      AND deletion_reason IS NULL)
  )
);

CREATE INDEX comments_tenant_post_status_idx
  ON community.comments (tenant_id, post_id, status, created_at, id);
CREATE INDEX comments_tenant_topic_status_idx
  ON community.comments (tenant_id, topic_id, status, created_at DESC);
CREATE INDEX comments_tenant_parent_idx
  ON community.comments (tenant_id, community_id, post_id, parent_comment_id);

CREATE FUNCTION community.enforce_comment_depth() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  parent_parent core.jixia_uuidv7;
BEGIN
  IF NEW.parent_comment_id IS NULL THEN
    RETURN NEW;
  END IF;
  SELECT parent_comment_id INTO parent_parent
    FROM community.comments
   WHERE tenant_id = NEW.tenant_id
     AND community_id = NEW.community_id
     AND post_id = NEW.post_id
     AND id = NEW.parent_comment_id;
  IF parent_parent IS NOT NULL THEN
    RAISE EXCEPTION 'comment replies are limited to one nesting level'
      USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END;
$$;

CREATE TRIGGER comments_depth_limit
  BEFORE INSERT OR UPDATE OF parent_comment_id ON community.comments
  FOR EACH ROW EXECUTE FUNCTION community.enforce_comment_depth();

-- 6. community.reactions
CREATE TABLE community.reactions (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  target_type TEXT NOT NULL CHECK (target_type IN ('topic', 'post', 'comment')),
  target_id core.jixia_uuidv7 NOT NULL,
  principal_id core.jixia_uuidv7 NOT NULL,
  reaction_type TEXT NOT NULL DEFAULT 'like' CHECK (reaction_type IN ('like')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT reactions_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT reactions_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT reactions_principal_fk FOREIGN KEY (tenant_id, principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX uq_reaction_unique
  ON community.reactions (tenant_id, community_id, target_type, target_id, principal_id, reaction_type);
CREATE INDEX reactions_tenant_target_idx
  ON community.reactions (tenant_id, community_id, target_type, target_id);

-- 7. community.follows
CREATE TABLE community.follows (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  follower_principal_id core.jixia_uuidv7 NOT NULL,
  target_type TEXT NOT NULL CHECK (target_type IN ('community', 'topic')),
  target_id core.jixia_uuidv7 NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT follows_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT follows_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT follows_follower_fk FOREIGN KEY (tenant_id, follower_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX uq_follow_unique
  ON community.follows (tenant_id, community_id, follower_principal_id, target_type, target_id);
CREATE INDEX follows_tenant_target_idx
  ON community.follows (tenant_id, target_type, target_id);

-- 8. community.attachments
CREATE TABLE community.attachments (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  owner_type TEXT NOT NULL CHECK (owner_type IN ('post', 'comment')),
  owner_id core.jixia_uuidv7 NOT NULL,
  uploader_principal_id core.jixia_uuidv7 NOT NULL,
  storage_key TEXT NOT NULL CHECK (length(storage_key) BETWEEN 1 AND 512),
  file_name TEXT NOT NULL CHECK (length(file_name) BETWEEN 1 AND 255),
  content_type TEXT NOT NULL CHECK (content_type ~ '^[a-z0-9]+/[a-z0-9.+-]+$'),
  size_bytes BIGINT NOT NULL CHECK (size_bytes BETWEEN 1 AND 67108864),
  sha256_hex TEXT NOT NULL CHECK (sha256_hex ~ '^[0-9a-f]{64}$'),
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'ready', 'deleted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  deleted_at TIMESTAMPTZ,
  deleted_by_principal_id core.jixia_uuidv7,
  deletion_reason TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT attachments_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT attachments_tenant_storage_key_key UNIQUE (tenant_id, storage_key),
  CONSTRAINT attachments_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT attachments_uploader_fk FOREIGN KEY (tenant_id, uploader_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT attachments_deleted_by_fk FOREIGN KEY (tenant_id, deleted_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT attachments_soft_delete_check CHECK (
    (status = 'deleted'
      AND deleted_at IS NOT NULL
      AND deleted_by_principal_id IS NOT NULL
      AND deletion_reason IS NOT NULL)
    OR (status <> 'deleted'
      AND deleted_at IS NULL
      AND deleted_by_principal_id IS NULL
      AND deletion_reason IS NULL)
  )
);

CREATE INDEX attachments_tenant_owner_idx
  ON community.attachments (tenant_id, community_id, owner_type, owner_id, status);
CREATE INDEX attachments_tenant_status_idx
  ON community.attachments (tenant_id, community_id, status);

-- 9. community.reports
CREATE TABLE community.reports (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  reporter_principal_id core.jixia_uuidv7 NOT NULL,
  target_type TEXT NOT NULL CHECK (target_type IN ('topic', 'post', 'comment')),
  target_id core.jixia_uuidv7 NOT NULL,
  reason_code TEXT NOT NULL CHECK (reason_code IN ('spam', 'harassment', 'illegal', 'other')),
  reason_detail TEXT CHECK (reason_detail IS NULL OR length(reason_detail) <= 2000),
  status TEXT NOT NULL DEFAULT 'open'
    CHECK (status IN ('open', 'under_review', 'resolved', 'dismissed')),
  reviewed_by_principal_id core.jixia_uuidv7,
  resolution_note TEXT CHECK (resolution_note IS NULL OR length(resolution_note) <= 2000),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  resolved_at TIMESTAMPTZ,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  CONSTRAINT reports_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT reports_tenant_community_id_key UNIQUE (tenant_id, community_id, id),
  CONSTRAINT reports_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT reports_reporter_fk FOREIGN KEY (tenant_id, reporter_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT reports_reviewer_fk FOREIGN KEY (tenant_id, reviewed_by_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT reports_resolution_check CHECK (
    (status IN ('resolved', 'dismissed')
      AND resolved_at IS NOT NULL
      AND reviewed_by_principal_id IS NOT NULL)
    OR (status IN ('open', 'under_review')
      AND resolved_at IS NULL
      AND reviewed_by_principal_id IS NULL)
  )
);

CREATE INDEX reports_tenant_community_status_idx
  ON community.reports (tenant_id, community_id, status, created_at DESC, id DESC);
CREATE INDEX reports_tenant_target_idx
  ON community.reports (tenant_id, community_id, target_type, target_id);

-- 10. community.moderation_actions (append-only)
CREATE TABLE community.moderation_actions (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  report_id core.jixia_uuidv7,
  actor_principal_id core.jixia_uuidv7 NOT NULL,
  target_type TEXT NOT NULL CHECK (target_type IN ('topic', 'post', 'comment')),
  target_id core.jixia_uuidv7 NOT NULL,
  action_type TEXT NOT NULL
    CHECK (action_type IN ('hide', 'unhide', 'lock', 'unlock', 'pin', 'unpin', 'delete')),
  reason TEXT NOT NULL CHECK (length(reason) BETWEEN 1 AND 1000),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT moderation_actions_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT moderation_actions_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT moderation_actions_report_fk FOREIGN KEY (tenant_id, community_id, report_id)
    REFERENCES community.reports (tenant_id, community_id, id) ON DELETE RESTRICT,
  CONSTRAINT moderation_actions_actor_fk FOREIGN KEY (tenant_id, actor_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT
);

CREATE INDEX moderation_actions_tenant_community_created_idx
  ON community.moderation_actions (tenant_id, community_id, created_at DESC, id DESC);
CREATE INDEX moderation_actions_tenant_target_idx
  ON community.moderation_actions (tenant_id, community_id, target_type, target_id);

CREATE FUNCTION community.prevent_moderation_action_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'community.moderation_actions is append-only and rejects UPDATE and DELETE'
    USING ERRCODE = '42501';
END;
$$;

CREATE TRIGGER moderation_actions_append_only
  BEFORE UPDATE OR DELETE ON community.moderation_actions
  FOR EACH ROW EXECUTE FUNCTION community.prevent_moderation_action_mutation();

-- 11. community.notifications
CREATE TABLE community.notifications (
  id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7(),
  tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT,
  community_id core.jixia_uuidv7 NOT NULL,
  recipient_principal_id core.jixia_uuidv7 NOT NULL,
  actor_principal_id core.jixia_uuidv7,
  notification_type TEXT NOT NULL
    CHECK (notification_type ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$' AND length(notification_type) <= 128),
  target_type TEXT NOT NULL
    CHECK (target_type IN ('community', 'category', 'topic', 'post', 'comment', 'report', 'moderation_action')),
  target_id core.jixia_uuidv7 NOT NULL,
  is_read BOOLEAN NOT NULL DEFAULT FALSE,
  read_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT notifications_tenant_id_key UNIQUE (tenant_id, id),
  CONSTRAINT notifications_community_fk FOREIGN KEY (tenant_id, community_id)
    REFERENCES community.communities (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT notifications_recipient_fk FOREIGN KEY (tenant_id, recipient_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT notifications_actor_fk FOREIGN KEY (tenant_id, actor_principal_id)
    REFERENCES core.principals (tenant_id, id) ON DELETE RESTRICT,
  CONSTRAINT notifications_read_check CHECK (is_read = (read_at IS NOT NULL))
);

CREATE INDEX notifications_tenant_recipient_read_idx
  ON community.notifications (tenant_id, recipient_principal_id, is_read, created_at DESC, id DESC);
```

## Constraints and indexes

| Constraint or index | Table | Definition |
|---|---|---|
| `communities_tenant_id_key` | `community.communities` | `UNIQUE (tenant_id, id)` |
| `communities_tenant_space_key` | `community.communities` | `UNIQUE (tenant_id, space_id)` |
| `communities_space_fk` | `community.communities` | `FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT` |
| `communities_organization_fk` | `community.communities` | `FOREIGN KEY (tenant_id, organization_id) REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT` |
| `uq_community_slug` | `community.communities` | Unique index on `(tenant_id, slug)`; slugs are never released |
| `uq_category_slug` | `community.categories` | Unique index on `(tenant_id, community_id, slug)` |
| `topics_category_fk` | `community.topics` | `FOREIGN KEY (tenant_id, community_id, category_id) REFERENCES community.categories (tenant_id, community_id, id) ON DELETE RESTRICT` |
| `topics_initial_post_fk` | `community.topics` | Deferrable `FOREIGN KEY (tenant_id, community_id, id, initial_post_id) REFERENCES community.posts (tenant_id, community_id, topic_id, id) ON DELETE RESTRICT` |
| `topics_initial_post_required` | `community.topics` | Deferrable constraint trigger requiring `initial_post_id IS NOT NULL` at commit |
| `posts_topic_fk` | `community.posts` | `FOREIGN KEY (tenant_id, community_id, topic_id) REFERENCES community.topics (tenant_id, community_id, id) ON DELETE RESTRICT` |
| `uq_topic_initial_post` | `community.posts` | `CREATE UNIQUE INDEX uq_topic_initial_post ON community.posts (tenant_id, topic_id) WHERE is_initial_post = TRUE` |
| `comments_post_fk` | `community.comments` | `FOREIGN KEY (tenant_id, community_id, topic_id, post_id) REFERENCES community.posts (tenant_id, community_id, topic_id, id) ON DELETE RESTRICT` |
| `comments_parent_fk` | `community.comments` | `FOREIGN KEY (tenant_id, community_id, post_id, parent_comment_id) REFERENCES community.comments (tenant_id, community_id, post_id, id) ON DELETE RESTRICT` |
| `uq_reaction_unique` | `community.reactions` | Unique index on `(tenant_id, community_id, target_type, target_id, principal_id, reaction_type)` |
| `uq_follow_unique` | `community.follows` | Unique index on `(tenant_id, community_id, follower_principal_id, target_type, target_id)` |
| `moderation_actions_report_fk` | `community.moderation_actions` | `FOREIGN KEY (tenant_id, community_id, report_id) REFERENCES community.reports (tenant_id, community_id, id) ON DELETE RESTRICT` |

All actor references use composite `(tenant_id, <actor>_principal_id)`
foreign keys to `core.principals (tenant_id, id) ON DELETE RESTRICT`. Every
table declares `UNIQUE (tenant_id, id)`.

### Column notes and constraint rationale

- `core.jixia_uuidv7` rejects any non-UUIDv7 value, including legacy
  `gen_random_uuid()` output, so omitted identifiers receive `DEFAULT uuidv7()`.
- `topics.initial_post_id` is nullable only until the third step of the
  Topic transaction. The deferred constraint trigger
  `topics_initial_post_required` raises SQLSTATE `23514` at commit if it is
  still `NULL`; the deferred composite FK checks that the Post belongs to the
  same tenant, Community and Topic.
- `posts.is_initial_post` is protected by the partial unique index
  `uq_topic_initial_post`; it is set to `TRUE` only for step 2 of Topic
  creation and is immutable.
- Comment nesting depth one is enforced by `comments_depth_limit`; the
  self-referencing composite FK guarantees the parent comment belongs to the
  same tenant, Community and Post.
- Polymorphic `target_id` columns in `reactions`, `follows`, `reports`,
  `moderation_actions` and `notifications` cannot use a single database FK;
  the owning submodule resolves the target in the same `PgTenantTx` before
  insert and validates same Community membership.
- `is_read = (read_at IS NOT NULL)` keeps notification read state consistent.
- `moderation_actions.report_id` is nullable and checked through the
  composite `(tenant_id, community_id, report_id)` foreign key when present.

## CommunitySettings JSONB constraints and evolution

`community.communities.settings` is a JSONB column containing a strictly
typed `CommunitySettings` object. The database CHECK requires an object with
`schema_version = 1`; the application deserializes into the Rust struct with
`#[serde(deny_unknown_fields)]` and validates field bounds (see
[M1-03](M1-03-domain-model.md#communitysettings)). The SQL constraint does not
duplicate every field check because PostgreSQL casting of arbitrary JSON
values can raise unrelated data exceptions; the Rust + JSON Schema + Zod
differential gate enforces the complete field set.

Evolution rules:

| Change type | `schema_version` | Database rule | Reader rule |
|---|---|---|---|
| Add optional field with default | stays `1` | Existing CHECK passes | New reader defaults missing key; old reader rejects unknown key only when serialized after write |
| Add required field or rename/remove field | increments to `2` | New CHECK accepts `1` or `2` via migration | Reader selects parser by `schema_version`; unknown versions fail |
| Change hard cap | stays `1` if lower; new migration if higher | Application and JSON Schema updated together | Lower caps reject existing over-limit values on next write |

Because `CommunitySettings` is a controlled value object, no arbitrary keys
are ever written. `settings->>'schema_version'` is always the text `1` in v1.
A future v2 migration rewrites the CHECK to accept both versions while keeping
old rows readable.

## Soft delete model

Content entities `communities`, `topics`, `posts`, `comments` and `attachments`
use three fields: `deleted_at TIMESTAMPTZ`, `deleted_by_principal_id
core.jixia_uuidv7` and `deletion_reason TEXT`. Each table has a status
consistency CHECK:

- `status = 'deleted'` requires all three fields non-null;
- any other status requires all three fields null.

Soft delete preserves rows for audit, moderation history, reports, resource
references and slug retention. No Community row or content row is physically
deleted. Slugs remain reserved after deletion. `reactions` and `follows` are
membership-like rows whose removal is a physical delete of the single row,
permitted only to the owning submodule and only through its delete grant.

## Tenant isolation and privileges

### Layer 1 and 2: transaction binding

All Community reads and writes run inside `PgTenantTx`
(`crates/kernel/src/tenant_tx.rs:102-153`), which executes
`SELECT set_config('app.current_tenant_id', $1, true)` and verifies the
transaction-local value before returning. No Community repository accepts a
bare connection.

### Layer 3: fail-closed FORCE RLS

Every one of the 11 tables enables and forces RLS and declares exactly one
`tenant_isolation` policy identical in shape to Phase 1:

```sql
ALTER TABLE community.communities ENABLE ROW LEVEL SECURITY;
ALTER TABLE community.communities FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON community.communities
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);
```

The same three statements are required for `categories`, `topics`, `posts`,
`comments`, `reactions`, `follows`, `attachments`, `reports`,
`moderation_actions` and `notifications`. When
`app.current_tenant_id` is unset or empty, `NULLIF` yields `NULL`, SELECT
returns zero rows and writes fail with SQLSTATE `42501`.

### Layer 4: composite foreign keys

All parent references use `(tenant_id, ...)` composite keys listed in the DDL.
A cross-tenant identifier fails the foreign key even if RLS is bypassed by a
defect.

### Privileges and append-only trigger

```sql
REVOKE ALL ON SCHEMA community FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA community FROM PUBLIC;
GRANT USAGE ON SCHEMA community TO jixia_app;
GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA community TO jixia_app;
GRANT UPDATE ON
  community.communities,
  community.categories,
  community.topics,
  community.posts,
  community.comments,
  community.attachments,
  community.reports,
  community.notifications
TO jixia_app;
GRANT DELETE ON community.reactions, community.follows TO jixia_app;
```

`jixia_app` has no `UPDATE` or `DELETE` on `moderation_actions`; the
`moderation_actions_append_only` trigger rejects both with SQLSTATE `42501` as
defense in depth. `jixia_app` remains `NOSUPERUSER NOCREATEDB NOCREATEROLE
NOBYPASSRLS` from `contracts/database/v1/core-schema.sql:14`.

## Lock ordering and concurrency

Community writes extend the Phase 1 global lock order
(`crates/kernel/src/locks.rs:25-93`):

| Level | Lock | Scope |
|---|---|---|
| L0 | `pg_advisory_xact_lock` on SHA-256 business key | Idempotency key, resource registry key, Community mutation scope |
| L1 | `FOR SHARE` on `core.organizations`, `core.spaces`, `core.principals`; `FOR NO KEY UPDATE` only when mutating the parent row | Core parent validation and Space/Principal updates |
| L2 | `FOR NO KEY UPDATE` in fixed order: `community.communities -> community.categories -> community.topics -> community.posts -> community.comments -> community.reports` | Community aggregates |

Rules:

- Never acquire an L2 lock before the required L1 parent locks.
- Never lock two principals without ordering their UUIDs ascending, matching
  `ordered_principal_ids` in `crates/kernel/src/locks.rs:85-93`.
- Never use `FOR UPDATE` on a Community row referenced by child foreign keys;
  `FOR NO KEY UPDATE` avoids blocking child inserts and matches
  `crates/kernel/src/space_service.rs:123-150`.
- Multi-row updates inside a submodule update rows in ascending UUIDv7 order
  or by the fixed parent-to-child order above.
- Owners transfer locks `community.communities`, then the target and current
  principal membership/assignment rows in L1 order, then commits in one
  transaction.
- M2 tests compare `pg_stat_database.deadlocks` delta and SQLSTATE `40P01`
  markers under concurrent writes, following the Phase 1 zero-deadlock
  evidence in `docs/plan/phase-1-evidence.md`.

## Indexing strategy

- Every Community index begins with `tenant_id` so stage 1 list filtering
  under RLS uses tenant-prefixed indexes without sequential scans.
- Keyset pagination orders by UUIDv7 `id` (or `(created_at DESC, id DESC)` for
  activity feeds) and decodes cursors of the form
  `v1:<3-char-tag>:<32-hex-uuidv7>`.
- Uniqueness is enforced with named indexes matching the M1 contract:
  `uq_community_slug`, `uq_category_slug`, `uq_topic_slug`,
  `uq_topic_initial_post`, `uq_reaction_unique`, `uq_follow_unique`.
- Lookup indexes cover the high-traffic paths:
  - community list by organization and status;
  - category list by Community and status/sort order;
  - topic list by category/community, status and last activity;
  - post list by topic and status;
  - comment list by post and status, plus parent lookup;
  - attachment list by owner and status;
  - report queue by Community and status;
  - moderation history by Community and created time;
  - notification inbox by recipient, read flag and created time.
- `core.resources` registration is indexed by its existing
  `resources_tenant_kind_scope_idx` and `resources_tenant_space_idx`; Community
  does not add indexes to `core` or change frozen DDL.
- Future `EXPLAIN (ANALYZE, BUFFERS)` evidence in M2 compares the same
  tenant-prefixed plan checks used by Phase 1.

## Verification plan (M2)

1. Apply `core-schema.sql` plus `migrations/0006_community_schema.sql` on
   `postgres:19-alpine3.25` with `ON_ERROR_STOP=1`.
2. Run `verify-community-rls.sql` proving 11 tables, zero `public` tables,
   `ENABLE` and `FORCE ROW LEVEL SECURITY`, one fail-closed
   `tenant_isolation` policy per table, least-privilege grants, cross-tenant
   INSERT/UPDATE rejection with `42501`, and append-only
   `moderation_actions` rejection with `42501`.
3. Run a Community RLS mutation gate analogous to
   `contracts/database/v1/verify-rls-mutation.sql`.
4. Run database tests for composite foreign key rejection, `uq_topic_initial_post`,
   deferred `initial_post_id` check, one-level comment depth, soft-delete
   status checks, settings JSONB check and concurrent lock order.
