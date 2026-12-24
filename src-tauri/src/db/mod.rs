// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use rusqlite::{Connection, OptionalExtension};
use rusqlite_migration::{M, Migrations};
use std::{path::Path, sync::Mutex, time::Duration};

pub mod agent_seed;

pub struct Database(pub Mutex<Connection>);
pub type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const MIGRATION_SQL: &[&str] = &[
    include_str!("0001.sql"),
    include_str!("0002.sql"),
    include_str!("0003.sql"),
    include_str!("0004.sql"),
    include_str!("0005.sql"),
    include_str!("0006.sql"),
    include_str!("0007.sql"),
    include_str!("0008.sql"),
    include_str!("0009.sql"),
    include_str!("0010.sql"),
    include_str!("0011.sql"),
    include_str!("0012.sql"),
    include_str!("0013.sql"),
    include_str!("0014.sql"),
    include_str!("0015.sql"),
    include_str!("0016.sql"),
    include_str!("0017.sql"),
    include_str!("0018.sql"),
    include_str!("0019.sql"),
    include_str!("0020.sql"),
    include_str!("0021.sql"),
    include_str!("0022.sql"),
    include_str!("0023.sql"),
    include_str!("0024.sql"),
    include_str!("0025.sql"),
    include_str!("0026.sql"),
    include_str!("0027.sql"),
    include_str!("0028.sql"),
    include_str!("0029.sql"),
    include_str!("0030.sql"),
    include_str!("0031.sql"),
    include_str!("0032.sql"),
    include_str!("0033.sql"),
    include_str!("0034.sql"),
    include_str!("0035.sql"),
    include_str!("0036.sql"),
    include_str!("0037.sql"),
    include_str!("0038.sql"),
    include_str!("0039.sql"),
    include_str!("0040.sql"),
    include_str!("0041.sql"),
    include_str!("0042.sql"),
    include_str!("0043.sql"),
    include_str!("0044.sql"),
    include_str!("0045.sql"),
    include_str!("0046.sql"),
];

fn migrations() -> Migrations<'static> {
    Migrations::new(MIGRATION_SQL.iter().map(|sql| M::up(sql)).collect())
}

#[cfg(test)]
pub fn migrations_for_test() -> Migrations<'static> {
    migrations()
}

pub fn migrations_prefix_for_test(count: usize) -> Migrations<'static> {
    migrations_prefix(count)
}

pub(crate) const fn schema_version() -> u32 {
    MIGRATION_SQL.len() as u32
}

pub(crate) fn migrations_prefix(count: usize) -> Migrations<'static> {
    Migrations::new(
        MIGRATION_SQL[..count]
            .iter()
            .map(|sql| M::up(sql))
            .collect(),
    )
}

pub fn open(path: &Path) -> DbResult<Database> {
    open_with_backup(path, |conn, backup| {
        conn.backup(
            rusqlite::MAIN_DB,
            backup,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        let copy = Connection::open_with_flags(backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let quick_check: String = copy.pragma_query_value(None, "quick_check", |row| row.get(0))?;
        let has_bad_fk = copy
            .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
            .optional()?
            .is_some();
        if quick_check != "ok" || has_bad_fk {
            return Err("Pre-migration backup failed integrity verification".into());
        }
        Ok(())
    })
}

fn open_with_backup(
    path: &Path,
    backup: impl FnOnce(&Connection, &Path) -> DbResult<()>,
) -> DbResult<Database> {
    let existed = path.exists();
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_millis(5000))?;
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > schema_version() {
        return Err("Database schema is newer than this Gintee version".into());
    }
    conn.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
    )?;
    if existed && (version as usize) < MIGRATION_SQL.len() {
        // Never overwrite a previous recovery point, including after a failed migration.
        let backup_path = path.with_file_name(format!(
            "billing.pre-migration-{}.sqlite",
            uuid::Uuid::now_v7()
        ));
        backup(&conn, &backup_path)?;
    }
    if (version as usize) < MIGRATION_SQL.len() {
        // Table-rebuild migrations (e.g. 0008.sql rebuilding document_series)
        // require foreign_keys=OFF outside the migration transaction, then
        // immediate FK verification.
        conn.execute_batch("PRAGMA foreign_keys=OFF;")?;
        migrations().to_latest(&mut conn)?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        let fk_violation: Option<String> = conn
            .query_row("PRAGMA foreign_key_check", [], |r| r.get(0))
            .optional()?;
        if fk_violation.is_some() {
            return Err("Foreign key integrity check failed after migration".into());
        }
    }
    // Registry contracts are seeded from Rust so the stored schemas cannot
    // drift from the ones the pipeline validates against.
    agent_seed::seed_agent_registry(&conn)?;
    agent_seed::seed_agent_coverage(&conn)?;
    let tx = conn.transaction()?;
    let has_device: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM device_info WHERE singleton=1)",
        [],
        |r| r.get(0),
    )?;
    if !has_device {
        tx.execute(
            "INSERT INTO device_info(singleton, device_id, created_at) VALUES (1, ?1, ?2)",
            rusqlite::params![
                uuid::Uuid::now_v7().to_string(),
                chrono::Utc::now().to_rfc3339()
            ],
        )?;
    }
    tx.commit()?;
    if (version as usize) < MIGRATION_SQL.len() {
        crate::services::accounting::backfill_on_open_connection(&mut conn)
            .map_err(|e| std::io::Error::other(e.message))?;
    }
    Ok(Database(Mutex::new(conn)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_failure_prevents_migration() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("billing.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE recovery_marker(value TEXT); INSERT INTO recovery_marker VALUES ('retained');").unwrap();
        let mut attempted = false;
        let result = open_with_backup(&path, |_, _| {
            attempted = true;
            Err(std::io::Error::other("injected backup failure").into())
        });
        assert!(attempted);
        assert!(result.is_err());
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name IN ('app_meta', 'device_info')",
                [],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("SELECT value FROM recovery_marker", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "retained"
        );
    }
}
