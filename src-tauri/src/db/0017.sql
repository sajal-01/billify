-- Stable print IDs are independent of accounting document types.
CREATE TABLE print_layouts (
    layout_id TEXT PRIMARY KEY NOT NULL,
    template_id TEXT NOT NULL UNIQUE,
    doc_type TEXT NOT NULL
) STRICT;
INSERT INTO print_layouts VALUES
    ('LAY-TGB', 'tax_gst_bill', 'sales_invoice'),
    ('LAY-TIF', 'tax_invoice_format', 'sales_invoice'),
    ('LAY-CLS', 'classic', 'sales_invoice'),
    ('LAY-MBL', 'modern_blue', 'sales_invoice'),
    ('LAY-CWI', 'construction_work', 'sales_invoice'),
    ('LAY-PRF', 'proforma_invoice', 'proforma_invoice'),
    ('LAY-QTN', 'quotation', 'quotation'),
    ('LAY-DLC', 'delivery_challan', 'delivery_challan'),
    ('LAY-PUR', 'purchase_order', 'purchase_order');
ALTER TABLE business_profile ADD COLUMN default_layout_id TEXT REFERENCES print_layouts(layout_id);
ALTER TABLE parties ADD COLUMN default_layout_id TEXT REFERENCES print_layouts(layout_id);
ALTER TABLE sales_invoices ADD COLUMN layout_id TEXT REFERENCES print_layouts(layout_id);
ALTER TABLE purchase_bills ADD COLUMN layout_id TEXT REFERENCES print_layouts(layout_id);

-- The migration runner wraps this backfill and trigger restoration in one transaction.
DROP TRIGGER sales_invoices_immutable_when_cancelled;
DROP TRIGGER sales_invoices_immutable_when_issued;
UPDATE sales_invoices AS d SET layout_id = l.layout_id
FROM document_template_configs c JOIN print_layouts l ON l.template_id = c.template_id
WHERE c.doc_scope = 'sales' AND c.doc_id = d.id;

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
)
BEGIN
    SELECT RAISE(ABORT, 'issued invoices are immutable except for governed cancellation');
END;

DROP TRIGGER purchase_bills_immutable_when_cancelled;
DROP TRIGGER purchase_bills_immutable_when_posted;
UPDATE purchase_bills AS d SET layout_id = l.layout_id
FROM document_template_configs c JOIN print_layouts l ON l.template_id = c.template_id
WHERE c.doc_scope = 'purchase' AND c.doc_id = d.id;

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
)
BEGIN
    SELECT RAISE(ABORT, 'posted purchase bills are immutable except for governed cancellation');
END;

-- Snapshot only compatible, explicit defaults; never change historical NULLs on read.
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

-- Snapshot only compatible, explicit defaults; never change historical NULLs on read.
CREATE TRIGGER purchase_bills_initial_layout
AFTER INSERT ON purchase_bills
WHEN NEW.status = 'draft' AND NEW.layout_id IS NULL
BEGIN
    UPDATE purchase_bills SET layout_id = COALESCE(
        (SELECT l.layout_id FROM parties p JOIN print_layouts l ON l.layout_id = p.default_layout_id
         WHERE p.id = NEW.vendor_id AND l.doc_type = NEW.doc_type),
        (SELECT l.layout_id FROM business_profile b JOIN print_layouts l ON l.layout_id = b.default_layout_id
         WHERE b.id = NEW.business_id AND l.doc_type = NEW.doc_type)
    ) WHERE id = NEW.id;
END;

UPDATE app_meta SET value = '17' WHERE key = 'schema_version';
