-- Migration 0003: Seed data for tax_rates and hsn_sac_master
-- GST rate structure verified Nov 2026 (post-56th GST Council rationalization,
-- effective 22 Sep 2025). See docs/DECISIONS.md for sources and rationale.

-- device_id uses a placeholder; production seed will use the actual device_id.
-- Using 'SEED' as a recognizable marker for seeded rows.

--------------------------------------------------------------------------------
-- Tax rates (basis points: 100 bps = 1%)
-- Main slabs: 0, 25, 300, 500, 1800, 4000 bps
-- Cess examples included for common cess-applicable goods
--------------------------------------------------------------------------------
INSERT INTO tax_rates (id, rate_bps, cess_bps, description, is_active, effective_from, device_id, created_at, updated_at) VALUES
    ('tr-nil',      0,    0, 'Nil / Exempt (0%)',           1, '2017-07-01', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-0.25',    25,    0, 'Rough diamonds / precious stones (0.25%)', 1, '2017-07-01', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-3',      300,    0, 'Gold / silver / jewellery (3%)',           1, '2017-07-01', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-5',      500,    0, 'Merit rate (5%)',              1, '2025-09-22', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-18',    1800,    0, 'Standard rate (18%)',          1, '2025-09-22', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-40',    4000,    0, 'Demerit / luxury rate (40%)',  1, '2025-09-22', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('tr-40-c12', 4000, 1200, 'Demerit + 12% cess',        1, '2025-09-22', 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z');

-- Update app_meta
UPDATE app_meta SET value = '3' WHERE key = 'schema_version';

--------------------------------------------------------------------------------
-- Starter HSN/SAC codes (small set, user-extendable)
-- Goods HSN codes
--------------------------------------------------------------------------------
INSERT INTO hsn_sac_master (id, code, description, type, default_rate_id, is_active, device_id, created_at, updated_at) VALUES
    ('hsn-1006',  '1006',  'Rice',                                     'goods', 'tr-nil',  1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-1001',  '1001',  'Wheat and meslin',                         'goods', 'tr-nil',  1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-0401',  '0401',  'Milk and cream (not concentrated)',        'goods', 'tr-nil',  1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-3004',  '3004',  'Medicaments (packaged)',                   'goods', 'tr-5',    1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-3401',  '3401',  'Soap and organic surface-active products', 'goods', 'tr-18',   1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-8471',  '8471',  'Automatic data processing machines',      'goods', 'tr-18',   1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-8517',  '8517',  'Telephones and smartphones',               'goods', 'tr-18',   1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-7108',  '7108',  'Gold (unwrought or semi-manufactured)',    'goods', 'tr-3',    1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-8703',  '8703',  'Motor cars and vehicles for transport',    'goods', 'tr-40',   1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('hsn-6109',  '6109',  'T-shirts, singlets and vests (knitted)',   'goods', 'tr-5',    1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z');

-- Service SAC codes
INSERT INTO hsn_sac_master (id, code, description, type, default_rate_id, is_active, device_id, created_at, updated_at) VALUES
    ('sac-9971',  '9971',  'Financial and related services',          'services', 'tr-18', 1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('sac-9983',  '9983',  'Other professional, technical and business services', 'services', 'tr-18', 1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('sac-9954',  '9954',  'Construction services',                   'services', 'tr-18', 1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('sac-9963',  '9963',  'Accommodation, food and beverage services', 'services', 'tr-5', 1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z'),
    ('sac-9985',  '9985',  'Support services',                        'services', 'tr-18', 1, 'SEED', '2026-11-30T00:00:00Z', '2026-11-30T00:00:00Z');
