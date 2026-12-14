-- Migration 0022: P07–P10 follow-up corrections.
--
-- 1. Prospect parties (QTN-09): quote-only parties that need no GSTIN and stay
--    out of ledgers/ageing until they appear on an issued sales invoice.
-- 2. Quotation revisions (QTN-01/02): a revision keeps the quotation number and
--    increments `revision`, so the document-number uniqueness must include the
--    revision for quotations while other document types stay unchanged.
-- 3. Issued-document immutability: posting types stay frozen, while commercial
--    (non-posting) documents may still be edited until they reach a terminal
--    commercial state (paid, converted, billed, superseded, …).

--------------------------------------------------------------------------------
-- 1. Prospect parties
--------------------------------------------------------------------------------
ALTER TABLE parties ADD COLUMN is_prospect INTEGER NOT NULL DEFAULT 0
    CHECK (is_prospect IN (0, 1));

CREATE INDEX idx_parties_prospect ON parties(is_prospect) WHERE is_prospect = 1;

--------------------------------------------------------------------------------
-- 2. Quotation revisions keep the same document number
--------------------------------------------------------------------------------
DROP INDEX IF EXISTS idx_sales_invoices_doc_number;

-- Non-quotation documents keep the original gapless uniqueness.
CREATE UNIQUE INDEX idx_sales_invoices_doc_number
    ON sales_invoices(financial_year_id, doc_type, doc_number)
    WHERE doc_number IS NOT NULL AND doc_type != 'quotation';

-- Quotations share one number across revisions; (number, revision) is unique.
CREATE UNIQUE INDEX idx_sales_invoices_quotation_revision
    ON sales_invoices(financial_year_id, doc_type, doc_number, revision)
    WHERE doc_number IS NOT NULL AND doc_type = 'quotation';

--------------------------------------------------------------------------------
-- 3. Issued-document immutability
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS sales_invoices_immutable_when_issued;

-- Posted accounting documents (invoice, credit note, debit note) are always
-- frozen once issued. Commercial documents (proforma, quotation, challan) are
-- frozen only after reaching a terminal workflow state, so they can still be
-- revised while draft/sent/accepted/delivered/partially-billed. `workflow_status`
-- remains excluded so conversions can move a paid proforma to converted.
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

-- Lineage lookups by source document are now common (challan → invoice,
-- proforma advance receipts).
CREATE INDEX idx_sales_invoices_source
    ON sales_invoices(source_document_type, source_document_id)
    WHERE source_document_id IS NOT NULL;

-- Line-level immutability follows the same rule as the header: issued
-- accounting documents stay frozen, while an open commercial document may
-- still have its draft lines rewritten.
DROP TRIGGER IF EXISTS sales_invoice_lines_no_insert_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_update_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_delete_non_draft;

CREATE TRIGGER sales_invoice_lines_no_insert_non_draft
BEFORE INSERT ON sales_invoice_lines
WHEN EXISTS (
    SELECT 1 FROM sales_invoices si
    WHERE si.id = NEW.invoice_id
      AND si.status != 'draft'
      AND NOT (
          si.status = 'issued'
          AND si.doc_type IN ('proforma_invoice', 'quotation', 'delivery_challan')
          AND si.workflow_status NOT IN (
              'paid', 'converted', 'rejected', 'expired', 'cancelled',
              'billed', 'superseded'
          )
      )
)
BEGIN
    SELECT RAISE(ABORT, 'cannot insert lines into non-draft invoice');
END;

CREATE TRIGGER sales_invoice_lines_no_update_non_draft
BEFORE UPDATE ON sales_invoice_lines
WHEN EXISTS (
    SELECT 1 FROM sales_invoices si
    WHERE si.id = OLD.invoice_id
      AND si.status != 'draft'
      AND NOT (
          si.status = 'issued'
          AND si.doc_type IN ('proforma_invoice', 'quotation', 'delivery_challan')
          AND si.workflow_status NOT IN (
              'paid', 'converted', 'rejected', 'expired', 'cancelled',
              'billed', 'superseded'
          )
      )
)
BEGIN
    SELECT RAISE(ABORT, 'cannot modify lines of non-draft invoice');
END;

CREATE TRIGGER sales_invoice_lines_no_delete_non_draft
BEFORE DELETE ON sales_invoice_lines
WHEN EXISTS (
    SELECT 1 FROM sales_invoices si
    WHERE si.id = OLD.invoice_id
      AND si.status != 'draft'
      AND NOT (
          si.status = 'issued'
          AND si.doc_type IN ('proforma_invoice', 'quotation', 'delivery_challan')
          AND si.workflow_status NOT IN (
              'paid', 'converted', 'rejected', 'expired', 'cancelled',
              'billed', 'superseded'
          )
      )
)
BEGIN
    SELECT RAISE(ABORT, 'cannot delete lines of non-draft invoice');
END;

--------------------------------------------------------------------------------
-- 3b. Posted purchase-bill immutability (same corrected predicate)
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS purchase_bills_immutable_when_posted;

-- The 0021 predicate fired on every non-cancellation update, which prevented a
-- posted purchase order from moving through its commercial workflow. Only an
-- actual change to a frozen column (or a malformed cancellation) aborts now.
CREATE TRIGGER purchase_bills_immutable_when_posted
BEFORE UPDATE ON purchase_bills
WHEN OLD.status = 'posted'
 AND (
    (
        NEW.status != 'cancelled'
        AND (
            NEW.layout_id IS NOT OLD.layout_id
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
    )
    OR (
        NEW.status = 'cancelled'
        AND (
            NEW.cancel_reason IS NULL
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
    )
 )
BEGIN
    SELECT RAISE(ABORT, 'posted purchase bills are immutable except for governed cancellation');
END;

--------------------------------------------------------------------------------
-- 4. Purchase-order over-receipt tolerance (configurable, defaults to zero)
--------------------------------------------------------------------------------
INSERT INTO app_meta(key, value) VALUES ('po.over_receipt_tolerance_qty', '0')
    ON CONFLICT(key) DO NOTHING;

UPDATE app_meta SET value = '22' WHERE key = 'schema_version';
