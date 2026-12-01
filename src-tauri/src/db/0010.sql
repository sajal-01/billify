-- Migration 0010: immutable issuance-time addresses and future IRP registration storage.
-- Do not backfill from mutable business or party masters.

CREATE TABLE einvoice_address_snapshots (
    id                    TEXT PRIMARY KEY NOT NULL,
    invoice_id            TEXT NOT NULL UNIQUE REFERENCES sales_invoices(id),
    business_id           TEXT NOT NULL REFERENCES business_profile(id),
    seller_name           TEXT NOT NULL,
    seller_address_line1  TEXT,
    seller_address_line2  TEXT,
    seller_city           TEXT,
    seller_state_code     TEXT,
    seller_pincode        TEXT,
    billing_address_line1 TEXT,
    billing_address_line2 TEXT,
    billing_city          TEXT,
    billing_state_code    TEXT,
    billing_pincode       TEXT,
    shipping_address_line1 TEXT,
    shipping_address_line2 TEXT,
    shipping_city          TEXT,
    shipping_state_code    TEXT,
    shipping_pincode       TEXT,
    device_id              TEXT NOT NULL,
    created_at             TEXT NOT NULL,
    updated_at             TEXT NOT NULL
) STRICT;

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

CREATE TRIGGER einvoice_address_snapshots_no_update
BEFORE UPDATE ON einvoice_address_snapshots
BEGIN
    SELECT RAISE(ABORT, 'address snapshots are immutable');
END;

CREATE TRIGGER einvoice_address_snapshots_no_delete
BEFORE DELETE ON einvoice_address_snapshots
BEGIN
    SELECT RAISE(ABORT, 'address snapshots cannot be deleted');
END;

-- Design only: a future writer must verify the signed response and audit registration.
CREATE TABLE einvoice_registrations (
    id                TEXT PRIMARY KEY NOT NULL,
    invoice_id        TEXT NOT NULL UNIQUE REFERENCES sales_invoices(id),
    business_id       TEXT NOT NULL REFERENCES business_profile(id),
    irn               TEXT NOT NULL UNIQUE CHECK (length(trim(irn)) > 0),
    ack_no            TEXT NOT NULL CHECK (length(trim(ack_no)) > 0),
    ack_date          TEXT NOT NULL CHECK (length(trim(ack_date)) > 0),
    signed_qr         TEXT NOT NULL CHECK (length(trim(signed_qr)) > 0),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;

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

CREATE TRIGGER einvoice_registrations_no_update
BEFORE UPDATE ON einvoice_registrations
BEGIN
    SELECT RAISE(ABORT, 'registrations are immutable');
END;

CREATE TRIGGER einvoice_registrations_no_delete
BEFORE DELETE ON einvoice_registrations
BEGIN
    SELECT RAISE(ABORT, 'registrations cannot be deleted');
END;

UPDATE app_meta SET value = '10' WHERE key = 'schema_version';
