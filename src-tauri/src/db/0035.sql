-- Migration 0035: users & roles, approvals, audit (B11).
--
-- Adds the business-database side of B11:
--   1. `approval_rules`: optional per-action approval gate with a threshold
--      (used by discount_above_limit). All rules start disabled so existing
--      behaviour is unchanged for a single owner.
--   2. `approval_requests`: pending/approved/rejected/consumed requests raised
--      when a non-owner tries an action whose rule is enabled.
--
-- Users live in auth.sqlite (auth_v3.sql). `audit_log` is unchanged and stays
-- append-only through its existing triggers.

CREATE TABLE approval_rules (
    action          TEXT PRIMARY KEY NOT NULL
                    CHECK (action IN (
                        'discount_above_limit',
                        'cancel_sales_invoice',
                        'cancel_purchase_bill',
                        'stock_adjustment'
                    )),
    enabled         INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    threshold_paise INTEGER NOT NULL DEFAULT 0 CHECK (threshold_paise >= 0),
    updated_by      TEXT NOT NULL DEFAULT '',
    updated_at      TEXT NOT NULL
) STRICT;

INSERT INTO approval_rules (action, enabled, threshold_paise, updated_by, updated_at) VALUES
    ('discount_above_limit', 0, 0, 'SEED', '2026-12-16T00:00:00Z'),
    ('cancel_sales_invoice', 0, 0, 'SEED', '2026-12-16T00:00:00Z'),
    ('cancel_purchase_bill', 0, 0, 'SEED', '2026-12-16T00:00:00Z'),
    ('stock_adjustment', 0, 0, 'SEED', '2026-12-16T00:00:00Z');

CREATE TABLE approval_requests (
    id           TEXT PRIMARY KEY NOT NULL,
    action       TEXT NOT NULL
                 CHECK (action IN (
                     'discount_above_limit',
                     'cancel_sales_invoice',
                     'cancel_purchase_bill',
                     'stock_adjustment'
                 )),
    entity_id    TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    summary      TEXT NOT NULL DEFAULT '',
    status       TEXT NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'approved', 'rejected', 'consumed', 'cancelled')),
    requested_by TEXT NOT NULL,
    requested_at TEXT NOT NULL,
    decided_by   TEXT,
    decided_at   TEXT,
    consumed_at  TEXT,
    device_id    TEXT NOT NULL,
    updated_at   TEXT NOT NULL
) STRICT;

CREATE INDEX idx_approval_requests_status ON approval_requests(status, requested_at);
CREATE INDEX idx_approval_requests_entity ON approval_requests(action, entity_id, status);

UPDATE app_meta SET value = '35' WHERE key = 'schema_version';
