-- Migration 0031: price lists, schemes and credit controls (B07).
--
-- Adds:
--   1. Price lists with effective dates and quantity slabs, assigned to parties.
--   2. Party-item special prices.
--   3. Schemes: buy X get Y, and date-bound item or category discounts.
--   4. Price provenance on issued lines, so a bill always says why it charged
--      what it charged.
--   5. Per-business credit-limit and overdue actions (warn or block).
--
-- Nothing here changes weighted-average valuation or any existing calculation:
-- a missing price list leaves the item's own sale price in charge, exactly as
-- before.

--------------------------------------------------------------------------------
-- 1. Price lists. Effective dates are inclusive. `is_default` is the list used
--    when a party has no explicit assignment.
--------------------------------------------------------------------------------
CREATE TABLE price_lists (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 120),
    description     TEXT,
    effective_from  TEXT NOT NULL CHECK (length(effective_from) = 10),
    effective_to    TEXT CHECK (effective_to IS NULL OR length(effective_to) = 10),
    is_default      INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    CHECK (effective_to IS NULL OR effective_to >= effective_from)
) STRICT;

CREATE INDEX idx_price_lists_effective ON price_lists(effective_from, effective_to)
    WHERE is_active = 1;

CREATE UNIQUE INDEX idx_price_lists_single_default
    ON price_lists(is_default) WHERE is_default = 1 AND is_active = 1;

CREATE TRIGGER price_lists_no_delete
BEFORE DELETE ON price_lists
BEGIN
    SELECT RAISE(ABORT, 'price lists cannot be hard-deleted; deactivate instead');
END;

--------------------------------------------------------------------------------
-- 2. Slab prices. The slab is "at least this quantity", in thousandths of the
--    item's base unit; the highest qualifying slab wins.
--------------------------------------------------------------------------------
CREATE TABLE price_list_items (
    id                        TEXT PRIMARY KEY NOT NULL,
    price_list_id             TEXT NOT NULL REFERENCES price_lists(id),
    item_id                   TEXT NOT NULL REFERENCES items(id),
    min_quantity_thousandths  INTEGER NOT NULL DEFAULT 0 CHECK (min_quantity_thousandths >= 0),
    price_paise               INTEGER NOT NULL CHECK (price_paise >= 0),
    device_id                 TEXT NOT NULL,
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL,
    UNIQUE (price_list_id, item_id, min_quantity_thousandths)
) STRICT;

CREATE INDEX idx_price_list_items_lookup
    ON price_list_items(price_list_id, item_id, min_quantity_thousandths);

-- Price rows are reference configuration and are replaced as a set. The issued
-- line snapshots the price it charged, so replacing a slab loses no history.

--------------------------------------------------------------------------------
-- 3. Party price-list assignment and party-item special price.
--------------------------------------------------------------------------------
ALTER TABLE parties ADD COLUMN price_list_id TEXT REFERENCES price_lists(id);

CREATE TABLE party_item_prices (
    id              TEXT PRIMARY KEY NOT NULL,
    party_id        TEXT NOT NULL REFERENCES parties(id),
    item_id         TEXT NOT NULL REFERENCES items(id),
    price_paise     INTEGER NOT NULL CHECK (price_paise >= 0),
    effective_from  TEXT NOT NULL CHECK (length(effective_from) = 10),
    effective_to    TEXT CHECK (effective_to IS NULL OR length(effective_to) = 10),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    UNIQUE (party_id, item_id, effective_from),
    CHECK (effective_to IS NULL OR effective_to >= effective_from)
) STRICT;

CREATE INDEX idx_party_item_prices_lookup
    ON party_item_prices(party_id, item_id, effective_from);


--------------------------------------------------------------------------------
-- 4. Schemes.
--
--    `buy_x_get_y`: buy `buy_qty_thousandths`, get `free_qty_thousandths` free.
--    `item_discount` / `category_discount`: `discount_bps` off the line, inside
--    the effective dates.
--
--    The GST treatment of free goods is a legal question, not a code decision:
--    `free_line_gst_treatment` is configurable and `gst_confirmed` records that
--    the owner's CA has signed it off. Nothing here is presented as settled law.
--------------------------------------------------------------------------------
CREATE TABLE schemes (
    id                     TEXT PRIMARY KEY NOT NULL,
    name                   TEXT NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 120),
    scheme_type            TEXT NOT NULL CHECK (scheme_type IN (
                               'buy_x_get_y', 'item_discount', 'category_discount')),
    item_id                TEXT REFERENCES items(id),
    category               TEXT,
    buy_qty_thousandths    INTEGER CHECK (buy_qty_thousandths IS NULL OR buy_qty_thousandths > 0),
    free_qty_thousandths   INTEGER CHECK (free_qty_thousandths IS NULL OR free_qty_thousandths > 0),
    discount_bps           INTEGER NOT NULL DEFAULT 0 CHECK (discount_bps BETWEEN 0 AND 10000),
    effective_from         TEXT NOT NULL CHECK (length(effective_from) = 10),
    effective_to           TEXT CHECK (effective_to IS NULL OR length(effective_to) = 10),
    free_line_gst_treatment TEXT NOT NULL DEFAULT 'same_as_item'
                           CHECK (free_line_gst_treatment IN (
                               'same_as_item', 'zero_rated', 'exempt', 'nil_rated')),
    gst_confirmed          INTEGER NOT NULL DEFAULT 0 CHECK (gst_confirmed IN (0, 1)),
    is_active              INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id              TEXT NOT NULL,
    created_at             TEXT NOT NULL,
    updated_at             TEXT NOT NULL,
    CHECK (effective_to IS NULL OR effective_to >= effective_from),
    CHECK (scheme_type <> 'buy_x_get_y'
           OR (item_id IS NOT NULL AND buy_qty_thousandths IS NOT NULL
               AND free_qty_thousandths IS NOT NULL)),
    CHECK (scheme_type <> 'item_discount' OR item_id IS NOT NULL),
    CHECK (scheme_type <> 'category_discount' OR category IS NOT NULL)
) STRICT;

CREATE INDEX idx_schemes_item ON schemes(item_id, effective_from, effective_to)
    WHERE is_active = 1;
CREATE INDEX idx_schemes_category ON schemes(category, effective_from, effective_to)
    WHERE is_active = 1;

CREATE TRIGGER schemes_no_delete
BEFORE DELETE ON schemes
BEGIN
    SELECT RAISE(ABORT, 'schemes cannot be hard-deleted; deactivate instead');
END;

--------------------------------------------------------------------------------
-- 5. Price provenance on issued lines. A bill says which rule set its price and
--    which scheme (if any) applied. `discount_detail_json` records the ordered
--    compound discount so a later reader can replay it.
--------------------------------------------------------------------------------
ALTER TABLE sales_invoice_lines ADD COLUMN price_source TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN price_list_id TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN scheme_id TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN scheme_label TEXT;
ALTER TABLE sales_invoice_lines ADD COLUMN discount_detail_json TEXT;

--------------------------------------------------------------------------------
-- 6. Credit controls. These are business settings, enforced by the issue path.
--------------------------------------------------------------------------------
ALTER TABLE business_profile
    ADD COLUMN credit_limit_action TEXT NOT NULL DEFAULT 'warn'
    CHECK (credit_limit_action IN ('warn', 'block'));
ALTER TABLE business_profile
    ADD COLUMN overdue_invoice_action TEXT NOT NULL DEFAULT 'warn'
    CHECK (overdue_invoice_action IN ('warn', 'block'));

UPDATE app_meta SET value = '31' WHERE key = 'schema_version';
