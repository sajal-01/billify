-- Migration 0030: item variants and stock analytics (B06).
--
-- Adds:
--   1. A parent link on items, so a variant is an ordinary child item with its
--      own SKU, barcode, price and stock. Existing stock, tax and reports keep
--      working because a child is a normal item.
--   2. Attribute values per child (size, colour, or any custom axis).
--   3. An index for rolling variant stock up to the parent.
--
-- Ageing, slow/dead stock and reorder are read-only analyses over the existing
-- append-only ledger; they add no tables and never change weighted-average
-- valuation.

--------------------------------------------------------------------------------
-- 1. Parent link. A parent is a catalogue row that groups children; it carries
--    no stock of its own. Two levels only: a child may not itself be a parent.
--------------------------------------------------------------------------------
ALTER TABLE items ADD COLUMN parent_item_id TEXT REFERENCES items(id);

CREATE INDEX idx_items_parent ON items(parent_item_id)
    WHERE parent_item_id IS NOT NULL AND is_active = 1;

--------------------------------------------------------------------------------
-- 2. Attribute values on the child. One row per axis (size, colour, ...).
--------------------------------------------------------------------------------
CREATE TABLE item_variant_attributes (
    id               TEXT PRIMARY KEY NOT NULL,
    item_id          TEXT NOT NULL REFERENCES items(id),
    attribute_name   TEXT NOT NULL CHECK (length(trim(attribute_name)) > 0 AND length(attribute_name) <= 40),
    attribute_value  TEXT NOT NULL CHECK (length(trim(attribute_value)) > 0 AND length(attribute_value) <= 80),
    ordinal          INTEGER NOT NULL DEFAULT 1 CHECK (ordinal >= 1),
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    UNIQUE (item_id, attribute_name)
) STRICT;

CREATE INDEX idx_item_variant_attributes_item
    ON item_variant_attributes(item_id, ordinal);

CREATE TRIGGER item_variant_attributes_no_delete
BEFORE DELETE ON item_variant_attributes
BEGIN
    SELECT RAISE(ABORT, 'variant attributes cannot be hard-deleted; edit the item instead');
END;

--------------------------------------------------------------------------------
-- 3. Two levels only, and a parent cannot become a child.
--------------------------------------------------------------------------------
CREATE TRIGGER items_variant_depth_is_two
BEFORE INSERT ON items
WHEN NEW.parent_item_id IS NOT NULL
  AND EXISTS (
      SELECT 1 FROM items p
      WHERE p.id = NEW.parent_item_id AND p.parent_item_id IS NOT NULL
  )
BEGIN
    SELECT RAISE(ABORT, 'a variant cannot itself be a variant parent');
END;

CREATE TRIGGER items_variant_parent_cannot_move
BEFORE UPDATE OF parent_item_id ON items
WHEN OLD.parent_item_id IS NOT NULL AND OLD.parent_item_id IS NOT NEW.parent_item_id
BEGIN
    SELECT RAISE(ABORT, 'a variant keeps its parent item');
END;

CREATE TRIGGER items_variant_parent_cannot_be_self
BEFORE UPDATE OF parent_item_id ON items
WHEN NEW.parent_item_id IS NOT NULL AND NEW.parent_item_id = NEW.id
BEGIN
    SELECT RAISE(ABORT, 'an item cannot be its own parent');
END;

UPDATE app_meta SET value = '30' WHERE key = 'schema_version';
