// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    billing_core::accounting::{JournalLineSpec, system_accounts},
    db::{self, migrations_prefix_for_test},
    services::accounting::{PostJournalInput, backfill_journals, post_journal_tx},
};
use rusqlite::{Connection, TransactionBehavior};

#[test]
fn post_journal_enforces_balance_and_fy_lock() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let mut conn = database.0.lock().unwrap();
    conn.execute(
        "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
         VALUES ('fy-open', '2026-27', '2026-04-01', '2027-03-31', 1, 0, 'dev', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
         VALUES ('fy-closed', '2025-26', '2025-04-01', '2026-03-31', 0, 1, 'dev', '2025-04-01T00:00:00Z', '2025-04-01T00:00:00Z')",
        [],
    )
    .unwrap();

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();

    // Unbalanced fails cleanly
    let err = post_journal_tx(
        &tx,
        PostJournalInput {
            entry_date: "2026-04-10",
            source_doc_type: "opening_stock",
            source_doc_id: "doc-unbal",
            narration: "Unbalanced",
            financial_year_id: Some("fy-open"),
            reverses_entry_id: None,
            idempotency_key: None,
            lines: vec![
                JournalLineSpec::debit(system_accounts::CASH, 1000, None, "dr"),
                JournalLineSpec::credit(system_accounts::OWNER_CAPITAL, 999, None, "cr"),
            ],
            device_id: "dev",
            now: "2026-04-10T00:00:00Z",
            allow_locked_fy: false,
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");

    // Locked FY fails cleanly
    let fy_err = post_journal_tx(
        &tx,
        PostJournalInput {
            entry_date: "2025-06-10",
            source_doc_type: "opening_stock",
            source_doc_id: "doc-locked",
            narration: "Locked FY",
            financial_year_id: Some("fy-closed"),
            reverses_entry_id: None,
            idempotency_key: None,
            lines: vec![
                JournalLineSpec::debit(system_accounts::CASH, 1000, None, "dr"),
                JournalLineSpec::credit(system_accounts::OWNER_CAPITAL, 1000, None, "cr"),
            ],
            device_id: "dev",
            now: "2026-04-10T00:00:00Z",
            allow_locked_fy: false,
        },
    )
    .unwrap_err();
    assert_eq!(fy_err.code, "FY_LOCKED");

    // Balanced succeeds and verifies audit_log
    let je_id = post_journal_tx(
        &tx,
        PostJournalInput {
            entry_date: "2026-04-10",
            source_doc_type: "opening_stock",
            source_doc_id: "doc-ok",
            narration: "Capital introduced",
            financial_year_id: Some("fy-open"),
            reverses_entry_id: None,
            idempotency_key: Some("idem-cap-1"),
            lines: vec![
                JournalLineSpec::debit(system_accounts::CASH, 50_000, None, "Cash in"),
                JournalLineSpec::credit(system_accounts::OWNER_CAPITAL, 50_000, None, "Capital"),
            ],
            device_id: "dev",
            now: "2026-04-10T00:00:00Z",
            allow_locked_fy: false,
        },
    )
    .unwrap();
    tx.commit().unwrap();

    let audit_cnt: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE entity = 'journal_entries' AND entity_id = ?1",
            [&je_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audit_cnt, 1);
}

#[test]
fn upgrade_populated_v8_db_takes_backup_and_backfills_idempotently() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("billing.sqlite");

    // Build and populate a schema-v8 database before double-entry existed
    {
        let mut conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        migrations_prefix_for_test(8).to_latest(&mut conn).unwrap();

        conn.execute_batch(
            "
            INSERT INTO device_info (singleton, device_id, created_at)
            VALUES (1, 'dev-pop-v8', '2026-04-01T00:00:00Z');

            INSERT INTO business_profile (id, legal_name, gstin, registration_type, state_code, device_id, created_at, updated_at)
            VALUES ('biz-1', 'Alpha Mfg', '27AAAPA1234A1Z5', 'regular', '27', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

            INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
            VALUES ('fy-1', '2026-27', '2026-04-01', '2027-03-31', 1, 0, 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

            INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at) VALUES
                ('ser-inv', 'sales_invoice', 'INV', 2, 'fy-1', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
                ('ser-pb',  'purchase_invoice', 'PINV', 2, 'fy-1', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
                ('ser-rcpt','receipt', 'RCPT', 2, 'fy-1', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
                ('ser-prod','production', 'PROD', 2, 'fy-1', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

            INSERT INTO parties (id, name, party_type, gstin, opening_balance_paise, opening_balance_type, device_id, created_at, updated_at) VALUES
                ('cust-1', 'Bharat Retail', 'customer', '27AAACR5055K1Z5', 50000, 'dr', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
                ('vend-1', 'Steel Mills',   'vendor',   '27AAACS1234F1Z2', 0,     'dr', 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

            INSERT INTO items (id, name, unit_code, sale_price_paise, purchase_price_paise, is_service, track_stock, device_id, created_at, updated_at) VALUES
                ('item-rm', 'Raw Steel',     'KGS', 12000, 10000, 0, 1, 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z'),
                ('item-fg', 'Finished Bracket','NOS', 50000, 0,   0, 1, 'dev-pop-v8', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z');

            INSERT INTO stock_movements (
                id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
                source_doc_type, unit_cost_paise, running_stock_thousandths, running_wac_paise, device_id, created_at
            ) VALUES (
                'mov-open', 'item-rm', 'wh-main', '2026-04-01', 'in', 10000,
                'opening_stock', 10000, 10000, 10000, 'dev-pop-v8', '2026-04-01T00:00:00Z'
            );

            INSERT INTO purchase_bills (
                id, doc_type, series_id, doc_number, vendor_invoice_no, vendor_invoice_date, bill_date,
                financial_year_id, business_id, vendor_id, supplier_registration_type, vendor_name_snapshot,
                place_of_supply_state_code, buyer_state_code, tax_regime, is_reverse_charge, round_off_enabled,
                total_gross_paise, total_discount_paise, total_taxable_paise, total_cgst_paise, total_sgst_paise,
                total_igst_paise, total_cess_paise, total_tax_paise, round_off_paise, grand_total_paise,
                vendor_payable_paise, eligible_itc_paise, ineligible_itc_paise, blocked_itc_17_5_paise,
                status, posted_at, device_id, created_at, updated_at
            ) VALUES (
                'pb-1', 'purchase_bill', 'ser-pb', 'PINV-0001', 'V-100', '2026-04-02', '2026-04-02',
                'fy-1', 'biz-1', 'vend-1', 'regular', 'Steel Mills',
                '27', '27', 'intra_state_sgst', 0, 1,
                50000, 0, 50000, 4500, 4500,
                0, 0, 9000, 0, 59000,
                59000, 0, 0, 9000,
                'draft', NULL, 'dev-pop-v8', '2026-04-02T00:00:00Z', '2026-04-02T00:00:00Z'
            );

            INSERT INTO purchase_bill_lines (
                id, bill_id, line_no, item_id, item_name_snapshot, hsn_sac_snapshot, unit_code_snapshot,
                is_service_snapshot, quantity_str, unit_price_paise, discount_kind, discount_value, discount_paise,
                gross_paise, taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                itc_eligibility, itc_reason, device_id, created_at, updated_at
            ) VALUES (
                'pbl-1', 'pb-1', 1, 'item-rm', 'Raw Steel', '7208', 'KGS',
                0, '5', 10000, 'none', 0, 0,
                50000, 50000, 1800, 0, 0, 'taxable',
                4500, 4500, 0, 0, 9000, 59000,
                'blocked_17_5', 'Blocked sec 17(5)', 'dev-pop-v8', '2026-04-02T00:00:00Z', '2026-04-02T00:00:00Z'
            );

            UPDATE purchase_bills SET status = 'posted', posted_at = '2026-04-02T00:00:00Z' WHERE id = 'pb-1';

            INSERT INTO stock_movements (
                id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
                source_doc_type, source_doc_id, source_line_id, unit_cost_paise, running_stock_thousandths, running_wac_paise,
                device_id, created_at
            ) VALUES (
                'mov-pb1', 'item-rm', 'wh-main', '2026-04-02', 'in', 5000,
                'purchase_bill', 'pb-1', 'pbl-1', 11800, 15000, 10600,
                'dev-pop-v8', '2026-04-02T00:00:00Z'
            );

            INSERT INTO sales_invoices (
                id, doc_type, series_id, doc_number, doc_date, financial_year_id, business_id, party_id,
                supplier_state_code, supplier_registration_type, party_name_snapshot, place_of_supply_state_code,
                document_kind, tax_regime, is_reverse_charge, round_off_enabled,
                total_gross_paise, total_discount_paise, total_taxable_paise, total_cgst_paise, total_sgst_paise,
                total_igst_paise, total_cess_paise, total_tax_paise, round_off_paise, grand_total_paise,
                status, issued_at, device_id, created_at, updated_at
            ) VALUES (
                'inv-1', 'sales_invoice', 'ser-inv', 'INV-0001', '2026-04-05', 'fy-1', 'biz-1', 'cust-1',
                '27', 'regular', 'Bharat Retail', '27', 'tax_invoice', 'intra_state_sgst', 0, 1,
                100000, 0, 100000, 9000, 9000, 0, 0, 18000, 0, 118000,
                'issued', '2026-04-05T00:00:00Z', 'dev-pop-v8', '2026-04-05T00:00:00Z', '2026-04-05T00:00:00Z'
            );

            INSERT INTO payments (
                id, business_id, financial_year_id, party_id, series_id, doc_number,
                payment_type, payment_date, mode, amount_paise, tds_paise, discount_allowed_paise,
                status, is_reversal, device_id, created_at, updated_at
            ) VALUES (
                'pay-1', 'biz-1', 'fy-1', 'cust-1', 'ser-rcpt', 'RCPT-0001',
                'receipt', '2026-04-06', 'bank', 80000, 0, 0,
                'posted', 0, 'dev-pop-v8', '2026-04-06T00:00:00Z', '2026-04-06T00:00:00Z'
            );
            ",
        )
        .unwrap();
    }

    // Open with v9 -> pre-migration backup + schema + auto backfill
    let upgraded = db::open(&db_path).unwrap();
    assert!(
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains("pre-migration"))
    );

    {
        let conn = upgraded.0.lock().unwrap();
        let je_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
            .unwrap();
        // Expect 5 entries: party_opening, opening_stock, purchase_bill (blocked 17(5) in Inventory), sales_invoice, receipt
        assert_eq!(je_count, 5);

        // Every entry balances
        let unbalanced: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT journal_entry_id, SUM(debit_paise) AS dr, SUM(credit_paise) AS cr
                    FROM journal_lines GROUP BY journal_entry_id HAVING dr != cr OR dr = 0
                 )",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unbalanced, 0);

        // Blocked 17(5) purchase bill added 9,000 tax to Inventory (50,000 + 9,000 = 59,000) and debited Input GST = 0
        let input_gst: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(debit_paise - credit_paise), 0)
                 FROM journal_lines WHERE account_id IN ('acct-1210', 'acct-1220', 'acct-1230', 'acct-1240')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(input_gst, 0);

        let inv_gl: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(debit_paise - credit_paise), 0)
                 FROM journal_lines WHERE account_id = 'acct-1130'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        // 100,000 opening + 59,000 blocked-ITC purchase = 159,000 (= 15 * 10,600 WAC)
        assert_eq!(inv_gl, 159_000);
    }

    // Re-running backfill is completely idempotent
    let second = backfill_journals(&upgraded).unwrap();
    assert_eq!(second.entries_created, 0);
    assert_eq!(second.entries_skipped, 5);
}
