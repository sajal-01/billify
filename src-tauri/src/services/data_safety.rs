// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::{
    AppError,
    audit::record_audit,
    backup_bundle::{SnapshotMetadata, read_bundle, write_bundle},
    data_export::{write_export, write_zip},
};
use crate::db::{self, Database};
use age::secrecy::SecretString;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Seek, Write},
    path::Path,
    time::Duration,
};
use tempfile::{NamedTempFile, TempDir};
use uuid::Uuid;

const SETTINGS: &str = "backup.settings";
const LAST: &str = "backup.last_verified";
const PARENT: &str = "backup.last_snapshot_id";
const DAILY: &str = "backup.last_automatic_day";
const APPLIED: &str = "backup.applied_restore_operation";
const PENDING: &str = "pending-restore";
const BUNDLE: &str = "snapshot.billify";
const RESTORE_FAILED: &str = "restore-failed";

#[derive(Clone, Copy, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct BackupSettings {
    pub retention_count: u32,
    pub warning_days: u32,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            retention_count: 7,
            warning_days: 7,
        }
    }
}

#[derive(Serialize, Type)]
pub struct BackupStatus {
    pub last_backup_at: Option<String>,
    pub warning: bool,
    pub settings: BackupSettings,
    pub native_dialogs: bool,
    pub restore_pending: bool,
    pub restore_failed: bool,
}

#[derive(Serialize, Type)]
pub struct BackupAction {
    pub message: String,
    pub restart_required: bool,
}

#[derive(Serialize, Type)]
pub struct BackupActivity {
    pub id: String,
    pub timestamp: String,
    pub action: String,
    pub kind: Option<String>,
}

pub fn get_backup_activity(db: &Database, all: bool) -> Result<Vec<BackupActivity>, AppError> {
    let conn = db.0.lock().map_err(internal("database_lock"))?;
    let mut statement = conn
        .prepare(
            "SELECT id, at, action,
                    CASE WHEN action = 'create' AND json_valid(after_json) THEN
                        CASE json_extract(after_json, '$.kind')
                            WHEN 'manual' THEN 'manual'
                            WHEN 'daily' THEN 'daily'
                            WHEN 'exit' THEN 'exit'
                        END
                    END AS kind
             FROM audit_log
             WHERE entity = 'data_backup' AND action IN ('create', 'restore')
             ORDER BY at DESC, rowid DESC LIMIT ?1",
        )
        .map_err(internal("backup_activity_prepare"))?;
    let rows = statement
        .query_map([if all { -1 } else { 5 }], |row| {
            Ok(BackupActivity {
                id: row.get(0)?,
                timestamp: row.get(1)?,
                action: row.get(2)?,
                kind: row.get(3)?,
            })
        })
        .map_err(internal("backup_activity_query"))?;
    rows.collect::<rusqlite::Result<_>>()
        .map_err(internal("backup_activity_read"))
}

fn problem(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn invalid_db() -> AppError {
    problem(
        "INVALID_BACKUP",
        "The backup database failed its integrity, schema, or accounting check.",
    )
}

fn internal<E>(operation: &'static str) -> impl FnOnce(E) -> AppError {
    move |_| AppError::internal(operation)
}

fn meta(conn: &Connection, key: &str) -> Result<Option<String>, AppError> {
    conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(internal("backup_read_meta"))
}

fn put_meta(conn: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    conn.execute("INSERT INTO app_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])
        .map_err(internal("backup_write_meta"))?;
    Ok(())
}

fn device(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton=1",
        [],
        |r| r.get(0),
    )
    .map_err(internal("backup_device"))
}

fn valid_settings(settings: BackupSettings) -> bool {
    (1..=365).contains(&settings.retention_count) && (1..=365).contains(&settings.warning_days)
}

fn settings(conn: &Connection) -> Result<BackupSettings, AppError> {
    let Some(value) = meta(conn, SETTINGS)? else {
        return Ok(BackupSettings::default());
    };
    let parsed = serde_json::from_str(&value).map_err(internal("backup_settings_decode"))?;
    if !valid_settings(parsed) {
        return Err(internal("backup_settings_range")(()));
    }
    Ok(parsed)
}

pub fn get_backup_status(db: &Database, dir: &Path) -> Result<BackupStatus, AppError> {
    let conn = db.0.lock().map_err(internal("database_lock"))?;
    let settings = settings(&conn)?;
    let last_backup_at = meta(&conn, LAST)?;
    let cutoff = Utc::now() - chrono::Duration::days(i64::from(settings.warning_days));
    let warning = last_backup_at
        .as_deref()
        .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
        .is_none_or(|at| at.with_timezone(&Utc) <= cutoff || at.with_timezone(&Utc) > Utc::now());
    Ok(BackupStatus {
        last_backup_at,
        warning,
        settings,
        native_dialogs: cfg!(any(desktop, target_os = "android")),
        restore_pending: dir.join(PENDING).exists(),
        restore_failed: dir.join(RESTORE_FAILED).exists(),
    })
}

pub fn set_backup_settings(db: &Database, settings: BackupSettings) -> Result<(), AppError> {
    if !valid_settings(settings) {
        return Err(problem(
            "VALIDATION_ERROR",
            "Retention and warning values must be between 1 and 365.",
        ));
    }
    let mut conn = db.0.lock().map_err(internal("database_lock"))?;
    let tx = conn.transaction().map_err(internal("backup_settings_tx"))?;
    let before = meta(&tx, SETTINGS)?;
    let after = serde_json::to_string(&settings).map_err(internal("backup_settings_encode"))?;
    let dev = device(&tx)?;
    put_meta(&tx, SETTINGS, &after)?;
    record_audit(
        &tx,
        "backup_settings",
        &dev,
        "update",
        Some(&dev),
        before.as_deref(),
        Some(&after),
        &dev,
    )
    .map_err(internal("backup_settings_audit"))?;
    tx.commit().map_err(internal("backup_settings_commit"))
}

fn passphrase(password: Option<String>) -> Result<Option<SecretString>, AppError> {
    if password
        .as_ref()
        .is_some_and(|p| p.is_empty() || p.len() > 1024)
    {
        return Err(problem(
            "VALIDATION_ERROR",
            "Enter a nonempty passphrase of at most 1024 UTF-8 bytes.",
        ));
    }
    Ok(password.map(Into::into))
}

fn version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

fn metadata(conn: &Connection) -> Result<SnapshotMetadata, AppError> {
    Ok(SnapshotMetadata {
        snapshot_id: Uuid::now_v7().to_string(),
        parent_snapshot_id: meta(conn, PARENT)?,
        device_id: device(conn)?,
        schema_version: version(conn).map_err(internal("backup_schema"))?,
        app_version: env!("CARGO_PKG_VERSION").into(),
        checksum: String::new(),
        created_at: Utc::now().to_rfc3339(),
    })
}

fn workspace(dir: &Path) -> Result<TempDir, AppError> {
    fs::create_dir_all(dir).map_err(internal("backup_create_app_dir"))?;
    tempfile::Builder::new()
        .prefix(".backup-work-")
        .tempdir_in(dir)
        .map_err(internal("backup_work_dir"))
}

fn open_readonly(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    Ok(conn)
}

fn validate_integrity(conn: &Connection, full: bool) -> Result<(), AppError> {
    let ok: String = conn
        .pragma_query_value(
            None,
            if full {
                "integrity_check"
            } else {
                "quick_check"
            },
            |r| r.get(0),
        )
        .map_err(|_| invalid_db())?;
    let fk_violation = conn
        .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
        .optional()
        .map_err(|_| invalid_db())?;
    if ok != "ok" || fk_violation.is_some() {
        return Err(invalid_db());
    }
    Ok(())
}

fn validate_accounting(conn: &Connection) -> Result<(), AppError> {
    let found: bool = conn
        .query_row(
            "SELECT EXISTS(
        SELECT 1 FROM journal_entries e LEFT JOIN journal_lines l ON l.journal_entry_id=e.id
        GROUP BY e.id HAVING COUNT(l.id)<2 OR SUM(l.debit_paise) <> SUM(l.credit_paise))",
            [],
            |r| r.get(0),
        )
        .map_err(|_| invalid_db())?;
    // Read the independent trial-balance totals without SQLite's i64 aggregate ceiling.
    let mut stmt = conn
        .prepare("SELECT debit_paise, credit_paise FROM journal_lines ORDER BY account_id")
        .map_err(|_| invalid_db())?;
    let lines = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(|_| invalid_db())?;
    let (mut debits, mut credits) = (0i128, 0i128);
    for line in lines {
        let (d, c) = line.map_err(|_| invalid_db())?;
        debits += i128::from(d);
        credits += i128::from(c);
    }
    if found || debits != credits {
        return Err(problem(
            "INVALID_ACCOUNTING",
            "Restore rejected: a journal entry or the trial balance is not balanced.",
        ));
    }
    Ok(())
}

type SchemaObject = (String, String, String, Option<String>);

fn schema_objects(conn: &Connection) -> rusqlite::Result<Vec<SchemaObject>> {
    let mut stmt = conn.prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY type, name")?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
}

fn validate_source(path: &Path, info: &SnapshotMetadata) -> Result<(), AppError> {
    let conn = open_readonly(path).map_err(|_| invalid_db())?;
    if version(&conn).map_err(|_| invalid_db())? != info.schema_version {
        return Err(invalid_db());
    }
    let mut expected = Connection::open_in_memory().map_err(internal("backup_schema_template"))?;
    db::migrations_prefix(info.schema_version as usize)
        .to_latest(&mut expected)
        .map_err(internal("backup_schema_template"))?;
    if schema_objects(&conn).map_err(|_| invalid_db())?
        != schema_objects(&expected).map_err(internal("backup_schema_template"))?
    {
        return Err(invalid_db());
    }
    validate_integrity(&conn, true)?;
    if device(&conn).map_err(|_| invalid_db())? != info.device_id {
        return Err(invalid_db());
    }
    Ok(())
}

fn snapshot(conn: &Connection, path: &Path, app_dir: &Path) -> Result<(), AppError> {
    conn.backup(
        rusqlite::MAIN_DB,
        path,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .map_err(internal("sqlite_online_backup"))?;
    let snap = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(internal("backup_verify_open"))?;
    snap.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;",
    )
    .map_err(internal("backup_snapshot_pragma"))?;
    super::setup::capture_legacy_logo(&snap, app_dir)?;
    validate_integrity(&snap, false)
}

fn make_bundle(
    conn: &Connection,
    dir: &Path,
    output: impl Write,
    info: SnapshotMetadata,
    password: Option<&SecretString>,
) -> Result<SnapshotMetadata, AppError> {
    let work = workspace(dir)?;
    let path = work.path().join("snapshot.sqlite");
    snapshot(conn, &path, dir)?;
    write_bundle(&path, output, info, password)
}

fn publish_bundle(
    conn: &Connection,
    dir: &Path,
    target: &Path,
    info: SnapshotMetadata,
    password: Option<&SecretString>,
) -> Result<SnapshotMetadata, AppError> {
    let parent = target
        .parent()
        .filter(|parent| parent.is_dir())
        .ok_or_else(|| problem("INVALID_DESTINATION", "Choose an existing backup folder."))?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(internal("backup_output_temp"))?;
    let mut output = BufWriter::new(temporary.as_file_mut());
    let info = make_bundle(conn, dir, &mut output, info, password)?;
    output.flush().map_err(internal("backup_output_flush"))?;
    drop(output);
    temporary
        .as_file()
        .sync_all()
        .map_err(internal("backup_output_sync"))?;
    temporary.persist_noclobber(target).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            problem(
                "DESTINATION_EXISTS",
                "Choose a new filename; existing backups are not overwritten.",
            )
        } else {
            AppError::internal("backup_output_publish")
        }
    })?;
    Ok(info)
}

fn record_completed(
    conn: &mut Connection,
    info: &SnapshotMetadata,
    kind: &str,
) -> Result<(), AppError> {
    let tx = conn.transaction().map_err(internal("backup_record_tx"))?;
    put_meta(&tx, LAST, &info.created_at)?;
    put_meta(&tx, PARENT, &info.snapshot_id)?;
    if kind == "daily" || kind == "exit" {
        put_meta(&tx, DAILY, &Utc::now().date_naive().to_string())?;
    }
    let audit = serde_json::json!({"kind":kind,"snapshot":info}).to_string();
    record_audit(
        &tx,
        "data_backup",
        &info.snapshot_id,
        "create",
        Some(&info.device_id),
        None,
        Some(&audit),
        &info.device_id,
    )
    .map_err(internal("backup_record_audit"))?;
    tx.commit().map_err(internal("backup_record_commit"))
}

pub fn backup_to_path(
    db: &Database,
    dir: &Path,
    target: &Path,
    password: Option<String>,
) -> Result<(), AppError> {
    let password = passphrase(password)?;
    let mut conn = db.0.lock().map_err(internal("database_lock"))?;
    let info = publish_bundle(&conn, dir, target, metadata(&conn)?, password.as_ref())?;
    record_completed(&mut conn, &info, "manual")
}

/// Always takes a verified backup before an update install, even if the daily
/// rolling backup already ran today. Returns the path of the verified bundle.
pub fn pre_update_backup(db: &Database, dir: &Path) -> Result<std::path::PathBuf, AppError> {
    let backup_dir = dir.join("backups").join("pre-update");
    fs::create_dir_all(&backup_dir).map_err(internal("pre_update_dir"))?;
    let target = backup_dir.join(format!("{}.billify", Uuid::now_v7()));
    backup_to_path(db, dir, &target, None)?;
    Ok(target)
}

pub fn backup_to_writer(
    db: &Database,
    dir: &Path,
    writer: impl Write,
    password: Option<String>,
) -> Result<(), AppError> {
    let password = passphrase(password)?;
    let mut conn = db.0.lock().map_err(internal("database_lock"))?;
    // Finish verification and encryption privately before sending bytes to a document provider.
    let mut work = tempfile::tempfile_in(dir).map_err(internal("backup_provider_temp"))?;
    let mut packed = BufWriter::new(&mut work);
    let info = make_bundle(&conn, dir, &mut packed, metadata(&conn)?, password.as_ref())?;
    packed.flush().map_err(internal("backup_provider_flush"))?;
    drop(packed);
    use std::io::Seek as _;
    work.rewind().map_err(internal("backup_provider_rewind"))?;
    let mut out = BufWriter::new(writer);
    io::copy(&mut work, &mut out).map_err(internal("backup_provider_write"))?;
    out.flush().map_err(internal("backup_provider_flush"))?;
    record_completed(&mut conn, &info, "manual")
}

fn uuid_name(path: &Path, extension: &str) -> Option<Uuid> {
    if path.extension()?.to_str()? != extension {
        return None;
    }
    let id = Uuid::parse_str(path.file_stem()?.to_str()?).ok()?;
    (id.get_version_num() == 7 && path.file_stem()?.to_str()? == id.to_string()).then_some(id)
}

pub fn rolling_backup(db: &Database, dir: &Path, on_exit: bool) -> Result<bool, AppError> {
    let mut conn = db.0.lock().map_err(internal("database_lock"))?;

    let today = Utc::now().date_naive().to_string();
    if !on_exit && meta(&conn, DAILY)?.as_deref() == Some(today.as_str()) {
        return Ok(false);
    }
    let dir_rolling = dir.join("backups").join("rolling");
    fs::create_dir_all(&dir_rolling).map_err(internal("backup_rolling_dir"))?;
    let info = metadata(&conn)?;
    let target = dir_rolling.join(format!("{}.billify", info.snapshot_id));
    let info = publish_bundle(&conn, dir, &target, info, None)?;
    record_completed(&mut conn, &info, if on_exit { "exit" } else { "daily" })?;
    let keep = settings(&conn)?.retention_count as usize;
    let mut files = Vec::new();
    for entry in fs::read_dir(&dir_rolling).map_err(internal("backup_retention_list"))? {
        let entry = entry.map_err(internal("backup_retention_entry"))?;
        if entry
            .file_type()
            .map_err(internal("backup_retention_type"))?
            .is_file()
            && let Some(id) = uuid_name(&entry.path(), "billify")
        {
            files.push((id, entry.path()));
        }
    }
    files.sort_unstable_by_key(|(id, _)| std::cmp::Reverse(*id));
    for (_, path) in files.into_iter().skip(keep) {
        fs::remove_file(path).map_err(internal("backup_retention_remove"))?;
    }
    Ok(true)
}

fn read_candidate(
    source: impl Read,
    path: &Path,
    password: Option<&SecretString>,
) -> Result<SnapshotMetadata, AppError> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(internal("restore_candidate_file"))?;
    let mut output = BufWriter::new(&mut file);
    let metadata = read_bundle(
        BufReader::new(source),
        &mut output,
        password,
        db::schema_version(),
    )?;
    output
        .flush()
        .map_err(internal("restore_candidate_flush"))?;
    drop(output);
    file.sync_all()
        .map_err(internal("restore_candidate_sync"))?;
    validate_source(path, &metadata)?;
    Ok(metadata)
}

fn open_migrated(path: &Path) -> Result<Database, AppError> {
    let candidate = db::open(path).map_err(|_| invalid_db())?;
    {
        let conn = candidate.0.lock().map_err(internal("database_lock"))?;
        validate_integrity(&conn, true)?;
        validate_accounting(&conn)?;
        settings(&conn).map_err(|_| invalid_db())?;
    }
    Ok(candidate)
}

pub fn stage_restore(
    db: &Database,
    dir: &Path,
    source: impl Read,
    password: Option<String>,
) -> Result<(), AppError> {
    let password = passphrase(password)?;
    let pending = dir.join(PENDING);
    if pending.exists() {
        return Err(problem(
            "RESTORE_PENDING",
            "A restore is already staged. Restart Billify to apply it.",
        ));
    }
    let work = workspace(dir)?;
    let raw = work.path().join("original.sqlite");
    let info = read_candidate(source, &raw, password.as_ref())?;
    let stage = workspace(dir)?;
    // Seal the exact source bytes before migration; startup re-verifies the sealed copy.
    let mut sealed = BufWriter::new(
        File::create(stage.path().join(BUNDLE)).map_err(internal("restore_seal_file"))?,
    );
    write_bundle(&raw, &mut sealed, info.clone(), None)?;
    sealed.flush().map_err(internal("restore_seal_flush"))?;
    sealed
        .get_ref()
        .sync_all()
        .map_err(internal("restore_seal_sync"))?;
    drop(sealed);
    drop(open_migrated(&raw)?);
    let operation = Uuid::now_v7().to_string();
    let mut operation_file =
        File::create(stage.path().join("operation")).map_err(internal("restore_operation_file"))?;
    operation_file
        .write_all(operation.as_bytes())
        .map_err(internal("restore_operation_write"))?;
    operation_file
        .sync_all()
        .map_err(internal("restore_operation_sync"))?;
    drop(operation_file);
    let _guard = db.0.lock().map_err(internal("database_lock"))?;
    if pending.exists() {
        return Err(problem(
            "RESTORE_PENDING",
            "A restore is already staged. Restart Billify to apply it.",
        ));
    }
    fs::rename(stage.path(), pending).map_err(internal("restore_stage_publish"))?;
    let _ = fs::remove_file(dir.join(RESTORE_FAILED));
    Ok(())
}

fn pending_operation(pending: &Path) -> Result<String, AppError> {
    let mut value = String::new();
    File::open(pending.join("operation"))
        .map_err(internal("restore_operation_read"))?
        .take(37)
        .read_to_string(&mut value)
        .map_err(internal("restore_operation_read"))?;
    let id = Uuid::parse_str(&value).map_err(|_| invalid_db())?;
    if id.get_version_num() != 7 || value != id.to_string() {
        return Err(invalid_db());
    }
    Ok(value)
}

pub fn apply_pending_restore(db: &Database, dir: &Path) -> Result<bool, AppError> {
    let pending = dir.join(PENDING);
    if !pending.exists() {
        return Ok(false);
    }
    let op = pending_operation(&pending)?;
    let mut live = db.0.lock().map_err(internal("database_lock"))?;
    if meta(&live, APPLIED)?.as_deref() == Some(op.as_str()) {
        fs::remove_dir_all(pending).map_err(internal("restore_stage_cleanup"))?;
        return Ok(false);
    }
    let work = workspace(dir)?;
    let raw = work.path().join("restore.sqlite");
    let packed = File::open(pending.join(BUNDLE)).map_err(internal("restore_pending_open"))?;
    let info = read_candidate(packed, &raw, None)?;
    let candidate = open_migrated(&raw)?;
    let mut source = candidate.0.lock().map_err(internal("database_lock"))?;
    let safety_dir = dir.join("backups").join("safety");
    fs::create_dir_all(&safety_dir).map_err(internal("restore_safety_dir"))?;
    let safety_meta = metadata(&live)?;
    let safety_path = safety_dir.join(format!("{}.billify", safety_meta.snapshot_id));
    let safety_info = publish_bundle(&live, dir, &safety_path, safety_meta, None)?;
    let tx = source.transaction().map_err(internal("restore_audit_tx"))?;
    put_meta(&tx, APPLIED, &op)?;
    put_meta(&tx, LAST, &info.created_at)?;
    put_meta(&tx, PARENT, &info.snapshot_id)?;
    let dev = device(&tx)?;
    let audit = serde_json::json!({"source":info,"safety":safety_info,"operation":op}).to_string();
    record_audit(
        &tx,
        "data_backup",
        &info.snapshot_id,
        "restore",
        Some(&dev),
        None,
        Some(&audit),
        &dev,
    )
    .map_err(internal("restore_audit"))?;
    tx.commit().map_err(internal("restore_audit_commit"))?;
    // SQLite holds a destination write transaction for the entire backup. On error or
    // interruption before the final step, it rolls back the destination; WAL is not renamed.
    {
        let swap = rusqlite::backup::Backup::new(&source, &mut live)
            .map_err(internal("restore_swap_begin"))?;
        swap.run_to_completion(128, Duration::from_millis(10), None)
            .map_err(internal("restore_swap_commit"))?;
    }
    // Cleanup failure cannot cause a second swap: APPLIED was committed with the replacement.
    if fs::remove_dir_all(pending).is_err() {
        tracing::warn!(
            operation = "restore_stage_cleanup",
            "Restore cleanup is pending"
        );
    }
    Ok(true)
}

pub(crate) fn discard_failed_restore(dir: &Path) {
    // The native picker input and all published safety points remain untouched.
    let _ = fs::remove_dir_all(dir.join(PENDING));
    let _ = fs::write(dir.join(RESTORE_FAILED), b"restore rejected\n");
}

fn prepare_export(
    db: &Database,
    dir: &Path,
    output: impl Write + Seek,
) -> Result<SnapshotMetadata, AppError> {
    let work = workspace(dir)?;
    let path = work.path().join("export.sqlite");
    let info = {
        let conn = db.0.lock().map_err(internal("database_lock"))?;
        let info = metadata(&conn)?;
        snapshot(&conn, &path, dir)?;
        info
    };
    let info = write_bundle(&path, io::sink(), info, None)?;
    let snapshot = open_readonly(&path).map_err(internal("export_snapshot_read"))?;
    let staging = workspace(work.path())?;
    write_export(&snapshot, staging.path(), &info)?;
    write_zip(staging.path(), output)?;
    Ok(info)
}

fn audit_export(conn: &Connection, info: &SnapshotMetadata) -> Result<(), AppError> {
    let audit = serde_json::to_string(info).map_err(internal("full_export_metadata"))?;
    record_audit(
        conn,
        "data_export",
        &info.snapshot_id,
        "create",
        Some(&info.device_id),
        None,
        Some(&audit),
        &info.device_id,
    )
    .map_err(internal("full_export_audit"))
}

fn export_exists() -> AppError {
    problem(
        "DESTINATION_EXISTS",
        "Choose a new filename; existing files are not overwritten.",
    )
}

pub fn export_all_data(db: &Database, dir: &Path, target: &Path) -> Result<(), AppError> {
    let invalid = || {
        problem(
            "INVALID_DESTINATION",
            "Choose a .zip filename in an existing folder.",
        )
    };
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.contains([':', '\\']) && !name.chars().any(char::is_control))
        .ok_or_else(invalid)?;
    if !target.is_absolute()
        || !target
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err(invalid());
    }
    let parent = target
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .filter(|parent| parent.is_dir())
        .ok_or_else(invalid)?;
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err(export_exists()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(invalid()),
    }

    let mut temporary = NamedTempFile::new_in(&parent).map_err(internal("full_export_temp"))?;
    let info = prepare_export(db, dir, temporary.as_file_mut())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(internal("full_export_sync"))?;
    let conn = db.0.lock().map_err(internal("database_lock"))?;
    let published = temporary.persist_noclobber(&target).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            export_exists()
        } else {
            AppError::internal("full_export_publish")
        }
    })?;
    if let Err(error) = audit_export(&conn, &info) {
        drop(published);
        let _ = fs::remove_file(&target);
        return Err(error);
    }
    Ok(())
}

#[cfg(target_os = "android")]
pub(crate) fn export_to_document(
    db: &Database,
    dir: &Path,
    open: impl FnOnce() -> Result<File, AppError>,
) -> Result<(), AppError> {
    // Finish the ZIP before opening the document provider's destination for writing.
    let mut archive = tempfile::tempfile_in(dir).map_err(internal("full_export_temp"))?;
    let info = prepare_export(db, dir, &mut archive)?;
    archive.rewind().map_err(internal("full_export_rewind"))?;
    let mut conn = db.0.lock().map_err(internal("database_lock"))?;
    let tx = conn
        .transaction()
        .map_err(internal("full_export_audit_tx"))?;
    audit_export(&tx, &info)?;
    let mut output = open()?;
    io::copy(&mut archive, &mut output).map_err(internal("full_export_write"))?;
    output.flush().map_err(internal("full_export_flush"))?;
    tx.commit().map_err(internal("full_export_audit_commit"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_activity_limits_orders_and_excludes_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
        assert!(get_backup_activity(&db, true).unwrap().is_empty());
        {
            let conn = db.0.lock().unwrap();
            for (id, entity, action, day) in [
                ("a", "data_backup", "create", 1),
                ("b", "data_backup", "create", 3),
                ("c", "data_backup", "create", 2),
                ("d", "data_backup", "create", 4),
                ("e", "data_backup", "create", 5),
                ("f", "data_backup", "restore", 5),
                ("g", "data_export", "create", 6),
                ("h", "data_backup", "update", 7),
            ] {
                conn.execute(
                    "INSERT INTO audit_log (id, entity, entity_id, action, device_id, after_json, at)
                     VALUES (?1, ?2, 'snapshot', ?3, 'device', '{}', ?4)",
                    params![id, entity, action, format!("2026-01-0{day}T00:00:00Z")],
                )
                .unwrap();
            }
        }
        for (all, expected) in [(false, "fedbc"), (true, "fedbca")] {
            let rows = get_backup_activity(&db, all).unwrap();
            assert_eq!(
                rows.iter().map(|r| r.id.as_str()).collect::<String>(),
                expected
            );
            assert_eq!(
                serde_json::to_value(&rows[0]).unwrap(),
                serde_json::json!({"id":"f", "timestamp":"2026-01-05T00:00:00Z", "action":"restore", "kind":null})
            );
            assert_eq!(rows[1].action, "create");
        }
    }

    #[test]
    fn backup_activity_only_exposes_known_creation_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
        for (action, payload, expected) in [
            (
                "create",
                Some(r#"{"kind":"manual","snapshot":"private"}"#),
                Some("manual"),
            ),
            ("create", Some(r#"{"kind":"daily"}"#), Some("daily")),
            ("create", Some(r#"{"kind":"exit"}"#), Some("exit")),
            ("create", Some(r#"{"kind":"private"}"#), None),
            ("create", Some(r#"{"kind":42}"#), None),
            ("create", Some("{broken"), None),
            ("create", Some("{}"), None),
            ("create", None, None),
            ("restore", Some(r#"{"kind":"manual"}"#), None),
        ] {
            record_audit(
                &db.0.lock().unwrap(),
                "data_backup",
                "snapshot",
                action,
                None,
                None,
                payload,
                "device",
            )
            .unwrap();
            let rows = get_backup_activity(&db, false).unwrap();
            assert_eq!(rows[0].kind.as_deref(), expected);
        }
    }

    #[test]
    fn interrupted_sqlite_swap_rolls_back_partial_pages() {
        let dir = tempfile::tempdir().unwrap();
        let live_path = dir.path().join("live.sqlite");
        let mut live = Connection::open(&live_path).unwrap();
        live.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE recovery_marker(value TEXT); INSERT INTO recovery_marker VALUES ('original');").unwrap();
        let source = Connection::open_in_memory().unwrap();
        source.execute_batch("CREATE TABLE recovery_marker(value TEXT); INSERT INTO recovery_marker VALUES ('replacement');
            CREATE TABLE payload(bytes BLOB); INSERT INTO payload VALUES(zeroblob(128000));").unwrap();
        {
            let backup = rusqlite::backup::Backup::new(&source, &mut live).unwrap();
            assert_eq!(backup.step(1).unwrap(), rusqlite::backup::StepResult::More);
            // SQLite hasn't committed its destination transaction. Dropping the
            // handle simulates the interrupted swap before its final step.
        }
        drop(live);
        let original = Connection::open(&live_path).unwrap();
        let marker: String = original
            .query_row("SELECT value FROM recovery_marker", [], |r| r.get(0))
            .unwrap();
        assert_eq!(marker, "original");
        assert!(original.prepare("SELECT bytes FROM payload").is_err());
    }

    #[test]
    fn only_managed_rolling_files_are_pruned_and_status_is_audited() {
        let dir = tempfile::tempdir().unwrap();
        let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
        assert!(get_backup_status(&db, dir.path()).unwrap().warning);
        set_backup_settings(
            &db,
            BackupSettings {
                retention_count: 2,
                warning_days: 4,
            },
        )
        .unwrap();
        rolling_backup(&db, dir.path(), false).unwrap();
        let rolling = dir.path().join("backups/rolling");
        let extra = rolling.join("keep-me.billify");
        fs::write(&extra, b"not managed").unwrap();
        let count = || fs::read_dir(&rolling).unwrap().count();
        assert_eq!(count(), 2);
        rolling_backup(&db, dir.path(), false).unwrap();
        assert_eq!(count(), 2, "daily backup runs once per UTC day");
        for _ in 0..3 {
            rolling_backup(&db, dir.path(), true).unwrap();
        }
        assert_eq!(count(), 3);
        assert!(extra.exists());
        let status = get_backup_status(&db, dir.path()).unwrap();
        assert!(status.last_backup_at.is_some());
        assert!(!status.warning);
        let conn = db.0.lock().unwrap();
        let audits: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity='data_backup'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(audits, 4);
    }

    #[test]
    fn migrates_supported_older_bundle_before_swap() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_path = dir.path().join("legacy.sqlite");
        let mut legacy = Connection::open(&legacy_path).unwrap();
        db::migrations_prefix(8).to_latest(&mut legacy).unwrap();
        let legacy_device = Uuid::now_v7().to_string();
        legacy
            .execute(
                "INSERT INTO device_info (singleton, device_id, created_at) VALUES (1,?1,?2)",
                params![legacy_device, Utc::now().to_rfc3339()],
            )
            .unwrap();
        let info = metadata(&legacy).unwrap();
        assert_eq!(info.schema_version, 8);
        drop(legacy);
        let mut bundle = Vec::new();
        write_bundle(&legacy_path, &mut bundle, info, None).unwrap();
        let live = db::open(&dir.path().join("billing.sqlite")).unwrap();
        stage_restore(&live, dir.path(), bundle.as_slice(), None).unwrap();
        assert!(apply_pending_restore(&live, dir.path()).unwrap());
        let conn = live.0.lock().unwrap();
        assert_eq!(version(&conn).unwrap(), db::schema_version());
        assert_eq!(device(&conn).unwrap(), legacy_device);
        validate_accounting(&conn).unwrap();
    }

    #[test]
    fn rejects_entries_that_offset_each_other_in_trial_balance() {
        let dir = tempfile::tempdir().unwrap();
        let source = db::open(&dir.path().join("source.sqlite")).unwrap();
        let live = db::open(&dir.path().join("live.sqlite")).unwrap();
        {
            let conn = source.0.lock().unwrap();
            for (credit_only, account) in [(false, "acct-1000"), (true, "acct-3000")] {
                let id = Uuid::now_v7().to_string();
                let dev = device(&conn).unwrap();
                conn.execute("INSERT INTO journal_entries (id, entry_date, source_doc_type, source_doc_id, narration, device_id, created_at, updated_at)
                    VALUES (?1,'2026-04-01','adjustment',?1,'fixture',?2,?3,?3)", params![id,dev,Utc::now().to_rfc3339()]).unwrap();
                for line_no in 1..=2 {
                    conn.execute("INSERT INTO journal_lines (id,journal_entry_id,line_no,account_id,debit_paise,credit_paise,device_id,created_at)
                    VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![Uuid::now_v7().to_string(), id, line_no, account,
                        if credit_only {0} else {100}, if credit_only {100} else {0}, dev,Utc::now().to_rfc3339()]).unwrap();
                }
            }
        }
        let package = dir.path().join("unbalanced.billify");
        backup_to_path(&source, dir.path(), &package, None).unwrap();
        let error =
            stage_restore(&live, dir.path(), File::open(package).unwrap(), None).unwrap_err();
        assert_eq!(error.code, "INVALID_ACCOUNTING");
        assert!(!dir.path().join(PENDING).exists());
        assert!(!apply_pending_restore(&live, dir.path()).unwrap());
    }
}
