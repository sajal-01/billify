-- Migration 0015: record versions, operation keys.
--
-- A1 in plan-docs/AGENT-ROADMAP.md. Every mutable aggregate gains a version so
-- an agent (or a second editor) cannot overwrite a record it did not read.
-- `agent_operations` is the idempotency record: one key per intended action,
-- bound to the payload hash. An identical retry returns the stored result; a
-- different payload under the same key is refused.

-- ---------------------------------------------------------------------------
-- Versions on the five mutable aggregates
-- ---------------------------------------------------------------------------
ALTER TABLE sales_invoices ADD COLUMN version INTEGER NOT NULL DEFAULT 1
    CHECK (version >= 1);
ALTER TABLE purchase_bills ADD COLUMN version INTEGER NOT NULL DEFAULT 1
    CHECK (version >= 1);
ALTER TABLE payments ADD COLUMN version INTEGER NOT NULL DEFAULT 1
    CHECK (version >= 1);
ALTER TABLE parties ADD COLUMN version INTEGER NOT NULL DEFAULT 1
    CHECK (version >= 1);
ALTER TABLE items ADD COLUMN version INTEGER NOT NULL DEFAULT 1
    CHECK (version >= 1);

-- ---------------------------------------------------------------------------
-- Operation keys
-- ---------------------------------------------------------------------------
CREATE TABLE agent_operations (
    operation_key   TEXT PRIMARY KEY NOT NULL
                    CHECK (length(operation_key) BETWEEN 1 AND 128),
    action_key      TEXT NOT NULL REFERENCES agent_action_registry(action_key),
    payload_hash    TEXT NOT NULL CHECK (length(payload_hash) = 71),
    -- The envelope returned the first time, replayed verbatim on retry.
    result_json     TEXT NOT NULL CHECK (json_valid(result_json)),
    created_at      TEXT NOT NULL
) STRICT;

CREATE INDEX idx_agent_operations_action
    ON agent_operations (action_key, created_at DESC);

UPDATE app_meta SET value = '15' WHERE key = 'schema_version';
