-- Migration 0025: recipient-generated RCM self-invoices.
--
-- A self-invoice is a compliance snapshot raised from an already posted
-- reverse-charge vendor bill. It has its own numbering series and never posts
-- to the ledger, stock or ITC again. The source vendor bill remains the
-- accounting document.

--------------------------------------------------------------------------------
-- 1. Add the RCM self-invoice document series.
--------------------------------------------------------------------------------
DROP INDEX IF EXISTS idx_document_series_fy;

CREATE TABLE document_series_new (
    id                TEXT PRIMARY KEY NOT NULL,
    doc_type          TEXT NOT NULL CHECK (doc_type IN (
                          'sales_invoice', 'purchase_invoice', 'credit_note', 'debit_note',
                          'quotation', 'proforma_invoice', 'sales_order', 'purchase_order',
                          'delivery_challan', 'receipt', 'payment', 'journal', 'production',
                          'rcm_self_invoice'
                      )),
    prefix            TEXT NOT NULL CHECK (length(prefix) >= 1),
    next_number       INTEGER NOT NULL DEFAULT 1 CHECK (next_number >= 1),
    financial_year_id TEXT NOT NULL REFERENCES financial_years(id),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    UNIQUE (doc_type, prefix, financial_year_id, device_id)
) STRICT;

INSERT INTO document_series_new (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
FROM document_series;

DROP TABLE document_series;
ALTER TABLE document_series_new RENAME TO document_series;

CREATE INDEX idx_document_series_fy ON document_series(financial_year_id);

INSERT INTO document_series (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))),
    'rcm_self_invoice',
    'RCM',
    1,
    fy.id,
    fy.device_id,
    fy.created_at,
    fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'rcm_self_invoice'
);

--------------------------------------------------------------------------------
-- 2. Self-invoice header. One row per source vendor bill.
--------------------------------------------------------------------------------
CREATE TABLE rcm_self_invoices (
    id                          TEXT PRIMARY KEY NOT NULL,
    series_id                   TEXT NOT NULL REFERENCES document_series(id),
    doc_number                  TEXT NOT NULL CHECK (length(trim(doc_number)) > 0),
    doc_date                    TEXT NOT NULL CHECK (length(doc_date) = 10),
    financial_year_id           TEXT NOT NULL REFERENCES financial_years(id),
    business_id                 TEXT NOT NULL REFERENCES business_profile(id),
    source_purchase_bill_id     TEXT NOT NULL UNIQUE REFERENCES purchase_bills(id),
    source_vendor_invoice_no    TEXT NOT NULL,
    source_vendor_invoice_date  TEXT NOT NULL CHECK (length(source_vendor_invoice_date) = 10),
    -- RCMDOM: domestic reverse charge. RCMIMP: import of service.
    supply_type                 TEXT NOT NULL CHECK (supply_type IN ('RCMDOM', 'RCMIMP')),
    -- Two-letter ISO origin country. RCMDOM always uses 'IN'; RCMIMP must be
    -- outside India (NIC error 2332).
    origin_country_code         TEXT NOT NULL CHECK (
                                    length(origin_country_code) = 2
                                    AND origin_country_code = upper(origin_country_code)
                                ),

    -- Supplier (the unregistered seller shown as URP in the IRP payload).
    supplier_id                 TEXT NOT NULL REFERENCES parties(id),
    supplier_name               TEXT NOT NULL CHECK (length(trim(supplier_name)) > 0),
    supplier_gstin              TEXT,
    supplier_registration_type  TEXT NOT NULL
                                CHECK (supplier_registration_type IN ('regular', 'composition', 'unregistered')),
    supplier_address1           TEXT,
    supplier_address2           TEXT,
    supplier_city               TEXT,
    supplier_state_code         TEXT CHECK (supplier_state_code IS NULL OR length(supplier_state_code) = 2),
    supplier_pincode            TEXT CHECK (supplier_pincode IS NULL OR length(supplier_pincode) = 6),

    -- Recipient (the business issuing this self-invoice).
    recipient_name              TEXT NOT NULL CHECK (length(trim(recipient_name)) > 0),
    recipient_gstin             TEXT NOT NULL CHECK (length(recipient_gstin) = 15),
    recipient_address1          TEXT,
    recipient_address2          TEXT,
    recipient_city              TEXT,
    recipient_state_code        TEXT NOT NULL CHECK (length(recipient_state_code) = 2),
    recipient_pincode           TEXT CHECK (recipient_pincode IS NULL OR length(recipient_pincode) = 6),

    place_of_supply_state_code  TEXT NOT NULL CHECK (length(place_of_supply_state_code) = 2),

    total_gross_paise           INTEGER NOT NULL DEFAULT 0 CHECK (total_gross_paise >= 0),
    total_discount_paise        INTEGER NOT NULL DEFAULT 0 CHECK (total_discount_paise >= 0),
    total_taxable_paise         INTEGER NOT NULL DEFAULT 0 CHECK (total_taxable_paise >= 0),
    total_cgst_paise            INTEGER NOT NULL DEFAULT 0 CHECK (total_cgst_paise >= 0),
    total_sgst_paise            INTEGER NOT NULL DEFAULT 0 CHECK (total_sgst_paise >= 0),
    total_igst_paise            INTEGER NOT NULL DEFAULT 0 CHECK (total_igst_paise >= 0),
    total_cess_paise            INTEGER NOT NULL DEFAULT 0 CHECK (total_cess_paise >= 0),
    total_tax_paise             INTEGER NOT NULL DEFAULT 0 CHECK (total_tax_paise >= 0),
    round_off_paise             INTEGER NOT NULL DEFAULT 0,
    grand_total_paise           INTEGER NOT NULL DEFAULT 0 CHECK (grand_total_paise >= 0),

    -- 'building' exists only inside the generation transaction so lines can be
    -- inserted before the header is sealed. Nothing outside the service writes it.
    status                      TEXT NOT NULL DEFAULT 'building'
                                CHECK (status IN ('building', 'issued')),
    device_id                   TEXT NOT NULL,
    created_at                  TEXT NOT NULL,
    updated_at                  TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_rcm_self_invoices_doc_number
    ON rcm_self_invoices(financial_year_id, doc_number);

CREATE INDEX idx_rcm_self_invoices_business
    ON rcm_self_invoices(business_id, financial_year_id, doc_date);

CREATE INDEX idx_rcm_self_invoices_supplier
    ON rcm_self_invoices(supplier_id, doc_date);

--------------------------------------------------------------------------------
-- 3. Self-invoice lines. Snapshots only; they never drive stock or ITC.
--------------------------------------------------------------------------------
CREATE TABLE rcm_self_invoice_lines (
    id                  TEXT PRIMARY KEY NOT NULL,
    self_invoice_id     TEXT NOT NULL REFERENCES rcm_self_invoices(id),
    line_no             INTEGER NOT NULL CHECK (line_no >= 1),
    item_id             TEXT NOT NULL REFERENCES items(id),
    item_name_snapshot  TEXT NOT NULL CHECK (length(trim(item_name_snapshot)) > 0),
    item_sku_snapshot   TEXT,
    hsn_sac_snapshot    TEXT NOT NULL CHECK (length(trim(hsn_sac_snapshot)) > 0),
    unit_code_snapshot  TEXT NOT NULL,
    is_service_snapshot INTEGER NOT NULL DEFAULT 0 CHECK (is_service_snapshot IN (0, 1)),
    quantity_str        TEXT NOT NULL,
    unit_price_paise    INTEGER NOT NULL CHECK (unit_price_paise >= 0),
    discount_paise      INTEGER NOT NULL DEFAULT 0 CHECK (discount_paise >= 0),
    gross_paise         INTEGER NOT NULL DEFAULT 0 CHECK (gross_paise >= 0),
    taxable_value_paise INTEGER NOT NULL DEFAULT 0 CHECK (taxable_value_paise >= 0),
    gst_rate_bps        INTEGER NOT NULL DEFAULT 0 CHECK (gst_rate_bps >= 0),
    cess_bps            INTEGER NOT NULL DEFAULT 0 CHECK (cess_bps >= 0),
    tax_inclusive       INTEGER NOT NULL DEFAULT 0 CHECK (tax_inclusive IN (0, 1)),
    treatment           TEXT NOT NULL DEFAULT 'taxable'
                        CHECK (treatment IN ('taxable', 'exempt', 'nil_rated', 'zero_rated', 'non_gst')),
    cgst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (cgst_paise >= 0),
    sgst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (sgst_paise >= 0),
    igst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (igst_paise >= 0),
    cess_paise          INTEGER NOT NULL DEFAULT 0 CHECK (cess_paise >= 0),
    total_tax_paise     INTEGER NOT NULL DEFAULT 0 CHECK (total_tax_paise >= 0),
    line_total_paise    INTEGER NOT NULL DEFAULT 0 CHECK (line_total_paise >= 0),
    device_id           TEXT NOT NULL,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    UNIQUE (self_invoice_id, line_no)
) STRICT;

--------------------------------------------------------------------------------
-- 4. Immutability. Issued self-invoices and their lines cannot change.
--------------------------------------------------------------------------------
CREATE TRIGGER rcm_self_invoices_no_delete
BEFORE DELETE ON rcm_self_invoices
BEGIN
    SELECT RAISE(ABORT, 'rcm self-invoices cannot be hard-deleted');
END;

CREATE TRIGGER rcm_self_invoices_immutable_when_issued
BEFORE UPDATE ON rcm_self_invoices
WHEN OLD.status = 'issued'
BEGIN
    SELECT RAISE(ABORT, 'issued rcm self-invoices are immutable');
END;

CREATE TRIGGER rcm_self_invoice_lines_insert_building_only
BEFORE INSERT ON rcm_self_invoice_lines
WHEN (SELECT status FROM rcm_self_invoices WHERE id = NEW.self_invoice_id) IS NOT 'building'
BEGIN
    SELECT RAISE(ABORT, 'rcm self-invoice lines can only be added while building');
END;

CREATE TRIGGER rcm_self_invoice_lines_no_update
BEFORE UPDATE ON rcm_self_invoice_lines
BEGIN
    SELECT RAISE(ABORT, 'rcm self-invoice lines are immutable');
END;

CREATE TRIGGER rcm_self_invoice_lines_no_delete
BEFORE DELETE ON rcm_self_invoice_lines
BEGIN
    SELECT RAISE(ABORT, 'rcm self-invoice lines cannot be deleted');
END;

UPDATE app_meta SET value = '25' WHERE key = 'schema_version';
