-- Migration 0042: restore issued-document immutability triggers dropped by the
-- migration 0037 table rebuilds.
--
-- Migration 0037 dropped the sales_invoice_lines non-draft line guards and the
-- e-invoice snapshot/registration insert guards before rebuilding sales_invoices
-- but did not recreate them. This migration recreates those exact triggers
-- (same predicates as migrations 0022 and 0011) without touching any data.

DROP TRIGGER IF EXISTS sales_invoice_lines_no_insert_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_update_non_draft;
DROP TRIGGER IF EXISTS sales_invoice_lines_no_delete_non_draft;
DROP TRIGGER IF EXISTS einvoice_address_snapshots_insert_guard;
DROP TRIGGER IF EXISTS einvoice_registrations_insert_guard;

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

UPDATE app_meta SET value = '42' WHERE key = 'schema_version';
