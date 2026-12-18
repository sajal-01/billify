-- Migration 0043: agent modes, policy profiles, runs and command coverage.
--
-- AGENT-MEGA Stage 1 (coverage manifest), Stage 5 (approvals and execution),
-- Stage 6 (policy and profiles) and Stage 7 (multi-step runs). Additive only;
-- existing rows are preserved.

--------------------------------------------------------------------------------
-- 1. Per-conversation Agent mode (the composer's permission dropdown)
--------------------------------------------------------------------------------
ALTER TABLE wally_conversations ADD COLUMN agent_mode TEXT NOT NULL DEFAULT 'ask'
    CHECK (agent_mode IN ('ask', 'approve', 'full'));
ALTER TABLE wally_conversations ADD COLUMN agent_mode_set_at TEXT;
ALTER TABLE wally_conversations ADD COLUMN agent_mode_session TEXT;

--------------------------------------------------------------------------------
-- 2. Business-wide agent policy settings (singleton)
--------------------------------------------------------------------------------
CREATE TABLE agent_policy_settings (
    singleton           INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    default_mode        TEXT NOT NULL DEFAULT 'ask'
                        CHECK (default_mode IN ('ask', 'approve', 'full')),
    full_access_persists INTEGER NOT NULL DEFAULT 0
                        CHECK (full_access_persists IN (0, 1)),
    paused              INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1)),
    daily_volume_limit  INTEGER NOT NULL DEFAULT 100 CHECK (daily_volume_limit >= 0),
    policy_version      INTEGER NOT NULL DEFAULT 1 CHECK (policy_version >= 1),
    updated_by          TEXT,
    updated_at          TEXT NOT NULL
) STRICT;

INSERT INTO agent_policy_settings (singleton, updated_at)
VALUES (1, '1970-01-01T00:00:00Z');

--------------------------------------------------------------------------------
-- 3. Per-action pins and limits set by the owner
--------------------------------------------------------------------------------
CREATE TABLE agent_action_pins (
    action_key      TEXT PRIMARY KEY NOT NULL
                    REFERENCES agent_action_registry(action_key),
    always_ask      INTEGER NOT NULL DEFAULT 0 CHECK (always_ask IN (0, 1)),
    disabled        INTEGER NOT NULL DEFAULT 0 CHECK (disabled IN (0, 1)),
    amount_limit    TEXT,
    daily_limit     INTEGER CHECK (daily_limit IS NULL OR daily_limit >= 0),
    updated_by      TEXT,
    updated_at      TEXT NOT NULL
) STRICT;

--------------------------------------------------------------------------------
-- 4. Agent approvals gain the payload, effect, record version and mode
--------------------------------------------------------------------------------
ALTER TABLE agent_approvals ADD COLUMN action_class TEXT NOT NULL DEFAULT 'sensitive_write';
ALTER TABLE agent_approvals ADD COLUMN payload_json TEXT;
ALTER TABLE agent_approvals ADD COLUMN effect_text TEXT;
ALTER TABLE agent_approvals ADD COLUMN record_type TEXT;
ALTER TABLE agent_approvals ADD COLUMN record_id TEXT;
ALTER TABLE agent_approvals ADD COLUMN record_version INTEGER;
ALTER TABLE agent_approvals ADD COLUMN conversation_id TEXT;
ALTER TABLE agent_approvals ADD COLUMN session_id TEXT;
ALTER TABLE agent_approvals ADD COLUMN mode TEXT;
ALTER TABLE agent_approvals ADD COLUMN result_json TEXT;

CREATE INDEX idx_agent_approvals_conversation
    ON agent_approvals (conversation_id, requested_at DESC);

--------------------------------------------------------------------------------
-- 5. Multi-step runs
--------------------------------------------------------------------------------
CREATE TABLE agent_runs (
    id              TEXT PRIMARY KEY NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES wally_conversations(id) ON DELETE CASCADE,
    goal            TEXT NOT NULL CHECK (length(trim(goal)) > 0),
    plan_json       TEXT NOT NULL CHECK (json_valid(plan_json)),
    status          TEXT NOT NULL DEFAULT 'planned'
                    CHECK (status IN ('planned', 'running', 'awaiting_approval',
                                      'completed', 'cancelled', 'failed')),
    mode            TEXT NOT NULL DEFAULT 'ask'
                    CHECK (mode IN ('ask', 'approve', 'full')),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    device_id       TEXT NOT NULL
) STRICT;

CREATE INDEX idx_agent_runs_conversation
    ON agent_runs (conversation_id, updated_at DESC);

CREATE TABLE agent_run_steps (
    id            TEXT PRIMARY KEY NOT NULL,
    run_id        TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    seq           INTEGER NOT NULL CHECK (seq >= 0),
    action_key    TEXT NOT NULL,
    title         TEXT NOT NULL,
    input_json    TEXT NOT NULL CHECK (json_valid(input_json)),
    operation_key TEXT NOT NULL UNIQUE,
    status        TEXT NOT NULL DEFAULT 'pending'
                  CHECK (status IN ('pending', 'running', 'awaiting_approval',
                                    'completed', 'failed', 'cancelled')),
    approval_id   TEXT,
    result_json   TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    UNIQUE (run_id, seq)
) STRICT;

CREATE INDEX idx_agent_run_steps_run ON agent_run_steps (run_id, seq);

--------------------------------------------------------------------------------
-- 6. Command coverage manifest (Stage 1), seeded from Rust
--------------------------------------------------------------------------------
CREATE TABLE agent_command_coverage (
    command      TEXT PRIMARY KEY NOT NULL,
    class        TEXT NOT NULL CHECK (class IN ('read', 'draft', 'write', 'user_only')),
    action_key   TEXT,
    default_mode TEXT NOT NULL CHECK (default_mode IN ('ask', 'approve', 'full', 'never')),
    service      TEXT NOT NULL,
    screen       TEXT NOT NULL,
    created_at   TEXT NOT NULL
) STRICT;

UPDATE app_meta SET value = '43' WHERE key = 'schema_version';
