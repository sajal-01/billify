-- Migration 0002: Master data foundation
-- Tables: states, business_profile, financial_years, units, tax_rates,
--         hsn_sac_master, parties, items, document_series, audit_log

--------------------------------------------------------------------------------
-- states: GST state/UT codes (Census 2011 based, verified Nov 2026)
--------------------------------------------------------------------------------
CREATE TABLE states (
    code       TEXT PRIMARY KEY NOT NULL CHECK (length(code) = 2),
    name       TEXT NOT NULL,
    is_ut      INTEGER NOT NULL DEFAULT 0 CHECK (is_ut IN (0, 1)),
    is_active  INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
) STRICT;

INSERT INTO states (code, name, is_ut) VALUES
    ('01', 'Jammu and Kashmir',  1),
    ('02', 'Himachal Pradesh',   0),
    ('03', 'Punjab',             0),
    ('04', 'Chandigarh',         1),
    ('05', 'Uttarakhand',        0),
    ('06', 'Haryana',            0),
    ('07', 'Delhi',              1),
    ('08', 'Rajasthan',          0),
    ('09', 'Uttar Pradesh',      0),
    ('10', 'Bihar',              0),
    ('11', 'Sikkim',             0),
    ('12', 'Arunachal Pradesh',  0),
    ('13', 'Nagaland',           0),
    ('14', 'Manipur',            0),
    ('15', 'Mizoram',            0),
    ('16', 'Tripura',            0),
    ('17', 'Meghalaya',          0),
    ('18', 'Assam',              0),
    ('19', 'West Bengal',        0),
    ('20', 'Jharkhand',          0),
    ('21', 'Odisha',             0),
    ('22', 'Chhattisgarh',       0),
    ('23', 'Madhya Pradesh',     0),
    ('24', 'Gujarat',            0),
    ('26', 'Dadra and Nagar Haveli and Daman and Diu', 1),
    ('27', 'Maharashtra',        0),
    ('29', 'Karnataka',          0),
    ('30', 'Goa',                0),
    ('31', 'Lakshadweep',        1),
    ('32', 'Kerala',             0),
    ('33', 'Tamil Nadu',         0),
    ('34', 'Puducherry',         1),
    ('35', 'Andaman and Nicobar Islands', 1),
    ('36', 'Telangana',          0),
    ('37', 'Andhra Pradesh',     0),
    ('38', 'Ladakh',             1),
    ('97', 'Other Territory',    0),
    ('99', 'Centre Jurisdiction', 0);

--------------------------------------------------------------------------------
-- business_profile: one row per business (singleton for now)
-- Logo stored as file path (not blob) — see docs/DECISIONS.md
--------------------------------------------------------------------------------
CREATE TABLE business_profile (
    id                TEXT PRIMARY KEY NOT NULL,
    legal_name        TEXT NOT NULL CHECK (length(trim(legal_name)) > 0),
    trade_name        TEXT,
    gstin             TEXT CHECK (gstin IS NULL OR length(gstin) = 15),
    pan               TEXT CHECK (pan IS NULL OR length(pan) = 10),
    registration_type TEXT NOT NULL DEFAULT 'unregistered'
                      CHECK (registration_type IN ('regular', 'composition', 'unregistered')),
    address_line1     TEXT,
    address_line2     TEXT,
    city              TEXT,
    state_code        TEXT REFERENCES states(code),
    pincode           TEXT CHECK (pincode IS NULL OR length(pincode) = 6),
    phone             TEXT,
    email             TEXT,
    logo_path         TEXT,
    bank_name         TEXT,
    bank_account_no   TEXT,
    bank_ifsc         TEXT,
    bank_branch       TEXT,
    bank_upi_id       TEXT,
    invoice_terms     TEXT,
    invoice_footer    TEXT,
    is_active         INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    deleted_at        TEXT,
    device_id         TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;

--------------------------------------------------------------------------------
-- financial_years
--------------------------------------------------------------------------------
CREATE TABLE financial_years (
    id          TEXT PRIMARY KEY NOT NULL,
    label       TEXT NOT NULL UNIQUE CHECK (length(label) >= 7),
    start_date  TEXT NOT NULL CHECK (length(start_date) = 10),
    end_date    TEXT NOT NULL CHECK (length(end_date) = 10),
    is_active   INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
    is_locked   INTEGER NOT NULL DEFAULT 0 CHECK (is_locked IN (0, 1)),
    device_id   TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    CHECK (start_date < end_date)
) STRICT;

--------------------------------------------------------------------------------
-- units: UQC-aligned codes per CBIC e-invoice/e-way bill specifications
--------------------------------------------------------------------------------
CREATE TABLE units (
    code        TEXT PRIMARY KEY NOT NULL CHECK (length(code) >= 2),
    description TEXT NOT NULL CHECK (length(trim(description)) > 0),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
) STRICT;

INSERT INTO units (code, description) VALUES
    ('BAG', 'Bags'),
    ('BAL', 'Bale'),
    ('BDL', 'Bundles'),
    ('BKL', 'Buckles'),
    ('BOU', 'Billion of Units'),
    ('BOX', 'Box'),
    ('BTL', 'Bottles'),
    ('BUN', 'Bunches'),
    ('CAN', 'Cans'),
    ('CBM', 'Cubic Metres'),
    ('CCM', 'Cubic Centimetres'),
    ('CMS', 'Centimetres'),
    ('CTN', 'Cartons'),
    ('DOZ', 'Dozens'),
    ('DRM', 'Drums'),
    ('GGK', 'Great Gross'),
    ('GMS', 'Grammes'),
    ('GRS', 'Gross'),
    ('GYD', 'Gross Yards'),
    ('KGS', 'Kilograms'),
    ('KLR', 'Kilolitre'),
    ('KME', 'Kilometre'),
    ('LTR', 'Litres'),
    ('MLT', 'Millitre'),
    ('MTR', 'Metres'),
    ('MTS', 'Metric Ton'),
    ('NOS', 'Numbers'),
    ('OTH', 'Others'),
    ('PAC', 'Packs'),
    ('PCS', 'Pieces'),
    ('PRS', 'Pairs'),
    ('QTL', 'Quintal'),
    ('ROL', 'Rolls'),
    ('SET', 'Sets'),
    ('SQF', 'Square Feet'),
    ('SQM', 'Square Metres'),
    ('SQY', 'Square Yards'),
    ('TBS', 'Tablets'),
    ('TGM', 'Ten Gross'),
    ('THD', 'Thousands'),
    ('TON', 'Tonnes'),
    ('TUB', 'Tubes'),
    ('UGS', 'US Gallons'),
    ('UNT', 'Units'),
    ('YDS', 'Yards');

--------------------------------------------------------------------------------
-- tax_rates: GST slabs stored as basis points (1 bp = 0.01%)
-- Post-rationalization structure (56th GST Council, effective 22 Sep 2025):
--   0%, 0.25%, 3%, 5%, 18%, 40% (see docs/DECISIONS.md)
-- Cess is a separate additive rate; cess_bps is non-null only for cess-applicable slabs
--------------------------------------------------------------------------------
CREATE TABLE tax_rates (
    id            TEXT PRIMARY KEY NOT NULL,
    rate_bps      INTEGER NOT NULL CHECK (rate_bps >= 0),
    cess_bps      INTEGER NOT NULL DEFAULT 0 CHECK (cess_bps >= 0),
    description   TEXT NOT NULL,
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    effective_from TEXT,
    device_id     TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    UNIQUE (rate_bps, cess_bps)
) STRICT;

--------------------------------------------------------------------------------
-- hsn_sac_master: user-extendable with a small starter set
--------------------------------------------------------------------------------
CREATE TABLE hsn_sac_master (
    id              TEXT PRIMARY KEY NOT NULL,
    code            TEXT NOT NULL UNIQUE CHECK (length(code) >= 4),
    description     TEXT NOT NULL CHECK (length(trim(description)) > 0),
    type            TEXT NOT NULL DEFAULT 'goods' CHECK (type IN ('goods', 'services')),
    default_rate_id TEXT REFERENCES tax_rates(id),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    device_id       TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;

--------------------------------------------------------------------------------
-- parties: customers, vendors, or both
--------------------------------------------------------------------------------
CREATE TABLE parties (
    id                      TEXT PRIMARY KEY NOT NULL,
    name                    TEXT NOT NULL CHECK (length(trim(name)) > 0),
    party_type              TEXT NOT NULL CHECK (party_type IN ('customer', 'vendor', 'both')),
    gstin                   TEXT CHECK (gstin IS NULL OR length(gstin) = 15),
    pan                     TEXT CHECK (pan IS NULL OR length(pan) = 10),
    billing_address_line1   TEXT,
    billing_address_line2   TEXT,
    billing_city            TEXT,
    billing_state_code      TEXT REFERENCES states(code),
    billing_pincode         TEXT CHECK (billing_pincode IS NULL OR length(billing_pincode) = 6),
    shipping_address_line1  TEXT,
    shipping_address_line2  TEXT,
    shipping_city           TEXT,
    shipping_state_code     TEXT REFERENCES states(code),
    shipping_pincode        TEXT CHECK (shipping_pincode IS NULL OR length(shipping_pincode) = 6),
    phone                   TEXT,
    email                   TEXT,
    credit_days             INTEGER NOT NULL DEFAULT 0 CHECK (credit_days >= 0),
    credit_limit_paise      INTEGER NOT NULL DEFAULT 0 CHECK (credit_limit_paise >= 0),
    opening_balance_paise   INTEGER NOT NULL DEFAULT 0,
    opening_balance_type    TEXT NOT NULL DEFAULT 'dr' CHECK (opening_balance_type IN ('dr', 'cr')),
    is_active               INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    deleted_at              TEXT,
    device_id               TEXT NOT NULL,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL
) STRICT;

-- GSTIN is unique per active party (allow NULL for unregistered)
CREATE UNIQUE INDEX idx_parties_gstin ON parties(gstin) WHERE gstin IS NOT NULL AND is_active = 1;

--------------------------------------------------------------------------------
-- items: goods and services
--------------------------------------------------------------------------------
CREATE TABLE items (
    id                   TEXT PRIMARY KEY NOT NULL,
    name                 TEXT NOT NULL CHECK (length(trim(name)) > 0),
    sku                  TEXT,
    hsn_sac_id           TEXT REFERENCES hsn_sac_master(id),
    unit_code            TEXT NOT NULL REFERENCES units(code),
    tax_rate_id          TEXT REFERENCES tax_rates(id),
    sale_price_paise     INTEGER NOT NULL DEFAULT 0 CHECK (sale_price_paise >= 0),
    purchase_price_paise INTEGER NOT NULL DEFAULT 0 CHECK (purchase_price_paise >= 0),
    is_service           INTEGER NOT NULL DEFAULT 0 CHECK (is_service IN (0, 1)),
    track_stock          INTEGER NOT NULL DEFAULT 1 CHECK (track_stock IN (0, 1)),
    reorder_level        INTEGER NOT NULL DEFAULT 0 CHECK (reorder_level >= 0),
    tax_inclusive         INTEGER NOT NULL DEFAULT 0 CHECK (tax_inclusive IN (0, 1)),
    is_active            INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    deleted_at           TEXT,
    device_id            TEXT NOT NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX idx_items_sku ON items(sku) WHERE sku IS NOT NULL AND is_active = 1;

--------------------------------------------------------------------------------
-- document_series: per-device, per-FY document numbering
--------------------------------------------------------------------------------
CREATE TABLE document_series (
    id               TEXT PRIMARY KEY NOT NULL,
    doc_type         TEXT NOT NULL CHECK (doc_type IN (
        'sales_invoice', 'purchase_invoice', 'credit_note', 'debit_note',
        'quotation', 'sales_order', 'purchase_order', 'delivery_challan',
        'receipt', 'payment', 'journal'
    )),
    prefix           TEXT NOT NULL CHECK (length(prefix) >= 1),
    next_number      INTEGER NOT NULL DEFAULT 1 CHECK (next_number >= 1),
    financial_year_id TEXT NOT NULL REFERENCES financial_years(id),
    device_id        TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    UNIQUE (doc_type, prefix, financial_year_id, device_id)
) STRICT;

--------------------------------------------------------------------------------
-- audit_log: append-only, trigger-enforced immutability
--------------------------------------------------------------------------------
CREATE TABLE audit_log (
    id          TEXT PRIMARY KEY NOT NULL,
    entity      TEXT NOT NULL CHECK (length(entity) > 0),
    entity_id   TEXT NOT NULL,
    action      TEXT NOT NULL CHECK (action IN ('create', 'update', 'delete', 'restore')),
    actor       TEXT,
    before_json TEXT,
    after_json  TEXT,
    device_id   TEXT NOT NULL,
    at          TEXT NOT NULL
) STRICT;

-- Trigger: block UPDATE on audit_log
CREATE TRIGGER audit_log_no_update
BEFORE UPDATE ON audit_log
BEGIN
    SELECT RAISE(ABORT, 'audit_log rows are immutable: UPDATE is prohibited');
END;

-- Trigger: block DELETE on audit_log
CREATE TRIGGER audit_log_no_delete
BEFORE DELETE ON audit_log
BEGIN
    SELECT RAISE(ABORT, 'audit_log rows are immutable: DELETE is prohibited');
END;

--------------------------------------------------------------------------------
-- Additional indexes for query performance
--------------------------------------------------------------------------------
CREATE INDEX idx_parties_name ON parties(name) WHERE is_active = 1;
CREATE INDEX idx_parties_party_type ON parties(party_type) WHERE is_active = 1;
CREATE INDEX idx_items_name ON items(name) WHERE is_active = 1;
CREATE INDEX idx_items_hsn ON items(hsn_sac_id) WHERE is_active = 1;
CREATE INDEX idx_hsn_sac_code ON hsn_sac_master(code);
CREATE INDEX idx_audit_log_entity ON audit_log(entity, entity_id);
CREATE INDEX idx_audit_log_at ON audit_log(at);
CREATE INDEX idx_document_series_fy ON document_series(financial_year_id);

--------------------------------------------------------------------------------
-- Update app_meta schema_version
--------------------------------------------------------------------------------
UPDATE app_meta SET value = '2' WHERE key = 'schema_version';
