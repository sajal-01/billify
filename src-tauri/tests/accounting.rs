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

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = billing_core::gstin::compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

fn setup_test_env(
    db: &db::Database,
) -> (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
) {
    use billify_lib::services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        parties::{PartyInput, create_party},
        setup::{CompleteSetupInput, complete_setup},
    };
    let setup = complete_setup(
        db,
        CompleteSetupInput {
            legal_name: "Omega Engineers Pvt Ltd".into(),
            trade_name: None,
            registration_type: "regular".into(),
            gstin: Some(valid_gstin("27", "AAACO1234F")),
            pan: Some("AAACO1234F".into()),
            address_line1: Some("MIDC".into()),
            address_line2: None,
            city: Some("Pune".into()),
            state_code: "27".into(),
            pincode: Some("411001".into()),
            phone: None,
            email: None,
            bank_name: None,
            bank_account_no: None,
            bank_ifsc: None,
            bank_branch: None,
            bank_upi_id: None,
            invoice_terms: None,
            invoice_footer: None,
            fy_label: "2026-27".into(),
            fy_start_date: "2026-04-01".into(),
            fy_end_date: "2027-03-31".into(),
            sales_invoice_prefix: "INV".into(),
            credit_note_prefix: "CN".into(),
            debit_note_prefix: "DN".into(),
            quotation_prefix: "QT".into(),
            purchase_invoice_prefix: "PINV".into(),
            receipt_prefix: "RCPT".into(),
            payment_prefix: "PAY".into(),
        },
    )
    .unwrap();
    let fy_id = setup.financial_year_id.unwrap();

    let customer = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Customer A".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBACO1234F")),
            pan: None,
            billing_address_line1: Some("Pune".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("411001".into()),
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone: None,
            email: None,
            credit_days: 30,
            credit_limit: "0.00".into(),
            opening_balance: "200.00".into(),
            opening_balance_type: "dr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let vendor = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Vendor B".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "CCACO1234F")),
            pan: None,
            billing_address_line1: Some("Mumbai".into()),
            billing_address_line2: None,
            billing_city: Some("Mumbai".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("400001".into()),
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone: None,
            email: None,
            credit_days: 30,
            credit_limit: "0.00".into(),
            opening_balance: "150.00".into(),
            opening_balance_type: "cr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let igst_vendor = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Vendor GJ IGST".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("24", "DDACO1234F")),
            pan: None,
            billing_address_line1: Some("Surat".into()),
            billing_address_line2: None,
            billing_city: Some("Surat".into()),
            billing_state_code: Some("24".into()),
            billing_pincode: Some("395001".into()),
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone: None,
            email: None,
            credit_days: 30,
            credit_limit: "0.00".into(),
            opening_balance: "0.00".into(),
            opening_balance_type: "cr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let hsn = search_hsn_sac(db, None, Some("goods".into()))
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let tr18 = billify_lib::services::catalog::list_tax_rates(db)
        .unwrap()
        .into_iter()
        .find(|t| t.rate_bps == 1800)
        .unwrap();

    let raw_item = create_item(
        db,
        ItemInput {
            name: "MS Angle".into(),
            sku: Some("RM-ANG".into()),
            hsn_sac_id: Some(hsn.id.clone()),
            unit_code: "KGS".into(),
            tax_rate_id: Some(tr18.id.clone()),
            sale_price: "150.00".into(),
            purchase_price: "100.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 0,
            tax_inclusive: false,
            category: None,
            brand: None,
            mrp: None,
            mrp_inclusive: None,
            alternate_units: None,
            barcodes: None,
            parent_item_id: None,
            variant_attributes: None,
        },
    )
    .unwrap();

    let fg_item = create_item(
        db,
        ItemInput {
            name: "Fabricated Frame".into(),
            sku: Some("FG-FRM".into()),
            hsn_sac_id: Some(hsn.id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some(tr18.id.clone()),
            sale_price: "500.00".into(),
            purchase_price: "0.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 0,
            tax_inclusive: false,
            category: None,
            brand: None,
            mrp: None,
            mrp_inclusive: None,
            alternate_units: None,
            barcodes: None,
            parent_item_id: None,
            variant_attributes: None,
        },
    )
    .unwrap();

    let svc_item = create_item(
        db,
        ItemInput {
            name: "Freight & Machining".into(),
            sku: Some("SVC-FRT".into()),
            hsn_sac_id: Some(hsn.id),
            unit_code: "NOS".into(),
            tax_rate_id: Some(tr18.id),
            sale_price: "100.00".into(),
            purchase_price: "100.00".into(),
            is_service: true,
            track_stock: false,
            reorder_level: 0,
            tax_inclusive: false,
            category: None,
            brand: None,
            mrp: None,
            mrp_inclusive: None,
            alternate_units: None,
            barcodes: None,
            parent_item_id: None,
            variant_attributes: None,
        },
    )
    .unwrap();

    (
        fy_id,
        customer.id,
        vendor.id,
        igst_vendor.id,
        raw_item.id,
        fg_item.id,
        svc_item.id,
        "2026-04-01".into(),
    )
}

#[test]
fn custom_accounts_immutability_reversals_and_reconciliations_hold() {
    use billify_lib::services::{
        accounting::{CreateAccountInput, create_account, list_accounts, set_account_active},
        accounting_reports::{
            AccountLedgerInput, AccountingPeriodInput, BalanceSheetInput, DayBookInput,
            get_account_ledger, get_accounting_reconciliation, get_balance_sheet, get_day_book,
            get_profit_and_loss, get_trial_balance,
        },
        gst_preview::PreviewDiscount,
        inventory::{
            OpeningStockInput, StockAdjustmentInput, create_stock_adjustment,
            set_negative_stock_policy, set_opening_stock,
        },
        manufacturing::{
            BomComponentInput, BomInput, CancelProductionOrderInput, CompleteProductionOrderInput,
            ProductionOrderInput, StartProductionOrderInput, cancel_production_order,
            complete_production_order, create_bom, create_production_order_draft,
            start_production_order,
        },
        payments::{
            PaymentAllocationInput, RecordPaymentInput, edit_payment_allocations, record_payment,
            reverse_payment,
        },
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, cancel_purchase_bill, create_purchase_draft,
            post_purchase_bill,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice,
        },
    };

    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, cust_id, vend_id, igst_vend_id, raw_id, fg_id, svc_id, _) = setup_test_env(&db);
    set_negative_stock_policy(&db, "warn".into()).unwrap();

    // 1. Custom account create + deactivate / protect system accounts
    assert_eq!(list_accounts(&db, true).unwrap().len(), 30);
    let custom = create_account(
        &db,
        CreateAccountInput {
            code: "5210".into(),
            name: "Factory Electricity".into(),
            account_type: "expense".into(),
            parent_id: Some("acct-5200".into()),
        },
    )
    .unwrap();
    assert!(!custom.is_system);
    assert!(set_account_active(&db, "acct-1000".into(), false).is_err());
    let deactivated = set_account_active(&db, custom.id.clone(), false).unwrap();
    assert!(!deactivated.is_active);
    let reactivated = set_account_active(&db, custom.id.clone(), true).unwrap();
    assert!(reactivated.is_active);

    // 2. Opening stock & stock adjustment
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: raw_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "10".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: raw_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-02".into(),
            direction: "out".into(),
            quantity: "1".into(),
            unit_cost: None,
            reason: "Sample QC".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    // 3. Purchase bill with mixed eligible + blocked 17(5) + service ineligible, plus RCM bill & cancel
    let pb1_draft = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "VB-101".into(),
            vendor_invoice_date: "2026-04-05".into(),
            bill_date: "2026-04-05".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: vend_id.clone(),
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![
                PurchaseBillLineInput {
                    vendor_part_code: None,
                    required_by_date: None,
                    item_id: raw_id.clone(),
                    quantity: "5".into(),
                    unit_price: Some("100.00".into()),
                    discount: PreviewDiscount::None,
                    tax_inclusive: Some(false),
                    treatment: Some("taxable".into()),
                    itc_eligibility: "eligible".into(),
                    itc_reason: None,
                    unit_code: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                },
                PurchaseBillLineInput {
                    vendor_part_code: None,
                    required_by_date: None,
                    item_id: raw_id.clone(),
                    quantity: "2".into(),
                    unit_price: Some("100.00".into()),
                    discount: PreviewDiscount::None,
                    tax_inclusive: Some(false),
                    treatment: Some("taxable".into()),
                    itc_eligibility: "blocked_17_5".into(),
                    itc_reason: Some("Blocked 17(5)".into()),
                    unit_code: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                },
                PurchaseBillLineInput {
                    vendor_part_code: None,
                    required_by_date: None,
                    item_id: svc_id,
                    quantity: "1".into(),
                    unit_price: Some("100.00".into()),
                    discount: PreviewDiscount::None,
                    tax_inclusive: Some(false),
                    treatment: Some("taxable".into()),
                    itc_eligibility: "ineligible".into(),
                    itc_reason: Some("Non-business".into()),
                    unit_code: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                },
            ],
        },
    )
    .unwrap();
    let pb1 = post_purchase_bill(&db, pb1_draft.id).unwrap();

    // RCM IGST purchase bill + second bill cancelled
    let pb_rcm = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "RCM-1".into(),
            vendor_invoice_date: "2026-04-06".into(),
            bill_date: "2026-04-06".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: igst_vend_id,
            supplier_registration_type: Some("unregistered".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: true,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                vendor_part_code: None,
                required_by_date: None,
                item_id: raw_id.clone(),
                quantity: "3".into(),
                unit_price: Some("101.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                itc_eligibility: "eligible".into(),
                itc_reason: None,
                unit_code: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap();
    post_purchase_bill(&db, pb_rcm.id).unwrap();

    let pb_cancel = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "VB-CAN".into(),
            vendor_invoice_date: "2026-04-07".into(),
            bill_date: "2026-04-07".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: vend_id.clone(),
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                vendor_part_code: None,
                required_by_date: None,
                item_id: raw_id.clone(),
                quantity: "1".into(),
                unit_price: Some("100.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                itc_eligibility: "eligible".into(),
                itc_reason: None,
                unit_code: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap();
    let pb_cancel_posted = post_purchase_bill(&db, pb_cancel.id).unwrap();
    cancel_purchase_bill(&db, pb_cancel_posted.id, "Duplicate entry".into()).unwrap();

    // 4. Manufacturing with non-zero rounding remainder (3 units @ labour=1.00 / total remainder) + cancel
    create_bom(
        &db,
        BomInput {
            finished_item_id: fg_id.clone(),
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: raw_id.clone(),
                qty: "1".into(),
                scrap_bp: 500, // 3 * 1.05 = 3.15
            }],
        },
    )
    .unwrap();

    let po1 = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: fg_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            planned_qty: "3".into(),
            start_date: "2026-04-08".into(),
            labour_cost: "100.00".into(),
            overhead_cost: "25.01".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    start_production_order(
        &db,
        StartProductionOrderInput {
            id: po1.id.clone(),
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();
    complete_production_order(
        &db,
        CompleteProductionOrderInput {
            id: po1.id,
            produced_qty: Some("3".into()),
            completion_date: "2026-04-09".into(),
            labour_cost: None,
            overhead_cost: None,
            wastage_qty: None,
            wastage_notes: None,
            allow_negative_stock_warning: true,
            component_batches: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();

    let po2 = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: fg_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            planned_qty: "2".into(),
            start_date: "2026-04-10".into(),
            labour_cost: "50.00".into(),
            overhead_cost: "0.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    start_production_order(
        &db,
        StartProductionOrderInput {
            id: po2.id.clone(),
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();
    let po2_done = complete_production_order(
        &db,
        CompleteProductionOrderInput {
            id: po2.id,
            produced_qty: None,
            completion_date: "2026-04-10".into(),
            labour_cost: None,
            overhead_cost: None,
            wastage_qty: None,
            wastage_notes: None,
            allow_negative_stock_warning: true,
            component_batches: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    cancel_production_order(
        &db,
        CancelProductionOrderInput {
            id: po2_done.id,
            reason: "Rework batch".into(),
            cancellation_date: Some("2026-04-11".into()),
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();

    // 5. Sales invoice + credit note + debit note + cancelled invoice
    let inv1_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-12".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            party_id: cust_id.clone(),
            buyer_type: Some("registered".into()),
            supply_type: None,
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: None,
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: None,
            transport: None,
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: vec![SalesInvoiceLineInput {
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                condition_note: None,
                item_id: fg_id.clone(),
                quantity: "2".into(),
                unit_price: Some("500.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                unit_code: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    let inv1 = issue_sales_invoice(&db, inv1_draft.id).unwrap();

    let cn1_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "credit_note".into(),
            linked_invoice_id: Some(inv1.id.clone()),
            note_reason: Some("Defective piece returned".into()),
            series_id: None,
            doc_date: "2026-04-13".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            party_id: cust_id.clone(),
            buyer_type: Some("registered".into()),
            supply_type: None,
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: None,
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: None,
            transport: None,
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: vec![SalesInvoiceLineInput {
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                condition_note: None,
                item_id: fg_id.clone(),
                quantity: "1".into(),
                unit_price: Some("100.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                unit_code: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    issue_sales_invoice(&db, cn1_draft.id).unwrap();

    let inv_cancel_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-14".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            party_id: cust_id.clone(),
            buyer_type: Some("registered".into()),
            supply_type: None,
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: None,
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: None,
            transport: None,
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: vec![SalesInvoiceLineInput {
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                condition_note: None,
                item_id: fg_id,
                quantity: "1".into(),
                unit_price: Some("500.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                unit_code: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    let inv_c = issue_sales_invoice(&db, inv_cancel_draft.id).unwrap();
    cancel_sales_invoice(&db, inv_c.id, "Buyer cancelled".into()).unwrap();

    // 6. Receipt with TDS & discount -> edit allocations (changing TDS/disc) -> vendor payment & reversal
    let rcpt = record_payment(
        &db,
        RecordPaymentInput {
            financial_year_id: fy_id.clone(),
            party_id: cust_id,
            series_id: None,
            payment_type: "receipt".into(),
            payment_date: "2026-04-15".into(),
            mode: "upi".into(),
            reference: Some("UPI-1".into()),
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "500.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: inv1.id.clone(),
                cash_amount: "500.00".into(),
                tds_amount: Some("10.00".into()),
                discount_allowed: Some("5.00".into()),
            }],
        },
    )
    .unwrap();
    edit_payment_allocations(
        &db,
        rcpt.id,
        vec![PaymentAllocationInput {
            invoice_id: inv1.id,
            cash_amount: "450.00".into(),
            tds_amount: Some("15.00".into()),
            discount_allowed: Some("10.00".into()),
        }],
    )
    .unwrap();

    let vpay = record_payment(
        &db,
        RecordPaymentInput {
            financial_year_id: fy_id.clone(),
            party_id: vend_id,
            series_id: None,
            payment_type: "payment".into(),
            payment_date: "2026-04-16".into(),
            mode: "bank".into(),
            reference: Some("NEFT-1".into()),
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "400.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: pb1.id,
                cash_amount: "400.00".into(),
                tds_amount: Some("8.00".into()),
                discount_allowed: Some("2.00".into()),
            }],
        },
    )
    .unwrap();
    reverse_payment(
        &db,
        vpay.id,
        "2026-04-17".into(),
        "NEFT returned".into(),
        false,
    )
    .unwrap();

    // 7. Verify all reports & all 3 reconciliations hold cleanly!
    let tb = get_trial_balance(
        &db,
        AccountingPeriodInput {
            financial_year_id: Some(fy_id.clone()),
            date_from: None,
            date_to: None,
        },
    )
    .unwrap();
    assert!(tb.is_balanced);
    assert_eq!(tb.total_debits, tb.total_credits);
    assert_eq!(tb.total_net_debits, tb.total_net_credits);

    let bs = get_balance_sheet(
        &db,
        BalanceSheetInput {
            financial_year_id: Some(fy_id.clone()),
            as_of_date: None,
        },
    )
    .unwrap();
    assert!(bs.is_balanced);

    let pnl = get_profit_and_loss(
        &db,
        AccountingPeriodInput {
            financial_year_id: Some(fy_id.clone()),
            date_from: None,
            date_to: None,
        },
    )
    .unwrap();
    assert!(!pnl.income_rows.is_empty());

    let day_book = get_day_book(
        &db,
        DayBookInput {
            financial_year_id: Some(fy_id.clone()),
            date_from: None,
            date_to: None,
            source_doc_type: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap();
    assert!(day_book.total >= 12);
    assert_eq!(day_book.total_debits, day_book.total_credits);

    let inv_ledger = get_account_ledger(
        &db,
        AccountLedgerInput {
            account_id: system_accounts::INVENTORY.into(),
            financial_year_id: Some(fy_id),
            date_from: None,
            date_to: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap();
    assert!(!inv_ledger.lines.is_empty());

    let recon = get_accounting_reconciliation(&db).unwrap();
    assert!(recon.trial_balance_balanced);
    assert!(recon.balance_sheet_balanced);
    assert!(
        recon.receivables.matched,
        "receivables: {:?}",
        recon.receivables
    );
    assert!(recon.inventory.matched, "inventory: {:?}", recon.inventory);
    assert!(recon.gst.matched, "gst: {:?}", recon.gst);
    assert!(recon.all_reconciled);
    assert_eq!(recon.receivables.difference, "0.00");
    assert_eq!(recon.inventory.difference, "0.00");
    assert_eq!(recon.gst.output_difference, "0.00");
    assert_eq!(recon.gst.rcm_difference, "0.00");
    assert_eq!(recon.gst.input_difference, "0.00");

    // Backfill remains strictly idempotent on live-posted books
    assert_eq!(backfill_journals(&db).unwrap().entries_created, 0);
}

#[derive(Debug, Clone)]
enum AccPropOp {
    BuyRaw {
        qty: u32,
        price_paise: i64,
        blocked: bool,
        rcm: bool,
        cancel: bool,
    },
    Produce {
        qty: u32,
        cancel: bool,
    },
    SellFg {
        qty: u32,
        credit_note: bool,
        cancel: bool,
    },
    Receipt {
        amt: i64,
        reverse: bool,
    },
    VendorPay {
        amt: i64,
        reverse: bool,
    },
}

fn acc_prop_strategy() -> impl proptest::prelude::Strategy<Value = AccPropOp> {
    use proptest::prelude::*;
    prop_oneof![
        (
            1u32..6,
            9700i64..10500i64,
            any::<bool>(),
            any::<bool>(),
            any::<bool>()
        )
            .prop_map(
                |(qty, price_paise, blocked, rcm, cancel)| AccPropOp::BuyRaw {
                    qty,
                    price_paise,
                    blocked,
                    rcm,
                    cancel,
                }
            ),
        (1u32..4, any::<bool>()).prop_map(|(qty, cancel)| AccPropOp::Produce { qty, cancel }),
        (1u32..3, any::<bool>(), any::<bool>()).prop_map(|(qty, credit_note, cancel)| {
            AccPropOp::SellFg {
                qty,
                credit_note,
                cancel,
            }
        }),
        (1000i64..20000i64, any::<bool>())
            .prop_map(|(amt, reverse)| AccPropOp::Receipt { amt, reverse }),
        (1000i64..20000i64, any::<bool>())
            .prop_map(|(amt, reverse)| AccPropOp::VendorPay { amt, reverse }),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(12))]
    #[test]
    fn random_sequence_all_reconciliations_hold(
        ops in proptest::collection::vec(acc_prop_strategy(), 3..10),
    ) {
        use billify_lib::billing_core::money_string;
        use billify_lib::services::{
            accounting_reports::get_accounting_reconciliation,
            gst_preview::PreviewDiscount,
            inventory::set_negative_stock_policy,
            manufacturing::{
                BomComponentInput, BomInput, CancelProductionOrderInput,
                CompleteProductionOrderInput, ProductionOrderInput, StartProductionOrderInput,
                cancel_production_order, complete_production_order, create_bom,
                create_production_order_draft, start_production_order,
            },
            payments::{RecordPaymentInput, record_payment, reverse_payment},
            purchases::{
                PurchaseBillInput, PurchaseBillLineInput, cancel_purchase_bill,
                create_purchase_draft, post_purchase_bill,
            },
            sales::{
                SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
                issue_sales_invoice,
            },
        };

        let temp = tempfile::tempdir().unwrap();
        let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
        let (fy_id, cust_id, vend_id, igst_vend_id, raw_id, fg_id, _, _) = setup_test_env(&db);
        set_negative_stock_policy(&db, "allow".into()).unwrap();

        create_bom(
            &db,
            BomInput {
                finished_item_id: fg_id.clone(),
                notes: None,
                components: vec![BomComponentInput {
                    component_item_id: raw_id.clone(),
                    qty: "1".into(),
                    scrap_bp: 500,
                }],
            },
        )
        .unwrap();

        let mut last_invoice_id: Option<String> = None;

        for (idx, op) in ops.into_iter().enumerate() {
            let date = format!("2026-05-{:02}", (idx % 25) + 1);
            match op {
                AccPropOp::BuyRaw { qty, price_paise, blocked, rcm, cancel } => {
                    let v = if rcm { &igst_vend_id } else { &vend_id };
                    let draft = create_purchase_draft(
                        &db,
                        PurchaseBillInput {
                            doc_type: "purchase_bill".into(),
                            linked_bill_id: None,
                            return_reason: None,
                            series_id: None,
                            vendor_invoice_no: format!("RV-{idx}"),
                            vendor_invoice_date: date.clone(),
                            bill_date: date,
                            due_date: None,
                            financial_year_id: fy_id.clone(),
                            warehouse_id: None,
                            vendor_id: v.clone(),
                            supplier_registration_type: Some(if rcm { "unregistered" } else { "regular" }.into()),
                            place_of_supply_state_code: Some("27".into()),
                            is_reverse_charge: rcm,
                            round_off_enabled: true,
                            notes: None,
                            idempotency_key: None,
                            client_expected_grand_total: None,
                            lines: vec![PurchaseBillLineInput {
                                vendor_part_code: None,
                                required_by_date: None,
                                item_id: raw_id.clone(),
                                quantity: qty.to_string(),
                                unit_price: Some(money_string(price_paise)),
                                discount: PreviewDiscount::None,
                                tax_inclusive: Some(false),
                                treatment: Some("taxable".into()),
                                itc_eligibility: if blocked { "blocked_17_5" } else { "eligible" }.into(),
                                itc_reason: if blocked { Some("Blocked 17(5)".into()) } else { None },
    unit_code: None,
                                batch_no: None,
                                serial_no: None,
                                expiry_date: None,
                            }],
                        },
                    )
                    .unwrap();
                    let posted = post_purchase_bill(&db, draft.id).unwrap();
                    if cancel {
                        cancel_purchase_bill(&db, posted.id, "Prop cancel".into()).unwrap();
                    }
                }
                AccPropOp::Produce { qty, cancel } => {
                    let draft = create_production_order_draft(
                        &db,
                        ProductionOrderInput {
                            finished_item_id: fg_id.clone(),
                            bom_id: None,
                            series_id: None,
                            financial_year_id: fy_id.clone(),
                            warehouse_id: None,
                            planned_qty: qty.to_string(),
                            start_date: date.clone(),
                            labour_cost: "17.00".into(),
                            overhead_cost: "3.01".into(),
                            notes: None,
                            idempotency_key: None,
                            finished_batch_no: None,
                            finished_expiry_date: None,
                        },
                    )
                    .unwrap();
                    let started = start_production_order(
                        &db,
                        StartProductionOrderInput {
                            id: draft.id,
                            allow_negative_stock_warning: true,
                        },
                    )
                    .unwrap();
                    let done = complete_production_order(
                        &db,
                        CompleteProductionOrderInput {
                            id: started.id,
                            produced_qty: None,
                            completion_date: date.clone(),
                            labour_cost: None,
                            overhead_cost: None,
                            wastage_qty: None,
                            wastage_notes: None,
                            allow_negative_stock_warning: true,
                            component_batches: None,
                            finished_batch_no: None,
                            finished_expiry_date: None,
                        },
                    )
                    .unwrap();
                    if cancel {
                        cancel_production_order(
                            &db,
                            CancelProductionOrderInput {
                                id: done.id,
                                reason: "Prop cancel".into(),
                                cancellation_date: Some(date),
                                allow_negative_stock_warning: true,
                            },
                        )
                        .unwrap();
                    }
                }
                AccPropOp::SellFg { qty, credit_note, cancel } => {
                    let is_cn = credit_note && last_invoice_id.is_some();
                    let draft = create_sales_draft(
                        &db,
                        SalesInvoiceInput {
                            doc_type: if is_cn { "credit_note" } else { "sales_invoice" }.into(),
                            linked_invoice_id: if is_cn { last_invoice_id.clone() } else { None },
                            note_reason: if is_cn { Some("Prop return".into()) } else { None },
                            series_id: None,
                            doc_date: date,
                            due_date: None,
                            financial_year_id: fy_id.clone(),
                            warehouse_id: None,
                            party_id: cust_id.clone(),
                            buyer_type: Some("registered".into()),
                            supply_type: None,
                            place_of_supply_reason: None,
                            customer_po_no: None,
                            customer_po_date: None,
                            challan_ref: None,
                            payment_mode: None,
                            declaration_text: None,
                            jurisdiction_text: None,
                            cheque_note: None,
                            received_now: None,
                            transport: None,
                            place_of_supply_state_code: Some("27".into()),
                            is_reverse_charge: false,
                            round_off_enabled: true,
                            notes: None,
                            idempotency_key: None,
                            client_expected_grand_total: None,
                            salesman_id: None,
                            cost_centre_id: None,
                            lines: vec![SalesInvoiceLineInput {
                                is_optional: None,
                                packages: None,
                                gross_weight: None,
                                net_weight: None,
                                batch_no: None,
                                serial_no: None,
                                expiry_date: None,
                                condition_note: None,
                                item_id: fg_id.clone(),
                                quantity: if is_cn { "1".into() } else { qty.to_string() },
                                unit_price: Some(if is_cn { "100.00" } else { "500.00" }.into()),
                                discount: PreviewDiscount::None,
                                tax_inclusive: Some(false),
                                treatment: Some("taxable".into()),
    unit_code: None,
                                scheme_discount_steps: None,
                            }],
                        },
                    )
                    .unwrap();
                    let issued = issue_sales_invoice(&db, draft.id).unwrap();
                    if cancel {
                        cancel_sales_invoice(&db, issued.id, "Prop cancel".into()).unwrap();
                    } else if !is_cn {
                        last_invoice_id = Some(issued.id);
                    }
                }
                AccPropOp::Receipt { amt, reverse } => {
                    let r = record_payment(
                        &db,
                        RecordPaymentInput {
                            financial_year_id: fy_id.clone(),
                            party_id: cust_id.clone(),
                            series_id: None,
                            payment_type: "receipt".into(),
                            payment_date: date.clone(),
                            mode: "cash".into(),
                            reference: None,
                            bank_account: None,
                            cheque_number: None,
                            cheque_date: None,
                            amount: money_string(amt),
                            notes: None,
                            idempotency_key: None,
                            allocations: vec![],
                        },
                    )
                    .unwrap();
                    if reverse {
                        reverse_payment(&db, r.id, date, "Prop rev".into(), false).unwrap();
                    }
                }
                AccPropOp::VendorPay { amt, reverse } => {
                    let p = record_payment(
                        &db,
                        RecordPaymentInput {
                            financial_year_id: fy_id.clone(),
                            party_id: vend_id.clone(),
                            series_id: None,
                            payment_type: "payment".into(),
                            payment_date: date.clone(),
                            mode: "bank".into(),
                            reference: None,
                            bank_account: None,
                            cheque_number: None,
                            cheque_date: None,
                            amount: money_string(amt),
                            notes: None,
                            idempotency_key: None,
                            allocations: vec![],
                        },
                    )
                    .unwrap();
                    if reverse {
                        reverse_payment(&db, p.id, date, "Prop rev".into(), false).unwrap();
                    }
                }
            }
        }

        let recon = get_accounting_reconciliation(&db).unwrap();
        proptest::prop_assert!(recon.trial_balance_balanced);
        proptest::prop_assert!(recon.balance_sheet_balanced);
        proptest::prop_assert!(recon.receivables.matched);
        proptest::prop_assert!(recon.inventory.matched);
        proptest::prop_assert!(recon.gst.matched);
        proptest::prop_assert!(recon.all_reconciled);
        proptest::prop_assert_eq!(backfill_journals(&db).unwrap().entries_created, 0);
    }
}
