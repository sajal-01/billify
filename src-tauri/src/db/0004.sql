-- Migration 0004: Sales invoices, credit/debit notes, snapshots, and immutability triggers

--------------------------------------------------------------------------------
-- sales_invoices: handles sales_invoice, credit_note, and debit_note via doc_type
-- Posted ('issued' / 'cancelled') records preserve full party & supplier snapshots.
--------------------------------------------------------------------------------
CREATE TABLE sales_invoices (
    id                                TEXT PRIMARY KEY NOT NULL,
    doc_type                          TEXT NOT NULL DEFAULT 'sales_invoice'
                                      CHECK (doc_type IN ('sales_invoice', 'credit_note', 'debit_note')),
    linked_invoice_id                 TEXT REFERENCES sales_invoices(id),
    note_reason                       TEXT,
    series_id                         TEXT NOT NULL REFERENCES document_series(id),
    doc_number                        TEXT,
    doc_date                          TEXT NOT NULL CHECK (length(doc_date) = 10),
    due_date                          TEXT CHECK (due_date IS NULL OR length(due_date) = 10),
    financial_year_id                 TEXT NOT NULL REFERENCES financial_years(id),
    business_id                       TEXT NOT NULL REFERENCES business_profile(id),
    party_id                          TEXT NOT NULL REFERENCES parties(id),
    buyer_type                        TEXT NOT NULL DEFAULT 'registered'
                                      CHECK (buyer_type IN (
                                          'registered', 'unregistered',
                                          'export_with_payment', 'export_without_payment',
                                          'sez_with_payment', 'sez_without_payment'
                                      )),
    supplier_gstin                    TEXT,
    supplier_state_code               TEXT NOT NULL CHECK (length(supplier_state_code) = 2),
    supplier_registration_type        TEXT NOT NULL
                                      CHECK (supplier_registration_type IN ('regular', 'composition', 'unregistered')),
    party_name_snapshot               TEXT NOT NULL CHECK (length(trim(party_name_snapshot)) > 0),
    party_gstin_snapshot              TEXT,
    party_pan_snapshot                TEXT,
    party_billing_address_snapshot    TEXT,
    party_billing_state_code_snapshot TEXT,
    party_shipping_address_snapshot   TEXT,
    party_shipping_state_code_snapshot TEXT,
    place_of_supply_state_code        TEXT NOT NULL CHECK (length(place_of_supply_state_code) = 2),
    document_kind                     TEXT NOT NULL
                                      CHECK (document_kind IN ('tax_invoice', 'bill_of_supply', 'non_gst_invoice')),
    tax_regime                        TEXT NOT NULL
                                      CHECK (tax_regime IN ('intra_state_sgst', 'intra_state_utgst', 'inter_state_igst', 'no_tax')),
    is_reverse_charge                 INTEGER NOT NULL DEFAULT 0 CHECK (is_reverse_charge IN (0, 1)),
    round_off_enabled                 INTEGER NOT NULL DEFAULT 1 CHECK (round_off_enabled IN (0, 1)),
    total_gross_paise                 INTEGER NOT NULL DEFAULT 0 CHECK (total_gross_paise >= 0),
    total_discount_paise              INTEGER NOT NULL DEFAULT 0 CHECK (total_discount_paise >= 0),
    total_taxable_paise               INTEGER NOT NULL DEFAULT 0 CHECK (total_taxable_paise >= 0),
    total_cgst_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (total_cgst_paise >= 0),
    total_sgst_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (total_sgst_paise >= 0),
    total_igst_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (total_igst_paise >= 0),
    total_cess_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (total_cess_paise >= 0),
    total_tax_paise                   INTEGER NOT NULL DEFAULT 0 CHECK (total_tax_paise >= 0),
    round_off_paise                   INTEGER NOT NULL DEFAULT 0,
    grand_total_paise                 INTEGER NOT NULL DEFAULT 0 CHECK (grand_total_paise >= 0),
    notes                             TEXT,
    status                            TEXT NOT NULL DEFAULT 'draft'
                                      CHECK (status IN ('draft', 'issued', 'cancelled')),
    issued_at                         TEXT,
    cancelled_at                      TEXT,
    cancel_reason                     TEXT,
    idempotency_key                   TEXT UNIQUE,
    device_id                         TEXT NOT NULL,
    created_at                        TEXT NOT NULL,
    updated_at                        TEXT NOT NULL
) STRICT;

-- Gapless unique numbering per (financial_year_id, doc_type, doc_number) once assigned
CREATE UNIQUE INDEX idx_sales_invoices_doc_number
    ON sales_invoices(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL;

CREATE INDEX idx_sales_invoices_list
    ON sales_invoices(financial_year_id, doc_date, status, party_id);

CREATE INDEX idx_sales_invoices_linked
    ON sales_invoices(linked_invoice_id)
    WHERE linked_invoice_id IS NOT NULL;

--------------------------------------------------------------------------------
-- sales_invoice_lines: per-line item snapshot & tax breakdown (paise)
--------------------------------------------------------------------------------
CREATE TABLE sales_invoice_lines (
    id                      TEXT PRIMARY KEY NOT NULL,
    invoice_id              TEXT NOT NULL REFERENCES sales_invoices(id),
    line_no                 INTEGER NOT NULL CHECK (line_no >= 1),
    item_id                 TEXT NOT NULL REFERENCES items(id),
    item_name_snapshot      TEXT NOT NULL CHECK (length(trim(item_name_snapshot)) > 0),
    item_sku_snapshot       TEXT,
    hsn_sac_snapshot        TEXT NOT NULL,
    unit_code_snapshot      TEXT NOT NULL,
    is_service_snapshot     INTEGER NOT NULL DEFAULT 0 CHECK (is_service_snapshot IN (0, 1)),
    quantity_str            TEXT NOT NULL,
    unit_price_paise        INTEGER NOT NULL CHECK (unit_price_paise >= 0),
    discount_kind           TEXT NOT NULL DEFAULT 'none'
                            CHECK (discount_kind IN ('none', 'percent_bps', 'amount_paise')),
    discount_value          INTEGER NOT NULL DEFAULT 0 CHECK (discount_value >= 0),
    discount_paise          INTEGER NOT NULL DEFAULT 0 CHECK (discount_paise >= 0),
    gross_paise             INTEGER NOT NULL DEFAULT 0 CHECK (gross_paise >= 0),
    taxable_value_paise     INTEGER NOT NULL DEFAULT 0 CHECK (taxable_value_paise >= 0),
    gst_rate_bps            INTEGER NOT NULL DEFAULT 0 CHECK (gst_rate_bps >= 0),
    cess_bps                INTEGER NOT NULL DEFAULT 0 CHECK (cess_bps >= 0),
    tax_inclusive           INTEGER NOT NULL DEFAULT 0 CHECK (tax_inclusive IN (0, 1)),
    treatment               TEXT NOT NULL DEFAULT 'taxable'
                            CHECK (treatment IN ('taxable', 'exempt', 'nil_rated', 'zero_rated', 'non_gst')),
    cgst_paise              INTEGER NOT NULL DEFAULT 0 CHECK (cgst_paise >= 0),
    sgst_paise              INTEGER NOT NULL DEFAULT 0 CHECK (sgst_paise >= 0),
    igst_paise              INTEGER NOT NULL DEFAULT 0 CHECK (igst_paise >= 0),
    cess_paise              INTEGER NOT NULL DEFAULT 0 CHECK (cess_paise >= 0),
    total_tax_paise         INTEGER NOT NULL DEFAULT 0 CHECK (total_tax_paise >= 0),
    line_total_paise        INTEGER NOT NULL DEFAULT 0 CHECK (line_total_paise >= 0),
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    UNIQUE (invoice_id, line_no)
) STRICT;

--------------------------------------------------------------------------------
-- Immutability triggers on sales_invoices & sales_invoice_lines
--------------------------------------------------------------------------------
CREATE TRIGGER sales_invoices_no_delete
BEFORE DELETE ON sales_invoices
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices cannot be hard-deleted');
END;

CREATE TRIGGER sales_invoices_immutable_when_cancelled
BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'cancelled invoices are immutable');
END;

CREATE TRIGGER sales_invoices_immutable_when_issued
BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'issued' AND (
    NEW.status != 'cancelled'
    OR NEW.cancel_reason IS NULL
    OR length(trim(NEW.cancel_reason)) = 0
    OR NEW.cancelled_at IS NULL
    OR NEW.doc_type IS NOT OLD.doc_type
    OR NEW.linked_invoice_id IS NOT OLD.linked_invoice_id
    OR NEW.note_reason IS NOT OLD.note_reason
    OR NEW.series_id IS NOT OLD.series_id
    OR NEW.doc_number IS NOT OLD.doc_number
    OR NEW.doc_date IS NOT OLD.doc_date
    OR NEW.due_date IS NOT OLD.due_date
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.business_id IS NOT OLD.business_id
    OR NEW.party_id IS NOT OLD.party_id
    OR NEW.buyer_type IS NOT OLD.buyer_type
    OR NEW.supplier_gstin IS NOT OLD.supplier_gstin
    OR NEW.supplier_state_code IS NOT OLD.supplier_state_code
    OR NEW.supplier_registration_type IS NOT OLD.supplier_registration_type
    OR NEW.party_name_snapshot IS NOT OLD.party_name_snapshot
    OR NEW.party_gstin_snapshot IS NOT OLD.party_gstin_snapshot
    OR NEW.party_pan_snapshot IS NOT OLD.party_pan_snapshot
    OR NEW.party_billing_address_snapshot IS NOT OLD.party_billing_address_snapshot
    OR NEW.party_billing_state_code_snapshot IS NOT OLD.party_billing_state_code_snapshot
    OR NEW.party_shipping_address_snapshot IS NOT OLD.party_shipping_address_snapshot
    OR NEW.party_shipping_state_code_snapshot IS NOT OLD.party_shipping_state_code_snapshot
    OR NEW.place_of_supply_state_code IS NOT OLD.place_of_supply_state_code
    OR NEW.document_kind IS NOT OLD.document_kind
    OR NEW.tax_regime IS NOT OLD.tax_regime
    OR NEW.is_reverse_charge IS NOT OLD.is_reverse_charge
    OR NEW.round_off_enabled IS NOT OLD.round_off_enabled
    OR NEW.total_gross_paise IS NOT OLD.total_gross_paise
    OR NEW.total_discount_paise IS NOT OLD.total_discount_paise
    OR NEW.total_taxable_paise IS NOT OLD.total_taxable_paise
    OR NEW.total_cgst_paise IS NOT OLD.total_cgst_paise
    OR NEW.total_sgst_paise IS NOT OLD.total_sgst_paise
    OR NEW.total_igst_paise IS NOT OLD.total_igst_paise
    OR NEW.total_cess_paise IS NOT OLD.total_cess_paise
    OR NEW.total_tax_paise IS NOT OLD.total_tax_paise
    OR NEW.round_off_paise IS NOT OLD.round_off_paise
    OR NEW.grand_total_paise IS NOT OLD.grand_total_paise
    OR NEW.issued_at IS NOT OLD.issued_at
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
)
BEGIN
    SELECT RAISE(ABORT, 'issued invoices are immutable except for governed cancellation');
END;

CREATE TRIGGER sales_invoice_lines_no_insert_non_draft
BEFORE INSERT ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot insert lines into non-draft invoice');
END;

CREATE TRIGGER sales_invoice_lines_no_update_non_draft
BEFORE UPDATE ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot modify lines of non-draft invoice');
END;

CREATE TRIGGER sales_invoice_lines_no_delete_non_draft
BEFORE DELETE ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot delete lines of non-draft invoice');
END;

UPDATE app_meta SET value = '4' WHERE key = 'schema_version';
