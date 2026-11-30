-- Migration 0006: Purchase bills, purchase returns, ITC eligibility, and vendor payment allocations

--------------------------------------------------------------------------------
-- purchase_bills: handles purchase_bill and purchase_return via doc_type
-- Vendor invoice number & date are captured from the supplier's bill.
--------------------------------------------------------------------------------
CREATE TABLE purchase_bills (
    id                          TEXT PRIMARY KEY NOT NULL,
    doc_type                    TEXT NOT NULL DEFAULT 'purchase_bill'
                                CHECK (doc_type IN ('purchase_bill', 'purchase_return')),
    linked_bill_id              TEXT REFERENCES purchase_bills(id),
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

-- Vendor invoice number must be unique per (financial_year_id, vendor_id, doc_type) for active bills
CREATE UNIQUE INDEX idx_purchase_bills_vendor_inv_unique
    ON purchase_bills(financial_year_id, vendor_id, doc_type, lower(trim(vendor_invoice_no)))
    WHERE status != 'cancelled';

CREATE UNIQUE INDEX idx_purchase_bills_doc_number
    ON purchase_bills(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL;

CREATE INDEX idx_purchase_bills_list
    ON purchase_bills(financial_year_id, bill_date, status, vendor_id);

--------------------------------------------------------------------------------
-- purchase_bill_lines: per-line item snapshot, tax split, and ITC eligibility
--------------------------------------------------------------------------------
CREATE TABLE purchase_bill_lines (
    id                      TEXT PRIMARY KEY NOT NULL,
    bill_id                 TEXT NOT NULL REFERENCES purchase_bills(id),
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
    itc_eligibility         TEXT NOT NULL DEFAULT 'eligible'
                            CHECK (itc_eligibility IN ('eligible', 'ineligible', 'blocked_17_5')),
    itc_reason              TEXT,
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    UNIQUE (bill_id, line_no)
) STRICT;

--------------------------------------------------------------------------------
-- Immutability triggers on purchase_bills & purchase_bill_lines
--------------------------------------------------------------------------------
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
-- Extend payment_allocations to allocate vendor payments against purchase_bills
-- Preserves any existing sales_invoice allocations cleanly without hard delete.
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS payment_allocations_no_delete;
DROP INDEX IF EXISTS idx_payment_alloc_active;
DROP INDEX IF EXISTS idx_payment_alloc_invoice;

ALTER TABLE payment_allocations RENAME TO payment_allocations_old;

CREATE TABLE payment_allocations (
    id                      TEXT PRIMARY KEY NOT NULL,
    payment_id              TEXT NOT NULL REFERENCES payments(id),
    invoice_id              TEXT REFERENCES sales_invoices(id),
    purchase_bill_id        TEXT REFERENCES purchase_bills(id),
    amount_paise            INTEGER NOT NULL CHECK (amount_paise >= 0),
    tds_paise               INTEGER NOT NULL DEFAULT 0 CHECK (tds_paise >= 0),
    discount_allowed_paise  INTEGER NOT NULL DEFAULT 0 CHECK (discount_allowed_paise >= 0),
    is_active               INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    CHECK (amount_paise + tds_paise + discount_allowed_paise > 0),
    CHECK (
        (invoice_id IS NOT NULL AND purchase_bill_id IS NULL)
        OR (invoice_id IS NULL AND purchase_bill_id IS NOT NULL)
    )
) STRICT;

INSERT INTO payment_allocations (
    id, payment_id, invoice_id, purchase_bill_id,
    amount_paise, tds_paise, discount_allowed_paise,
    is_active, device_id, created_at, updated_at
)
SELECT
    id, payment_id, invoice_id, NULL,
    amount_paise, tds_paise, discount_allowed_paise,
    is_active, device_id, created_at, updated_at
FROM payment_allocations_old;

DROP TABLE payment_allocations_old;

CREATE UNIQUE INDEX idx_payment_alloc_active_sales
    ON payment_allocations(payment_id, invoice_id)
    WHERE is_active = 1 AND invoice_id IS NOT NULL;

CREATE UNIQUE INDEX idx_payment_alloc_active_purchase
    ON payment_allocations(payment_id, purchase_bill_id)
    WHERE is_active = 1 AND purchase_bill_id IS NOT NULL;

CREATE INDEX idx_payment_alloc_invoice
    ON payment_allocations(invoice_id, is_active)
    WHERE invoice_id IS NOT NULL;

CREATE INDEX idx_payment_alloc_purchase_bill
    ON payment_allocations(purchase_bill_id, is_active)
    WHERE purchase_bill_id IS NOT NULL;

CREATE TRIGGER payment_allocations_no_delete
BEFORE DELETE ON payment_allocations
BEGIN
    SELECT RAISE(ABORT, 'payment_allocations cannot be hard-deleted');
END;

UPDATE app_meta SET value = '6' WHERE key = 'schema_version';
