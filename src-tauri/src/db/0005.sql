-- Migration 0005: Payments, receipts, allocations, cheque tracking, and immutability triggers

--------------------------------------------------------------------------------
-- payments: customer receipts ('receipt') and outgoing payments/refunds ('payment')
-- Posted payments are immutable except for governed cheque status clearance and
-- governed reversal (which preserves the original row and posts a reversing entry).
--------------------------------------------------------------------------------
CREATE TABLE payments (
    id                      TEXT PRIMARY KEY NOT NULL,
    business_id             TEXT NOT NULL REFERENCES business_profile(id),
    financial_year_id       TEXT NOT NULL REFERENCES financial_years(id),
    party_id                TEXT NOT NULL REFERENCES parties(id),
    series_id               TEXT NOT NULL REFERENCES document_series(id),
    doc_number              TEXT NOT NULL CHECK (length(trim(doc_number)) > 0),
    payment_type            TEXT NOT NULL CHECK (payment_type IN ('receipt', 'payment')),
    payment_date            TEXT NOT NULL CHECK (length(payment_date) = 10),
    mode                    TEXT NOT NULL
                            CHECK (mode IN ('cash', 'bank', 'upi', 'cheque', 'card', 'other')),
    reference               TEXT,
    bank_account            TEXT,
    cheque_number           TEXT,
    cheque_date             TEXT CHECK (cheque_date IS NULL OR length(cheque_date) = 10),
    cheque_status           TEXT CHECK (cheque_status IS NULL OR cheque_status IN ('pending', 'cleared', 'bounced')),
    amount_paise            INTEGER NOT NULL CHECK (amount_paise > 0),
    tds_paise               INTEGER NOT NULL DEFAULT 0 CHECK (tds_paise >= 0),
    discount_allowed_paise  INTEGER NOT NULL DEFAULT 0 CHECK (discount_allowed_paise >= 0),
    notes                   TEXT,
    status                  TEXT NOT NULL DEFAULT 'posted'
                            CHECK (status IN ('posted', 'reversed')),
    is_reversal             INTEGER NOT NULL DEFAULT 0 CHECK (is_reversal IN (0, 1)),
    reversed_payment_id     TEXT REFERENCES payments(id),
    reversal_reason         TEXT,
    idempotency_key         TEXT UNIQUE,
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_payments_doc_number
    ON payments(financial_year_id, payment_type, doc_number);

CREATE INDEX idx_payments_party_date
    ON payments(party_id, payment_date, status);

CREATE INDEX idx_payments_fy_type
    ON payments(financial_year_id, payment_type, payment_date);

CREATE UNIQUE INDEX idx_payments_reversed_unique
    ON payments(reversed_payment_id)
    WHERE reversed_payment_id IS NOT NULL;

--------------------------------------------------------------------------------
-- payment_allocations: links payments to sales_invoices with TDS/discount adjustments
-- Soft-deactivated (`is_active = 0`) upon governed edit/reversal; never hard-deleted.
--------------------------------------------------------------------------------
CREATE TABLE payment_allocations (
    id                      TEXT PRIMARY KEY NOT NULL,
    payment_id              TEXT NOT NULL REFERENCES payments(id),
    invoice_id              TEXT NOT NULL REFERENCES sales_invoices(id),
    amount_paise            INTEGER NOT NULL CHECK (amount_paise >= 0),
    tds_paise               INTEGER NOT NULL DEFAULT 0 CHECK (tds_paise >= 0),
    discount_allowed_paise  INTEGER NOT NULL DEFAULT 0 CHECK (discount_allowed_paise >= 0),
    is_active               INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    CHECK (amount_paise + tds_paise + discount_allowed_paise > 0)
) STRICT;

CREATE UNIQUE INDEX idx_payment_alloc_active
    ON payment_allocations(payment_id, invoice_id)
    WHERE is_active = 1;

CREATE INDEX idx_payment_alloc_invoice
    ON payment_allocations(invoice_id, is_active);

--------------------------------------------------------------------------------
-- Immutability triggers on payments and payment_allocations
--------------------------------------------------------------------------------
CREATE TRIGGER payments_no_delete
BEFORE DELETE ON payments
BEGIN
    SELECT RAISE(ABORT, 'payments cannot be hard-deleted');
END;

CREATE TRIGGER payments_immutable_after_reversal
BEFORE UPDATE ON payments
WHEN OLD.status = 'reversed' OR OLD.is_reversal = 1
BEGIN
    SELECT RAISE(ABORT, 'reversed payments and reversal entries are immutable');
END;

CREATE TRIGGER payments_immutable_core_fields
BEFORE UPDATE ON payments
WHEN OLD.status = 'posted' AND (
    NEW.business_id IS NOT OLD.business_id
    OR NEW.financial_year_id IS NOT OLD.financial_year_id
    OR NEW.party_id IS NOT OLD.party_id
    OR NEW.series_id IS NOT OLD.series_id
    OR NEW.doc_number IS NOT OLD.doc_number
    OR NEW.payment_type IS NOT OLD.payment_type
    OR NEW.payment_date IS NOT OLD.payment_date
    OR NEW.mode IS NOT OLD.mode
    OR NEW.amount_paise IS NOT OLD.amount_paise
    OR NEW.is_reversal IS NOT OLD.is_reversal
    OR NEW.reversed_payment_id IS NOT OLD.reversed_payment_id
    OR NEW.device_id IS NOT OLD.device_id
    OR NEW.created_at IS NOT OLD.created_at
    OR (NEW.status = 'reversed' AND (NEW.reversal_reason IS NULL OR length(trim(NEW.reversal_reason)) = 0))
)
BEGIN
    SELECT RAISE(ABORT, 'posted payment core fields are immutable except governed status/allocation updates');
END;

CREATE TRIGGER payment_allocations_no_delete
BEFORE DELETE ON payment_allocations
BEGIN
    SELECT RAISE(ABORT, 'payment_allocations cannot be hard-deleted');
END;

UPDATE app_meta SET value = '5' WHERE key = 'schema_version';
