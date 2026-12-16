-- Migration 0029: batch, expiry, serial and warranty tracking (B05).
--
-- Adds:
--   1. A batch master per item + godown with mfg / expiry dates and an MRP.
--   2. A serial register with warranty dates and an in-stock status.
--   3. Batch / serial / expiry columns on purchase lines, transfer lines and
--      production orders so goods receipt, transfer and production can record
--      which batch and serial moved.
--   4. The expired-batch policy setting.
--
-- Batch and serial balances are never stored here: they are derived from the
-- append-only stock_movements ledger, so a new trigger surface cannot drift.

--------------------------------------------------------------------------------
-- 1. Batch master. One row per item, godown and batch number. Never deleted.
--------------------------------------------------------------------------------
CREATE TABLE item_batches (
    id            TEXT PRIMARY KEY NOT NULL,
    item_id       TEXT NOT NULL REFERENCES items(id),
    warehouse_id  TEXT NOT NULL REFERENCES warehouses(id),
    batch_no      TEXT NOT NULL CHECK (length(trim(batch_no)) > 0 AND length(batch_no) <= 64),
    mfg_date      TEXT CHECK (mfg_date IS NULL OR length(mfg_date) = 10),
    expiry_date   TEXT CHECK (expiry_date IS NULL OR length(expiry_date) = 10),
    mrp_paise     INTEGER NOT NULL DEFAULT 0 CHECK (mrp_paise >= 0),
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id     TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    UNIQUE (item_id, warehouse_id, batch_no),
    CHECK (mfg_date IS NULL OR expiry_date IS NULL OR expiry_date >= mfg_date)
) STRICT;

CREATE INDEX idx_item_batches_item ON item_batches(item_id, warehouse_id);
CREATE INDEX idx_item_batches_expiry ON item_batches(expiry_date)
    WHERE expiry_date IS NOT NULL AND is_active = 1;

CREATE TRIGGER item_batches_no_delete
BEFORE DELETE ON item_batches
BEGIN
    SELECT RAISE(ABORT, 'batches cannot be hard-deleted; deactivate instead');
END;

CREATE TRIGGER item_batches_immutable_identity
BEFORE UPDATE OF item_id, warehouse_id, batch_no ON item_batches
WHEN OLD.item_id <> NEW.item_id
  OR OLD.warehouse_id <> NEW.warehouse_id
  OR OLD.batch_no <> NEW.batch_no
BEGIN
    SELECT RAISE(ABORT, 'a batch keeps its item, godown and batch number');
END;

--------------------------------------------------------------------------------
-- 2. Serial register. A serial is in stock at most once, enforced twice: the
--    status column plus a partial unique index on in-stock rows.
--------------------------------------------------------------------------------
CREATE TABLE item_serials (
    id                   TEXT PRIMARY KEY NOT NULL,
    item_id              TEXT NOT NULL REFERENCES items(id),
    serial_no            TEXT NOT NULL CHECK (length(trim(serial_no)) > 0 AND length(serial_no) <= 96),
    warehouse_id         TEXT NOT NULL REFERENCES warehouses(id),
    status               TEXT NOT NULL DEFAULT 'in_stock'
                         CHECK (status IN ('in_stock', 'issued', 'returned')),
    warranty_start_date  TEXT CHECK (warranty_start_date IS NULL OR length(warranty_start_date) = 10),
    warranty_end_date    TEXT CHECK (warranty_end_date IS NULL OR length(warranty_end_date) = 10),
    warranty_notes       TEXT,
    device_id            TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL,
    UNIQUE (item_id, serial_no),
    CHECK (warranty_start_date IS NULL OR warranty_end_date IS NULL
           OR warranty_end_date >= warranty_start_date)
) STRICT;

CREATE UNIQUE INDEX idx_item_serials_in_stock
    ON item_serials(item_id, serial_no)
    WHERE status = 'in_stock';

CREATE INDEX idx_item_serials_item ON item_serials(item_id, status);
CREATE INDEX idx_item_serials_warranty ON item_serials(warranty_end_date)
    WHERE warranty_end_date IS NOT NULL;

CREATE TRIGGER item_serials_no_delete
BEFORE DELETE ON item_serials
BEGIN
    SELECT RAISE(ABORT, 'serials cannot be hard-deleted');
END;

CREATE TRIGGER item_serials_immutable_identity
BEFORE UPDATE OF item_id, serial_no ON item_serials
WHEN OLD.item_id <> NEW.item_id OR OLD.serial_no <> NEW.serial_no
BEGIN
    SELECT RAISE(ABORT, 'a serial keeps its item and serial number');
END;

--------------------------------------------------------------------------------
-- 3. Batch / serial / expiry on receipt, transfer and production.
--------------------------------------------------------------------------------
ALTER TABLE purchase_bill_lines ADD COLUMN batch_no TEXT;
ALTER TABLE purchase_bill_lines ADD COLUMN serial_no TEXT;
ALTER TABLE purchase_bill_lines ADD COLUMN expiry_date TEXT
    CHECK (expiry_date IS NULL OR length(expiry_date) = 10);

ALTER TABLE stock_transfer_lines ADD COLUMN batch_no TEXT;
ALTER TABLE stock_transfer_lines ADD COLUMN expiry_date TEXT
    CHECK (expiry_date IS NULL OR length(expiry_date) = 10);

ALTER TABLE production_order_components ADD COLUMN batch_no TEXT;
ALTER TABLE production_order_components ADD COLUMN expiry_date TEXT
    CHECK (expiry_date IS NULL OR length(expiry_date) = 10);

ALTER TABLE production_orders ADD COLUMN finished_batch_no TEXT;
ALTER TABLE production_orders ADD COLUMN finished_expiry_date TEXT
    CHECK (finished_expiry_date IS NULL OR length(finished_expiry_date) = 10);

--------------------------------------------------------------------------------
-- 4. Expired-batch policy: block the movement, warn, or allow it silently.
--------------------------------------------------------------------------------
ALTER TABLE business_profile
    ADD COLUMN expired_batch_policy TEXT NOT NULL DEFAULT 'warn'
    CHECK (expired_batch_policy IN ('block', 'warn', 'allow'));

UPDATE app_meta SET value = '29' WHERE key = 'schema_version';
