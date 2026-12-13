-- Migration 0016: agent profiles, policy versions and approvals.
--
-- The policy substrate for phase 2 (plan §6). It stores decisions, not powers:
-- the pipeline still re-checks permission, versions and limits at execution.
--
-- The seeded profile is deliberately cautious: reads are autonomous, every
-- write is approval-required. Nothing in this phase ships autonomous writes.

CREATE TABLE agent_profiles (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL CHECK (length(trim(name)) > 0),
    active          INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    -- Modes for reads and writes. Stored per class rather than per action so a
    -- new action inherits the safe default instead of defaulting open.
    read_mode       TEXT NOT NULL DEFAULT 'autonomous'
                    CHECK (read_mode IN ('disabled', 'draft_only', 'approval_required', 'autonomous')),
    write_mode      TEXT NOT NULL DEFAULT 'approval_required'
                    CHECK (write_mode IN ('disabled', 'draft_only', 'approval_required', 'autonomous')),
    -- Optional ceiling for any single write, as an ungrouped decimal string.
    amount_limit    TEXT,
    policy_version  INTEGER NOT NULL DEFAULT 1 CHECK (policy_version >= 1),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;

CREATE TABLE agent_approvals (
    id              TEXT PRIMARY KEY NOT NULL,
    action_key      TEXT NOT NULL REFERENCES agent_action_registry(action_key),
    payload_hash    TEXT NOT NULL CHECK (length(payload_hash) = 71),
    -- JSON map of target record -> version at approval time.
    target_versions TEXT NOT NULL CHECK (json_valid(target_versions)),
    policy_version  INTEGER NOT NULL CHECK (policy_version >= 1),
    state           TEXT NOT NULL DEFAULT 'pending'
                    CHECK (state IN ('pending', 'approved', 'rejected', 'expired', 'consumed')),
    requested_at    TEXT NOT NULL,
    decided_at      TEXT,
    expires_at      TEXT NOT NULL,
    -- The operation key that consumed the approval, so a replay cannot reuse it.
    consumed_by     TEXT,
    rationale       TEXT
) STRICT;

CREATE INDEX idx_agent_approvals_pending
    ON agent_approvals (state, expires_at);

-- One approval can be consumed once.
CREATE UNIQUE INDEX idx_agent_approvals_consumed
    ON agent_approvals (consumed_by)
    WHERE consumed_by IS NOT NULL;

INSERT INTO agent_profiles (
    id, name, active, read_mode, write_mode, policy_version, created_at, updated_at
) VALUES (
    'owner-default',
    'Owner (default)',
    1,
    'autonomous',
    'approval_required',
    1,
    '1970-01-01T00:00:00Z',
    '1970-01-01T00:00:00Z'
);

UPDATE app_meta SET value = '16' WHERE key = 'schema_version';
