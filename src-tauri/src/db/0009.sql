-- Migration 0009: Double-entry accounting schema (Chart of Accounts,
-- append-only journal_entries and journal_lines, immutability triggers,
-- and seeded Indian SME system accounts).

--------------------------------------------------------------------------------
-- 1. accounts (Chart of Accounts)
--------------------------------------------------------------------------------
CREATE TABLE accounts (
    id         TEXT PRIMARY KEY NOT NULL,
    code       TEXT NOT NULL UNIQUE CHECK (length(trim(code)) >= 1),
    name       TEXT NOT NULL CHECK (length(trim(name)) > 0),
    type       TEXT NOT NULL CHECK (type IN ('asset', 'liability', 'equity', 'income', 'expense')),
    parent_id  TEXT REFERENCES accounts(id),
    is_system  INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    is_active  INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id  TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_accounts_name_unique ON accounts(lower(trim(name)));
CREATE INDEX idx_accounts_type_active ON accounts(type, is_active);

CREATE TRIGGER accounts_no_delete
BEFORE DELETE ON accounts
BEGIN
    SELECT RAISE(ABORT, 'accounts cannot be hard-deleted');
END;

CREATE TRIGGER accounts_protect_system
BEFORE UPDATE ON accounts
WHEN OLD.is_system = 1 AND (
    NEW.code != OLD.code
    OR NEW.type != OLD.type
    OR NEW.is_system != 1
    OR NEW.is_active != 1
)
BEGIN
    SELECT RAISE(ABORT, 'system accounts cannot change code, type, system flag, or be deactivated');
END;

--------------------------------------------------------------------------------
-- 2. Seeded Indian SME Chart of Accounts (30 system accounts)
--------------------------------------------------------------------------------
INSERT INTO accounts (id, code, name, type, parent_id, is_system, is_active, device_id, created_at, updated_at) VALUES
    ('acct-1000', '1000', 'Cash in Hand',                    'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1010', '1010', 'Bank Account',                    'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1110', '1110', 'Accounts Receivable',             'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1130', '1130', 'Inventory',                       'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1210', '1210', 'Input CGST',                      'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1220', '1220', 'Input SGST / UTGST',              'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1230', '1230', 'Input IGST',                      'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1240', '1240', 'Input Cess',                      'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-1250', '1250', 'TDS Receivable',                  'asset',     NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2110', '2110', 'Accounts Payable',                'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2210', '2210', 'Output CGST',                     'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2220', '2220', 'Output SGST / UTGST',             'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2230', '2230', 'Output IGST',                     'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2240', '2240', 'Output Cess',                     'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2250', '2250', 'Output GST - RCM Payable',        'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-2260', '2260', 'TDS Payable',                     'liability', NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-3000', '3000', 'Owner Capital',                   'equity',    NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-3100', '3100', 'Opening Balance Equity',          'equity',    NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-4000', '4000', 'Sales Revenue',                   'income',    NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-4100', '4100', 'Sales Returns',                   'income',    NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-4200', '4200', 'Discount Received',               'income',    NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5000', '5000', 'Cost of Goods Sold',              'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5100', '5100', 'Purchases & Service Expenses',    'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5110', '5110', 'Inventory Adjustments',           'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5200', '5200', 'Operating Expenses',              'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5300', '5300', 'Discount Allowed',                'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5400', '5400', 'Round Off',                       'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5500', '5500', 'Production Labour Absorbed',      'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5510', '5510', 'Production Overhead Absorbed',    'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
    ('acct-5520', '5520', 'Production Rounding Variance',    'expense',   NULL, 1, 1, 'SEED', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

--------------------------------------------------------------------------------
-- 3. journal_entries & journal_lines (append-only double-entry ledger)
--------------------------------------------------------------------------------
CREATE TABLE journal_entries (
    id                   TEXT PRIMARY KEY NOT NULL,
    entry_date           TEXT NOT NULL CHECK (length(entry_date) = 10),
    source_doc_type      TEXT NOT NULL CHECK (source_doc_type IN (
                             'party_opening',
                             'opening_stock',
                             'adjustment',
                             'sales_invoice', 'sales_invoice_cancel',
                             'credit_note', 'credit_note_cancel',
                             'debit_note', 'debit_note_cancel',
                             'purchase_bill', 'purchase_bill_cancel',
                             'purchase_return', 'purchase_return_cancel',
                             'receipt', 'receipt_reversal',
                             'payment', 'payment_reversal',
                             'payment_edit_reversal',
                             'production_output', 'production_reversal'
                         )),
    source_doc_id        TEXT NOT NULL CHECK (length(trim(source_doc_id)) > 0),
    narration            TEXT NOT NULL CHECK (length(trim(narration)) > 0),
    financial_year_id    TEXT REFERENCES financial_years(id),
    status               TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'reversed')),
    reverses_entry_id    TEXT REFERENCES journal_entries(id),
    reversed_by_entry_id TEXT REFERENCES journal_entries(id),
    reversal_reason      TEXT,
    idempotency_key      TEXT UNIQUE,
    device_id            TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
) STRICT;

CREATE INDEX idx_journal_entries_date ON journal_entries(entry_date, created_at);
CREATE INDEX idx_journal_entries_source ON journal_entries(source_doc_type, source_doc_id);
CREATE INDEX idx_journal_entries_fy ON journal_entries(financial_year_id, status);

CREATE TABLE journal_lines (
    id               TEXT PRIMARY KEY NOT NULL,
    journal_entry_id TEXT NOT NULL REFERENCES journal_entries(id),
    line_no          INTEGER NOT NULL CHECK (line_no >= 1),
    account_id       TEXT NOT NULL REFERENCES accounts(id),
    debit_paise      INTEGER NOT NULL DEFAULT 0 CHECK (debit_paise >= 0),
    credit_paise     INTEGER NOT NULL DEFAULT 0 CHECK (credit_paise >= 0),
    party_id         TEXT REFERENCES parties(id),
    description      TEXT,
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    CHECK ((debit_paise > 0 AND credit_paise = 0) OR (credit_paise > 0 AND debit_paise = 0)),
    UNIQUE (journal_entry_id, line_no)
) STRICT;

CREATE INDEX idx_journal_lines_account ON journal_lines(account_id, journal_entry_id);
CREATE INDEX idx_journal_lines_party ON journal_lines(party_id) WHERE party_id IS NOT NULL;

--------------------------------------------------------------------------------
-- 4. Append-only immutability triggers on journal_entries and journal_lines
--------------------------------------------------------------------------------
CREATE TRIGGER journal_entries_no_delete
BEFORE DELETE ON journal_entries
BEGIN
    SELECT RAISE(ABORT, 'journal_entries is append-only: DELETE is prohibited');
END;

CREATE TRIGGER journal_entries_immutable_when_reversed
BEFORE UPDATE ON journal_entries
WHEN OLD.status = 'reversed'
BEGIN
    SELECT RAISE(ABORT, 'reversed journal entries are immutable');
END;

CREATE TRIGGER journal_entries_immutable_when_posted
BEFORE UPDATE ON journal_entries
WHEN OLD.status = 'posted' AND (
    NEW.status != 'reversed'
    OR NEW.reversed_by_entry_id IS NULL
    OR length(trim(NEW.reversed_by_entry_id)) = 0
    OR NEW.reversal_reason IS NULL
    OR length(trim(NEW.reversal_reason)) = 0
    OR NEW.id IS NOT OLD.id
    OR NEW.entry_date IS NOT OLD.entry_date
    OR NEW.source_doc_type IS NOT OLD.source_doc_type
    OR NEW.source_doc_id IS NOT OLD.source_doc_id
    OR NEW.narration IS NOT OLD.narration
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.reverses_entry_id IS NOT OLD.reverses_entry_id
    OR NEW.idempotency_key IS NOT OLD.idempotency_key
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
)
BEGIN
    SELECT RAISE(ABORT, 'posted journal entries are immutable except for governed reversal');
END;

CREATE TRIGGER journal_lines_no_update
BEFORE UPDATE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines is append-only: UPDATE is prohibited');
END;

CREATE TRIGGER journal_lines_no_delete
BEFORE DELETE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines is append-only: DELETE is prohibited');
END;

UPDATE app_meta SET value = '9' WHERE key = 'schema_version';
