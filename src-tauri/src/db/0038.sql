-- Migration 0038: B12 completion (possible-match confirmations, IMS payloads).
--
-- Additive only: no existing row or table is rewritten or dropped.
-- 1. received_invoices gains source_format ('tabular' | 'ims_json') and
--    ims_payload_json (the raw IMS utility record, kept so the decision export
--    can echo the verified utility fields without guessing).
-- 2. gstr2b_match_confirmations stores a user's explicit confirmation of a
--    suggested possible match. It never posts to the books.

PRAGMA legacy_alter_table=ON;

-- 0. Rebuild received_invoice_imports to allow the 'ims_json' file kind.
--    Every existing row is copied as-is; no row is rewritten or dropped.
CREATE TABLE received_invoice_imports_new (
    id              TEXT PRIMARY KEY NOT NULL,
    gstin           TEXT NOT NULL CHECK (length(gstin) = 15),
    tax_period      TEXT NOT NULL CHECK (length(tax_period) = 7),
    file_name       TEXT,
    file_kind       TEXT NOT NULL CHECK (file_kind IN ('csv', 'xlsx', 'ims_json')),
    mapping_json    TEXT NOT NULL,
    row_count       INTEGER NOT NULL DEFAULT 0 CHECK (row_count >= 0),
    imported_count  INTEGER NOT NULL DEFAULT 0 CHECK (imported_count >= 0),
    duplicate_count INTEGER NOT NULL DEFAULT 0 CHECK (duplicate_count >= 0),
    updated_count   INTEGER NOT NULL DEFAULT 0 CHECK (updated_count >= 0),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL
) STRICT;

INSERT INTO received_invoice_imports_new (
    id, gstin, tax_period, file_name, file_kind, mapping_json,
    row_count, imported_count, duplicate_count, updated_count, device_id, created_at
)
SELECT id, gstin, tax_period, file_name, file_kind, mapping_json,
       row_count, imported_count, duplicate_count, updated_count, device_id, created_at
FROM received_invoice_imports;

DROP TABLE received_invoice_imports;
ALTER TABLE received_invoice_imports_new RENAME TO received_invoice_imports;

ALTER TABLE received_invoices
    ADD COLUMN source_format TEXT NOT NULL DEFAULT 'tabular'
    CHECK (source_format IN ('tabular', 'ims_json'));

ALTER TABLE received_invoices
    ADD COLUMN ims_payload_json TEXT;

CREATE TABLE gstr2b_match_confirmations (
    gstin                TEXT NOT NULL CHECK (length(gstin) = 15),
    tax_period           TEXT NOT NULL CHECK (length(tax_period) = 7),
    received_invoice_id  TEXT NOT NULL REFERENCES received_invoices(id),
    purchase_bill_id     TEXT NOT NULL REFERENCES purchase_bills(id),
    confirmed_by         TEXT NOT NULL,
    confirmed_at         TEXT NOT NULL,
    PRIMARY KEY (gstin, tax_period, received_invoice_id, purchase_bill_id)
) STRICT;

CREATE INDEX idx_gstr2b_confirmation_bill
    ON gstr2b_match_confirmations(purchase_bill_id);

UPDATE app_meta SET value = '38' WHERE key = 'schema_version';
