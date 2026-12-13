-- Migration 0019: transport and dispatch snapshot for P04.
-- Transport is stored separately from the invoice row. A draft may change it;
-- once the invoice is issued the row is frozen by the triggers below.

CREATE TABLE sales_invoice_transport (
    invoice_id               TEXT PRIMARY KEY NOT NULL REFERENCES sales_invoices(id),
    transporter_name         TEXT,
    transporter_id           TEXT,
    transport_mode           TEXT CHECK (transport_mode IS NULL OR transport_mode IN ('road', 'rail', 'air', 'ship')),
    vehicle_no               TEXT,
    vehicle_type             TEXT CHECK (vehicle_type IS NULL OR vehicle_type IN ('regular', 'over_dimensional')),
    driver_name              TEXT,
    driver_mobile            TEXT,
    transport_doc_type       TEXT CHECK (transport_doc_type IS NULL OR transport_doc_type IN ('lr', 'rr', 'awb', 'bl')),
    transport_doc_no         TEXT,
    transport_doc_date       TEXT CHECK (transport_doc_date IS NULL OR length(transport_doc_date) = 10),
    dispatch_from            TEXT,
    destination              TEXT,
    eway_bill_no             TEXT,
    eway_bill_valid_until    TEXT CHECK (eway_bill_valid_until IS NULL OR length(eway_bill_valid_until) = 10),
    supplier_ref             TEXT,
    other_ref                TEXT,
    distance_km              INTEGER CHECK (distance_km IS NULL OR (distance_km >= 1 AND distance_km <= 4000)),
    device_id                TEXT NOT NULL,
    created_at               TEXT NOT NULL,
    updated_at               TEXT NOT NULL
) STRICT;

CREATE TRIGGER sales_invoice_transport_draft_only_insert
BEFORE INSERT ON sales_invoice_transport
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'transport can only be added to a draft invoice');
END;

CREATE TRIGGER sales_invoice_transport_draft_only_update
BEFORE UPDATE ON sales_invoice_transport
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued invoice transport is immutable');
END;

CREATE TRIGGER sales_invoice_transport_draft_only_delete
BEFORE DELETE ON sales_invoice_transport
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued invoice transport is immutable');
END;

ALTER TABLE business_profile
    ADD COLUMN einvoice_applicable INTEGER NOT NULL DEFAULT 0
    CHECK (einvoice_applicable IN (0, 1));

UPDATE app_meta SET value = '19' WHERE key = 'schema_version';
