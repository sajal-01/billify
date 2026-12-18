-- Migration 0040: B15 profitability and MSME reports.
--
-- Additive only: existing rows are not rewritten or dropped.
-- 1. parties gains optional MSME classification and Udyam registration number.
-- 2. msme_report_settings stores the configurable payment-period limit
--    (default 45 days; the MSMED Act rules must be confirmed with the CA).
-- 3. An index on stock_movements(source_line_id) supports profitability by line.

ALTER TABLE parties ADD COLUMN msme_type TEXT
    CHECK (msme_type IS NULL OR msme_type IN ('micro', 'small', 'medium'));

ALTER TABLE parties ADD COLUMN udyam_number TEXT
    CHECK (udyam_number IS NULL OR length(udyam_number) BETWEEN 1 AND 40);

CREATE TABLE msme_report_settings (
    singleton  INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    limit_days INTEGER NOT NULL DEFAULT 45 CHECK (limit_days BETWEEN 1 AND 365),
    updated_by TEXT,
    updated_at TEXT NOT NULL
) STRICT;

INSERT INTO msme_report_settings (singleton, limit_days, updated_by, updated_at)
VALUES (1, 45, NULL, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

CREATE INDEX idx_stock_movements_source_line ON stock_movements(source_line_id);

UPDATE app_meta SET value = '40' WHERE key = 'schema_version';
