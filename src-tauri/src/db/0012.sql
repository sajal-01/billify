-- Migration 0012: Wally agent store.
--
-- Four tables only. Phase 1 is chat and model bookkeeping; there is no action,
-- approval or run-step storage because Wally cannot write business records yet
-- (see plan-docs/AGENT-ROADMAP.md §9 for the tables that arrive with A1/A2).
--
-- Conventions match earlier migrations: STRICT tables, UTC RFC 3339 text
-- timestamps written by Rust, integer token and millisecond counters, and
-- append-only history enforced by triggers where the record is financial or
-- evidentiary.

--------------------------------------------------------------------------------
-- wally_conversations: one chat thread
--------------------------------------------------------------------------------
CREATE TABLE wally_conversations (
    id              TEXT PRIMARY KEY NOT NULL,
    title           TEXT NOT NULL DEFAULT 'New conversation'
                    CHECK (length(trim(title)) > 0),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    archived_at     TEXT,
    -- Nullable: set when a retention policy is applied. Never deletes records
    -- referenced by a future agent run.
    retention_until TEXT,
    device_id       TEXT NOT NULL
) STRICT;

CREATE INDEX idx_wally_conversations_updated
    ON wally_conversations (archived_at, updated_at DESC);

--------------------------------------------------------------------------------
-- wally_messages: ordered turns of a conversation
--
-- parts_json holds the agent-core `Part` array. Storing our own shape (not the
-- frontend `ai`-SDK type) keeps history stable across frontend upgrades.
--------------------------------------------------------------------------------
CREATE TABLE wally_messages (
    id              TEXT PRIMARY KEY NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES wally_conversations(id) ON DELETE CASCADE,
    seq             INTEGER NOT NULL CHECK (seq >= 0),
    role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    parts_json      TEXT NOT NULL,
    engine          TEXT NOT NULL CHECK (length(engine) > 0),
    model           TEXT NOT NULL CHECK (length(model) > 0),
    prompt_tokens   INTEGER NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    output_tokens   INTEGER NOT NULL DEFAULT 0 CHECK (output_tokens >= 0),
    latency_ms      INTEGER NOT NULL DEFAULT 0 CHECK (latency_ms >= 0),
    created_at      TEXT NOT NULL,
    UNIQUE (conversation_id, seq)
) STRICT;

CREATE INDEX idx_wally_messages_conversation
    ON wally_messages (conversation_id, seq);

-- Messages are append-only: a turn that was shown to the user is history.
CREATE TRIGGER wally_messages_no_update
BEFORE UPDATE ON wally_messages
BEGIN
    SELECT RAISE(ABORT, 'wally_messages rows are immutable: UPDATE is prohibited');
END;

--------------------------------------------------------------------------------
-- wally_models: installed model bundles
--
-- Weights live on disk outside the database and outside the backup bundle.
-- This table records identity and provenance only.
--------------------------------------------------------------------------------
CREATE TABLE wally_models (
    id              TEXT PRIMARY KEY NOT NULL,
    engine          TEXT NOT NULL CHECK (length(engine) > 0),
    tier            TEXT NOT NULL CHECK (tier IN ('e2b', 'e4b')),
    file_name       TEXT NOT NULL CHECK (length(file_name) > 0),
    size_bytes      INTEGER NOT NULL CHECK (size_bytes >= 0),
    -- `sha256:<hex>`; verified after download and on every load.
    sha256          TEXT NOT NULL CHECK (length(sha256) = 71),
    state           TEXT NOT NULL CHECK (state IN ('not_installed', 'downloading', 'ready', 'corrupt')),
    installed_at    TEXT,
    verified_at     TEXT,
    device_id       TEXT NOT NULL,
    UNIQUE (engine, tier)
) STRICT;

--------------------------------------------------------------------------------
-- wally_settings: singleton
--------------------------------------------------------------------------------
CREATE TABLE wally_settings (
    singleton       INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    engine          TEXT NOT NULL DEFAULT 'stub'
                    CHECK (engine IN ('stub', 'litert', 'external')),
    model_tier      TEXT NOT NULL DEFAULT 'e2b' CHECK (model_tier IN ('e2b', 'e4b')),
    locale          TEXT NOT NULL DEFAULT 'en' CHECK (locale IN ('en', 'hi')),
    -- Opt-in to the higher-quality tier after acknowledging peak RAM.
    e4b_acknowledged INTEGER NOT NULL DEFAULT 0 CHECK (e4b_acknowledged IN (0, 1)),
    enabled         INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    updated_at      TEXT NOT NULL
) STRICT;

INSERT INTO wally_settings (singleton, updated_at)
VALUES (1, '1970-01-01T00:00:00Z');

UPDATE app_meta SET value = '12' WHERE key = 'schema_version';
