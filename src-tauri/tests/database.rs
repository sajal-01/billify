// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::db;
use rusqlite::Connection;

#[test]
fn migration_failure_rolls_back_and_retains_backup() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");
    let conn = Connection::open(&path).unwrap();
    // Conflict with the second CREATE, after app_meta would have been created.
    conn.execute_batch(
        "CREATE TABLE device_info(marker TEXT); INSERT INTO device_info VALUES ('original');",
    )
    .unwrap();
    assert!(db::open(&path).is_err());
    let backup_path = std::fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .contains("pre-migration")
        })
        .unwrap()
        .path();
    let backup = Connection::open(backup_path).unwrap();
    for db in [&conn, &backup] {
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name='app_meta'",
                [],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            db.query_row("SELECT marker FROM device_info", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "original"
        );
        assert_eq!(
            db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
}

fn identity(conn: &Connection) -> String {
    conn.query_row("SELECT device_id FROM device_info", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn migrations_are_idempotent_and_pragmas_are_per_connection() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");
    let database = db::open(&path).unwrap();
    let id;
    {
        let conn = database.0.lock().unwrap();
        id = identity(&conn);
        assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
        for (pragma, expected) in [
            ("foreign_keys", 1),
            ("busy_timeout", 5000),
            ("synchronous", 2),
            ("user_version", 6),
        ] {
            let actual: u32 = conn
                .query_row(&format!("PRAGMA {pragma}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(actual, expected);
        }
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }
    drop(database);
    let reopened = db::open(&path).unwrap();
    assert_eq!(identity(&reopened.0.lock().unwrap()), id);
    assert_eq!(
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains("pre-migration"))
            .count(),
        0
    );
}

#[test]
fn pending_migration_backs_up_existing_wal_database_and_restores() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");
    let old = Connection::open(&path).unwrap();
    old.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE recovery_marker(value TEXT); INSERT INTO recovery_marker VALUES ('retained');").unwrap();
    let migrated = db::open(&path).unwrap();
    let backup_path = std::fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().contains("pre-migration"))
        .unwrap()
        .path();
    let backup = Connection::open(backup_path).unwrap();
    let restored_path = temp.path().join("restored.sqlite");
    backup
        .backup(
            rusqlite::MAIN_DB,
            &restored_path,
            None::<fn(rusqlite::backup::Progress)>,
        )
        .unwrap();
    let restored = Connection::open(&restored_path).unwrap();
    assert_eq!(
        restored
            .query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert_eq!(
        restored
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        restored
            .query_row("SELECT value FROM recovery_marker", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    drop(restored);
    let restored = db::open(&restored_path).unwrap();
    assert!(!identity(&restored.0.lock().unwrap()).is_empty());
    assert!(!identity(&migrated.0.lock().unwrap()).is_empty());
}

#[test]
fn online_backup_preserves_device_identity() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    let restored_path = temp.path().join("restored.sqlite");
    conn.backup(
        rusqlite::MAIN_DB,
        &restored_path,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .unwrap();
    let restored = db::open(&restored_path).unwrap();
    assert_eq!(identity(&conn), identity(&restored.0.lock().unwrap()));
}
