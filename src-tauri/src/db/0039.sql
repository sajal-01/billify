-- Migration 0039: B13 effective-dated GST thresholds (configuration, not code).
--
-- Additive only. Values are taken from the official GSTR-1 Excel Workbook
-- Template V2.2 instruction sheet (B2CL invoice value threshold: more than
-- INR 100,000 from the August 2024 return period onwards; more than INR
-- 250,000 up to the July 2024 return period). The date key is the document /
-- return-period month start so a lookup is "latest row with effective_from <=
-- the document date".

CREATE TABLE gst_thresholds (
    threshold_key  TEXT NOT NULL CHECK (length(trim(threshold_key)) > 0),
    effective_from TEXT NOT NULL CHECK (length(effective_from) = 10),
    amount_paise   INTEGER NOT NULL CHECK (amount_paise >= 0),
    note           TEXT,
    device_id      TEXT NOT NULL,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    PRIMARY KEY (threshold_key, effective_from)
) STRICT;

-- device_info is seeded after migrations run on a fresh database, so the seed
-- rows use a fixed system device id and timestamps.
INSERT INTO gst_thresholds (
    threshold_key, effective_from, amount_paise, note, device_id, created_at, updated_at
) VALUES (
    'b2cl_invoice_value', '2017-07-01', 25000000,
    'GSTR-1 V2.2 instructions: B2CL invoice value more than INR 250,000 up to the July 2024 return period.',
    'system', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
);

INSERT INTO gst_thresholds (
    threshold_key, effective_from, amount_paise, note, device_id, created_at, updated_at
) VALUES (
    'b2cl_invoice_value', '2024-08-01', 10000000,
    'GSTR-1 V2.2 instructions: B2CL invoice value more than INR 100,000 from the August 2024 return period onwards.',
    'system', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
);

UPDATE app_meta SET value = '39' WHERE key = 'schema_version';
