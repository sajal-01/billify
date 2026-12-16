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

UPDATE app_meta SET value = '34' WHERE key = 'schema_version';
