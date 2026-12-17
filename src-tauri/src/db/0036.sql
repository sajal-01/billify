-- Migration 0036: GSTR-2B reconciliation and offline IMS (B12a).
--
-- Adds a normalised received-invoice store fed by a generic CSV/XLSX import
-- with a saved column mapping. No government portal format is parsed here;
-- B12b will add official parsers behind the adapter boundary. Nothing in
-- these tables posts to journals, stock or purchase bills, and no existing
-- table or row is modified.

CREATE TABLE received_invoice_mappings (
    id               TEXT PRIMARY KEY NOT NULL,
    name             TEXT NOT NULL CHECK (length(trim(name)) > 0),
    header_signature TEXT NOT NULL,
    mapping_json     TEXT NOT NULL,
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
) STRICT;

CREATE TABLE received_invoice_imports (
    id              TEXT PRIMARY KEY NOT NULL,
    gstin           TEXT NOT NULL CHECK (length(gstin) = 15),
    tax_period      TEXT NOT NULL CHECK (length(tax_period) = 7),
    file_name       TEXT,
    file_kind       TEXT NOT NULL CHECK (file_kind IN ('csv', 'xlsx')),
    mapping_json    TEXT NOT NULL,
    row_count       INTEGER NOT NULL DEFAULT 0 CHECK (row_count >= 0),
    imported_count  INTEGER NOT NULL DEFAULT 0 CHECK (imported_count >= 0),
    duplicate_count INTEGER NOT NULL DEFAULT 0 CHECK (duplicate_count >= 0),
    updated_count   INTEGER NOT NULL DEFAULT 0 CHECK (updated_count >= 0),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL
) STRICT;

CREATE TABLE received_invoices (
    id                        TEXT PRIMARY KEY NOT NULL,
    import_id                 TEXT NOT NULL REFERENCES received_invoice_imports(id),
    gstin                     TEXT NOT NULL CHECK (length(gstin) = 15),
    tax_period                TEXT NOT NULL CHECK (length(tax_period) = 7),
    document_type             TEXT NOT NULL DEFAULT 'invoice'
                              CHECK (document_type IN ('invoice', 'credit_note', 'debit_note')),
    supplier_gstin            TEXT NOT NULL CHECK (length(supplier_gstin) = 15),
    supplier_name             TEXT,
    invoice_number_raw        TEXT NOT NULL CHECK (length(trim(invoice_number_raw)) > 0),
    invoice_number_normalised TEXT NOT NULL CHECK (length(invoice_number_normalised) > 0),
    invoice_date              TEXT NOT NULL CHECK (length(invoice_date) = 10),
    taxable_value_paise       INTEGER NOT NULL DEFAULT 0 CHECK (taxable_value_paise >= 0),
    cgst_paise                INTEGER NOT NULL DEFAULT 0 CHECK (cgst_paise >= 0),
    sgst_paise                INTEGER NOT NULL DEFAULT 0 CHECK (sgst_paise >= 0),
    igst_paise                INTEGER NOT NULL DEFAULT 0 CHECK (igst_paise >= 0),
    cess_paise                INTEGER NOT NULL DEFAULT 0 CHECK (cess_paise >= 0),
    total_paise               INTEGER NOT NULL DEFAULT 0 CHECK (total_paise >= 0),
    itc_eligible              INTEGER NOT NULL DEFAULT 1 CHECK (itc_eligible IN (0, 1)),
    source_key                TEXT NOT NULL,
    fingerprint               TEXT NOT NULL,
    device_id                 TEXT NOT NULL,
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL,
    UNIQUE (gstin, source_key)
) STRICT;

CREATE INDEX idx_received_invoices_period
    ON received_invoices(gstin, tax_period, invoice_date);

-- IMS decisions are keyed by the source document, not by the import row, so
-- re-importing the same or an updated file preserves them.
CREATE TABLE ims_decisions (
    gstin         TEXT NOT NULL CHECK (length(gstin) = 15),
    tax_period    TEXT NOT NULL CHECK (length(tax_period) = 7),
    source_key    TEXT NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('accept', 'reject', 'pending')),
    reason        TEXT,
    decided_by    TEXT NOT NULL,
    decided_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    PRIMARY KEY (gstin, tax_period, source_key),
    CHECK (status = 'accept' OR (reason IS NOT NULL AND length(trim(reason)) > 0))
) STRICT;

CREATE TABLE gstr2b_tolerance_settings (
    singleton                INTEGER PRIMARY KEY CHECK (singleton = 1),
    amount_tolerance_paise   INTEGER NOT NULL DEFAULT 0 CHECK (amount_tolerance_paise >= 0),
    date_tolerance_days      INTEGER NOT NULL DEFAULT 0 CHECK (date_tolerance_days >= 0),
    updated_by               TEXT NOT NULL DEFAULT '',
    updated_at               TEXT NOT NULL
) STRICT;

INSERT INTO gstr2b_tolerance_settings (
    singleton, amount_tolerance_paise, date_tolerance_days, updated_by, updated_at
) VALUES (1, 0, 0, 'SEED', '2026-12-17T00:00:00Z');

UPDATE app_meta SET value = '36' WHERE key = 'schema_version';
