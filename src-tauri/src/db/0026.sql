-- Migration 0026: IRN import, portal cancellation, and the 10-crore
-- reporting-limit setting.

--------------------------------------------------------------------------------
-- 1. 30-day reporting-limit setting.
--------------------------------------------------------------------------------
ALTER TABLE business_profile
    ADD COLUMN turnover_10cr_or_more INTEGER NOT NULL DEFAULT 0
    CHECK (turnover_10cr_or_more IN (0, 1));

--------------------------------------------------------------------------------
-- 2. IRP response evidence on the immutable registration.
-- Existing rows keep the safe default and remain readable.
--------------------------------------------------------------------------------
ALTER TABLE einvoice_registrations ADD COLUMN doc_type TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN irp_doc_type TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN doc_number TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN doc_date TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN financial_year_id TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN supplier_gstin TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN buyer_gstin TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN portal_status TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN jwt_kid TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN verification_status TEXT NOT NULL
    DEFAULT 'unverified_no_key'
    CHECK (verification_status IN ('verified', 'unverified_no_key', 'invalid'));
ALTER TABLE einvoice_registrations ADD COLUMN response_sha256 TEXT;
ALTER TABLE einvoice_registrations ADD COLUMN imported_at TEXT;

--------------------------------------------------------------------------------
-- 3. Portal cancellation is a separate append-only fact. It must never update
-- the registration or the issued invoice row.
--------------------------------------------------------------------------------
CREATE TABLE einvoice_portal_cancellations (
    id               TEXT PRIMARY KEY NOT NULL,
    invoice_id       TEXT NOT NULL UNIQUE REFERENCES sales_invoices(id),
    registration_id  TEXT NOT NULL UNIQUE REFERENCES einvoice_registrations(id),
    business_id      TEXT NOT NULL REFERENCES business_profile(id),
    irn              TEXT NOT NULL CHECK (length(trim(irn)) > 0),
    cancelled_at     TEXT NOT NULL CHECK (length(trim(cancelled_at)) > 0),
    reason_code      TEXT NOT NULL CHECK (reason_code IN ('1', '2', '3', '4')),
    remarks          TEXT,
    reference        TEXT,
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
) STRICT;

CREATE TRIGGER einvoice_portal_cancellations_insert_guard
BEFORE INSERT ON einvoice_portal_cancellations
BEGIN
    SELECT RAISE(ABORT, 'cancellation must match an issued invoice registration in the same business')
    WHERE NOT EXISTS (
        SELECT 1
        FROM einvoice_registrations r
        JOIN sales_invoices i ON i.id = r.invoice_id AND i.business_id = r.business_id
        WHERE r.id = NEW.registration_id
          AND r.invoice_id = NEW.invoice_id
          AND r.business_id = NEW.business_id
          AND r.irn = NEW.irn
          AND i.status IN ('issued', 'cancelled')
    );
    SELECT RAISE(ABORT, 'cancellations cannot be replaced')
    WHERE EXISTS (
        SELECT 1 FROM einvoice_portal_cancellations
        WHERE id = NEW.id OR invoice_id = NEW.invoice_id OR registration_id = NEW.registration_id
    );
END;

CREATE TRIGGER einvoice_portal_cancellations_no_update
BEFORE UPDATE ON einvoice_portal_cancellations
BEGIN
    SELECT RAISE(ABORT, 'portal cancellations are immutable');
END;

CREATE TRIGGER einvoice_portal_cancellations_no_delete
BEFORE DELETE ON einvoice_portal_cancellations
BEGIN
    SELECT RAISE(ABORT, 'portal cancellations cannot be deleted');
END;

UPDATE app_meta SET value = '26' WHERE key = 'schema_version';
