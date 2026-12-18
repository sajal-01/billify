-- Migration 0034: bank reconciliation and post-dated cheques (B10).
--
-- Task 1: bank accounts mapped to ledger accounts, and a business setting for
-- the default charge account. Later B10 tasks add statement import, matching,
-- drafts and reconciliation records to this same migration (not yet shipped).

CREATE TABLE bank_accounts (
    id                   TEXT PRIMARY KEY NOT NULL,
    name                 TEXT NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 120),
    bank_name            TEXT,
    account_number       TEXT,
    ledger_account_id    TEXT NOT NULL REFERENCES accounts(id),
    opening_balance_paise INTEGER NOT NULL DEFAULT 0,
    is_default           INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    is_active            INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id            TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_bank_accounts_name ON bank_accounts(lower(trim(name)));
CREATE UNIQUE INDEX idx_bank_accounts_single_default
    ON bank_accounts(is_default) WHERE is_default = 1 AND is_active = 1;

CREATE TRIGGER bank_accounts_no_delete
BEFORE DELETE ON bank_accounts
BEGIN
    SELECT RAISE(ABORT, 'bank accounts cannot be hard-deleted; deactivate instead');
END;

-- Seed the existing single bank ledger as the default account, so every
-- existing payment that names no bank keeps posting to acct-1010 exactly as
-- it does today.
INSERT INTO bank_accounts (
    id, name, bank_name, account_number, ledger_account_id,
    opening_balance_paise, is_default, is_active, device_id, created_at, updated_at
) VALUES (
    'bank-default', 'Bank Account', NULL, NULL, 'acct-1010',
    0, 1, 1, 'SEED', '2026-12-16T00:00:00Z', '2026-12-16T00:00:00Z'
);

-- Default account for bank charges on reconciliation drafts. Validated by the
-- service to exist and be an active account; NULL means use the business
-- default (prefer a "Bank Charges" account, else acct-5200).
ALTER TABLE business_profile ADD COLUMN bank_charge_account_id TEXT REFERENCES accounts(id);

--------------------------------------------------------------------------------
-- Task 2: bank statement import with saved column mappings and duplicate
-- detection. Imported files are untrusted input: size and row caps are
-- enforced in Rust before any row is stored.
--------------------------------------------------------------------------------
CREATE TABLE bank_statement_mappings (
    id                TEXT PRIMARY KEY NOT NULL,
    name              TEXT NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 120),
    header_signature  TEXT NOT NULL,
    date_col          INTEGER NOT NULL CHECK (date_col >= 0),
    description_col   INTEGER NOT NULL CHECK (description_col >= 0),
    reference_col     INTEGER,
    debit_col         INTEGER,
    credit_col        INTEGER,
    amount_col        INTEGER,
    type_col          INTEGER,
    balance_col       INTEGER,
    bank_account_id   TEXT REFERENCES bank_accounts(id),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;

CREATE TABLE bank_statement_imports (
    id                TEXT PRIMARY KEY NOT NULL,
    bank_account_id   TEXT NOT NULL REFERENCES bank_accounts(id),
    file_name         TEXT,
    file_kind         TEXT NOT NULL CHECK (file_kind IN ('csv', 'xlsx')),
    row_count         INTEGER NOT NULL DEFAULT 0 CHECK (row_count >= 0),
    imported_count    INTEGER NOT NULL DEFAULT 0 CHECK (imported_count >= 0),
    duplicate_count   INTEGER NOT NULL DEFAULT 0 CHECK (duplicate_count >= 0),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL
) STRICT;

CREATE TABLE bank_statement_lines (
    id                TEXT PRIMARY KEY NOT NULL,
    import_id         TEXT NOT NULL REFERENCES bank_statement_imports(id),
    bank_account_id   TEXT NOT NULL REFERENCES bank_accounts(id),
    txn_date          TEXT NOT NULL CHECK (length(txn_date) = 10),
    description       TEXT NOT NULL DEFAULT '',
    reference         TEXT,
    debit_paise       INTEGER NOT NULL DEFAULT 0 CHECK (debit_paise >= 0),
    credit_paise      INTEGER NOT NULL DEFAULT 0 CHECK (credit_paise >= 0),
    balance_paise     INTEGER,
    fingerprint       TEXT NOT NULL,
    status            TEXT NOT NULL DEFAULT 'unmatched'
                      CHECK (status IN ('unmatched', 'matched', 'ignored')),
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    CHECK ((debit_paise > 0 AND credit_paise = 0) OR (credit_paise > 0 AND debit_paise = 0)),
    UNIQUE (bank_account_id, fingerprint)
) STRICT;

CREATE INDEX idx_bank_statement_lines_acct_date
    ON bank_statement_lines(bank_account_id, txn_date);
CREATE INDEX idx_bank_statement_lines_status
    ON bank_statement_lines(bank_account_id, status);

CREATE TRIGGER bank_statement_imports_no_delete
BEFORE DELETE ON bank_statement_imports
BEGIN
    SELECT RAISE(ABORT, 'bank statement imports cannot be hard-deleted');
END;

CREATE TRIGGER bank_statement_lines_no_delete
BEFORE DELETE ON bank_statement_lines
BEGIN
    SELECT RAISE(ABORT, 'bank statement lines cannot be hard-deleted');
END;

--------------------------------------------------------------------------------
-- Task 3: match proposals, user-confirmed matches, and drafts from unmatched
-- statement lines. A draft has no ledger effect until it is posted.
--------------------------------------------------------------------------------
CREATE TABLE bank_statement_matches (
    id               TEXT PRIMARY KEY NOT NULL,
    line_id          TEXT NOT NULL REFERENCES bank_statement_lines(id),
    matched_kind     TEXT NOT NULL CHECK (matched_kind IN ('payment', 'journal')),
    matched_id       TEXT NOT NULL,
    amount_paise     INTEGER NOT NULL CHECK (amount_paise > 0),
    created_at       TEXT NOT NULL,
    UNIQUE (line_id, matched_kind, matched_id)
) STRICT;

CREATE INDEX idx_bank_matches_line ON bank_statement_matches(line_id);
CREATE INDEX idx_bank_matches_entry ON bank_statement_matches(matched_kind, matched_id);

CREATE TABLE bank_reconciliation_drafts (
    id                  TEXT PRIMARY KEY NOT NULL,
    line_id             TEXT NOT NULL REFERENCES bank_statement_lines(id),
    kind                TEXT NOT NULL CHECK (kind IN ('receipt', 'payment', 'charge')),
    party_id            TEXT REFERENCES parties(id),
    expense_account_id  TEXT REFERENCES accounts(id),
    amount_paise        INTEGER NOT NULL CHECK (amount_paise > 0),
    txn_date            TEXT NOT NULL CHECK (length(txn_date) = 10),
    description         TEXT NOT NULL DEFAULT '',
    reference           TEXT,
    status              TEXT NOT NULL DEFAULT 'draft'
                        CHECK (status IN ('draft', 'posted', 'discarded')),
    payment_id          TEXT REFERENCES payments(id),
    journal_entry_id    TEXT REFERENCES journal_entries(id),
    device_id           TEXT NOT NULL,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
) STRICT;

CREATE INDEX idx_bank_drafts_line ON bank_reconciliation_drafts(line_id);

UPDATE app_meta SET value = '34' WHERE key = 'schema_version';
