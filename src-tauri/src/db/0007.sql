-- Migration 0007: Inventory & Stock Ledger (append-only stock_movements, warehouses,
-- optional batch/serial/expiry flags per item, and negative stock policy setting).

--------------------------------------------------------------------------------
-- warehouses: single default seeded, structure ready for multi-location support
--------------------------------------------------------------------------------
CREATE TABLE warehouses (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0),
    code        TEXT NOT NULL UNIQUE CHECK (length(trim(code)) > 0),
    address     TEXT,
    is_default  INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    deleted_at  TEXT,
    device_id   TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_warehouses_single_default
    ON warehouses(is_default)
    WHERE is_default = 1 AND is_active = 1;

INSERT INTO warehouses (
    id, name, code, address, is_default, is_active, device_id, created_at, updated_at
) VALUES (
    'wh-main', 'Main Warehouse', 'MAIN', NULL, 1, 1, 'SEED',
    '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'
);

CREATE TRIGGER warehouses_no_delete
BEFORE DELETE ON warehouses
BEGIN
    SELECT RAISE(ABORT, 'warehouses cannot be hard-deleted');
END;

--------------------------------------------------------------------------------
-- Optional batch / serial / expiry tracking flags on items
-- Negative stock policy on business_profile ('block' | 'warn' | 'allow')
--------------------------------------------------------------------------------
ALTER TABLE items ADD COLUMN track_batch INTEGER NOT NULL DEFAULT 0 CHECK (track_batch IN (0, 1));
ALTER TABLE items ADD COLUMN track_serial INTEGER NOT NULL DEFAULT 0 CHECK (track_serial IN (0, 1));
ALTER TABLE items ADD COLUMN has_expiry INTEGER NOT NULL DEFAULT 0 CHECK (has_expiry IN (0, 1));

ALTER TABLE business_profile ADD COLUMN negative_stock_policy TEXT NOT NULL DEFAULT 'warn'
    CHECK (negative_stock_policy IN ('block', 'warn', 'allow'));

--------------------------------------------------------------------------------
-- stock_movements: append-only inventory movement ledger
-- Quantities in integer thousandths (3 decimal places); costs in integer paise.
--------------------------------------------------------------------------------
CREATE TABLE stock_movements (
    id                          TEXT PRIMARY KEY NOT NULL,
    item_id                     TEXT NOT NULL REFERENCES items(id),
    warehouse_id                TEXT NOT NULL REFERENCES warehouses(id),
    movement_date               TEXT NOT NULL CHECK (length(movement_date) = 10),
    direction                   TEXT NOT NULL CHECK (direction IN ('in', 'out')),
    quantity_thousandths        INTEGER NOT NULL CHECK (quantity_thousandths > 0),
    source_doc_type             TEXT NOT NULL CHECK (source_doc_type IN (
                                    'opening_stock',
                                    'sales_invoice', 'sales_invoice_cancel',
                                    'credit_note', 'credit_note_cancel',
                                    'debit_note', 'debit_note_cancel',
                                    'purchase_bill', 'purchase_bill_cancel',
                                    'purchase_return', 'purchase_return_cancel',
                                    'adjustment'
                                )),
    source_doc_id               TEXT,
    source_line_id              TEXT,
    unit_cost_paise             INTEGER NOT NULL DEFAULT 0 CHECK (unit_cost_paise >= 0),
    running_stock_thousandths   INTEGER NOT NULL,
    running_wac_paise           INTEGER NOT NULL DEFAULT 0 CHECK (running_wac_paise >= 0),
    reason                      TEXT,
    batch_no                    TEXT,
    serial_no                   TEXT,
    expiry_date                 TEXT CHECK (expiry_date IS NULL OR length(expiry_date) = 10),
    idempotency_key             TEXT UNIQUE,
    device_id                   TEXT NOT NULL,
    created_at                  TEXT NOT NULL
) STRICT;

CREATE TRIGGER stock_movements_no_update
BEFORE UPDATE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only: UPDATE is prohibited');
END;

CREATE TRIGGER stock_movements_no_delete
BEFORE DELETE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only: DELETE is prohibited');
END;

CREATE INDEX idx_stock_movements_item_wh
    ON stock_movements(item_id, warehouse_id, created_at);

CREATE INDEX idx_stock_movements_date
    ON stock_movements(movement_date, created_at);

CREATE INDEX idx_stock_movements_source
    ON stock_movements(source_doc_type, source_doc_id)
    WHERE source_doc_id IS NOT NULL;

--------------------------------------------------------------------------------
-- Update schema_version metadata
--------------------------------------------------------------------------------
UPDATE app_meta SET value = '7' WHERE key = 'schema_version';
