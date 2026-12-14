-- Migration 0021: commercial document semantics for P07–P10.
--
-- Quotations, proformas, delivery challans and purchase orders previously
-- stored only invoice-shaped data. This migration adds the document-specific
-- fields, a commercial workflow state that is independent of the accounting
-- status, per-line dispatch extras, the document link ledger and an "at party"
-- transit location for returnable challans.
--
-- The accounting status stays draft / issued / cancelled. `workflow_status`
-- carries the commercial lifecycle (sent, accepted, paid, expired, converted,
-- delivered, partially_received, closed, …) so conversions can update it
-- without weakening issued-document immutability. It is deliberately excluded
-- from the immutability triggers; every other new column is protected once the
-- document is issued/posted.

--------------------------------------------------------------------------------
-- 1. sales_invoices: commercial fields
--------------------------------------------------------------------------------
ALTER TABLE sales_invoices ADD COLUMN workflow_status TEXT NOT NULL DEFAULT 'draft'
    CHECK (workflow_status IN (
        'draft', 'issued', 'sent', 'accepted', 'rejected', 'expired', 'paid', 'converted',
        'delivered', 'returned', 'partially_billed', 'billed', 'superseded',
        'cancelled', 'approved', 'closed', 'partially_received'
    ));
ALTER TABLE sales_invoices ADD COLUMN valid_until TEXT
    CHECK (valid_until IS NULL OR length(valid_until) = 10);
ALTER TABLE sales_invoices ADD COLUMN purpose TEXT
    CHECK (purpose IS NULL OR purpose IN (
        'advance_request', 'full_prepayment', 'export_customs', 'internal_approval',
        'credit_support'
    ));
ALTER TABLE sales_invoices ADD COLUMN reference_quotation_id TEXT;
ALTER TABLE sales_invoices ADD COLUMN reference_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN advance_requested_paise INTEGER NOT NULL DEFAULT 0
    CHECK (advance_requested_paise >= 0);
ALTER TABLE sales_invoices ADD COLUMN advance_requested_percent_bps INTEGER NOT NULL DEFAULT 0
    CHECK (advance_requested_percent_bps BETWEEN 0 AND 10000);
ALTER TABLE sales_invoices ADD COLUMN advance_due_date TEXT
    CHECK (advance_due_date IS NULL OR length(advance_due_date) = 10);
ALTER TABLE sales_invoices ADD COLUMN early_pay_discount_percent_bps INTEGER NOT NULL DEFAULT 0
    CHECK (early_pay_discount_percent_bps BETWEEN 0 AND 10000);
ALTER TABLE sales_invoices ADD COLUMN early_pay_within_days INTEGER
    CHECK (early_pay_within_days IS NULL OR early_pay_within_days >= 0);
ALTER TABLE sales_invoices ADD COLUMN revision INTEGER NOT NULL DEFAULT 0
    CHECK (revision >= 0);
ALTER TABLE sales_invoices ADD COLUMN lock_quoted_prices INTEGER NOT NULL DEFAULT 0
    CHECK (lock_quoted_prices IN (0, 1));
ALTER TABLE sales_invoices ADD COLUMN enquiry_ref TEXT;
ALTER TABLE sales_invoices ADD COLUMN enquiry_date TEXT
    CHECK (enquiry_date IS NULL OR length(enquiry_date) = 10);
ALTER TABLE sales_invoices ADD COLUMN kind_attention TEXT;
ALTER TABLE sales_invoices ADD COLUMN subject TEXT;
ALTER TABLE sales_invoices ADD COLUMN project_name TEXT;
ALTER TABLE sales_invoices ADD COLUMN delivery_time TEXT;
ALTER TABLE sales_invoices ADD COLUMN delivery_basis TEXT
    CHECK (delivery_basis IS NULL OR delivery_basis IN (
        'ex_works', 'for_destination', 'freight_extra', 'other'
    ));
ALTER TABLE sales_invoices ADD COLUMN payment_terms_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN gst_basis TEXT
    CHECK (gst_basis IS NULL OR gst_basis IN ('extra', 'inclusive'));
ALTER TABLE sales_invoices ADD COLUMN warranty_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN inclusions_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN exclusions_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN challan_purpose TEXT
    CHECK (challan_purpose IS NULL OR challan_purpose IN (
        'supply_invoice_to_follow', 'job_work_out', 'job_work_in', 'stock_transfer',
        'on_approval', 'sales_return', 'other'
    ));
ALTER TABLE sales_invoices ADD COLUMN consignee_type TEXT
    CHECK (consignee_type IS NULL OR consignee_type IN ('party', 'warehouse', 'job_worker'));
ALTER TABLE sales_invoices ADD COLUMN ship_from_address TEXT;
ALTER TABLE sales_invoices ADD COLUMN ship_to_address TEXT;
ALTER TABLE sales_invoices ADD COLUMN reference_doc TEXT;
ALTER TABLE sales_invoices ADD COLUMN dispatch_datetime TEXT;
ALTER TABLE sales_invoices ADD COLUMN expected_return_date TEXT
    CHECK (expected_return_date IS NULL OR length(expected_return_date) = 10);
ALTER TABLE sales_invoices ADD COLUMN packages INTEGER
    CHECK (packages IS NULL OR packages >= 0);
ALTER TABLE sales_invoices ADD COLUMN gross_weight TEXT;
ALTER TABLE sales_invoices ADD COLUMN net_weight TEXT;
ALTER TABLE sales_invoices ADD COLUMN receiver_name TEXT;
ALTER TABLE sales_invoices ADD COLUMN receiver_ack_at TEXT;
ALTER TABLE sales_invoices ADD COLUMN source_document_id TEXT;
ALTER TABLE sales_invoices ADD COLUMN source_document_type TEXT;

-- The existing immutability trigger must be dropped before the backfill:
-- issued rows are part of the update and the trigger would reject it.
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_issued;

-- Backfill the commercial state from the accounting state for existing rows.
UPDATE sales_invoices SET workflow_status = CASE
    WHEN status = 'issued' THEN 'issued'
    WHEN status = 'cancelled' THEN 'cancelled'
    ELSE 'draft'
END;

-- Recreate the immutability trigger so every new commercial column is frozen
-- with the issued snapshot. `workflow_status` is intentionally excluded: a
-- conversion must be able to mark an issued proforma/quotation as converted.

CREATE TRIGGER sales_invoices_immutable_when_issued
BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'issued' AND (
    NEW.status != 'cancelled'
    OR NEW.cancel_reason IS NULL
    OR length(trim(NEW.cancel_reason)) = 0
    OR NEW.cancelled_at IS NULL
    OR NEW.layout_id IS NOT OLD.layout_id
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
    OR NEW.supply_type IS NOT OLD.supply_type
    OR NEW.customer_po_no IS NOT OLD.customer_po_no
    OR NEW.customer_po_date IS NOT OLD.customer_po_date
    OR NEW.challan_ref IS NOT OLD.challan_ref
    OR NEW.payment_mode IS NOT OLD.payment_mode
    OR NEW.declaration_text IS NOT OLD.declaration_text
    OR NEW.jurisdiction_text IS NOT OLD.jurisdiction_text
    OR NEW.cheque_note IS NOT OLD.cheque_note
    OR NEW.place_of_supply_reason IS NOT OLD.place_of_supply_reason
    OR NEW.received_now_paise IS NOT OLD.received_now_paise
    OR NEW.valid_until IS NOT OLD.valid_until
    OR NEW.purpose IS NOT OLD.purpose
    OR NEW.reference_quotation_id IS NOT OLD.reference_quotation_id
    OR NEW.reference_text IS NOT OLD.reference_text
    OR NEW.advance_requested_paise IS NOT OLD.advance_requested_paise
    OR NEW.advance_requested_percent_bps IS NOT OLD.advance_requested_percent_bps
    OR NEW.advance_due_date IS NOT OLD.advance_due_date
    OR NEW.early_pay_discount_percent_bps IS NOT OLD.early_pay_discount_percent_bps
    OR NEW.early_pay_within_days IS NOT OLD.early_pay_within_days
    OR NEW.revision IS NOT OLD.revision
    OR NEW.lock_quoted_prices IS NOT OLD.lock_quoted_prices
    OR NEW.enquiry_ref IS NOT OLD.enquiry_ref
    OR NEW.enquiry_date IS NOT OLD.enquiry_date
    OR NEW.kind_attention IS NOT OLD.kind_attention
    OR NEW.subject IS NOT OLD.subject
    OR NEW.project_name IS NOT OLD.project_name
    OR NEW.delivery_time IS NOT OLD.delivery_time
    OR NEW.delivery_basis IS NOT OLD.delivery_basis
    OR NEW.payment_terms_text IS NOT OLD.payment_terms_text
    OR NEW.gst_basis IS NOT OLD.gst_basis
    OR NEW.warranty_text IS NOT OLD.warranty_text
    OR NEW.inclusions_text IS NOT OLD.inclusions_text
    OR NEW.exclusions_text IS NOT OLD.exclusions_text
    OR NEW.challan_purpose IS NOT OLD.challan_purpose
    OR NEW.consignee_type IS NOT OLD.consignee_type
    OR NEW.ship_from_address IS NOT OLD.ship_from_address
    OR NEW.ship_to_address IS NOT OLD.ship_to_address
    OR NEW.reference_doc IS NOT OLD.reference_doc
    OR NEW.dispatch_datetime IS NOT OLD.dispatch_datetime
    OR NEW.expected_return_date IS NOT OLD.expected_return_date
    OR NEW.packages IS NOT OLD.packages
    OR NEW.gross_weight IS NOT OLD.gross_weight
    OR NEW.net_weight IS NOT OLD.net_weight
    OR NEW.receiver_name IS NOT OLD.receiver_name
    OR NEW.receiver_ack_at IS NOT OLD.receiver_ack_at
    OR NEW.source_document_id IS NOT OLD.source_document_id
    OR NEW.source_document_type IS NOT OLD.source_document_type
)
BEGIN
    SELECT RAISE(ABORT, 'issued invoices are immutable except for governed cancellation');
END;

--------------------------------------------------------------------------------
-- 2. sales_invoice_lines: dispatch and quotation extras
--------------------------------------------------------------------------------
ALTER TABLE sales_invoice_lines ADD COLUMN is_optional INTEGER NOT NULL DEFAULT 0
    CHECK (is_optional IN (0, 1));
ALTER TABLE sales_invoice_lines ADD COLUMN packages INTEGER
    CHECK (packages IS NULL OR packages >= 0);
ALTER TABLE sales_invoice_lines ADD COLUMN gross_weight TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN net_weight TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN batch_no TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN serial_no TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN expiry_date TEXT
    CHECK (expiry_date IS NULL OR length(expiry_date) = 10);
ALTER TABLE sales_invoice_lines ADD COLUMN condition_note TEXT;

--------------------------------------------------------------------------------
-- 3. purchase_bills: procurement fields
--------------------------------------------------------------------------------
ALTER TABLE purchase_bills ADD COLUMN workflow_status TEXT NOT NULL DEFAULT 'draft'
    CHECK (workflow_status IN (
        'draft', 'approved', 'sent', 'partially_received', 'closed',
        'cancelled', 'received'
    ));
ALTER TABLE purchase_bills ADD COLUMN delivery_location TEXT;
ALTER TABLE purchase_bills ADD COLUMN expected_delivery_date TEXT
    CHECK (expected_delivery_date IS NULL OR length(expected_delivery_date) = 10);
ALTER TABLE purchase_bills ADD COLUMN vendor_quote_ref TEXT;
ALTER TABLE purchase_bills ADD COLUMN vendor_quote_date TEXT
    CHECK (vendor_quote_date IS NULL OR length(vendor_quote_date) = 10);
ALTER TABLE purchase_bills ADD COLUMN indent_no TEXT;
ALTER TABLE purchase_bills ADD COLUMN cost_centre TEXT;
ALTER TABLE purchase_bills ADD COLUMN advance_percent_bps INTEGER NOT NULL DEFAULT 0
    CHECK (advance_percent_bps BETWEEN 0 AND 10000);
ALTER TABLE purchase_bills ADD COLUMN net_days INTEGER
    CHECK (net_days IS NULL OR net_days >= 0);
ALTER TABLE purchase_bills ADD COLUMN freight_paid_by TEXT
    CHECK (freight_paid_by IS NULL OR freight_paid_by IN ('vendor', 'buyer'));
ALTER TABLE purchase_bills ADD COLUMN packing_terms TEXT;
ALTER TABLE purchase_bills ADD COLUMN insurance_terms TEXT;
ALTER TABLE purchase_bills ADD COLUMN quality_requirements TEXT;
ALTER TABLE purchase_bills ADD COLUMN test_certificate_required INTEGER NOT NULL DEFAULT 0
    CHECK (test_certificate_required IN (0, 1));
ALTER TABLE purchase_bills ADD COLUMN approved_by TEXT;
ALTER TABLE purchase_bills ADD COLUMN approved_on TEXT
    CHECK (approved_on IS NULL OR length(approved_on) = 10);
ALTER TABLE purchase_bills ADD COLUMN source_document_id TEXT;
ALTER TABLE purchase_bills ADD COLUMN source_document_type TEXT;

DROP TRIGGER IF EXISTS purchase_bills_immutable_when_posted;

UPDATE purchase_bills SET workflow_status = CASE
    WHEN status = 'posted' THEN 'received'
    WHEN status = 'cancelled' THEN 'cancelled'
    ELSE 'draft'
END;

CREATE TRIGGER purchase_bills_immutable_when_posted
BEFORE UPDATE ON purchase_bills
WHEN OLD.status = 'posted' AND (
    NEW.status != 'cancelled'
    OR NEW.cancel_reason IS NULL
    OR length(trim(NEW.cancel_reason)) = 0
    OR NEW.cancelled_at IS NULL
    OR NEW.layout_id IS NOT OLD.layout_id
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
    OR NEW.delivery_location IS NOT OLD.delivery_location
    OR NEW.expected_delivery_date IS NOT OLD.expected_delivery_date
    OR NEW.vendor_quote_ref IS NOT OLD.vendor_quote_ref
    OR NEW.vendor_quote_date IS NOT OLD.vendor_quote_date
    OR NEW.indent_no IS NOT OLD.indent_no
    OR NEW.cost_centre IS NOT OLD.cost_centre
    OR NEW.advance_percent_bps IS NOT OLD.advance_percent_bps
    OR NEW.net_days IS NOT OLD.net_days
    OR NEW.freight_paid_by IS NOT OLD.freight_paid_by
    OR NEW.packing_terms IS NOT OLD.packing_terms
    OR NEW.insurance_terms IS NOT OLD.insurance_terms
    OR NEW.quality_requirements IS NOT OLD.quality_requirements
    OR NEW.test_certificate_required IS NOT OLD.test_certificate_required
    OR NEW.approved_by IS NOT OLD.approved_by
    OR NEW.approved_on IS NOT OLD.approved_on
    OR NEW.source_document_id IS NOT OLD.source_document_id
    OR NEW.source_document_type IS NOT OLD.source_document_type
)
BEGIN
    SELECT RAISE(ABORT, 'posted purchase bills are immutable except for governed cancellation');
END;

--------------------------------------------------------------------------------
-- 4. purchase_bill_lines: procurement extras
--------------------------------------------------------------------------------
ALTER TABLE purchase_bill_lines ADD COLUMN vendor_part_code TEXT;
ALTER TABLE purchase_bill_lines ADD COLUMN required_by_date TEXT
    CHECK (required_by_date IS NULL OR length(required_by_date) = 10);

--------------------------------------------------------------------------------
-- 5. document_links: lineage, conversion and stock ownership
--------------------------------------------------------------------------------
CREATE TABLE document_links (
    id                 TEXT PRIMARY KEY NOT NULL,
    source_doc_type    TEXT NOT NULL CHECK (source_doc_type IN (
                           'sales_invoice', 'proforma_invoice', 'quotation',
                           'delivery_challan', 'purchase_order', 'purchase_bill'
                       )),
    source_doc_id      TEXT NOT NULL,
    target_doc_type    TEXT NOT NULL CHECK (target_doc_type IN (
                           'sales_invoice', 'proforma_invoice', 'quotation',
                           'delivery_challan', 'purchase_order', 'purchase_bill',
                           'payment'
                       )),
    target_doc_id      TEXT NOT NULL,
    moved_stock        INTEGER NOT NULL DEFAULT 0 CHECK (moved_stock IN (0, 1)),
    device_id          TEXT NOT NULL,
    created_at         TEXT NOT NULL,
    UNIQUE (source_doc_type, source_doc_id, target_doc_type, target_doc_id)
) STRICT;

CREATE INDEX idx_document_links_source
    ON document_links(source_doc_type, source_doc_id);
CREATE INDEX idx_document_links_target
    ON document_links(target_doc_type, target_doc_id);

CREATE TABLE document_line_links (
    id               TEXT PRIMARY KEY NOT NULL,
    link_id          TEXT NOT NULL REFERENCES document_links(id),
    source_line_id   TEXT NOT NULL,
    target_line_id   TEXT NOT NULL,
    converted_qty    TEXT NOT NULL CHECK (length(trim(converted_qty)) > 0),
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    UNIQUE (link_id, source_line_id)
) STRICT;

CREATE INDEX idx_document_line_links_source ON document_line_links(source_line_id);

--------------------------------------------------------------------------------
-- 6. At-party transit location for returnable delivery challans
--------------------------------------------------------------------------------
INSERT INTO warehouses (id, name, code, address, is_default, is_active, device_id, created_at, updated_at)
SELECT 'wh-at-party', 'At Party / In Transit', 'AT-PARTY', NULL, 0, 1, 'SEED',
       '2026-12-13T00:00:00Z', '2026-12-13T00:00:00Z'
WHERE NOT EXISTS (SELECT 1 FROM warehouses WHERE id = 'wh-at-party');

--------------------------------------------------------------------------------
-- 7. stock_movements: challan movement source types (safe table rebuild)
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS stock_movements_no_update;
DROP TRIGGER IF EXISTS stock_movements_no_delete;
DROP INDEX IF EXISTS idx_stock_movements_item_wh;
DROP INDEX IF EXISTS idx_stock_movements_date;
DROP INDEX IF EXISTS idx_stock_movements_source;

CREATE TABLE stock_movements_new (
    id                          TEXT PRIMARY KEY NOT NULL,
    item_id                     TEXT NOT NULL REFERENCES items(id),
    warehouse_id                TEXT NOT NULL REFERENCES warehouses(id),
    movement_date               TEXT NOT NULL CHECK (length(movement_date) = 10),
    direction                   TEXT NOT NULL CHECK (direction IN ('in', 'out')),
    quantity_thousandths        INTEGER NOT NULL CHECK (quantity_thousandths > 0),
    source_doc_type             TEXT NOT NULL CHECK (source_doc_type IN (
                                    'opening_stock',
                                    'sales_invoice', 'sales_invoice_cancel',
                                    'credit_note', 'credit_note_cancel',
                                    'debit_note', 'debit_note_cancel',
                                    'purchase_bill', 'purchase_bill_cancel',
                                    'purchase_return', 'purchase_return_cancel',
                                    'adjustment',
                                    'production_consume',
                                    'production_output',
                                    'production_reversal',
                                    'delivery_challan', 'delivery_challan_cancel',
                                    'delivery_challan_return'
                                )),
    source_doc_id               TEXT,
    source_line_id              TEXT,
    unit_cost_paise             INTEGER NOT NULL DEFAULT 0 CHECK (unit_cost_paise >= 0),
    running_stock_thousandths   INTEGER NOT NULL,
    running_wac_paise           INTEGER NOT NULL DEFAULT 0 CHECK (running_wac_paise >= 0),
    reason                      TEXT,
    batch_no                    TEXT,
    serial_no                   TEXT,
    expiry_date                 TEXT CHECK (expiry_date IS NULL OR length(expiry_date) = 10),
    idempotency_key             TEXT UNIQUE,
    device_id                   TEXT NOT NULL,
    created_at                  TEXT NOT NULL
) STRICT;

INSERT INTO stock_movements_new (
    id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
    source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
    running_stock_thousandths, running_wac_paise, reason,
    batch_no, serial_no, expiry_date, idempotency_key, device_id, created_at
)
SELECT
    id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
    source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
    running_stock_thousandths, running_wac_paise, reason,
    batch_no, serial_no, expiry_date, idempotency_key, device_id, created_at
FROM stock_movements;

DROP TABLE stock_movements;
ALTER TABLE stock_movements_new RENAME TO stock_movements;

CREATE TRIGGER stock_movements_no_update
BEFORE UPDATE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only: UPDATE is prohibited');
END;

CREATE TRIGGER stock_movements_no_delete
BEFORE DELETE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only: DELETE is prohibited');
END;

CREATE INDEX idx_stock_movements_item_wh
    ON stock_movements(item_id, warehouse_id, created_at);

CREATE INDEX idx_stock_movements_date
    ON stock_movements(movement_date, created_at);

CREATE INDEX idx_stock_movements_source
    ON stock_movements(source_doc_type, source_doc_id)
    WHERE source_doc_id IS NOT NULL;

UPDATE app_meta SET value = '21' WHERE key = 'schema_version';
