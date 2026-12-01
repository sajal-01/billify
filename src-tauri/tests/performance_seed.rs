// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! From the repo root: `cargo test --manifest-path src-tauri/Cargo.toml --test performance_seed -- --ignored --nocapture`
//! Set `BILLIFY_PERF_INVOICES` to scale the seed (default 10,000, max 1,000,000).
//! Set `BILLIFY_PERF_OUTPUT_DIR` to a new directory to keep `billing.sqlite`.
//! Source IDs, dates, amounts and ledger relationships are reproducible; the posting
//! service deliberately supplies its usual journal/audit UUIDs and audit timestamps.

use billify_lib::{
    db,
    services::accounting::{post_sales_journal_tx, sync_party_opening_journal_tx},
};
use billing_core::gstin::compute_gstin_checksum;
use chrono::{Days, NaiveDate};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

const DEVICE: &str = "00000000-0000-7000-8000-000000000001";
const START: &str = "2026-04-01";
const START_AT: &str = "2026-04-01T00:00:00Z";
const BATCH_SIZE: i64 = 1_000;

#[test]
#[ignore = "generates a configurable synthetic reporting dataset"]
fn seed_performance_database() {
    let invoices = std::env::var_os("BILLIFY_PERF_INVOICES").map_or(10_000, |value| {
        value
            .to_str()
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|count| (1..=1_000_000).contains(count))
            .expect("BILLIFY_PERF_INVOICES must be an integer between 1 and 1000000")
    });
    let customers = (invoices / 10).clamp(1, 1_000);
    let output = std::env::var_os("BILLIFY_PERF_OUTPUT_DIR").map(std::path::PathBuf::from);
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let mut conn = database.0.lock().unwrap();

    let gstin_prefix = "27AAAPA1234A1Z";
    let gstin = format!(
        "{gstin_prefix}{}",
        compute_gstin_checksum(gstin_prefix).unwrap()
    );
    seed_masters(&mut conn, invoices, customers, &gstin);
    for first in (1..=invoices).step_by(BATCH_SIZE as usize) {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        seed_sales(
            &tx,
            first,
            (first + BATCH_SIZE - 1).min(invoices),
            invoices,
            customers,
            &gstin,
        );
        tx.commit().unwrap();
    }
    verify_seed(&conn, invoices, customers);

    println!(
        "Seeded {customers} customers, {invoices} invoices, {} journal entries and {} journal lines",
        invoices + customers,
        4 * invoices + 2 * customers
    );
    if let Some(dir) = output {
        // Do not write into an existing directory or touch an application database.
        std::fs::create_dir(&dir).expect("BILLIFY_PERF_OUTPUT_DIR must be a new directory");
        let path = dir.join("billing.sqlite");
        conn.backup(
            rusqlite::MAIN_DB,
            &path,
            None::<fn(rusqlite::backup::Progress)>,
        )
        .unwrap();
        println!("SQLite seed: {}", path.display());
    }
}

fn seed_masters(conn: &mut Connection, invoices: i64, customers: i64, gstin: &str) {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    tx.execute(
        "UPDATE device_info SET device_id = ?1, created_at = ?2",
        params![DEVICE, START_AT],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO business_profile (id, legal_name, gstin, registration_type, state_code, device_id, created_at, updated_at)
         VALUES ('perf-biz', 'Synthetic Services', ?1, 'regular', '27', ?2, ?3, ?3)",
        params![gstin, DEVICE, START_AT],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO financial_years (id, label, start_date, end_date, is_active, device_id, created_at, updated_at)
         VALUES ('perf-fy', '2026-27', ?1, '2027-03-31', 1, ?2, ?3, ?3)",
        params![START, DEVICE, START_AT],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at)
         VALUES ('perf-series', 'sales_invoice', 'INV', ?1, 'perf-fy', ?2, ?3, ?3)",
        params![invoices + 1, DEVICE, START_AT],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO items (id, name, unit_code, tax_rate_id, sale_price_paise, is_service, track_stock, device_id, created_at, updated_at)
         VALUES ('perf-item', 'Support Service', 'OTH', 'tr-18', 10000, 1, 0, ?1, ?2, ?2)",
        params![DEVICE, START_AT],
    )
    .unwrap();
    for n in 1..=customers {
        let party_id = format!("perf-customer-{n:04}");
        tx.execute(
            "INSERT INTO parties (id, name, party_type, billing_state_code, opening_balance_paise, device_id, created_at, updated_at)
             VALUES (?1, ?2, 'customer', '27', ?3, ?4, ?5, ?5)",
            params![party_id, format!("Synthetic Customer {n:04}"), 5000 + 100 * n, DEVICE, START_AT],
        )
        .unwrap();
        sync_party_opening_journal_tx(&tx, &party_id, DEVICE, START_AT, false).unwrap();
    }
    tx.commit().unwrap();
}

fn seed_sales(tx: &Connection, first: i64, last: i64, invoices: i64, customers: i64, gstin: &str) {
    // Batch deterministic source rows; let the production posting service build the ledger and audit rows.
    let mut header = tx.prepare_cached(
        "INSERT INTO sales_invoices (
            id, series_id, doc_number, doc_date, due_date, financial_year_id, business_id, party_id,
            buyer_type, supplier_gstin, supplier_state_code, supplier_registration_type, party_name_snapshot,
            party_billing_state_code_snapshot, place_of_supply_state_code, document_kind, tax_regime,
            round_off_enabled, total_gross_paise, total_taxable_paise, total_cgst_paise, total_sgst_paise,
            total_tax_paise, grand_total_paise, device_id, created_at, updated_at
         ) VALUES (?1, 'perf-series', ?2, ?3, ?4, 'perf-fy', 'perf-biz', ?5,
            'unregistered', ?6, '27', 'regular', ?7, '27', '27', 'tax_invoice', 'intra_state_sgst',
            0, ?8, ?8, ?9, ?9, 2 * ?9, ?8 + 2 * ?9, ?10, ?11, ?11)",
    ).unwrap();
    let mut line = tx.prepare_cached(
        "INSERT INTO sales_invoice_lines (
            id, invoice_id, line_no, item_id, item_name_snapshot, hsn_sac_snapshot, unit_code_snapshot,
            is_service_snapshot, quantity_str, unit_price_paise, gross_paise, taxable_value_paise,
            gst_rate_bps, cgst_paise, sgst_paise, total_tax_paise, line_total_paise, device_id, created_at, updated_at
         ) VALUES (?1, ?2, 1, 'perf-item', 'Support Service', '998313', 'OTH',
            1, ?3, 10000, ?4, ?4, 1800, ?5, ?5, 2 * ?5, ?4 + 2 * ?5, ?6, ?7, ?7)",
    ).unwrap();
    let mut issue = tx
        .prepare_cached("UPDATE sales_invoices SET status = 'issued', issued_at = ?1 WHERE id = ?2")
        .unwrap();
    let start = NaiveDate::parse_from_str(START, "%Y-%m-%d").unwrap();
    for n in first..=last {
        let id = format!("perf-invoice-{n:07}");
        let customer = (n - 1) % customers + 1;
        let date = start + Days::new(((n - 1) * 365 / invoices) as u64);
        let now = format!("{date}T12:00:00Z");
        let quantity = (n - 1) % 25 + 1;
        let taxable = quantity * 10_000;
        let tax_per_side = quantity * 900;
        header
            .execute(params![
                id,
                format!("INV-{n:04}"),
                date.to_string(),
                (date + Days::new(30)).to_string(),
                format!("perf-customer-{customer:04}"),
                gstin,
                format!("Synthetic Customer {customer:04}"),
                taxable,
                tax_per_side,
                DEVICE,
                now,
            ])
            .unwrap();
        line.execute(params![
            format!("{id}-line"),
            id,
            quantity.to_string(),
            taxable,
            tax_per_side,
            DEVICE,
            now
        ])
        .unwrap();
        issue.execute(params![now, id]).unwrap();
        assert!(post_sales_journal_tx(tx, &id, DEVICE, &now, false).unwrap());
    }
}

fn verify_seed(conn: &Connection, invoices: i64, customers: i64) {
    for (table, expected) in [
        ("accounts", 30),
        ("sales_invoices", invoices),
        ("sales_invoice_lines", invoices),
        ("journal_entries", invoices + customers),
        ("journal_lines", 4 * invoices + 2 * customers),
        ("audit_log", invoices + customers),
    ] {
        let actual: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(actual, expected, "{table} row count");
    }
    let bad_entry = conn.query_row(
        "SELECT j.id FROM journal_entries j
         LEFT JOIN journal_lines l ON l.journal_entry_id = j.id
         LEFT JOIN sales_invoices s ON j.source_doc_type = 'sales_invoice' AND s.id = j.source_doc_id
         LEFT JOIN parties p ON j.source_doc_type = 'party_opening' AND p.id = j.source_doc_id
         GROUP BY j.id
         HAVING COALESCE(SUM(l.debit_paise), 0) <= 0
             OR SUM(l.debit_paise) != SUM(l.credit_paise)
             OR SUM(l.debit_paise) != COALESCE(s.grand_total_paise, p.opening_balance_paise, 0)
         LIMIT 1",
        [],
        |r| r.get::<_, String>(0),
    ).optional().unwrap();
    assert_eq!(bad_entry, None, "every journal must balance to its source");
    assert_eq!(
        conn.query_row("PRAGMA foreign_key_check", [], |r| r.get::<_, String>(0))
            .optional()
            .unwrap(),
        None
    );
}
