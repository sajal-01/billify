-- Migration auth_v3: multiple local users with roles (B11).
--
-- Rebuilds `users` without the single-row constraint so an installation can
-- have an owner plus accountant, cashier and stock-keeper accounts. The
-- existing user (if any) becomes the owner. A separate `auth_throttle` row
-- keeps brute-force throttling global across usernames, and triggers keep at
-- least one active owner and prohibit hard deletion (attribution needs rows).

CREATE TABLE users_v3 (
    id              TEXT PRIMARY KEY NOT NULL,
    username        TEXT NOT NULL COLLATE NOCASE UNIQUE,
    password_hash   TEXT NOT NULL,
    role            TEXT NOT NULL DEFAULT 'owner'
                    CHECK (role IN ('owner', 'accountant', 'cashier', 'stock_keeper')),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at      TEXT NOT NULL,
    failed_attempts INTEGER NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
    retry_after     INTEGER NOT NULL DEFAULT 0 CHECK (retry_after >= 0),
    remember_until  INTEGER NOT NULL DEFAULT 0 CHECK (remember_until >= 0)
) STRICT;

INSERT INTO users_v3 (
    id, username, password_hash, role, is_active, created_at,
    failed_attempts, retry_after, remember_until
)
SELECT id, username, password_hash, 'owner', 1, created_at,
       failed_attempts, retry_after, remember_until
FROM users;

DROP TABLE users;
ALTER TABLE users_v3 RENAME TO users;

CREATE TABLE auth_throttle (
    singleton       INTEGER PRIMARY KEY CHECK (singleton = 1),
    failed_attempts INTEGER NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
    retry_after     INTEGER NOT NULL DEFAULT 0 CHECK (retry_after >= 0)
) STRICT;

INSERT INTO auth_throttle (singleton, failed_attempts, retry_after)
VALUES (1, 0, 0);

CREATE TRIGGER users_no_delete
BEFORE DELETE ON users
BEGIN
    SELECT RAISE(ABORT, 'users cannot be hard-deleted; deactivate instead');
END;

CREATE TRIGGER users_keep_active_owner
BEFORE UPDATE ON users
WHEN OLD.role = 'owner' AND OLD.is_active = 1
     AND (NEW.role <> 'owner' OR NEW.is_active = 0)
     AND (SELECT COUNT(*) FROM users WHERE role = 'owner' AND is_active = 1) <= 1
BEGIN
    SELECT RAISE(ABORT, 'at least one active owner is required');
END;
