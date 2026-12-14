-- Migration 0027: item master depth (B03).
--
-- Adds:
--   1. Base/alternate units with exact integer conversion ratios.
--   2. Many barcodes per item, unique among active rows.
--   3. Category, brand and MRP / MRP-inclusive flags.
--   4. Effective-dated GST rates per HSN/SAC.
--   5. Configurable HSN/SAC minimum digits on the business profile.
--   6. Unit ratio and base quantity snapshots on issued document lines.
--
-- Stock remains stored in each item's base unit (items.unit_code). An alternate
-- unit row stores how many thousandths of the base unit one alternate unit
-- contains: 1 CTN = 24 PCS is stored as conversion_ratio_thousandths = 24000.

--------------------------------------------------------------------------------
-- 1. Business profile: configurable HSN/SAC minimum digits.
--------------------------------------------------------------------------------
ALTER TABLE business_profile
    ADD COLUMN hsn_min_digits INTEGER NOT NULL DEFAULT 4
    CHECK (hsn_min_digits BETWEEN 4 AND 8);

--------------------------------------------------------------------------------
-- 2. Item master attributes.
--------------------------------------------------------------------------------
ALTER TABLE items ADD COLUMN category TEXT;
ALTER TABLE items ADD COLUMN brand TEXT;
ALTER TABLE items ADD COLUMN mrp_paise INTEGER NOT NULL DEFAULT 0
    CHECK (mrp_paise >= 0);
ALTER TABLE items ADD COLUMN mrp_inclusive INTEGER NOT NULL DEFAULT 0
    CHECK (mrp_inclusive IN (0, 1));

--------------------------------------------------------------------------------
-- 3. Alternate units. The base unit stays in items.unit_code with an implicit
--    ratio of 1000; at most two alternate rows are allowed per item.
--------------------------------------------------------------------------------
CREATE TABLE item_units (
    id                            TEXT PRIMARY KEY NOT NULL,
    item_id                       TEXT NOT NULL REFERENCES items(id),
    unit_code                     TEXT NOT NULL REFERENCES units(code),
    conversion_ratio_thousandths  INTEGER NOT NULL
                                  CHECK (conversion_ratio_thousandths > 0),
    device_id                     TEXT NOT NULL,
    created_at                    TEXT NOT NULL,
    updated_at                    TEXT NOT NULL,
    UNIQUE (item_id, unit_code)
) STRICT;

CREATE TRIGGER item_units_base_unit_is_not_alternate
BEFORE INSERT ON item_units
WHEN EXISTS (
    SELECT 1 FROM items WHERE id = NEW.item_id AND unit_code = NEW.unit_code
)
BEGIN
    SELECT RAISE(ABORT, 'The base unit cannot also be an alternate unit');
END;

CREATE TRIGGER item_units_max_two_alternates
BEFORE INSERT ON item_units
WHEN (SELECT COUNT(*) FROM item_units WHERE item_id = NEW.item_id) >= 2
BEGIN
    SELECT RAISE(ABORT, 'An item supports a base unit and at most two alternate units');
END;

CREATE INDEX idx_item_units_item ON item_units(item_id);

--------------------------------------------------------------------------------
-- 4. Barcodes. Many per item; a barcode may be reused only after the previous
--    active row is deactivated.
--------------------------------------------------------------------------------
CREATE TABLE item_barcodes (
    id          TEXT PRIMARY KEY NOT NULL,
    item_id     TEXT NOT NULL REFERENCES items(id),
    barcode     TEXT NOT NULL CHECK (length(trim(barcode)) > 0),
    label       TEXT,
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id   TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;

-- Uniqueness applies only to active rows, so a retired barcode can be reused.
CREATE UNIQUE INDEX idx_item_barcodes_active_unique
    ON item_barcodes(barcode)
    WHERE is_active = 1;

CREATE INDEX idx_item_barcodes_item ON item_barcodes(item_id);

--------------------------------------------------------------------------------
-- 5. Effective-dated GST rates per HSN/SAC. The latest row whose effective_from
--    is on or before the document date wins. Existing defaults start at the GST
--    launch date so current catalogue behaviour is unchanged.
--------------------------------------------------------------------------------
CREATE TABLE hsn_rate_history (
    id              TEXT PRIMARY KEY NOT NULL,
    hsn_sac_id      TEXT NOT NULL REFERENCES hsn_sac_master(id),
    tax_rate_id     TEXT NOT NULL REFERENCES tax_rates(id),
    effective_from  TEXT NOT NULL CHECK (length(effective_from) = 10),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    UNIQUE (hsn_sac_id, effective_from)
) STRICT;

CREATE INDEX idx_hsn_rate_history_lookup
    ON hsn_rate_history(hsn_sac_id, effective_from);

INSERT INTO hsn_rate_history (
    id, hsn_sac_id, tax_rate_id, effective_from, device_id, created_at, updated_at
)
SELECT lower(hex(randomblob(16))), h.id, h.default_rate_id, '2017-07-01',
       'migration-0027', '2017-07-01T00:00:00Z', '2017-07-01T00:00:00Z'
FROM hsn_sac_master h
WHERE h.default_rate_id IS NOT NULL;

--------------------------------------------------------------------------------
-- 6. Line snapshots: the selected unit's ratio and the exact base quantity.
--    Existing rows keep ratio 1000 and base quantity 0; stock hooks fall back
--    to the legacy quantity_str for those rows.
--------------------------------------------------------------------------------
ALTER TABLE sales_invoice_lines
    ADD COLUMN unit_conversion_ratio_thousandths INTEGER NOT NULL DEFAULT 1000
    CHECK (unit_conversion_ratio_thousandths > 0);
ALTER TABLE sales_invoice_lines
    ADD COLUMN base_quantity_thousandths INTEGER NOT NULL DEFAULT 0
    CHECK (base_quantity_thousandths >= 0);
ALTER TABLE purchase_bill_lines
    ADD COLUMN unit_conversion_ratio_thousandths INTEGER NOT NULL DEFAULT 1000
    CHECK (unit_conversion_ratio_thousandths > 0);
ALTER TABLE purchase_bill_lines
    ADD COLUMN base_quantity_thousandths INTEGER NOT NULL DEFAULT 0
    CHECK (base_quantity_thousandths >= 0);

UPDATE app_meta SET value = '27' WHERE key = 'schema_version';
