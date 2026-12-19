-- Migration 0044: editions, notification center persistence and notification settings.
--
-- Additive only: existing rows are not rewritten or dropped.
-- 1. edition_settings stores the active edition (Free by default) and plan fields.
-- 2. notifications stores non-computed notification-center items. Due-bill
--    notifications remain computed on open and are not duplicated here.
-- 3. notification_settings stores the per-install toast preference and position.

CREATE TABLE edition_settings (
    singleton  INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    edition    TEXT NOT NULL DEFAULT 'free' CHECK (edition IN ('free', 'cloud')),
    plan_name  TEXT NOT NULL DEFAULT 'Offline' CHECK (length(plan_name) BETWEEN 1 AND 60),
    status     TEXT NOT NULL DEFAULT 'active' CHECK (length(status) BETWEEN 1 AND 40),
    updated_by TEXT,
    updated_at TEXT NOT NULL
) STRICT;

INSERT INTO edition_settings (singleton, edition, plan_name, status, updated_at)
VALUES (1, 'free', 'Offline', 'active', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

CREATE TABLE notifications (
    id         TEXT PRIMARY KEY NOT NULL CHECK (length(id) BETWEEN 1 AND 80),
    kind       TEXT NOT NULL CHECK (length(kind) BETWEEN 1 AND 64),
    severity   TEXT NOT NULL CHECK (severity IN ('info', 'success', 'warning', 'error')),
    title      TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    body       TEXT NOT NULL CHECK (length(body) <= 2000),
    created    TEXT NOT NULL,
    read       INTEGER NOT NULL DEFAULT 0 CHECK (read IN (0, 1)),
    dismissed  INTEGER NOT NULL DEFAULT 0 CHECK (dismissed IN (0, 1)),
    dedupe_key TEXT CHECK (dedupe_key IS NULL OR length(dedupe_key) BETWEEN 1 AND 200),
    action     TEXT CHECK (action IS NULL OR length(action) BETWEEN 1 AND 80)
) STRICT;

CREATE UNIQUE INDEX idx_notifications_dedupe
    ON notifications(dedupe_key) WHERE dedupe_key IS NOT NULL;
CREATE INDEX idx_notifications_created ON notifications(created DESC);

CREATE TABLE notification_settings (
    singleton      INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    toast_enabled  INTEGER NOT NULL DEFAULT 1 CHECK (toast_enabled IN (0, 1)),
    toast_position TEXT NOT NULL DEFAULT 'top-right' CHECK (toast_position IN (
        'top-center', 'bottom-center', 'top-left', 'bottom-left', 'top-right', 'bottom-right'
    )),
    updated_by     TEXT,
    updated_at     TEXT NOT NULL
) STRICT;

INSERT INTO notification_settings (singleton, toast_enabled, toast_position, updated_at)
VALUES (1, 1, 'top-right', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

UPDATE app_meta SET value = '44' WHERE key = 'schema_version';
