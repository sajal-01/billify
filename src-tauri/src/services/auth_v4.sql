ALTER TABLE users ADD COLUMN recovery_hash TEXT;

CREATE TABLE recovery_throttle (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    failed_attempts INTEGER NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
    retry_after INTEGER NOT NULL DEFAULT 0 CHECK (retry_after >= 0)
) STRICT;
INSERT INTO recovery_throttle (singleton) VALUES (1);
