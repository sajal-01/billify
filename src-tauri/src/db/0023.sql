-- Migration 0023: partial document conversions (P11).
--
-- 1. `sales_invoices.workflow_status` gains 'partially_converted' so a
--    quotation/proforma converted in more than one step can advertise that
--    some quantity still remains. SQLite cannot widen a CHECK constraint in
--    place, so the table is rebuilt. The migration runner opens the connection
--    with `PRAGMA foreign_keys=OFF`, which makes the standard SQLite rebuild
--    sequence safe: create, copy, drop, rename. Recreating the table also
--    drops its indexes and triggers, so every one is restored below exactly as
--    shipped by 0011/0017/0021/0022.
-- 2. `purchase_bills.workflow_status` already permits 'partially_received' and
--    'closed', which is all the purchase-order side needs, so it is untouched.
-- 3. `document_links.partial_conversion` records whether a conversion left
--    quantity behind, which drives the UI's remaining-quantity display.
--
-- Foreign-key safety: child tables (sales_invoice_lines, payment_allocations,
-- e_invoice snapshots, ...) keep their textual `REFERENCES sales_invoices(id)`
-- clause. Because the rebuilt table is renamed to the same final name, those
-- clauses resolve to the new table once the rename commits. The application's
-- post-migration `PRAGMA foreign_key_check` proves it.
--
-- `legacy_alter_table` is enabled only for this migration. The modern RENAME
-- reparses triggers owned by other tables and fails while their bodies still
-- name the temporarily dropped `sales_invoices`; legacy mode skips that
-- reparse, and this table's self-reference already names the final table.

PRAGMA legacy_alter_table=ON;

--------------------------------------------------------------------------------
-- 1. Rebuild sales_invoices with the widened workflow_status CHECK
--------------------------------------------------------------------------------
CREATE TABLE sales_invoices_new (
    id                                 TEXT PRIMARY KEY NOT NULL,
    doc_type                           TEXT NOT NULL DEFAULT 'sales_invoice'
                                       CHECK (doc_type IN (
                                           'sales_invoice', 'credit_note', 'debit_note',
                                           'proforma_invoice', 'quotation', 'delivery_challan'
                                       )),
    linked_invoice_id                  TEXT REFERENCES sales_invoices(id),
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
    updated_at                         TEXT NOT NULL,
    version                            INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    layout_id                          TEXT REFERENCES print_layouts(layout_id),
    supply_type                        TEXT
                                       CHECK (supply_type IS NULL OR supply_type IN (
                                           'b2b', 'b2c', 'sez', 'export', 'deemed_export', 'nil_rated'
                                       )),
    customer_po_no                     TEXT
                                       CHECK (customer_po_no IS NULL OR length(customer_po_no) <= 30),
    customer_po_date                   TEXT
                                       CHECK (customer_po_date IS NULL OR length(customer_po_date) = 10),
    challan_ref                        TEXT,
    payment_mode                       TEXT
                                       CHECK (payment_mode IS NULL OR payment_mode IN (
                                           'cash', 'upi', 'cheque', 'neft_rtgs', 'credit'
                                       )),
    declaration_text                   TEXT,
    jurisdiction_text                  TEXT,
    cheque_note                        TEXT,
    place_of_supply_reason             TEXT,
    received_now_paise                 INTEGER NOT NULL DEFAULT 0
                                       CHECK (received_now_paise >= 0),
    workflow_status                    TEXT NOT NULL DEFAULT 'draft'
                                       CHECK (workflow_status IN (
                                           'draft', 'issued', 'sent', 'accepted', 'rejected', 'expired', 'paid', 'converted',
                                           'delivered', 'returned', 'partially_billed', 'partially_converted', 'billed', 'superseded',
                                           'cancelled', 'approved', 'closed', 'partially_received'
                                       )),
    valid_until                        TEXT
                                       CHECK (valid_until IS NULL OR length(valid_until) = 10),
    purpose                            TEXT
                                       CHECK (purpose IS NULL OR purpose IN (
                                           'advance_request', 'full_prepayment', 'export_customs', 'internal_approval',
                                           'credit_support'
                                       )),
    reference_quotation_id             TEXT,
    reference_text                     TEXT,
    advance_requested_paise            INTEGER NOT NULL DEFAULT 0
                                       CHECK (advance_requested_paise >= 0),
    advance_requested_percent_bps      INTEGER NOT NULL DEFAULT 0
                                       CHECK (advance_requested_percent_bps BETWEEN 0 AND 10000),
    advance_due_date                   TEXT
                                       CHECK (advance_due_date IS NULL OR length(advance_due_date) = 10),
    early_pay_discount_percent_bps     INTEGER NOT NULL DEFAULT 0
                                       CHECK (early_pay_discount_percent_bps BETWEEN 0 AND 10000),
    early_pay_within_days              INTEGER
                                       CHECK (early_pay_within_days IS NULL OR early_pay_within_days >= 0),
    revision                           INTEGER NOT NULL DEFAULT 0
                                       CHECK (revision >= 0),
    lock_quoted_prices                 INTEGER NOT NULL DEFAULT 0
                                       CHECK (lock_quoted_prices IN (0, 1)),
    enquiry_ref                        TEXT,
    enquiry_date                       TEXT
                                       CHECK (enquiry_date IS NULL OR length(enquiry_date) = 10),
    kind_attention                     TEXT,
    subject                            TEXT,
    project_name                       TEXT,
    delivery_time                      TEXT,
    delivery_basis                     TEXT
                                       CHECK (delivery_basis IS NULL OR delivery_basis IN (
                                           'ex_works', 'for_destination', 'freight_extra', 'other'
                                       )),
    payment_terms_text                 TEXT,
    gst_basis                          TEXT
                                       CHECK (gst_basis IS NULL OR gst_basis IN ('extra', 'inclusive')),
    warranty_text                      TEXT,
    inclusions_text                    TEXT,
    exclusions_text                    TEXT,
    challan_purpose                    TEXT
                                       CHECK (challan_purpose IS NULL OR challan_purpose IN (
                                           'supply_invoice_to_follow', 'job_work_out', 'job_work_in', 'stock_transfer',
                                           'on_approval', 'sales_return', 'other'
                                       )),
    consignee_type                     TEXT
                                       CHECK (consignee_type IS NULL OR consignee_type IN ('party', 'warehouse', 'job_worker')),
    ship_from_address                  TEXT,
    ship_to_address                    TEXT,
    reference_doc                      TEXT,
    dispatch_datetime                  TEXT,
    expected_return_date               TEXT
                                       CHECK (expected_return_date IS NULL OR length(expected_return_date) = 10),
    packages                           INTEGER
                                       CHECK (packages IS NULL OR packages >= 0),
    gross_weight                       TEXT,
    net_weight                         TEXT,
    receiver_name                      TEXT,
    receiver_ack_at                    TEXT,
    source_document_id                 TEXT,
    source_document_type               TEXT
) STRICT;

INSERT INTO sales_invoices_new SELECT * FROM sales_invoices;

DROP TABLE sales_invoices;
ALTER TABLE sales_invoices_new RENAME TO sales_invoices;

-- Recreate the indexes dropped with the old table.
CREATE UNIQUE INDEX idx_sales_invoices_doc_number
    ON sales_invoices(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL AND doc_type != 'quotation';

CREATE UNIQUE INDEX idx_sales_invoices_quotation_revision
    ON sales_invoices(financial_year_id, doc_type, doc_number, revision)
    WHERE doc_number IS NOT NULL AND doc_type = 'quotation';

CREATE INDEX idx_sales_invoices_list
    ON sales_invoices(financial_year_id, doc_date, status, party_id);

CREATE INDEX idx_sales_invoices_linked
    ON sales_invoices(linked_invoice_id)
    WHERE linked_invoice_id IS NOT NULL;

CREATE INDEX idx_sales_invoices_source
    ON sales_invoices(source_document_type, source_document_id)
    WHERE source_document_id IS NOT NULL;

-- Recreate the four triggers dropped with the old table.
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

CREATE TRIGGER sales_invoices_initial_layout
AFTER INSERT ON sales_invoices
WHEN NEW.status = 'draft' AND NEW.layout_id IS NULL
BEGIN
    UPDATE sales_invoices SET layout_id = COALESCE(
        (SELECT l.layout_id FROM parties p JOIN print_layouts l ON l.layout_id = p.default_layout_id
         WHERE p.id = NEW.party_id AND l.doc_type = NEW.doc_type),
        (SELECT l.layout_id FROM business_profile b JOIN print_layouts l ON l.layout_id = b.default_layout_id
         WHERE b.id = NEW.business_id AND l.doc_type = NEW.doc_type)
    ) WHERE id = NEW.id;
END;

CREATE TRIGGER sales_invoices_immutable_when_issued
BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'issued'
 AND (
    OLD.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
    OR (
        OLD.doc_type IN ('proforma_invoice', 'quotation', 'delivery_challan')
        AND OLD.workflow_status IN (
            'paid', 'converted', 'rejected', 'expired', 'cancelled',
            'billed', 'superseded'
        )
    )
 )
 AND (
    (
        NEW.status != 'cancelled'
        AND (
            NEW.layout_id IS NOT OLD.layout_id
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
    )
    OR (
        NEW.status = 'cancelled'
        AND (
            NEW.cancel_reason IS NULL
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
    )
 )
BEGIN
    SELECT RAISE(ABORT, 'issued invoices are immutable except for governed cancellation');
END;

--------------------------------------------------------------------------------
-- 2. document_links: partial-conversion flag
--------------------------------------------------------------------------------
ALTER TABLE document_links ADD COLUMN partial_conversion INTEGER NOT NULL DEFAULT 0
    CHECK (partial_conversion IN (0, 1));

-- Remaining-quantity display and "what is still open" queries scan partial
-- links by source.
CREATE INDEX idx_document_links_partial
    ON document_links(source_doc_type, source_doc_id)
    WHERE partial_conversion = 1;

PRAGMA legacy_alter_table=OFF;

UPDATE app_meta SET value = '23' WHERE key = 'schema_version';
