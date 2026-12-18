-- Migration 0041: G01 GSTIN verification on parties and optional lookup provider.
--
-- Additive only: existing rows are not rewritten or dropped.
-- 1. parties gains gstin_status, gstin_verified_on and gstin_verification_source.
-- 2. gstin_lookup_cache caches provider lookup results by GSTIN.
-- 3. gstin_provider_settings stores the opt-in lookup provider configuration
--    (disabled by default; the API key itself lives in the OS keychain).

ALTER TABLE parties ADD COLUMN gstin_status TEXT
    CHECK (gstin_status IS NULL OR gstin_status IN
           ('unverified', 'active', 'cancelled', 'suspended', 'inactive', 'unknown'));

ALTER TABLE parties ADD COLUMN gstin_verified_on TEXT
    CHECK (gstin_verified_on IS NULL OR length(gstin_verified_on) = 10);

ALTER TABLE parties ADD COLUMN gstin_verification_source TEXT;

CREATE TABLE gstin_lookup_cache (
    gstin        TEXT PRIMARY KEY NOT NULL CHECK (length(gstin) = 15),
    status       TEXT NOT NULL CHECK (status IN
                    ('active', 'cancelled', 'suspended', 'inactive', 'unknown')),
    legal_name   TEXT,
    trade_name   TEXT,
    state_code   TEXT,
    address      TEXT,
    source       TEXT NOT NULL,
    verified_on  TEXT NOT NULL CHECK (length(verified_on) = 10),
    raw_json     TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
) STRICT;

CREATE TABLE gstin_provider_settings (
    singleton     INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
    enabled       INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    provider_name TEXT NOT NULL DEFAULT '',
    endpoint_url  TEXT,
    auth_header   TEXT NOT NULL DEFAULT 'Authorization',
    auth_scheme   TEXT NOT NULL DEFAULT 'Bearer',
    cache_days    INTEGER NOT NULL DEFAULT 30 CHECK (cache_days BETWEEN 0 AND 365),
    updated_by    TEXT,
    updated_at    TEXT NOT NULL
) STRICT;

INSERT INTO gstin_provider_settings (
    singleton, enabled, provider_name, endpoint_url, updated_at
) VALUES (1, 0, '', NULL, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

UPDATE app_meta SET value = '41' WHERE key = 'schema_version';
