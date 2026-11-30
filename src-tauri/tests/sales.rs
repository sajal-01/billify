// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac, update_item},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party, update_party},
        sales::{
            ListSalesInvoicesInput, SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice,
            create_sales_draft, duplicate_sales_invoice_as_draft, issue_sales_invoice,
            list_sales_invoices, update_sales_draft,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;
use rusqlite::Connection;
use std::{collections::BTreeSet, sync::Arc, thread};

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

fn seed_master_data(database: &Database) -> (String, String, String, String) {
    let biz_pan = "AAPFU0939F";
    let setup = complete_setup(
        database,
        CompleteSetupInput {
            legal_name: "Tectune Enterprises".into(),
            trade_name: None,
            registration_type: "regular".into(),
            gstin: Some(valid_gstin("27", biz_pan)),
            pan: Some(biz_pan.into()),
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

    let party = create_party(
        database,
        PartyInput {
            name: "Buyer Corp".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
            pan: None,
            billing_address_line1: Some("10 FC Road".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("411004".into()),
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
            opening_balance_type: "dr".into(),
        },
    )
    .unwrap()
    .party;

    let hsn_id = search_hsn_sac(database, Some("8471".into()), None).unwrap()[0]
        .id
        .clone();
    let item = create_item(
        database,
        ItemInput {
            name: "Router X".into(),
            sku: Some("RTR-X".into()),
            hsn_sac_id: Some(hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "70.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 2,
            tax_inclusive: false,
        },
    )
    .unwrap();

    (setup.financial_year_id.unwrap(), party.id, item.id, hsn_id)
}

fn draft_input(fy_id: &str, party_id: &str, item_id: &str) -> SalesInvoiceInput {
    SalesInvoiceInput {
        doc_type: "sales_invoice".into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: "2026-06-15".into(),
        due_date: Some("2026-07-15".into()),
        financial_year_id: fy_id.to_owned(),
        party_id: party_id.to_owned(),
        buyer_type: None,
        place_of_supply_state_code: None,
        is_reverse_charge: false,
        round_off_enabled: true,
        notes: Some("Deliver at gate 2".into()),
        idempotency_key: None,
        client_expected_grand_total: Some("999.99".into()), // Must be ignored
        lines: vec![SalesInvoiceLineInput {
            item_id: item_id.to_owned(),
            quantity: "2.500".into(),
            unit_price: None,
            discount: PreviewDiscount::PercentBps(1000), // 10% -> 250.00 - 25.00 = 225.00 taxable + 18% GST (20.25 + 20.25 = 40.50) = 265.50 -> round-off +0.50 -> 266.00
            tax_inclusive: None,
            treatment: None,
        }],
    }
}

#[test]
fn server_recomputes_totals_snapshots_and_enforces_immutability_triggers() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, party_id, item_id, hsn_id) = seed_master_data(&database);

    // Create draft (ignores client_expected_grand_total "999.99")
    let draft = create_sales_draft(&database, draft_input(&fy_id, &party_id, &item_id)).unwrap();
    assert_eq!(draft.status, "draft");
    assert!(draft.doc_number.is_none());
    assert_eq!(draft.total_taxable, "225.00");
    assert_eq!(draft.total_cgst, "20.25");
    assert_eq!(draft.total_sgst, "20.25");
    assert_eq!(draft.round_off, "0.50");
    assert_eq!(draft.grand_total, "266.00");

    // Issue invoice -> assigns INV-0001 and freezes snapshot
    let issued = issue_sales_invoice(&database, draft.id.clone()).unwrap();
    assert_eq!(issued.status, "issued");
    assert_eq!(issued.doc_number.as_deref(), Some("INV-0001"));
    assert_eq!(issued.party_name_snapshot, "Buyer Corp");
    assert_eq!(issued.lines[0].hsn_sac_snapshot, "8471");

    // Mutating master party & item afterwards must NOT alter the issued invoice
    update_party(
        &database,
        party_id.clone(),
        PartyInput {
            name: "Buyer Corp Renamed".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
            pan: None,
            billing_address_line1: Some("New Address".into()),
            billing_address_line2: None,
            billing_city: Some("Mumbai".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: None,
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone: None,
            email: None,
            credit_days: 0,
            credit_limit: "0.00".into(),
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
        },
    )
    .unwrap();
    update_item(
        &database,
        item_id.clone(),
        ItemInput {
            name: "Router X Gen 2".into(),
            sku: Some("RTR-X".into()),
            hsn_sac_id: Some(hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-5".into()),
            sale_price: "999.00".into(),
            purchase_price: "70.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 2,
            tax_inclusive: false,
        },
    )
    .unwrap();

    let reloaded =
        billify_lib::services::sales::get_sales_invoice(&database, issued.id.clone()).unwrap();
    assert_eq!(reloaded.party_name_snapshot, "Buyer Corp");
    assert_eq!(reloaded.lines[0].item_name_snapshot, "Router X");
    assert_eq!(reloaded.lines[0].gst_rate_bps, 1800);
    assert_eq!(reloaded.grand_total, "266.00");

    // Service refuses update_draft on issued invoice
    assert_eq!(
        update_sales_draft(
            &database,
            issued.id.clone(),
            draft_input(&fy_id, &party_id, &item_id)
        )
        .unwrap_err()
        .code,
        "IMMUTABLE_DOCUMENT"
    );

    // Raw SQL immutability triggers block DELETE, direct total UPDATE, and line mutation
    {
        let conn = database.0.lock().unwrap();
        assert!(
            conn.execute("DELETE FROM sales_invoices WHERE id = ?1", [&issued.id])
                .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE sales_invoices SET grand_total_paise = 1 WHERE id = ?1",
                [&issued.id],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE sales_invoice_lines SET unit_price_paise = 1 WHERE invoice_id = ?1",
                [&issued.id],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "DELETE FROM sales_invoice_lines WHERE invoice_id = ?1",
                [&issued.id],
            )
            .is_err()
        );
    }

    // Cancel requires reason, keeps doc_number used, and blocks further updates
    assert!(cancel_sales_invoice(&database, issued.id.clone(), "   ".into()).is_err());
    let cancelled = cancel_sales_invoice(
        &database,
        issued.id.clone(),
        "Customer cancelled order".into(),
    )
    .unwrap();
    assert_eq!(cancelled.status, "cancelled");
    assert_eq!(cancelled.doc_number.as_deref(), Some("INV-0001"));

    {
        let conn = database.0.lock().unwrap();
        assert!(
            conn.execute(
                "UPDATE sales_invoices SET notes = 'tamper' WHERE id = ?1",
                [&cancelled.id],
            )
            .is_err()
        );
    }

    // Duplicate cancelled/issued invoice as draft gets fresh draft with next number on issue
    let dup = duplicate_sales_invoice_as_draft(
        &database,
        cancelled.id,
        "2026-06-20".into(),
        fy_id.clone(),
    )
    .unwrap();
    assert_eq!(dup.status, "draft");
    assert!(dup.doc_number.is_none());
    let dup_issued = issue_sales_invoice(&database, dup.id).unwrap();
    assert_eq!(dup_issued.doc_number.as_deref(), Some("INV-0002"));
}

#[test]
fn concurrent_issuance_allocates_gapless_unique_numbers() {
    let temp = tempfile::tempdir().unwrap();
    let database = Arc::new(db::open(&temp.path().join("billing.sqlite")).unwrap());
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    // Pre-create 8 drafts
    let mut draft_ids = Vec::new();
    for _ in 0..8 {
        let d = create_sales_draft(&database, draft_input(&fy_id, &party_id, &item_id)).unwrap();
        draft_ids.push(d.id);
    }

    let handles: Vec<_> = draft_ids
        .into_iter()
        .map(|id| {
            let db_ref = Arc::clone(&database);
            thread::spawn(move || {
                issue_sales_invoice(&db_ref, id)
                    .unwrap()
                    .doc_number
                    .unwrap()
            })
        })
        .collect();

    let numbers: BTreeSet<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(numbers.len(), 8);
    for i in 1..=8 {
        assert!(numbers.contains(&format!("INV-{i:04}")));
    }
}

#[test]
fn credit_debit_notes_fy_lock_backdating_and_filters() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    // Issue invoice on 2026-06-15 (grand total 266.00)
    let d = create_sales_draft(&database, draft_input(&fy_id, &party_id, &item_id)).unwrap();
    let inv = issue_sales_invoice(&database, d.id).unwrap();

    // Back-dating inside unlocked FY is allowed for a second invoice
    let mut back_in = draft_input(&fy_id, &party_id, &item_id);
    back_in.doc_date = "2026-04-10".into();
    let back_draft = create_sales_draft(&database, back_in).unwrap();
    let back_inv = issue_sales_invoice(&database, back_draft.id).unwrap();
    assert_eq!(back_inv.doc_date, "2026-04-10");

    // Credit note linked to inv
    let mut cn_in = draft_input(&fy_id, &party_id, &item_id);
    cn_in.doc_type = "credit_note".into();
    cn_in.linked_invoice_id = Some(inv.id.clone());
    cn_in.note_reason = Some("Goods returned".into());
    cn_in.doc_date = "2026-06-16".into();
    let cn_draft = create_sales_draft(&database, cn_in).unwrap();
    let cn = issue_sales_invoice(&database, cn_draft.id).unwrap();
    assert_eq!(cn.doc_number.as_deref(), Some("CN-0001"));

    // Second credit note exceeding original invoice grand total is rejected on issue
    let mut cn2_in = draft_input(&fy_id, &party_id, &item_id);
    cn2_in.doc_type = "credit_note".into();
    cn2_in.linked_invoice_id = Some(inv.id.clone());
    cn2_in.note_reason = Some("Duplicate return".into());
    cn2_in.doc_date = "2026-06-17".into();
    let cn2_draft = create_sales_draft(&database, cn2_in).unwrap();
    assert_eq!(
        issue_sales_invoice(&database, cn2_draft.id)
            .unwrap_err()
            .code,
        "CREDIT_LIMIT_EXCEEDED"
    );

    // Filter list
    let filtered = list_sales_invoices(
        &database,
        ListSalesInvoicesInput {
            financial_year_id: Some(fy_id.clone()),
            doc_type: Some("sales_invoice".into()),
            status: Some("issued".into()),
            party_id: Some(party_id.clone()),
            date_from: Some("2026-06-01".into()),
            date_to: Some("2026-06-30".into()),
            min_amount: Some("200.00".into()),
            max_amount: Some("300.00".into()),
            search: Some("INV-0001".into()),
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(filtered.total, 1);

    // Lock FY -> refuses new drafts and edits
    {
        let conn = database.0.lock().unwrap();
        conn.execute(
            "UPDATE financial_years SET is_locked = 1 WHERE id = ?1",
            [&fy_id],
        )
        .unwrap();
    }
    let locked_err =
        create_sales_draft(&database, draft_input(&fy_id, &party_id, &item_id)).unwrap_err();
    assert_eq!(locked_err.code, "FY_LOCKED");
}

#[test]
fn upgrade_from_schema_v3_with_data_preserves_master_data_and_takes_backup() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("billing.sqlite");

    // Create DB at v3 (migrations 0001..=0003) and populate device + party
    {
        let mut conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")
            .unwrap();
        db::migrations_prefix_for_test(3)
            .to_latest(&mut conn)
            .unwrap();
        conn.execute(
            "INSERT INTO device_info (singleton, device_id, created_at) VALUES (1, 'dev-v3', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            3
        );
    }

    // Open with latest (v4) -> must take pre-migration backup and retain device_info
    let upgraded = db::open(&db_path).unwrap();
    assert!(
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains("pre-migration"))
    );
    {
        let conn = upgraded.0.lock().unwrap();
        let ver: u32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 9);
        let dev: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dev, "dev-v3");
    }

    // Master data + sales invoice flow works on upgraded DB
    let (fy_id, party_id, item_id, _) = seed_master_data(&upgraded);
    let draft = create_sales_draft(&upgraded, draft_input(&fy_id, &party_id, &item_id)).unwrap();
    let issued = issue_sales_invoice(&upgraded, draft.id).unwrap();
    assert_eq!(issued.doc_number.as_deref(), Some("INV-0001"));
}
