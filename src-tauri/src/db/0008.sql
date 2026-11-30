-- Migration 0008: Light manufacturing (single-level BOMs, production orders,
-- component consumption snapshots, 'production' document series, and extended
-- stock_movements source_doc_type values via safe table rebuild).

--------------------------------------------------------------------------------
-- 1. Safe table rebuild for document_series to add 'production' doc_type
--    (preserves all existing series IDs referenced by sales_invoices/payments/purchase_bills)
--------------------------------------------------------------------------------
CREATE TABLE document_series_new (
    id                TEXT PRIMARY KEY NOT NULL,
    doc_type          TEXT NOT NULL CHECK (doc_type IN (
                          'sales_invoice', 'purchase_invoice', 'credit_note', 'debit_note',
                          'quotation', 'sales_order', 'purchase_order', 'delivery_challan',
                          'receipt', 'payment', 'journal', 'production'
                      )),
    prefix            TEXT NOT NULL CHECK (length(prefix) >= 1),
    next_number       INTEGER NOT NULL DEFAULT 1 CHECK (next_number >= 1),
    financial_year_id TEXT NOT NULL REFERENCES financial_years(id),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    UNIQUE (doc_type, prefix, financial_year_id, device_id)
) STRICT;

INSERT INTO document_series_new (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
FROM document_series;

DROP TABLE document_series;
ALTER TABLE document_series_new RENAME TO document_series;

CREATE INDEX idx_document_series_fy ON document_series(financial_year_id);

-- Backfill 'production' series for any existing financial years
INSERT INTO document_series (
    id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at
)
SELECT
    lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))),
    'production',
    'PROD',
    1,
    fy.id,
    fy.device_id,
    fy.created_at,
    fy.updated_at
FROM financial_years fy
WHERE NOT EXISTS (
    SELECT 1 FROM document_series ds
    WHERE ds.financial_year_id = fy.id AND ds.doc_type = 'production'
);

--------------------------------------------------------------------------------
-- 2. Safe table rebuild for stock_movements to add production movement types
--    ('production_consume', 'production_output', 'production_reversal')
--    Preserves existing rows, append-only triggers, and indexes.
--------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS stock_movements_no_update;
DROP TRIGGER IF EXISTS stock_movements_no_delete;
DROP INDEX IF EXISTS idx_stock_movements_item_wh;
DROP INDEX IF EXISTS idx_stock_movements_date;
DROP INDEX IF EXISTS idx_stock_movements_source;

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
                                    'production_reversal'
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
    ON stock_movements(source_doc_type, source_doc_id)
    WHERE source_doc_id IS NOT NULL;

--------------------------------------------------------------------------------
-- 3. boms & bom_components (single-level BOMs, one active version per finished item)
--------------------------------------------------------------------------------
CREATE TABLE boms (
    id               TEXT PRIMARY KEY NOT NULL,
    finished_item_id TEXT NOT NULL REFERENCES items(id),
    version          INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    is_active        INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    notes            TEXT,
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    UNIQUE (finished_item_id, version)
) STRICT;

CREATE UNIQUE INDEX idx_boms_one_active_per_item
    ON boms(finished_item_id)
    WHERE is_active = 1;

CREATE TRIGGER boms_no_delete
BEFORE DELETE ON boms
BEGIN
    SELECT RAISE(ABORT, 'boms cannot be hard-deleted');
END;

CREATE TABLE bom_components (
    id                TEXT PRIMARY KEY NOT NULL,
    bom_id            TEXT NOT NULL REFERENCES boms(id),
    line_no           INTEGER NOT NULL CHECK (line_no >= 1),
    component_item_id TEXT NOT NULL REFERENCES items(id),
    qty_thousandths   INTEGER NOT NULL CHECK (qty_thousandths > 0),
    scrap_bp          INTEGER NOT NULL DEFAULT 0 CHECK (scrap_bp >= 0 AND scrap_bp <= 10000),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    UNIQUE (bom_id, line_no),
    UNIQUE (bom_id, component_item_id)
) STRICT;

CREATE INDEX idx_bom_components_bom ON bom_components(bom_id);

CREATE TRIGGER bom_components_no_self_reference_insert
BEFORE INSERT ON bom_components
WHEN NEW.component_item_id = (SELECT finished_item_id FROM boms WHERE id = NEW.bom_id)
BEGIN
    SELECT RAISE(ABORT, 'bom component cannot equal finished item');
END;

CREATE TRIGGER bom_components_no_self_reference_update
BEFORE UPDATE ON bom_components
WHEN NEW.component_item_id = (SELECT finished_item_id FROM boms WHERE id = NEW.bom_id)
BEGIN
    SELECT RAISE(ABORT, 'bom component cannot equal finished item');
END;

--------------------------------------------------------------------------------
-- 4. production_orders & production_order_components
--------------------------------------------------------------------------------
CREATE TABLE production_orders (
    id                       TEXT PRIMARY KEY NOT NULL,
    series_id                TEXT NOT NULL REFERENCES document_series(id),
    doc_number               TEXT,
    status                   TEXT NOT NULL DEFAULT 'draft'
                             CHECK (status IN ('draft', 'in_progress', 'completed', 'cancelled')),
    bom_id                   TEXT NOT NULL REFERENCES boms(id),
    bom_version              INTEGER NOT NULL CHECK (bom_version >= 1),
    finished_item_id         TEXT NOT NULL REFERENCES items(id),
    financial_year_id        TEXT NOT NULL REFERENCES financial_years(id),
    planned_qty_thousandths  INTEGER NOT NULL CHECK (planned_qty_thousandths > 0),
    produced_qty_thousandths INTEGER CHECK (produced_qty_thousandths IS NULL OR produced_qty_thousandths > 0),
    start_date               TEXT NOT NULL CHECK (length(start_date) = 10),
    completion_date          TEXT CHECK (completion_date IS NULL OR length(completion_date) = 10),
    labour_cost_paise        INTEGER NOT NULL DEFAULT 0 CHECK (labour_cost_paise >= 0),
    overhead_cost_paise      INTEGER NOT NULL DEFAULT 0 CHECK (overhead_cost_paise >= 0),
    total_cost_paise         INTEGER NOT NULL DEFAULT 0 CHECK (total_cost_paise >= 0),
    unit_cost_paise          INTEGER NOT NULL DEFAULT 0 CHECK (unit_cost_paise >= 0),
    rounding_remainder_paise INTEGER NOT NULL DEFAULT 0,
    cost_estimated           INTEGER NOT NULL DEFAULT 0 CHECK (cost_estimated IN (0, 1)),
    wastage_qty_thousandths  INTEGER CHECK (wastage_qty_thousandths IS NULL OR wastage_qty_thousandths >= 0),
    wastage_notes            TEXT,
    notes                    TEXT,
    cancel_reason            TEXT,
    started_at               TEXT,
    completed_at             TEXT,
    cancelled_at             TEXT,
    idempotency_key          TEXT UNIQUE,
    device_id                TEXT NOT NULL,
    created_at               TEXT NOT NULL,
    updated_at               TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_production_orders_doc_number
    ON production_orders(financial_year_id, doc_number)
    WHERE doc_number IS NOT NULL;

CREATE INDEX idx_production_orders_list
    ON production_orders(financial_year_id, start_date, status, finished_item_id);

CREATE INDEX idx_production_orders_bom
    ON production_orders(bom_id);

CREATE TABLE production_order_components (
    id                       TEXT PRIMARY KEY NOT NULL,
    production_order_id      TEXT NOT NULL REFERENCES production_orders(id),
    line_no                  INTEGER NOT NULL CHECK (line_no >= 1),
    component_item_id        TEXT NOT NULL REFERENCES items(id),
    item_name_snapshot       TEXT NOT NULL CHECK (length(trim(item_name_snapshot)) > 0),
    unit_code_snapshot       TEXT NOT NULL,
    bom_qty_thousandths      INTEGER NOT NULL CHECK (bom_qty_thousandths > 0),
    scrap_bp                 INTEGER NOT NULL DEFAULT 0 CHECK (scrap_bp >= 0 AND scrap_bp <= 10000),
    required_qty_thousandths INTEGER NOT NULL CHECK (required_qty_thousandths > 0),
    consumed_qty_thousandths INTEGER NOT NULL CHECK (consumed_qty_thousandths > 0),
    unit_cost_paise          INTEGER NOT NULL CHECK (unit_cost_paise >= 0),
    line_cost_paise          INTEGER NOT NULL CHECK (line_cost_paise >= 0),
    is_cost_estimated        INTEGER NOT NULL DEFAULT 0 CHECK (is_cost_estimated IN (0, 1)),
    device_id                TEXT NOT NULL,
    created_at               TEXT NOT NULL,
    updated_at               TEXT NOT NULL,
    UNIQUE (production_order_id, line_no)
) STRICT;

-- Protect BOM lines once used by any production order
CREATE TRIGGER bom_components_no_update_when_used
BEFORE UPDATE ON bom_components
WHEN EXISTS (SELECT 1 FROM production_orders WHERE bom_id = OLD.bom_id)
BEGIN
    SELECT RAISE(ABORT, 'cannot modify components of a BOM used by production orders');
END;

CREATE TRIGGER bom_components_no_delete_when_used
BEFORE DELETE ON bom_components
WHEN EXISTS (SELECT 1 FROM production_orders WHERE bom_id = OLD.bom_id)
BEGIN
    SELECT RAISE(ABORT, 'cannot delete components of a BOM used by production orders');
END;

-- Production order immutability & no hard delete
CREATE TRIGGER production_orders_no_delete
BEFORE DELETE ON production_orders
BEGIN
    SELECT RAISE(ABORT, 'production_orders cannot be hard-deleted');
END;

CREATE TRIGGER production_orders_immutable_when_cancelled
BEFORE UPDATE ON production_orders
WHEN OLD.status = 'cancelled'
BEGIN
    SELECT RAISE(ABORT, 'cancelled production orders are immutable');
END;

CREATE TRIGGER production_orders_immutable_when_completed
BEFORE UPDATE ON production_orders
WHEN OLD.status = 'completed' AND (
    NEW.status != 'cancelled'
    OR NEW.cancel_reason IS NULL
    OR length(trim(NEW.cancel_reason)) = 0
    OR NEW.cancelled_at IS NULL
    OR NEW.series_id IS NOT OLD.series_id
    OR NEW.doc_number IS NOT OLD.doc_number
    OR NEW.bom_id IS NOT OLD.bom_id
    OR NEW.bom_version IS NOT OLD.bom_version
    OR NEW.finished_item_id IS NOT OLD.finished_item_id
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.planned_qty_thousandths IS NOT OLD.planned_qty_thousandths
    OR NEW.produced_qty_thousandths IS NOT OLD.produced_qty_thousandths
    OR NEW.start_date IS NOT OLD.start_date
    OR NEW.completion_date IS NOT OLD.completion_date
    OR NEW.labour_cost_paise IS NOT OLD.labour_cost_paise
    OR NEW.overhead_cost_paise IS NOT OLD.overhead_cost_paise
    OR NEW.total_cost_paise IS NOT OLD.total_cost_paise
    OR NEW.unit_cost_paise IS NOT OLD.unit_cost_paise
    OR NEW.cost_estimated IS NOT OLD.cost_estimated
    OR NEW.completed_at IS NOT OLD.completed_at
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
)
BEGIN
    SELECT RAISE(ABORT, 'completed production orders are immutable except for governed cancellation');
END;

CREATE TRIGGER production_order_components_no_update
BEFORE UPDATE ON production_order_components
BEGIN
    SELECT RAISE(ABORT, 'production_order_components are immutable');
END;

CREATE TRIGGER production_order_components_no_delete
BEFORE DELETE ON production_order_components
BEGIN
    SELECT RAISE(ABORT, 'production_order_components cannot be hard-deleted');
END;

UPDATE app_meta SET value = '8' WHERE key = 'schema_version';
