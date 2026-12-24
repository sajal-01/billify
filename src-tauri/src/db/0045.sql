-- Replace the legacy demonstration engine without rewriting an applied migration.
UPDATE wally_settings SET engine = 'litert' WHERE engine IN ('stub', 'external');
UPDATE app_meta SET value = '45' WHERE key = 'schema_version';
