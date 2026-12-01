-- Copyright (c) 2026-27 tectune.in. All rights reserved.
-- SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

CREATE TABLE users (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    id TEXT NOT NULL UNIQUE,
    username TEXT NOT NULL COLLATE NOCASE UNIQUE,
    password_hash TEXT NOT NULL,
    created_at TEXT NOT NULL,
    failed_attempts INTEGER NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
    retry_after INTEGER NOT NULL DEFAULT 0 CHECK (retry_after >= 0)
) STRICT;
