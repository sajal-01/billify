-- Migration 0020: construction work billing (P06, CWI).
--
-- Projects and work orders are masters. Construction billing data lives in
-- side tables keyed by the existing sales invoice / sales invoice line, so the
-- shipped sales_invoices schema is not rebuilt. Issued-document immutability
-- is preserved: every construction detail table is draft-only through the
-- triggers below, while the existing sales_invoice immutability triggers keep
-- the frozen invoice snapshot intact.
--
-- Legal note: retention, advance recovery, labour cess and TDS treatment are
-- domain/verify items. The tables only store what the user entered; Rust
-- arithmetic is documented where it is applied.

CREATE TABLE projects (
    id            TEXT PRIMARY KEY NOT NULL,
    name          TEXT NOT NULL CHECK (length(trim(name)) > 0),
    party_id      TEXT NOT NULL REFERENCES parties(id),
    site_address  TEXT,
    default_sac   TEXT,
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id     TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;

CREATE INDEX idx_projects_party ON projects(party_id);
CREATE INDEX idx_projects_active ON projects(is_active, name);

CREATE TABLE work_orders (
    id                       TEXT PRIMARY KEY NOT NULL,
    project_id               TEXT NOT NULL REFERENCES projects(id),
    wo_no                    TEXT NOT NULL CHECK (length(trim(wo_no)) > 0),
    wo_date                  TEXT NOT NULL CHECK (length(wo_date) = 10),
    contract_value_paise     INTEGER NOT NULL DEFAULT 0 CHECK (contract_value_paise >= 0),
    approved_variations_paise INTEGER NOT NULL DEFAULT 0,
    notes                    TEXT,
    device_id                TEXT NOT NULL,
    created_at               TEXT NOT NULL,
    updated_at               TEXT NOT NULL,
    UNIQUE (project_id, wo_no)
) STRICT;

CREATE INDEX idx_work_orders_project ON work_orders(project_id);

--------------------------------------------------------------------------------
-- construction_invoice_details: one header per construction invoice.
--------------------------------------------------------------------------------
CREATE TABLE construction_invoice_details (
    invoice_id               TEXT PRIMARY KEY NOT NULL REFERENCES sales_invoices(id),
    project_id               TEXT NOT NULL REFERENCES projects(id),
    work_order_id            TEXT NOT NULL REFERENCES work_orders(id),
    bill_type                TEXT NOT NULL CHECK (bill_type IN (
                                 'running', 'final', 'advance', 'material_supply', 'variation'
                             )),
    ra_no                    INTEGER CHECK (ra_no IS NULL OR ra_no >= 1),
    bill_period_from         TEXT CHECK (bill_period_from IS NULL OR length(bill_period_from) = 10),
    bill_period_to           TEXT CHECK (bill_period_to IS NULL OR length(bill_period_to) = 10),
    role_preset              TEXT CHECK (role_preset IS NULL OR role_preset IN (
                                 'contractor', 'subcontractor', 'material_supplier'
                             )),
    retention_percent_bps    INTEGER NOT NULL DEFAULT 0
                             CHECK (retention_percent_bps BETWEEN 0 AND 10000),
    advance_recovery_paise   INTEGER NOT NULL DEFAULT 0 CHECK (advance_recovery_paise >= 0),
    other_deduction_paise    INTEGER NOT NULL DEFAULT 0 CHECK (other_deduction_paise >= 0),
    other_deduction_label    TEXT,
    labour_cess_percent_bps  INTEGER NOT NULL DEFAULT 0
                             CHECK (labour_cess_percent_bps BETWEEN 0 AND 10000),
    tds_info_paise           INTEGER NOT NULL DEFAULT 0 CHECK (tds_info_paise >= 0),
    device_id                TEXT NOT NULL,
    created_at               TEXT NOT NULL,
    updated_at               TEXT NOT NULL
) STRICT;

-- RA numbers are unique per work order once assigned. Only running bills
-- receive one, so the partial index keeps other bill types unconstrained.
CREATE UNIQUE INDEX idx_construction_wo_ra
    ON construction_invoice_details(work_order_id, ra_no)
    WHERE ra_no IS NOT NULL;

CREATE INDEX idx_construction_details_project
    ON construction_invoice_details(project_id);
CREATE INDEX idx_construction_details_work_order
    ON construction_invoice_details(work_order_id);

--------------------------------------------------------------------------------
-- construction_invoice_groups: group header rows and their defaults.
--------------------------------------------------------------------------------
CREATE TABLE construction_invoice_groups (
    id                TEXT PRIMARY KEY NOT NULL,
    invoice_id        TEXT NOT NULL REFERENCES sales_invoices(id),
    group_kind        TEXT NOT NULL CHECK (group_kind IN (
                          'material', 'labour', 'equipment', 'subcontract', 'extras', 'custom'
                      )),
    label             TEXT NOT NULL CHECK (length(trim(label)) > 0),
    default_sac       TEXT,
    default_rate_paise INTEGER CHECK (default_rate_paise IS NULL OR default_rate_paise >= 0),
    sort_order        INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;

CREATE INDEX idx_construction_groups_invoice
    ON construction_invoice_groups(invoice_id, sort_order);

--------------------------------------------------------------------------------
-- construction_line_details: per item line running-bill quantities.
--
-- `row_type` keeps the spec's enum; group headers are rows in the group table
-- (they cannot be sales_invoice_lines because that table requires an item).
--------------------------------------------------------------------------------
CREATE TABLE construction_line_details (
    line_id                TEXT PRIMARY KEY NOT NULL REFERENCES sales_invoice_lines(id)
                           ON DELETE CASCADE,
    invoice_id             TEXT NOT NULL REFERENCES sales_invoices(id),
    group_id               TEXT REFERENCES construction_invoice_groups(id),
    row_type               TEXT NOT NULL DEFAULT 'item'
                           CHECK (row_type IN ('item', 'group_header')),
    boq_item_no            TEXT,
    contract_qty_str       TEXT,
    previous_qty_str       TEXT NOT NULL DEFAULT '0',
    this_bill_qty_str      TEXT NOT NULL DEFAULT '0',
    cumulative_qty_str     TEXT NOT NULL DEFAULT '0',
    percent_complete_bps   INTEGER NOT NULL DEFAULT 0 CHECK (percent_complete_bps >= 0),
    is_variation           INTEGER NOT NULL DEFAULT 0 CHECK (is_variation IN (0, 1)),
    sort_order             INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0),
    device_id              TEXT NOT NULL,
    created_at             TEXT NOT NULL,
    updated_at             TEXT NOT NULL
) STRICT;

CREATE INDEX idx_construction_lines_invoice
    ON construction_line_details(invoice_id, sort_order);
CREATE INDEX idx_construction_lines_boq
    ON construction_line_details(invoice_id, boq_item_no);

--------------------------------------------------------------------------------
-- Draft-only guards. Issued construction detail is immutable alongside the
-- invoice header and lines.
--------------------------------------------------------------------------------
CREATE TRIGGER construction_details_draft_only_insert
BEFORE INSERT ON construction_invoice_details
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'construction details can only be added to a draft invoice');
END;

CREATE TRIGGER construction_details_draft_only_update
BEFORE UPDATE ON construction_invoice_details
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction details are immutable');
END;

CREATE TRIGGER construction_details_draft_only_delete
BEFORE DELETE ON construction_invoice_details
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction details are immutable');
END;

CREATE TRIGGER construction_groups_draft_only_insert
BEFORE INSERT ON construction_invoice_groups
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'construction groups can only be added to a draft invoice');
END;

CREATE TRIGGER construction_groups_draft_only_update
BEFORE UPDATE ON construction_invoice_groups
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction groups are immutable');
END;

CREATE TRIGGER construction_groups_draft_only_delete
BEFORE DELETE ON construction_invoice_groups
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction groups are immutable');
END;

CREATE TRIGGER construction_lines_draft_only_insert
BEFORE INSERT ON construction_line_details
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'construction line details can only be added to a draft invoice');
END;

CREATE TRIGGER construction_lines_draft_only_update
BEFORE UPDATE ON construction_line_details
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction line details are immutable');
END;

CREATE TRIGGER construction_lines_draft_only_delete
BEFORE DELETE ON construction_line_details
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) != 'draft'
BEGIN
    SELECT RAISE(ABORT, 'issued construction line details are immutable');
END;

-- Construction units beyond the CBIC UQC seed. Additive only; existing rows
-- are left untouched.
INSERT OR IGNORE INTO units (code, description) VALUES
    ('CUM', 'Cubic Metres (work)'),
    ('RMT', 'Running Metres'),
    ('LS', 'Lump Sum');

UPDATE app_meta SET value = '20' WHERE key = 'schema_version';
