-- Migration 0014: agent action registry.
--
-- One row per action the agent may see, derived from a real command. The
-- registry is the runtime source of truth for input/output schemas, the
-- permission an action needs and the modes it supports. It deliberately holds
-- no authority: policy and the correctness pipeline decide whether an action
-- runs (see plan-docs/AGENT-IMPLEMENTATION-PLAN-PHASE-2.md §3).
--
-- Phase 2 seeds the sales slice only. Other modules are added in later phases
-- with their own schema versions, so a change to one action cannot silently
-- change another.

CREATE TABLE agent_action_registry (
    action_key      TEXT PRIMARY KEY NOT NULL,
    module          TEXT NOT NULL CHECK (length(module) > 0),
    entity_type     TEXT NOT NULL CHECK (length(entity_type) > 0),
    operation       TEXT NOT NULL CHECK (length(operation) > 0),
    kind            TEXT NOT NULL CHECK (kind IN ('read', 'draft', 'commit')),
    schema_version  INTEGER NOT NULL CHECK (schema_version >= 1),
    -- JSON Schema documents (objects), stored as text so the validator reads
    -- exactly what was reviewed and checked in.
    input_schema    TEXT NOT NULL CHECK (json_valid(input_schema)),
    output_schema   TEXT NOT NULL CHECK (json_valid(output_schema)),
    required_permission TEXT NOT NULL CHECK (length(required_permission) > 0),
    -- JSON arrays: supported modes, written tables, post-verify action keys,
    -- parity test ids.
    supported_modes TEXT NOT NULL CHECK (json_valid(supported_modes)),
    writes          TEXT NOT NULL CHECK (json_valid(writes)),
    post_verify     TEXT NOT NULL CHECK (json_valid(post_verify)),
    tests           TEXT NOT NULL CHECK (json_valid(tests)),
    -- Money at or above this amount always needs approval, whatever the mode.
    approval_above_field TEXT,
    approval_above_value TEXT,
    created_at      TEXT NOT NULL
) STRICT;

CREATE INDEX idx_agent_action_registry_module
    ON agent_action_registry (module, action_key);

-- Registry rows are contracts. Editing one in place would invalidate approvals
-- silently, so a change requires a new schema version and a new migration.
CREATE TRIGGER agent_action_registry_no_update
BEFORE UPDATE ON agent_action_registry
BEGIN
    SELECT RAISE(ABORT, 'agent_action_registry rows are immutable: add a new schema version instead');
END;

UPDATE app_meta SET value = '14' WHERE key = 'schema_version';
