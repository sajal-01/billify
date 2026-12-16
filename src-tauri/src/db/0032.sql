-- Migration 0032: POS counter billing (B08).
--
-- Adds:
--   1. A shared "Walk-in Customer" party for anonymous counter sales. It is a
--      counter-only identity: no credit tender, and excluded from ageing,
--      reminders and credit-limit checks by the services.
--   2. Held carts: a serialised cart that is NOT an invoice, so holding never
--      consumes a document number or moves stock.
--   3. Split-tender records: an ordered join from a checkout to the existing
--      `payments` rows, so cash + card + UPI for one bill are real receipts in
--      the same transaction as the issue.
--   4. A checkout log keyed by idempotency, so a repeated checkout returns the
--      first bill instead of billing twice.
--
-- Shifts and cash variance are deliberately NOT in this migration; they move to
-- B08b (see docs/audit/B08.md).
--
-- Nothing here changes an existing calculation: a bill with a single tender and
-- no held cart behaves exactly as before.

--------------------------------------------------------------------------------
-- 1. The walk-in party. `is_walkin` marks the counter-only identity so the
--    services can exclude it from ageing, reminders and credit control.
--    `parties.deleted_at`/`is_active` already exist; the row is permanent.
--------------------------------------------------------------------------------
ALTER TABLE parties ADD COLUMN is_walkin INTEGER NOT NULL DEFAULT 0
    CHECK (is_walkin IN (0, 1));

-- At most one walk-in party per business.
CREATE UNIQUE INDEX idx_parties_single_walkin
    ON parties(is_walkin) WHERE is_walkin = 1 AND is_active = 1;

INSERT INTO parties (
    id, name, party_type, gstin, pan,
    billing_address_line1, billing_address_line2, billing_city,
    billing_state_code, billing_pincode,
    shipping_address_line1, shipping_address_line2, shipping_city,
    shipping_state_code, shipping_pincode,
    phone, email, credit_days, credit_limit_paise,
    opening_balance_paise, opening_balance_type,
    is_active, deleted_at, device_id, created_at, updated_at, is_walkin
) VALUES (
    'party-walkin', 'Walk-in Customer', 'customer', NULL, NULL,
    NULL, NULL, NULL, NULL, NULL,
    NULL, NULL, NULL, NULL, NULL,
    NULL, NULL, 0, 0,
    0, 'dr',
    1, NULL, 'SEED', '2026-12-16T00:00:00Z', '2026-12-16T00:00:00Z', 1
);

--------------------------------------------------------------------------------
-- 2. Held carts. A cart is a serialised line list owned by the local device.
--    It never appears in a register and never reaches GST views.
--------------------------------------------------------------------------------
CREATE TABLE pos_held_carts (
    id              TEXT PRIMARY KEY NOT NULL,
    label           TEXT NOT NULL CHECK (length(trim(label)) > 0 AND length(label) <= 120),
    party_id        TEXT REFERENCES parties(id),
    -- The cart rows as JSON: item, quantity, unit, price, discount. Validated
    -- again by Rust on recall; this table is a convenience store, not a source
    -- of truth for tax.
    cart_json       TEXT NOT NULL,
    item_count      INTEGER NOT NULL DEFAULT 0 CHECK (item_count >= 0),
    running_total_paise INTEGER NOT NULL DEFAULT 0 CHECK (running_total_paise >= 0),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;

CREATE INDEX idx_pos_held_carts_created ON pos_held_carts(created_at DESC);

--------------------------------------------------------------------------------
-- 3. Checkout log. One row per completed counter sale, keyed by idempotency so
--    a repeated submit returns the first bill instead of a second one.
--    `invoice_id` points at the issued document; `receipt_total_paise` is the
--    sum of the tenders and `change_paise` what was handed back.
--------------------------------------------------------------------------------
CREATE TABLE pos_checkouts (
    id                  TEXT PRIMARY KEY NOT NULL,
    idempotency_key     TEXT NOT NULL UNIQUE,
    invoice_id          TEXT NOT NULL UNIQUE REFERENCES sales_invoices(id),
    party_id            TEXT NOT NULL REFERENCES parties(id),
    receipt_total_paise INTEGER NOT NULL CHECK (receipt_total_paise >= 0),
    grand_total_paise   INTEGER NOT NULL CHECK (grand_total_paise >= 0),
    change_paise        INTEGER NOT NULL DEFAULT 0 CHECK (change_paise >= 0),
    credit_paise        INTEGER NOT NULL DEFAULT 0 CHECK (credit_paise >= 0),
    device_id           TEXT NOT NULL,
    created_at          TEXT NOT NULL
) STRICT;

CREATE INDEX idx_pos_checkouts_created ON pos_checkouts(created_at DESC);
CREATE INDEX idx_pos_checkouts_party ON pos_checkouts(party_id, created_at);

--------------------------------------------------------------------------------
-- 4. Tender lines. Each row ties one checkout to one posted receipt in
--    `payments`, so every mode in a split tender is a real, allocatable
--    receipt and appears in the payment register and the ledger.
--------------------------------------------------------------------------------
CREATE TABLE pos_tenders (
    id              TEXT PRIMARY KEY NOT NULL,
    checkout_id     TEXT NOT NULL REFERENCES pos_checkouts(id),
    payment_id      TEXT NOT NULL REFERENCES payments(id),
    mode            TEXT NOT NULL
                    CHECK (mode IN ('cash', 'card', 'upi', 'bank')),
    amount_paise    INTEGER NOT NULL CHECK (amount_paise > 0),
    reference       TEXT,
    position        INTEGER NOT NULL CHECK (position >= 0),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    UNIQUE (checkout_id, position)
) STRICT;

CREATE INDEX idx_pos_tenders_checkout ON pos_tenders(checkout_id, position);

-- A counter sale is permanent evidence: neither the checkout nor its tenders
-- may be hard-deleted, matching the issued-document rule.
CREATE TRIGGER pos_checkouts_no_delete
BEFORE DELETE ON pos_checkouts
BEGIN
    SELECT RAISE(ABORT, 'POS checkouts cannot be deleted; cancel the invoice instead');
END;

CREATE TRIGGER pos_tenders_no_delete
BEFORE DELETE ON pos_tenders
BEGIN
    SELECT RAISE(ABORT, 'POS tenders cannot be deleted; reverse the receipt instead');
END;

UPDATE app_meta SET value = '32' WHERE key = 'schema_version';
