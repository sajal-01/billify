-- Expose the additional percentages present in the bundled HSN reference as
-- selectable tax-rate records. Do not change any existing item's rate or HSN history.
INSERT INTO tax_rates (id, rate_bps, cess_bps, description, is_active, effective_from, device_id, created_at, updated_at)
VALUES
    ('tr-1.5', 150, 0, 'GST (1.5%)', 1, NULL, 'SEED', strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    ('tr-6',   600, 0, 'GST (6%)',   1, NULL, 'SEED', strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    ('tr-12', 1200, 0, 'GST (12%)',  1, NULL, 'SEED', strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    ('tr-28', 2800, 0, 'GST (28%)',  1, NULL, 'SEED', strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now'))
ON CONFLICT DO NOTHING;

UPDATE app_meta SET value = '46' WHERE key = 'schema_version';
