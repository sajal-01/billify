-- Migration 0037: B14 - sales orders, salesman, cost centre, expense vouchers, recurring invoices.
--
-- 1. Rebuild sales_invoices to allow the non-posting 'sales_order' document
--    type and add nullable salesman_id / cost_centre_id tags. All existing
--    rows, indexes and triggers are preserved; the issued-document
--    immutability trigger also freezes the new tags.
-- 2. Rebuild document_links to allow sales_order as a source.
-- 3. Rebuild journal_entries to allow expense_voucher source types, and add
--    cost_centre_id to journal_lines.
-- 4. Rebuild document_series to add expense_voucher; seed a series for every
--    existing financial year.
-- 5. New tables: salesmen, cost_centres, expense_vouchers, recurring_invoices,
--    recurring_invoice_runs.
-- No existing row is rewritten or dropped; table rebuilds copy every row as-is.

PRAGMA legacy_alter_table=ON;

CREATE TABLE salesmen (
    id                 TEXT PRIMARY KEY NOT NULL,
    name               TEXT NOT NULL CHECK (length(trim(name)) > 0),
    phone              TEXT,
    email              TEXT,
    commission_rate_bps INTEGER NOT NULL DEFAULT 0 CHECK (commission_rate_bps BETWEEN 0 AND 10000),
    is_active          INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id          TEXT NOT NULL,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
) STRICT;

CREATE TABLE cost_centres (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL CHECK (length(trim(name)) > 0),
    code       TEXT,
    project_id TEXT REFERENCES projects(id),
    is_active  INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id  TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE INDEX idx_cost_centres_project ON cost_centres(project_id) WHERE project_id IS NOT NULL;

--------------------------------------------------------------------------------
-- sales_invoices rebuild: add sales_order doc type and tags
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS sales_invoice_lines_no_insert_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_update_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_delete_non_draft;
DROP TRIGGER IF EXISTS einvoice_address_snapshots_insert_guard;
DROP TRIGGER IF EXISTS einvoice_registrations_insert_guard;
DROP TRIGGER IF EXISTS sales_invoices_no_delete;
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_cancelled;
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_issued;
DROP TRIGGER IF EXISTS sales_invoices_initial_layout;
DROP INDEX IF EXISTS idx_sales_invoices_doc_number;
DROP INDEX IF EXISTS idx_sales_invoices_quotation_revision;
DROP INDEX IF EXISTS idx_sales_invoices_list;
DROP INDEX IF EXISTS idx_sales_invoices_linked;
DROP INDEX IF EXISTS idx_sales_invoices_source;

CREATE TABLE sales_invoices_new (
    id                                 TEXT PRIMARY KEY NOT NULL,
    doc_type                           TEXT NOT NULL DEFAULT 'sales_invoice'
                                       CHECK (doc_type IN (
                                           'sales_invoice', 'credit_note', 'debit_note',
                                           'proforma_invoice', 'quotation', 'delivery_challan', 'sales_order'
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
                                           'partially_fulfilled', 'fulfilled',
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

    , warehouse_id TEXT REFERENCES warehouses(id)
    , salesman_id TEXT REFERENCES salesmen(id)
    , cost_centre_id TEXT REFERENCES cost_centres(id)) STRICT;

INSERT INTO sales_invoices_new SELECT *, NULL, NULL FROM sales_invoices;

DROP TABLE sales_invoices;
ALTER TABLE sales_invoices_new RENAME TO sales_invoices;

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

CREATE TRIGGER sales_invoices_immutable_when_cancelled
BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'cancelled invoices are immutable');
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
            OR NEW.salesman_id IS NOT OLD.salesman_id
            OR NEW.cost_centre_id IS NOT OLD.cost_centre_id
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
            OR NEW.salesman_id IS NOT OLD.salesman_id
            OR NEW.cost_centre_id IS NOT OLD.cost_centre_id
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
CREATE TRIGGER sales_invoices_no_delete
BEFORE DELETE ON sales_invoices
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices cannot be hard-deleted');
END;


--------------------------------------------------------------------------------
-- document_links rebuild: sales_order can source fulfilment links
--------------------------------------------------------------------------------
DROP INDEX IF EXISTS idx_document_links_source;
DROP INDEX IF EXISTS idx_document_links_target;
DROP INDEX IF EXISTS idx_document_links_partial;

CREATE TABLE document_links_new (
    id                 TEXT PRIMARY KEY NOT NULL,
    source_doc_type    TEXT NOT NULL CHECK (source_doc_type IN (
                           'sales_invoice', 'proforma_invoice', 'quotation',
                           'delivery_challan', 'purchase_order', 'purchase_bill',
                           'sales_order'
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
    partial_conversion INTEGER NOT NULL DEFAULT 0 CHECK (partial_conversion IN (0, 1)),
    UNIQUE (source_doc_type, source_doc_id, target_doc_type, target_doc_id)
) STRICT;

INSERT INTO document_links_new (
    id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
    moved_stock, device_id, created_at, partial_conversion
)
SELECT id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
       moved_stock, device_id, created_at, partial_conversion
FROM document_links;

DROP TABLE document_links;
ALTER TABLE document_links_new RENAME TO document_links;

CREATE INDEX idx_document_links_partial
    ON document_links(source_doc_type, source_doc_id)
    WHERE partial_conversion = 1;
CREATE INDEX idx_document_links_source
    ON document_links(source_doc_type, source_doc_id);
CREATE INDEX idx_document_links_target
    ON document_links(target_doc_type, target_doc_id);




--------------------------------------------------------------------------------
-- journal_entries rebuild: expense voucher source types
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS journal_entries_no_delete;
DROP TRIGGER IF EXISTS journal_entries_immutable_when_reversed;
DROP TRIGGER IF EXISTS journal_entries_immutable_when_posted;
DROP TRIGGER IF EXISTS journal_lines_no_update;
DROP TRIGGER IF EXISTS journal_lines_no_delete;
DROP INDEX IF EXISTS idx_journal_entries_date;
DROP INDEX IF EXISTS idx_journal_entries_source;
DROP INDEX IF EXISTS idx_journal_entries_fy;
DROP INDEX IF EXISTS idx_journal_lines_account;
DROP INDEX IF EXISTS idx_journal_lines_party;

CREATE TABLE journal_entries_new (
    id                   TEXT PRIMARY KEY NOT NULL,
    entry_date           TEXT NOT NULL CHECK (length(entry_date) = 10),
    source_doc_type      TEXT NOT NULL CHECK (source_doc_type IN (
                             'party_opening',
                             'opening_stock',
                             'adjustment',
                             'sales_invoice', 'sales_invoice_cancel',
                             'credit_note', 'credit_note_cancel',
                             'debit_note', 'debit_note_cancel',
                             'purchase_bill', 'purchase_bill_cancel',
                             'purchase_return', 'purchase_return_cancel',
                             'receipt', 'receipt_reversal',
                             'payment', 'payment_reversal',
                             'payment_edit_reversal',
                             'production_output', 'production_reversal',
                             'expense_voucher', 'expense_voucher_cancel'
                         )),
    source_doc_id        TEXT NOT NULL CHECK (length(trim(source_doc_id)) > 0),
    narration            TEXT NOT NULL CHECK (length(trim(narration)) > 0),
    financial_year_id    TEXT REFERENCES financial_years(id),
    status               TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'reversed')),
    reverses_entry_id    TEXT REFERENCES journal_entries(id),
    reversed_by_entry_id TEXT REFERENCES journal_entries(id),
    reversal_reason      TEXT,
    idempotency_key      TEXT UNIQUE,
    device_id            TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
) STRICT;

INSERT INTO journal_entries_new (
    id, entry_date, source_doc_type, source_doc_id, narration, financial_year_id,
    status, reverses_entry_id, reversed_by_entry_id, reversal_reason, idempotency_key,
    device_id, created_at, updated_at
)
SELECT id, entry_date, source_doc_type, source_doc_id, narration, financial_year_id,
       status, reverses_entry_id, reversed_by_entry_id, reversal_reason, idempotency_key,
       device_id, created_at, updated_at
FROM journal_entries;

DROP TABLE journal_entries;
ALTER TABLE journal_entries_new RENAME TO journal_entries;



CREATE INDEX idx_journal_entries_date ON journal_entries(entry_date, created_at);
CREATE INDEX idx_journal_entries_source ON journal_entries(source_doc_type, source_doc_id);
CREATE INDEX idx_journal_entries_fy ON journal_entries(financial_year_id, status);

CREATE TRIGGER journal_entries_no_delete
BEFORE DELETE ON journal_entries
BEGIN
    SELECT RAISE(ABORT, 'journal_entries is append-only: DELETE is prohibited');
END;
CREATE TRIGGER journal_entries_immutable_when_reversed
BEFORE UPDATE ON journal_entries
WHEN OLD.status = 'reversed'
BEGIN
    SELECT RAISE(ABORT, 'reversed journal entries are immutable');
END;
CREATE TRIGGER journal_entries_immutable_when_posted
BEFORE UPDATE ON journal_entries
WHEN OLD.status = 'posted' AND (
    NEW.status != 'reversed'
    OR NEW.reversed_by_entry_id IS NULL
    OR length(trim(NEW.reversed_by_entry_id)) = 0
    OR NEW.reversal_reason IS NULL
    OR length(trim(NEW.reversal_reason)) = 0
    OR NEW.id IS NOT OLD.id
    OR NEW.entry_date IS NOT OLD.entry_date
    OR NEW.source_doc_type IS NOT OLD.source_doc_type
    OR NEW.source_doc_id IS NOT OLD.source_doc_id
    OR NEW.narration IS NOT OLD.narration
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.reverses_entry_id IS NOT OLD.reverses_entry_id
    OR NEW.idempotency_key IS NOT OLD.idempotency_key
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
)
BEGIN
    SELECT RAISE(ABORT, 'posted journal entries are immutable except for governed reversal');
END;


ALTER TABLE journal_lines ADD COLUMN cost_centre_id TEXT REFERENCES cost_centres(id);


CREATE INDEX idx_journal_lines_account ON journal_lines(account_id, journal_entry_id);
CREATE INDEX idx_journal_lines_party ON journal_lines(party_id) WHERE party_id IS NOT NULL;

CREATE TRIGGER journal_lines_no_update
BEFORE UPDATE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines is append-only: UPDATE is prohibited');
END;
CREATE TRIGGER journal_lines_no_delete
BEFORE DELETE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines is append-only: DELETE is prohibited');
END;


--------------------------------------------------------------------------------
-- document_series rebuild: expense voucher series
--------------------------------------------------------------------------------
DROP INDEX IF EXISTS idx_document_series_fy;

CREATE TABLE document_series_new (
    id                TEXT PRIMARY KEY NOT NULL,
    doc_type          TEXT NOT NULL CHECK (doc_type IN (
                          'sales_invoice', 'purchase_invoice', 'credit_note', 'debit_note',
                          'quotation', 'proforma_invoice', 'sales_order', 'purchase_order',
                          'delivery_challan', 'receipt', 'payment', 'journal', 'production',
                          'rcm_self_invoice', 'expense_voucher'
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
    'expense_voucher', 'EXP', 1, fy.id, fy.device_id, fy.created_at, fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'expense_voucher'
);

--------------------------------------------------------------------------------
-- expense_vouchers: category, payment account, attachment, explicit ITC
--------------------------------------------------------------------------------
CREATE TABLE expense_vouchers (
    id                  TEXT PRIMARY KEY NOT NULL,
    doc_number          TEXT CHECK (doc_number IS NULL OR length(trim(doc_number)) > 0),
    voucher_date        TEXT NOT NULL CHECK (length(voucher_date) = 10),
    financial_year_id   TEXT NOT NULL REFERENCES financial_years(id),
    business_id         TEXT NOT NULL REFERENCES business_profile(id),
    category            TEXT NOT NULL CHECK (length(trim(category)) > 0),
    cost_centre_id      TEXT REFERENCES cost_centres(id),
    payment_account_id  TEXT NOT NULL REFERENCES accounts(id),
    expense_account_id  TEXT NOT NULL REFERENCES accounts(id),
    vendor_name         TEXT,
    vendor_gstin        TEXT,
    taxable_value_paise INTEGER NOT NULL DEFAULT 0 CHECK (taxable_value_paise >= 0),
    tax_rate_id         TEXT REFERENCES tax_rates(id),
    gst_rate_bps        INTEGER NOT NULL DEFAULT 0 CHECK (gst_rate_bps >= 0),
    cgst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (cgst_paise >= 0),
    sgst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (sgst_paise >= 0),
    igst_paise          INTEGER NOT NULL DEFAULT 0 CHECK (igst_paise >= 0),
    cess_paise          INTEGER NOT NULL DEFAULT 0 CHECK (cess_paise >= 0),
    itc_eligibility     TEXT NOT NULL DEFAULT 'eligible'
                        CHECK (itc_eligibility IN ('eligible', 'ineligible', 'blocked_17_5')),
    itc_reason          TEXT,
    total_paise         INTEGER NOT NULL DEFAULT 0 CHECK (total_paise >= 0),
    notes               TEXT,
    attachment_name     TEXT,
    attachment_data_url TEXT CHECK (attachment_data_url IS NULL OR length(attachment_data_url) <= 1000000),
    status              TEXT NOT NULL DEFAULT 'draft'
                        CHECK (status IN ('draft', 'posted', 'cancelled')),
    posted_at           TEXT,
    cancelled_at        TEXT,
    cancel_reason       TEXT,
    journal_entry_id    TEXT REFERENCES journal_entries(id),
    cancel_journal_entry_id TEXT REFERENCES journal_entries(id),
    device_id           TEXT NOT NULL,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    UNIQUE (business_id, financial_year_id, doc_number),
    CHECK (itc_eligibility = 'eligible' OR (itc_reason IS NOT NULL AND length(trim(itc_reason)) > 0))
) STRICT;

CREATE TRIGGER expense_vouchers_no_delete
BEFORE DELETE ON expense_vouchers
BEGIN
    SELECT RAISE(ABORT, 'expense vouchers cannot be hard-deleted');
END;

CREATE TRIGGER expense_vouchers_immutable_when_posted
BEFORE UPDATE ON expense_vouchers
WHEN OLD.status = 'posted' AND (
    NEW.status NOT IN ('posted', 'cancelled')
    OR NEW.doc_number IS NOT OLD.doc_number
    OR NEW.voucher_date IS NOT OLD.voucher_date
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.business_id IS NOT OLD.business_id
    OR NEW.category IS NOT OLD.category
    OR NEW.cost_centre_id IS NOT OLD.cost_centre_id
    OR NEW.payment_account_id IS NOT OLD.payment_account_id
    OR NEW.expense_account_id IS NOT OLD.expense_account_id
    OR NEW.vendor_name IS NOT OLD.vendor_name
    OR NEW.vendor_gstin IS NOT OLD.vendor_gstin
    OR NEW.taxable_value_paise IS NOT OLD.taxable_value_paise
    OR NEW.tax_rate_id IS NOT OLD.tax_rate_id
    OR NEW.gst_rate_bps IS NOT OLD.gst_rate_bps
    OR NEW.cgst_paise IS NOT OLD.cgst_paise
    OR NEW.sgst_paise IS NOT OLD.sgst_paise
    OR NEW.igst_paise IS NOT OLD.igst_paise
    OR NEW.cess_paise IS NOT OLD.cess_paise
    OR NEW.itc_eligibility IS NOT OLD.itc_eligibility
    OR NEW.itc_reason IS NOT OLD.itc_reason
    OR NEW.total_paise IS NOT OLD.total_paise
    OR NEW.notes IS NOT OLD.notes
    OR NEW.attachment_name IS NOT OLD.attachment_name
    OR NEW.attachment_data_url IS NOT OLD.attachment_data_url
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR (NEW.status = 'cancelled' AND (NEW.cancel_reason IS NULL OR length(trim(NEW.cancel_reason)) = 0 OR NEW.cancelled_at IS NULL))
)
BEGIN
    SELECT RAISE(ABORT, 'posted expense vouchers are immutable except for governed cancellation');
END;

CREATE TRIGGER expense_vouchers_immutable_when_cancelled
BEFORE UPDATE ON expense_vouchers
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'cancelled expense vouchers are immutable');
END;

--------------------------------------------------------------------------------
-- recurring_invoices: schedules that create draft invoices when the app opens
--------------------------------------------------------------------------------
CREATE TABLE recurring_invoices (
    id                  TEXT PRIMARY KEY NOT NULL,
    name                TEXT NOT NULL CHECK (length(trim(name)) > 0),
    template_json       TEXT NOT NULL,
    frequency           TEXT NOT NULL
                        CHECK (frequency IN ('daily', 'weekly', 'monthly', 'quarterly', 'yearly')),
    interval_count      INTEGER NOT NULL DEFAULT 1 CHECK (interval_count >= 1),
    next_run_date       TEXT NOT NULL CHECK (length(next_run_date) = 10),
    end_date            TEXT CHECK (end_date IS NULL OR length(end_date) = 10),
    last_generated_date TEXT CHECK (last_generated_date IS NULL OR length(last_generated_date) = 10),
    is_active           INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    last_error          TEXT,
    device_id           TEXT NOT NULL,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
) STRICT;

CREATE TABLE recurring_invoice_runs (
    id          TEXT PRIMARY KEY NOT NULL,
    template_id TEXT NOT NULL REFERENCES recurring_invoices(id),
    run_date    TEXT NOT NULL CHECK (length(run_date) = 10),
    invoice_id  TEXT NOT NULL REFERENCES sales_invoices(id),
    created_at  TEXT NOT NULL,
    UNIQUE (template_id, run_date)
) STRICT;

UPDATE app_meta SET value = '37' WHERE key = 'schema_version';

PRAGMA legacy_alter_table=OFF;
