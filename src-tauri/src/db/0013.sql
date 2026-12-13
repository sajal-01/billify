-- Migration 0013: model licence acceptance and download progress.
--
-- Production ordering: the user accepts the model terms, and only then may the
-- downloader request bytes. The acceptance is recorded per tier with the terms
-- version, so a future terms change re-asks instead of silently reusing an old
-- consent.
--
-- Development builds skip the gate through an explicit developer setting; the
-- row still records how the model arrived, so a support conversation can tell
-- the two apart.

--------------------------------------------------------------------------------
-- wally_model_terms: one acceptance per tier
--------------------------------------------------------------------------------
CREATE TABLE wally_model_terms (
    tier            TEXT PRIMARY KEY NOT NULL CHECK (tier IN ('e2b', 'e4b')),
    -- Bumped when the displayed terms change. A stale version must re-accept.
    terms_version   INTEGER NOT NULL CHECK (terms_version >= 1),
    accepted_at     TEXT NOT NULL,
    device_id       TEXT NOT NULL
) STRICT;

--------------------------------------------------------------------------------
-- Download bookkeeping on the existing model table
--------------------------------------------------------------------------------
ALTER TABLE wally_models ADD COLUMN downloaded_bytes INTEGER NOT NULL DEFAULT 0
    CHECK (downloaded_bytes >= 0);

-- `pending` covers a download that was started and not finished; `ready` is
-- only written after the digest matches.
ALTER TABLE wally_models ADD COLUMN revision TEXT;

ALTER TABLE wally_models ADD COLUMN last_error TEXT;

--------------------------------------------------------------------------------
-- Settings: developer override for the terms gate
--
-- Off in a release build. It exists so a developer can iterate on the chat
-- surface without a 2.5 GB download each time, and so CI can exercise the
-- downloader against a small fixture.
--------------------------------------------------------------------------------
ALTER TABLE wally_settings ADD COLUMN developer_mode INTEGER NOT NULL DEFAULT 0
    CHECK (developer_mode IN (0, 1));

UPDATE app_meta SET value = '13' WHERE key = 'schema_version';
