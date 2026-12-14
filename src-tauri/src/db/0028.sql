-- Migration 0028: multiple godowns and stock transfers (B04).
--
-- Adds:
--   1. Per-godown GSTIN and negative-stock policy.
--   2. A warehouse reference on sales, purchases and production orders.
--   3. A stock-transfer document with two movements per line.
--   4. The transfer source-document types on the append-only stock ledger.

--------------------------------------------------------------------------------
-- 1. Godown master attributes. A NULL policy falls back to the business policy.
--------------------------------------------------------------------------------
ALTER TABLE warehouses ADD COLUMN gstin TEXT
    CHECK (gstin IS NULL OR length(gstin) = 15);
ALTER TABLE warehouses ADD COLUMN negative_stock_policy TEXT
    CHECK (negative_stock_policy IS NULL
           OR negative_stock_policy IN ('block', 'warn', 'allow'));

--------------------------------------------------------------------------------
-- 2. Document-level godown selection. NULL keeps the current default-godown
--    behaviour, so existing documents and callers are unchanged.
--------------------------------------------------------------------------------
ALTER TABLE sales_invoices ADD COLUMN warehouse_id TEXT REFERENCES warehouses(id);
ALTER TABLE purchase_bills ADD COLUMN warehouse_id TEXT REFERENCES warehouses(id);
ALTER TABLE production_orders ADD COLUMN warehouse_id TEXT REFERENCES warehouses(id);

--------------------------------------------------------------------------------
-- 3. Stock transfer header and lines. A transfer never touches GST or the
--    ledger; it only moves quantity between two godowns.
--------------------------------------------------------------------------------
CREATE TABLE stock_transfers (
    id                 TEXT PRIMARY KEY NOT NULL,
    transfer_no        TEXT NOT NULL CHECK (length(trim(transfer_no)) > 0),
    transfer_date      TEXT NOT NULL CHECK (length(transfer_date) = 10),
    financial_year_id  TEXT NOT NULL REFERENCES financial_years(id),
    from_warehouse_id  TEXT NOT NULL REFERENCES warehouses(id),
    to_warehouse_id    TEXT NOT NULL REFERENCES warehouses(id),
    status             TEXT NOT NULL DEFAULT 'posted'
                       CHECK (status IN ('posted', 'cancelled')),
    notes              TEXT,
    cancel_reason      TEXT,
    cancelled_at       TEXT,
    device_id          TEXT NOT NULL,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    CHECK (from_warehouse_id <> to_warehouse_id)
) STRICT;

CREATE UNIQUE INDEX idx_stock_transfers_number
    ON stock_transfers(financial_year_id, transfer_no);
CREATE INDEX idx_stock_transfers_date
    ON stock_transfers(transfer_date, created_at);

CREATE TABLE stock_transfer_lines (
    id                     TEXT PRIMARY KEY NOT NULL,
    transfer_id            TEXT NOT NULL REFERENCES stock_transfers(id),
    line_no                INTEGER NOT NULL CHECK (line_no >= 1),
    item_id                TEXT NOT NULL REFERENCES items(id),
    item_name_snapshot     TEXT NOT NULL CHECK (length(trim(item_name_snapshot)) > 0),
    unit_code_snapshot     TEXT NOT NULL,
    quantity_str           TEXT NOT NULL,
    quantity_thousandths   INTEGER NOT NULL CHECK (quantity_thousandths > 0),
    device_id              TEXT NOT NULL,
    created_at             TEXT NOT NULL,
    updated_at             TEXT NOT NULL,
    UNIQUE (transfer_id, line_no)
) STRICT;

CREATE TRIGGER stock_transfers_no_delete
BEFORE DELETE ON stock_transfers
BEGIN
    SELECT RAISE(ABORT, 'stock transfers cannot be hard-deleted');
END;

CREATE TRIGGER stock_transfers_only_cancel_once
BEFORE UPDATE ON stock_transfers
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'a cancelled stock transfer is immutable');
END;

CREATE TRIGGER stock_transfer_lines_no_update
BEFORE UPDATE ON stock_transfer_lines
BEGIN
    SELECT RAISE(ABORT, 'stock transfer lines are immutable');
END;

CREATE TRIGGER stock_transfer_lines_no_delete
BEFORE DELETE ON stock_transfer_lines
BEGIN
    SELECT RAISE(ABORT, 'stock transfer lines cannot be deleted');
END;

--------------------------------------------------------------------------------
-- 4. Rebuild stock_movements to admit the transfer source types. SQLite cannot
--    alter a CHECK, so follow the 0021 rebuild pattern. Data is preserved.
--------------------------------------------------------------------------------
CREATE TABLE stock_movements_new (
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
                                    'adjustment',
                                    'production_consume',
                                    'production_output',
                                    'production_reversal',
                                    'delivery_challan', 'delivery_challan_cancel',
                                    'delivery_challan_return',
                                    'stock_transfer', 'stock_transfer_cancel'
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

INSERT INTO stock_movements_new (
    id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
    source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
    running_stock_thousandths, running_wac_paise, reason,
    batch_no, serial_no, expiry_date, idempotency_key, device_id, created_at
)
SELECT
    id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
    source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
    running_stock_thousandths, running_wac_paise, reason,
    batch_no, serial_no, expiry_date, idempotency_key, device_id, created_at
FROM stock_movements;

DROP TABLE stock_movements;
ALTER TABLE stock_movements_new RENAME TO stock_movements;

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
    ON stock_movements(source_doc_type, source_doc_id);

UPDATE app_meta SET value = '28' WHERE key = 'schema_version';
