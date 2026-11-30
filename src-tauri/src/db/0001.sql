CREATE TABLE app_meta (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT;
INSERT INTO app_meta(key, value) VALUES ('schema_version', '1');
CREATE TABLE device_info (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    device_id TEXT NOT NULL UNIQUE,
        created_at TEXT NOT NULL
) STRICT;
