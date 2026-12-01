-- Migration 0011: Commercial document types (quotation, proforma_invoice,
-- delivery_challan, purchase_order), 'proforma_invoice' document series,
-- and per-document dynamic template & branding metadata storage.

--------------------------------------------------------------------------------
-- 1. Rebuild document_series to include 'proforma_invoice' and backfill series
--------------------------------------------------------------------------------
DROP INDEX IF EXISTS idx_document_series_fy;

CREATE TABLE document_series_new (
    id                TEXT PRIMARY KEY NOT NULL,
    doc_type          TEXT NOT NULL CHECK (doc_type IN (
                          'sales_invoice', 'purchase_invoice', 'credit_note', 'debit_note',
                          'quotation', 'proforma_invoice', 'sales_order', 'purchase_order',
                          'delivery_challan', 'receipt', 'payment', 'journal', 'production'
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

-- Backfill commercial document series for any existing financial years
INSERT INTO document_series (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))),
    'proforma_invoice',
    'PI',
    1,
    fy.id,
    fy.device_id,
    fy.created_at,
    fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'proforma_invoice'
);

INSERT INTO document_series (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))),
    'purchase_order',
    'PO',
    1,
    fy.id,
    fy.device_id,
    fy.created_at,
    fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'purchase_order'
);

INSERT INTO document_series (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))),
    'delivery_challan',
    'DC',
    1,
    fy.id,
    fy.device_id,
    fy.created_at,
    fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'delivery_challan'
);

--------------------------------------------------------------------------------
-- 2. Rebuild sales_invoices to allow 'proforma_invoice', 'quotation', 'delivery_challan'
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS sales_invoice_lines_no_insert_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_update_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_delete_non_draft;
DROP TRIGGER IF EXISTS einvoice_address_snapshots_insert_guard;
DROP TRIGGER IF EXISTS einvoice_registrations_insert_guard;
DROP TRIGGER IF EXISTS sales_invoices_no_delete;
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_cancelled;
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_issued;
DROP INDEX IF EXISTS idx_sales_invoices_doc_number;
DROP INDEX IF EXISTS idx_sales_invoices_list;
DROP INDEX IF EXISTS idx_sales_invoices_linked;

CREATE TABLE sales_invoices_new (
    id                                 TEXT PRIMARY KEY NOT NULL,
    doc_type                           TEXT NOT NULL DEFAULT 'sales_invoice'
                                       CHECK (doc_type IN (
                                           'sales_invoice', 'credit_note', 'debit_note',
                                           'proforma_invoice', 'quotation', 'delivery_challan'
                                       )),
    linked_invoice_id                  TEXT REFERENCES sales_invoices_new(id),
    note_reason                        TEXT,
    series_id                          TEXT NOT NULL REFERENCES document_series(id),
    doc_number                         TEXT,
    doc_date                           TEXT NOT NULL CHECK (length(doc_date) = 10),
    due_date                           TEXT CHECK (due_date IS NULL OR length(due_date) = 10),
    financial_year_id                  TEXT NOT NULL REFERENCES financial_years(id),
    business_id                        TEXT NOT NULL REFERENCES business_profile(id),
    party_id                           TEXT NOT NULL REFERENCES parties(id),
    buyer_type                         TEXT NOT NULL DEFAULT 'registered'
                                       CHECK (buyer_type IN (
                                           'registered', 'unregistered',
                                           'export_with_payment', 'export_without_payment',
                                           'sez_with_payment', 'sez_without_payment'
                                       )),
    supplier_gstin                     TEXT,
    supplier_state_code                TEXT NOT NULL CHECK (length(supplier_state_code) = 2),
    supplier_registration_type         TEXT NOT NULL
                                       CHECK (supplier_registration_type IN ('regular', 'composition', 'unregistered')),
    party_name_snapshot                TEXT NOT NULL CHECK (length(trim(party_name_snapshot)) > 0),
    party_gstin_snapshot               TEXT,
    party_pan_snapshot                 TEXT,
    party_billing_address_snapshot     TEXT,
    party_billing_state_code_snapshot  TEXT,
    party_shipping_address_snapshot    TEXT,
    party_shipping_state_code_snapshot TEXT,
    place_of_supply_state_code         TEXT NOT NULL CHECK (length(place_of_supply_state_code) = 2),
    document_kind                      TEXT NOT NULL
                                       CHECK (document_kind IN ('tax_invoice', 'bill_of_supply', 'non_gst_invoice')),
    tax_regime                         TEXT NOT NULL
                                       CHECK (tax_regime IN ('intra_state_sgst', 'intra_state_utgst', 'inter_state_igst', 'no_tax')),
    is_reverse_charge                  INTEGER NOT NULL DEFAULT 0 CHECK (is_reverse_charge IN (0, 1)),
    round_off_enabled                  INTEGER NOT NULL DEFAULT 1 CHECK (round_off_enabled IN (0, 1)),
    total_gross_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (total_gross_paise >= 0),
    total_discount_paise               INTEGER NOT NULL DEFAULT 0 CHECK (total_discount_paise >= 0),
    total_taxable_paise                INTEGER NOT NULL DEFAULT 0 CHECK (total_taxable_paise >= 0),
    total_cgst_paise                   INTEGER NOT NULL DEFAULT 0 CHECK (total_cgst_paise >= 0),
    total_sgst_paise                   INTEGER NOT NULL DEFAULT 0 CHECK (total_sgst_paise >= 0),
    total_igst_paise                   INTEGER NOT NULL DEFAULT 0 CHECK (total_igst_paise >= 0),
    total_cess_paise                   INTEGER NOT NULL DEFAULT 0 CHECK (total_cess_paise >= 0),
    total_tax_paise                    INTEGER NOT NULL DEFAULT 0 CHECK (total_tax_paise >= 0),
    round_off_paise                    INTEGER NOT NULL DEFAULT 0,
    grand_total_paise                  INTEGER NOT NULL DEFAULT 0 CHECK (grand_total_paise >= 0),
    notes                              TEXT,
    status                             TEXT NOT NULL DEFAULT 'draft'
                                       CHECK (status IN ('draft', 'issued', 'cancelled')),
    issued_at                          TEXT,
    cancelled_at                       TEXT,
    cancel_reason                      TEXT,
    idempotency_key                    TEXT UNIQUE,
    device_id                          TEXT NOT NULL,
    created_at                         TEXT NOT NULL,
    updated_at                         TEXT NOT NULL
) STRICT;

INSERT INTO sales_invoices_new SELECT * FROM sales_invoices;
DROP TABLE sales_invoices;
ALTER TABLE sales_invoices_new RENAME TO sales_invoices;

CREATE UNIQUE INDEX idx_sales_invoices_doc_number
    ON sales_invoices(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL;

CREATE INDEX idx_sales_invoices_list
    ON sales_invoices(financial_year_id, doc_date, status, party_id);

CREATE INDEX idx_sales_invoices_linked
    ON sales_invoices(linked_invoice_id)
    WHERE linked_invoice_id IS NOT NULL;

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

CREATE TRIGGER einvoice_address_snapshots_insert_guard
BEFORE INSERT ON einvoice_address_snapshots
BEGIN
    SELECT RAISE(ABORT, 'address snapshot must belong to a draft invoice in the same business')
    WHERE NOT EXISTS (
        SELECT 1 FROM sales_invoices
        WHERE id = NEW.invoice_id AND business_id = NEW.business_id AND status = 'draft'
    );
    -- REPLACE can bypass DELETE triggers when recursive_triggers is off.
    SELECT RAISE(ABORT, 'address snapshots cannot be replaced')
    WHERE EXISTS (
        SELECT 1 FROM einvoice_address_snapshots WHERE id = NEW.id OR invoice_id = NEW.invoice_id
    );
END;

CREATE TRIGGER einvoice_registrations_insert_guard
BEFORE INSERT ON einvoice_registrations
BEGIN
    SELECT RAISE(ABORT, 'registration must belong to an issued invoice in the same business')
    WHERE NOT EXISTS (
        SELECT 1 FROM sales_invoices
        WHERE id = NEW.invoice_id AND business_id = NEW.business_id AND status = 'issued'
    );
    SELECT RAISE(ABORT, 'registrations cannot be replaced')
    WHERE EXISTS (
        SELECT 1 FROM einvoice_registrations
        WHERE id = NEW.id OR invoice_id = NEW.invoice_id OR irn = NEW.irn
    );
END;

--------------------------------------------------------------------------------
-- 3. Rebuild purchase_bills to allow 'purchase_order'
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS purchase_bill_lines_no_insert_non_draft;
DROP TRIGGER IF EXISTS purchase_bill_lines_no_update_non_draft;
DROP TRIGGER IF EXISTS purchase_bill_lines_no_delete_non_draft;
DROP TRIGGER IF EXISTS purchase_bills_no_delete;
DROP TRIGGER IF EXISTS purchase_bills_immutable_when_cancelled;
DROP TRIGGER IF EXISTS purchase_bills_immutable_when_posted;
DROP INDEX IF EXISTS idx_purchase_bills_vendor_inv_unique;
DROP INDEX IF EXISTS idx_purchase_bills_doc_number;
DROP INDEX IF EXISTS idx_purchase_bills_list;

CREATE TABLE purchase_bills_new (
    id                          TEXT PRIMARY KEY NOT NULL,
    doc_type                    TEXT NOT NULL DEFAULT 'purchase_bill'
                                CHECK (doc_type IN ('purchase_bill', 'purchase_return', 'purchase_order')),
    linked_bill_id              TEXT REFERENCES purchase_bills_new(id),
    return_reason               TEXT,
    series_id                   TEXT NOT NULL REFERENCES document_series(id),
    doc_number                  TEXT,
    vendor_invoice_no           TEXT NOT NULL CHECK (length(trim(vendor_invoice_no)) > 0),
    vendor_invoice_date         TEXT NOT NULL CHECK (length(vendor_invoice_date) = 10),
    bill_date                   TEXT NOT NULL CHECK (length(bill_date) = 10),
    due_date                    TEXT CHECK (due_date IS NULL OR length(due_date) = 10),
    financial_year_id           TEXT NOT NULL REFERENCES financial_years(id),
    business_id                 TEXT NOT NULL REFERENCES business_profile(id),
    vendor_id                   TEXT NOT NULL REFERENCES parties(id),
    supplier_registration_type  TEXT NOT NULL
                                CHECK (supplier_registration_type IN ('regular', 'composition', 'unregistered')),
    vendor_name_snapshot        TEXT NOT NULL CHECK (length(trim(vendor_name_snapshot)) > 0),
    vendor_gstin_snapshot       TEXT,
    vendor_pan_snapshot         TEXT,
    vendor_address_snapshot     TEXT,
    vendor_state_code_snapshot  TEXT,
    place_of_supply_state_code  TEXT NOT NULL CHECK (length(place_of_supply_state_code) = 2),
    buyer_gstin_snapshot        TEXT,
    buyer_state_code            TEXT NOT NULL CHECK (length(buyer_state_code) = 2),
    tax_regime                  TEXT NOT NULL
                                CHECK (tax_regime IN ('intra_state_sgst', 'intra_state_utgst', 'inter_state_igst', 'no_tax')),
    is_reverse_charge           INTEGER NOT NULL DEFAULT 0 CHECK (is_reverse_charge IN (0, 1)),
    round_off_enabled           INTEGER NOT NULL DEFAULT 1 CHECK (round_off_enabled IN (0, 1)),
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
    vendor_payable_paise        INTEGER NOT NULL DEFAULT 0 CHECK (vendor_payable_paise >= 0),
    eligible_itc_paise          INTEGER NOT NULL DEFAULT 0 CHECK (eligible_itc_paise >= 0),
    ineligible_itc_paise        INTEGER NOT NULL DEFAULT 0 CHECK (ineligible_itc_paise >= 0),
    blocked_itc_17_5_paise      INTEGER NOT NULL DEFAULT 0 CHECK (blocked_itc_17_5_paise >= 0),
    notes                       TEXT,
    status                      TEXT NOT NULL DEFAULT 'draft'
                                CHECK (status IN ('draft', 'posted', 'cancelled')),
    posted_at                   TEXT,
    cancelled_at                TEXT,
    cancel_reason               TEXT,
    idempotency_key             TEXT UNIQUE,
    device_id                   TEXT NOT NULL,
    created_at                  TEXT NOT NULL,
    updated_at                  TEXT NOT NULL
) STRICT;

INSERT INTO purchase_bills_new SELECT * FROM purchase_bills;
DROP TABLE purchase_bills;
ALTER TABLE purchase_bills_new RENAME TO purchase_bills;

CREATE UNIQUE INDEX idx_purchase_bills_vendor_inv_unique
    ON purchase_bills(financial_year_id, vendor_id, doc_type, lower(trim(vendor_invoice_no)))
    WHERE status != 'cancelled' AND doc_type != 'purchase_order';

CREATE UNIQUE INDEX idx_purchase_bills_doc_number
    ON purchase_bills(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL;

CREATE INDEX idx_purchase_bills_list
    ON purchase_bills(financial_year_id, bill_date, status, vendor_id);

CREATE TRIGGER purchase_bills_no_delete
BEFORE DELETE ON purchase_bills
BEGIN
    SELECT RAISE(ABORT, 'purchase_bills cannot be hard-deleted');
END;

CREATE TRIGGER purchase_bills_immutable_when_cancelled
BEFORE UPDATE ON purchase_bills
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'cancelled purchase bills are immutable');
END;

CREATE TRIGGER purchase_bills_immutable_when_posted
BEFORE UPDATE ON purchase_bills
WHEN OLD.status = 'posted' AND (
    NEW.status != 'cancelled'
    OR NEW.cancel_reason IS NULL
    OR length(trim(NEW.cancel_reason)) = 0
    OR NEW.cancelled_at IS NULL
    OR NEW.doc_type IS NOT OLD.doc_type
    OR NEW.linked_bill_id IS NOT OLD.linked_bill_id
    OR NEW.vendor_id IS NOT OLD.vendor_id
    OR NEW.vendor_invoice_no IS NOT OLD.vendor_invoice_no
    OR NEW.vendor_invoice_date IS NOT OLD.vendor_invoice_date
    OR NEW.bill_date IS NOT OLD.bill_date
    OR NEW.total_taxable_paise IS NOT OLD.total_taxable_paise
    OR NEW.total_tax_paise IS NOT OLD.total_tax_paise
    OR NEW.vendor_payable_paise IS NOT OLD.vendor_payable_paise
    OR NEW.grand_total_paise IS NOT OLD.grand_total_paise
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
)
BEGIN
    SELECT RAISE(ABORT, 'posted purchase bills are immutable except for governed cancellation');
END;

CREATE TRIGGER purchase_bill_lines_no_insert_non_draft
BEFORE INSERT ON purchase_bill_lines
WHEN (SELECT status FROM purchase_bills WHERE id = NEW.bill_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot insert lines into non-draft purchase bill');
END;

CREATE TRIGGER purchase_bill_lines_no_update_non_draft
BEFORE UPDATE ON purchase_bill_lines
WHEN (SELECT status FROM purchase_bills WHERE id = OLD.bill_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot modify lines of non-draft purchase bill');
END;

CREATE TRIGGER purchase_bill_lines_no_delete_non_draft
BEFORE DELETE ON purchase_bill_lines
WHEN (SELECT status FROM purchase_bills WHERE id = OLD.bill_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot delete lines of non-draft purchase bill');
END;

--------------------------------------------------------------------------------
-- 4. document_template_configs: per-document template, accent, dispatch & media overrides
--------------------------------------------------------------------------------
CREATE TABLE document_template_configs (
    id                 TEXT PRIMARY KEY NOT NULL,
    doc_scope          TEXT NOT NULL CHECK (doc_scope IN ('sales', 'purchase')),
    doc_id             TEXT NOT NULL CHECK (length(trim(doc_id)) > 0),
    template_id        TEXT NOT NULL CHECK (length(trim(template_id)) > 0),
    accent_color       TEXT,
    document_title     TEXT,
    meta_json          TEXT NOT NULL DEFAULT '{}',
    logo_mode          TEXT NOT NULL DEFAULT 'default' CHECK (logo_mode IN ('default', 'custom', 'hidden')),
    logo_data_url      TEXT,
    signature_mode     TEXT NOT NULL DEFAULT 'default' CHECK (signature_mode IN ('default', 'custom', 'hidden')),
    signature_data_url TEXT,
    device_id          TEXT NOT NULL,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    UNIQUE (doc_scope, doc_id)
) STRICT;

CREATE INDEX idx_doc_template_configs_lookup ON document_template_configs(doc_scope, doc_id);

CREATE TRIGGER document_template_configs_no_delete
BEFORE DELETE ON document_template_configs
BEGIN
    SELECT RAISE(ABORT, 'document_template_configs cannot be hard-deleted');
END;

UPDATE app_meta SET value = '11' WHERE key = 'schema_version';
