-- Migration 0018: statutory sales-invoice fields for P03.
-- Adds supply classification, customer PO / challan references, payment
-- instructions, printed declarations and the optional receipt-on-issue amount.
-- Recreates the issued-invoice immutability trigger so every new column is
-- protected as part of the issued snapshot.

ALTER TABLE sales_invoices
    ADD COLUMN supply_type TEXT
    CHECK (supply_type IS NULL OR supply_type IN (
        'b2b', 'b2c', 'sez', 'export', 'deemed_export', 'nil_rated'
    ));
ALTER TABLE sales_invoices
    ADD COLUMN customer_po_no TEXT
    CHECK (customer_po_no IS NULL OR length(customer_po_no) <= 30);
ALTER TABLE sales_invoices
    ADD COLUMN customer_po_date TEXT
    CHECK (customer_po_date IS NULL OR length(customer_po_date) = 10);
ALTER TABLE sales_invoices ADD COLUMN challan_ref TEXT;
ALTER TABLE sales_invoices
    ADD COLUMN payment_mode TEXT
    CHECK (payment_mode IS NULL OR payment_mode IN (
        'cash', 'upi', 'cheque', 'neft_rtgs', 'credit'
    ));
ALTER TABLE sales_invoices ADD COLUMN declaration_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN jurisdiction_text TEXT;
ALTER TABLE sales_invoices ADD COLUMN cheque_note TEXT;
ALTER TABLE sales_invoices ADD COLUMN place_of_supply_reason TEXT;
ALTER TABLE sales_invoices
    ADD COLUMN received_now_paise INTEGER NOT NULL DEFAULT 0
    CHECK (received_now_paise >= 0);

-- Preserve the tax driver for historical rows without inventing a new one.
-- The 0017 immutability trigger must be dropped first: issued rows are part of
-- the backfill and the trigger would reject any change, including this one.
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_issued;

UPDATE sales_invoices
SET supply_type = CASE buyer_type
    WHEN 'registered' THEN 'b2b'
    WHEN 'unregistered' THEN 'b2c'
    WHEN 'export_with_payment' THEN 'export'
    WHEN 'export_without_payment' THEN 'export'
    WHEN 'sez_with_payment' THEN 'sez'
    WHEN 'sez_without_payment' THEN 'sez'
    ELSE NULL
END
WHERE supply_type IS NULL;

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
)
BEGIN
    SELECT RAISE(ABORT, 'issued invoices are immutable except for governed cancellation');
END;

UPDATE app_meta SET value = '18' WHERE key = 'schema_version';
