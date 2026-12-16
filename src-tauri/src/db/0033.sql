-- Migration 0033: sharing and payment reminders (B09).
--
-- Adds:
--   1. Per-party reminder settings: an explicit opt-out flag and the date the
--      user last marked the party reminded. Kept in a separate table so the
--      existing parties DTO and every fixture stay unchanged.
--   2. A business-level due-soon window (days), default 7, used by the in-app
--      notification computed when the app opens.
--
-- No network capability is added, and issued documents are untouched.

CREATE TABLE party_reminder_settings (
    party_id         TEXT PRIMARY KEY NOT NULL REFERENCES parties(id),
    opt_out          INTEGER NOT NULL DEFAULT 0 CHECK (opt_out IN (0, 1)),
    last_reminded_on TEXT CHECK (last_reminded_on IS NULL OR length(last_reminded_on) = 10),
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
) STRICT;

CREATE INDEX idx_party_reminder_settings_optout ON party_reminder_settings(opt_out);

ALTER TABLE business_profile
    ADD COLUMN due_soon_days INTEGER NOT NULL DEFAULT 7
    CHECK (due_soon_days BETWEEN 1 AND 90);

UPDATE app_meta SET value = '33' WHERE key = 'schema_version';
