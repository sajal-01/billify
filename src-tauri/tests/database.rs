// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{db, services::audit::record_audit};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::json;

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
            ("user_version", 38),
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

#[test]
fn upgrade_from_v7_preserves_stock_movements_triggers_and_series() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");

    // Seed schema v7 with existing stock_movements, financial_years, and document_series rows
    {
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        db::migrations_prefix_for_test(7)
            .to_latest(&mut conn)
            .unwrap();
        conn.execute(
            "INSERT INTO device_info (singleton, device_id, created_at)
             VALUES (1, 'dev-v7', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO business_profile (id, legal_name, registration_type, state_code, device_id, created_at, updated_at)
             VALUES ('biz-1', 'Test Mfg', 'regular', '27', 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
             VALUES ('fy-1', '2026-27', '2026-04-01', '2027-03-31', 1, 0, 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at)
             VALUES ('ser-inv', 'sales_invoice', 'INV', 2, 'fy-1', 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, name, unit_code, sale_price_paise, purchase_price_paise, is_service, track_stock, device_id, created_at, updated_at)
             VALUES ('item-raw', 'Steel Plate', 'KGS', 20000, 15000, 0, 1, 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, party_type, device_id, created_at, updated_at)
             VALUES ('party-1', 'Buyer One', 'customer', 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sales_invoices (
                id, doc_type, series_id, doc_number, doc_date, financial_year_id, business_id, party_id,
                supplier_state_code, supplier_registration_type, party_name_snapshot, place_of_supply_state_code,
                document_kind, tax_regime, status, issued_at, device_id, created_at, updated_at
             ) VALUES (
                'inv-1', 'sales_invoice', 'ser-inv', 'INV-0001', '2026-04-05', 'fy-1', 'biz-1', 'party-1',
                '27', 'regular', 'Buyer One', '27', 'tax_invoice', 'intra_state_sgst', 'issued',
                '2026-04-05T00:00:00Z', 'dev-v7', '2026-04-01T00:00:00Z', '2026-04-05T00:00:00Z'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stock_movements (
                id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
                source_doc_type, unit_cost_paise, running_stock_thousandths, running_wac_paise,
                device_id, created_at
             ) VALUES (
                'mov-old', 'item-raw', 'wh-main', '2026-04-01', 'in', 25000,
                'opening_stock', 15000, 25000, 15000, 'dev-v7', '2026-04-01T00:00:00Z'
             )",
            [],
        )
        .unwrap();
    }

    // Upgrade to v8 (table rebuilds for document_series & stock_movements) with pre-migration backup
    let upgraded = db::open(&path).unwrap();
    assert!(
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains("pre-migration"))
    );

    let conn = upgraded.0.lock().unwrap();
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        38
    );

    // Existing stock_movements row survives & triggers stay active
    let qty: i64 = conn
        .query_row(
            "SELECT quantity_thousandths FROM stock_movements WHERE id = 'mov-old'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(qty, 25_000);
    assert!(
        conn.execute(
            "UPDATE stock_movements SET quantity_thousandths = 1 WHERE id = 'mov-old'",
            [],
        )
        .is_err()
    );
    assert!(
        conn.execute("DELETE FROM stock_movements WHERE id = 'mov-old'", [])
            .is_err()
    );

    // New production stock movement types are allowed
    conn.execute(
        "INSERT INTO stock_movements (
            id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
            source_doc_type, unit_cost_paise, running_stock_thousandths, running_wac_paise,
            device_id, created_at
         ) VALUES (
            'mov-prod', 'item-raw', 'wh-main', '2026-04-06', 'out', 5000,
            'production_consume', 15000, 20000, 15000, 'dev-v7', '2026-04-06T00:00:00Z'
         )",
        [],
    )
    .unwrap();

    // Production series was backfilled and existing sales invoice FK survived rebuild
    let prod_prefix: String = conn
        .query_row(
            "SELECT prefix FROM document_series WHERE financial_year_id = 'fy-1' AND doc_type = 'production'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(prod_prefix, "PROD");
    let inv_series: String = conn
        .query_row(
            "SELECT ds.prefix FROM sales_invoices si JOIN document_series ds ON ds.id = si.series_id WHERE si.id = 'inv-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(inv_series, "INV");
}

const V8_PARTY_AUDIT: &str =
    r#"{"name":"Customer V8","opening_balance_paise":12500,"opening_balance_type":"dr"}"#;

fn assert_v8_party_and_audit(conn: &Connection) -> String {
    assert_eq!(identity(conn), "dev-v8");
    let party: (String, i64, String) = conn
        .query_row(
            "SELECT name, opening_balance_paise, opening_balance_type FROM parties WHERE id = 'p-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(party, ("Customer V8".into(), 12_500, "dr".into()));
    conn.query_one(
        "SELECT id FROM audit_log WHERE entity = 'parties' AND entity_id = 'p-1'
         AND action = 'create' AND actor = 'dev-v8' AND device_id = 'dev-v8'
         AND before_json IS NULL AND after_json = ?1",
        [V8_PARTY_AUDIT],
        |r| r.get(0),
    )
    .unwrap()
}

fn assert_schema_version(conn: &Connection, version: u32) {
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        version
    );
    assert_eq!(
        conn.query_row(
            "SELECT value FROM app_meta WHERE key = 'schema_version'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        version.to_string()
    );
}

fn assert_backfilled_opening(conn: &Connection) -> (String, String) {
    assert_schema_version(conn, 38);
    let entry_id: String = conn
        .query_one(
            "SELECT id FROM journal_entries WHERE source_doc_type = 'party_opening' AND source_doc_id = 'p-1'
             AND financial_year_id = 'fy-1' AND entry_date = '2026-04-01' AND status = 'posted'
             AND device_id = 'dev-v8'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT a.code, l.debit_paise, l.credit_paise, l.party_id FROM journal_lines l
             JOIN accounts a ON a.id = l.account_id WHERE l.journal_entry_id = ?1 ORDER BY l.line_no",
        )
        .unwrap();
    let lines: Vec<(String, i64, i64, Option<String>)> = stmt
        .query_map([&entry_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        lines,
        [
            ("1110".into(), 12_500, 0, Some("p-1".into())),
            ("3100".into(), 0, 12_500, None),
        ]
    );
    let (audit_id, payload): (String, String) = conn
        .query_one(
            "SELECT id, after_json FROM audit_log WHERE entity = 'journal_entries' AND entity_id = ?1
             AND action = 'create' AND actor = 'dev-v8' AND device_id = 'dev-v8' AND before_json IS NULL",
            [&entry_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&payload).unwrap(),
        json!({
            "entry_date": "2026-04-01", "source_doc_type": "party_opening", "source_doc_id": "p-1",
            "total_paise": 12_500, "line_count": 2,
        })
    );
    for (table, expected) in [
        ("accounts", 30),
        ("journal_entries", 1),
        ("journal_lines", 2),
        ("audit_log", 2),
    ] {
        assert_eq!(
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            expected,
            "{table} row count"
        );
    }
    (entry_id, audit_id)
}

#[test]
fn upgrade_from_v8_adds_accounting_and_preserves_data() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");

    let (old, party_audit_id) = {
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;",
        )
        .unwrap();
        db::migrations_prefix_for_test(8)
            .to_latest(&mut conn)
            .unwrap();
        conn.execute(
            "INSERT INTO device_info (singleton, device_id, created_at)
             VALUES (1, 'dev-v8', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
             VALUES ('fy-1', '2026-27', '2026-04-01', '2027-03-31', 1, 0, 'dev-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO parties (id, name, party_type, opening_balance_paise, opening_balance_type, device_id, created_at, updated_at)
             VALUES ('p-1', 'Customer V8', 'customer', 12500, 'dr', 'dev-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        record_audit(
            &tx,
            "parties",
            "p-1",
            "create",
            Some("dev-v8"),
            None,
            Some(V8_PARTY_AUDIT),
            "dev-v8",
        )
        .unwrap();
        tx.commit().unwrap();
        let audit_id = assert_v8_party_and_audit(&conn);
        (conn, audit_id)
    };

    // Keep the v8 connection open so the backup must include committed WAL data.
    let upgraded = db::open(&path).unwrap();
    drop(old);
    let backups = || {
        std::fs::read_dir(temp.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                let name = p.file_name().unwrap().to_string_lossy();
                name.starts_with("billing.pre-migration-") && name.ends_with(".sqlite")
            })
            .collect::<Vec<_>>()
    };
    let backup_paths = backups();
    assert_eq!(backup_paths.len(), 1);
    let backup =
        Connection::open_with_flags(&backup_paths[0], OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_schema_version(&backup, 8);
    assert_eq!(assert_v8_party_and_audit(&backup), party_audit_id);
    assert_eq!(
        backup
            .query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        backup.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name IN ('accounts', 'journal_entries', 'journal_lines')", [], |r| r.get::<_, i64>(0)).unwrap(),
        0
    );
    assert_eq!(
        backup
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );

    let conn = upgraded.0.lock().unwrap();
    assert_eq!(assert_v8_party_and_audit(&conn), party_audit_id);
    let (entry_id, audit_id) = assert_backfilled_opening(&conn);
    assert_eq!(
        conn.query_row("PRAGMA foreign_key_check", [], |r| r.get::<_, String>(0))
            .optional()
            .unwrap(),
        None
    );

    // System account protection & no-delete triggers work
    assert!(
        conn.execute("DELETE FROM accounts WHERE id = 'acct-1000'", [])
            .is_err()
    );
    assert!(
        conn.execute(
            "UPDATE accounts SET is_active = 0 WHERE id = 'acct-1000'",
            [],
        )
        .is_err()
    );

    // Try to tamper with the migrated rows rather than inserting an unbalanced fixture.
    for sql in [
        "INSERT INTO journal_lines (
             id, journal_entry_id, line_no, account_id, debit_paise, credit_paise, device_id, created_at
         ) VALUES ('jl-bad', ?1, 3, 'acct-1000', 100, 100, 'dev-v8', '2026-04-01T00:00:00Z')",
        "UPDATE journal_entries SET narration = 'tamper' WHERE id = ?1",
        "DELETE FROM journal_entries WHERE id = ?1",
        "UPDATE journal_lines SET debit_paise = 200 WHERE journal_entry_id = ?1 AND line_no = 1",
        "DELETE FROM journal_lines WHERE journal_entry_id = ?1",
    ] {
        assert!(conn.execute(sql, [&entry_id]).is_err(), "{sql}");
    }
    for sql in [
        "UPDATE audit_log SET after_json = '{}' WHERE id = ?1",
        "DELETE FROM audit_log WHERE id = ?1",
    ] {
        for id in [&party_audit_id, &audit_id] {
            assert!(conn.execute(sql, [id]).is_err(), "{sql}");
        }
    }
    drop(conn);
    drop(upgraded);

    // Reopening the upgraded database must not migrate or duplicate ledger/audit rows.
    let reopened = db::open(&path).unwrap();
    let conn = reopened.0.lock().unwrap();
    assert_eq!(assert_v8_party_and_audit(&conn), party_audit_id);
    assert_eq!(assert_backfilled_opening(&conn), (entry_id, audit_id));
    assert_eq!(backups(), backup_paths);
}

#[test]
fn migration_0026_adds_irn_evidence_and_immutable_portal_cancellations() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    // The 30-day reporting-limit setting lives on the business profile.
    let turnover_columns: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('business_profile')
             WHERE name = 'turnover_10cr_or_more'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        turnover_columns, 1,
        "missing business_profile.turnover_10cr_or_more"
    );

    // The IRP response evidence columns extend the immutable registration.
    for column in [
        "doc_type",
        "irp_doc_type",
        "doc_number",
        "doc_date",
        "financial_year_id",
        "supplier_gstin",
        "buyer_gstin",
        "portal_status",
        "jwt_kid",
        "verification_status",
        "response_sha256",
        "imported_at",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('einvoice_registrations')
                 WHERE name = ?1",
                [column],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing einvoice_registrations.{column}");
    }

    let table_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema
             WHERE type = 'table' AND name = 'einvoice_portal_cancellations'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        table_count, 1,
        "missing einvoice_portal_cancellations table"
    );

    for trigger in [
        "einvoice_portal_cancellations_no_update",
        "einvoice_portal_cancellations_no_delete",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema
                 WHERE type = 'trigger' AND name = ?1",
                [trigger],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing trigger {trigger}");
    }
}

#[test]
fn migration_0027_adds_item_master_depth_and_effective_rates() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    // Item master attributes.
    for column in ["category", "brand", "mrp_paise", "mrp_inclusive"] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('items') WHERE name = ?1",
                [column],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing items.{column}");
    }

    // Alternate units, barcodes and HSN rate history.
    for table in ["item_units", "item_barcodes", "hsn_rate_history"] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table} table");
    }

    // The HSN minimum-digit setting gates the finder.
    let digits: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('business_profile') WHERE name='hsn_min_digits'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(digits, 1, "missing business_profile.hsn_min_digits");

    // Line snapshots for unit ratio and base quantity.
    for (table, column) in [
        ("sales_invoice_lines", "unit_conversion_ratio_thousandths"),
        ("sales_invoice_lines", "base_quantity_thousandths"),
        ("purchase_bill_lines", "unit_conversion_ratio_thousandths"),
        ("purchase_bill_lines", "base_quantity_thousandths"),
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name=?2",
                [table, column],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table}.{column}");
    }

    // A barcode is unique among active rows only: an inactive duplicate is fine.
    conn.execute(
        "INSERT INTO items (id, name, unit_code, is_active, device_id, created_at, updated_at)
         VALUES ('itm-1', 'Carton item', 'NOS', 1, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO item_barcodes (id, item_id, barcode, is_active, device_id, created_at, updated_at)
         VALUES ('bc-1', 'itm-1', '8901234567890', 1, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let dup_active = conn.execute(
        "INSERT INTO item_barcodes (id, item_id, barcode, is_active, device_id, created_at, updated_at)
         VALUES ('bc-2', 'itm-1', '8901234567890', 1, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(
        dup_active.is_err(),
        "active duplicate barcode must be rejected"
    );
    conn.execute(
        "INSERT INTO item_barcodes (id, item_id, barcode, is_active, device_id, created_at, updated_at)
         VALUES ('bc-3', 'itm-1', '8901234567890', 0, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
}

#[test]
fn migration_0029_adds_batches_serials_and_warranty() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    for table in ["item_batches", "item_serials"] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table} table");
    }

    for (table, column) in [
        ("purchase_bill_lines", "batch_no"),
        ("purchase_bill_lines", "serial_no"),
        ("purchase_bill_lines", "expiry_date"),
        ("stock_transfer_lines", "batch_no"),
        ("stock_transfer_lines", "expiry_date"),
        ("production_order_components", "batch_no"),
        ("production_orders", "finished_batch_no"),
        ("business_profile", "expired_batch_policy"),
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name=?2",
                [table, column],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table}.{column}");
    }

    for trigger in [
        "item_batches_no_delete",
        "item_batches_immutable_identity",
        "item_serials_no_delete",
        "item_serials_immutable_identity",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='trigger' AND name=?1",
                [trigger],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {trigger} trigger");
    }

    // A serial can be in stock in only one row at a time.
    conn.execute(
        "INSERT INTO items (id, name, unit_code, is_active, device_id, created_at, updated_at)
         VALUES ('itm-serial', 'Serial widget', 'NOS', 1, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let insert_serial = |id: &str, status: &str| {
        conn.execute(
            "INSERT INTO item_serials (id, item_id, serial_no, warehouse_id, status,
                                       device_id, created_at, updated_at)
             VALUES (?1, 'itm-serial', 'SN-DUP', 'wh-main', ?2, 'dev',
                     '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            rusqlite::params![id, status],
        )
    };
    insert_serial("ser-1", "in_stock").unwrap();
    assert!(
        insert_serial("ser-2", "in_stock").is_err(),
        "a serial must not be in stock twice"
    );
    // A serial keeps one register row for its whole life; the status moves
    // on that row as it is issued and returned.
    assert!(
        insert_serial("ser-3", "issued").is_err(),
        "a serial must keep one register row"
    );
    conn.execute(
        "UPDATE item_serials SET status = 'issued' WHERE id = 'ser-1'",
        [],
    )
    .unwrap();
    let status: String = conn
        .query_row(
            "SELECT status FROM item_serials WHERE id = 'ser-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "issued");

    // Batches keep their identity and cannot be deleted.
    conn.execute(
        "INSERT INTO item_batches (id, item_id, warehouse_id, batch_no, device_id, created_at, updated_at)
         VALUES ('bat-1', 'itm-serial', 'wh-main', 'B-1', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    assert!(
        conn.execute(
            "UPDATE item_batches SET batch_no = 'B-2' WHERE id = 'bat-1'",
            []
        )
        .is_err(),
        "a batch cannot be renamed"
    );
    assert!(
        conn.execute("DELETE FROM item_batches WHERE id = 'bat-1'", [])
            .is_err(),
        "a batch cannot be deleted"
    );
}

#[test]
fn migration_0030_adds_variants_and_attribute_registers() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    let parent_col: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('items') WHERE name='parent_item_id'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(parent_col, 1, "missing items.parent_item_id");

    let table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name='item_variant_attributes'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(table, 1, "missing item_variant_attributes table");

    for trigger in [
        "items_variant_depth_is_two",
        "items_variant_parent_cannot_move",
        "items_variant_parent_cannot_be_self",
        "item_variant_attributes_no_delete",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='trigger' AND name=?1",
                [trigger],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {trigger} trigger");
    }

    // Two levels only: a grandchild insert is refused by the trigger itself.
    conn.execute(
        "INSERT INTO items (id, name, unit_code, is_active, device_id, created_at, updated_at)
         VALUES ('vp', 'Parent', 'NOS', 1, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (id, name, unit_code, is_active, parent_item_id, device_id, created_at, updated_at)
         VALUES ('vc', 'Child', 'NOS', 1, 'vp', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let grandchild = conn.execute(
        "INSERT INTO items (id, name, unit_code, is_active, parent_item_id, device_id, created_at, updated_at)
         VALUES ('vg', 'Grandchild', 'NOS', 1, 'vc', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(grandchild.is_err(), "a variant cannot itself be a parent");

    // One value per attribute axis per item, and attribute rows cannot vanish.
    conn.execute(
        "INSERT INTO item_variant_attributes
            (id, item_id, attribute_name, attribute_value, device_id, created_at, updated_at)
         VALUES ('va1', 'vc', 'Size', 'M', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let dup = conn.execute(
        "INSERT INTO item_variant_attributes
            (id, item_id, attribute_name, attribute_value, device_id, created_at, updated_at)
         VALUES ('va2', 'vc', 'Size', 'L', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(dup.is_err(), "one value per attribute axis");
    assert!(
        conn.execute("DELETE FROM item_variant_attributes WHERE id = 'va1'", [])
            .is_err(),
        "variant attributes cannot be hard-deleted"
    );
}

#[test]
fn migration_0031_adds_price_lists_schemes_and_credit_actions() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    for table in [
        "price_lists",
        "price_list_items",
        "party_item_prices",
        "schemes",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table} table");
    }

    for (table, column) in [
        ("parties", "price_list_id"),
        ("sales_invoice_lines", "price_source"),
        ("sales_invoice_lines", "price_list_id"),
        ("sales_invoice_lines", "scheme_id"),
        ("sales_invoice_lines", "scheme_label"),
        ("sales_invoice_lines", "discount_detail_json"),
        ("business_profile", "credit_limit_action"),
        ("business_profile", "overdue_invoice_action"),
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name=?2",
                [table, column],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table}.{column}");
    }

    // Only one default price list at a time, and lists cannot vanish.
    conn.execute(
        "INSERT INTO price_lists (id, name, effective_from, is_default, is_active,
                                  device_id, created_at, updated_at)
         VALUES ('pl-1', 'Default', '2026-04-01', 1, 1, 'dev',
                 '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let second_default = conn.execute(
        "INSERT INTO price_lists (id, name, effective_from, is_default, is_active,
                                  device_id, created_at, updated_at)
         VALUES ('pl-2', 'Another', '2026-04-01', 1, 1, 'dev',
                 '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(second_default.is_err(), "only one default price list");
    assert!(
        conn.execute("DELETE FROM price_lists WHERE id = 'pl-1'", [])
            .is_err(),
        "price lists cannot be hard-deleted"
    );

    // A buy-X-get-Y scheme needs both quantities; the CHECK enforces it.
    let invalid_scheme = conn.execute(
        "INSERT INTO schemes (id, name, scheme_type, item_id, discount_bps,
                              effective_from, free_line_gst_treatment, gst_confirmed,
                              is_active, device_id, created_at, updated_at)
         VALUES ('sc-1', 'Bad', 'buy_x_get_y', NULL, 0, '2026-04-01',
                 'same_as_item', 0, 1, 'dev', '2026-01-01T00:00:00Z',
                 '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(
        invalid_scheme.is_err(),
        "buy-x-get-y needs quantities and an item"
    );
}

#[test]
fn migration_0032_adds_pos_tables_walkin_party_and_tender_guards() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    for table in ["pos_held_carts", "pos_checkouts", "pos_tenders"] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table} table");
    }

    // The shared walk-in party exists exactly once and is flagged.
    let (name, is_walkin): (String, i64) = conn
        .query_row(
            "SELECT name, is_walkin FROM parties WHERE id = 'party-walkin'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(name, "Walk-in Customer");
    assert_eq!(is_walkin, 1);

    // A second walk-in party is refused.
    let second = conn.execute(
        "INSERT INTO parties (
            id, name, party_type, credit_days, credit_limit_paise,
            opening_balance_paise, opening_balance_type, is_active,
            device_id, created_at, updated_at, is_walkin
         ) VALUES ('party-walkin-2', 'Another Walk-in', 'customer', 0, 0,
                   0, 'dr', 1, 'dev', '2026-01-01T00:00:00Z',
                   '2026-01-01T00:00:00Z', 1)",
        [],
    );
    assert!(second.is_err(), "only one walk-in party may exist");

    // A checkout must be keyed by idempotency, and neither it nor its tenders
    // may be hard-deleted.
    let checkout_trigger: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema
             WHERE type='trigger' AND name IN ('pos_checkouts_no_delete',
                                               'pos_tenders_no_delete')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(checkout_trigger, 2, "pos delete guards are missing");

    // An invalid tender mode is rejected by the schema itself.
    let bad_mode = conn.execute(
        "INSERT INTO pos_tenders (
            id, checkout_id, payment_id, mode, amount_paise, position,
            device_id, created_at
         ) VALUES ('t-1', 'missing', 'missing', 'bitcoin', 100, 0,
                   'dev', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(bad_mode.is_err(), "only cash/card/upi/bank are tenders");
}

#[test]
fn migration_0033_adds_reminder_settings_and_due_soon_window() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    let found: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name='party_reminder_settings'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(found, 1, "missing party_reminder_settings");

    // Reminder settings reference an existing party; opt_out is 0/1; the date
    // is a YYYY-MM-DD or NULL.
    let bad_party = conn.execute(
        "INSERT INTO party_reminder_settings
            (party_id, opt_out, last_reminded_on, device_id, created_at, updated_at)
         VALUES ('missing-party', 0, NULL, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(bad_party.is_err(), "party_id must reference a real party");

    let bad_opt = conn.execute(
        "INSERT INTO party_reminder_settings
            (party_id, opt_out, device_id, created_at, updated_at)
         VALUES ('party-walkin', 2, 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    );
    assert!(bad_opt.is_err(), "opt_out must be 0 or 1");

    // Business-level due-soon window defaults to 7 and is bounded.
    conn.execute(
        "INSERT INTO business_profile
            (id, legal_name, state_code, is_active, device_id, created_at, updated_at)
         VALUES ('biz-1', 'Test Biz', '27', 1, 'dev',
                 '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let window: i64 = conn
        .query_row(
            "SELECT due_soon_days FROM business_profile WHERE id = 'biz-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(window, 7);
    let bad_window = conn.execute(
        "UPDATE business_profile SET due_soon_days = 0 WHERE id = 'biz-1'",
        [],
    );
    assert!(
        bad_window.is_err(),
        "due_soon_days must be between 1 and 90"
    );
}

#[test]
fn migration_0034_adds_bank_accounts_mapped_to_ledger_accounts() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let conn = database.0.lock().unwrap();
    assert_schema_version(&conn, 38);

    for table in [
        "bank_accounts",
        "bank_statement_mappings",
        "bank_statement_imports",
        "bank_statement_lines",
        "bank_statement_matches",
        "bank_reconciliation_drafts",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table} table");
    }

    // The seeded default account maps the existing bank ledger.
    let (name, ledger, is_default): (String, String, i64) = conn
        .query_row(
            "SELECT name, ledger_account_id, is_default FROM bank_accounts WHERE id = 'bank-default'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(name, "Bank Account");
    assert_eq!(ledger, "acct-1010");
    assert_eq!(is_default, 1);

    // The business profile gains the optional charge account setting.
    let col: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('business_profile') WHERE name = 'bank_charge_account_id'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(col, 1);

    // Bank accounts cannot be hard-deleted.
    assert!(
        conn.execute("DELETE FROM bank_accounts WHERE id = 'bank-default'", [])
            .is_err(),
        "bank accounts are permanent"
    );
}
