// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billing_core::gstin::compute_gstin_checksum;
use gintee_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac, update_item},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party, update_party},
        sales::{
            InvoiceTransport, ListSalesInvoicesInput, SalesInvoiceInput, SalesInvoiceLineInput,
            cancel_sales_invoice, create_sales_draft, duplicate_sales_document_as_type,
            duplicate_sales_invoice_as_draft, get_last_sale_rates, get_sales_invoice,
            issue_sales_invoice, list_sales_invoices, update_sales_draft,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use rusqlite::Connection;
use std::{collections::BTreeSet, path::Path, sync::Arc, thread};

fn schema_version(conn: &Connection) -> u32 {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

fn fresh_schema_version(dir: &Path) -> u32 {
    let fresh = db::open(&dir.join("fresh.sqlite")).unwrap();
    schema_version(&fresh.0.lock().unwrap())
}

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

    // Upgrade tests seed a pre-0022 schema, where `is_prospect` does not exist.
    // The current writer always targets the latest schema, so use a compatible
    // raw insert when seeding a legacy database.
    let has_prospect = {
        let conn = database.0.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('parties') WHERE name = 'is_prospect'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    };
    let party_id = if has_prospect {
        create_party(
            database,
            PartyInput {
                is_prospect: None,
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
                price_list_id: None,
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap()
        .party
        .id
    } else {
        let conn = database.0.lock().unwrap();
        let device: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO parties (
                id, name, party_type, gstin, billing_address_line1, billing_city,
                billing_state_code, billing_pincode, credit_days, credit_limit_paise,
                opening_balance_paise, opening_balance_type, is_active, device_id,
                created_at, updated_at
             ) VALUES (
                'seed-party-1', 'Buyer Corp', 'customer', ?1, '10 FC Road', 'Pune',
                '27', '411004', 30, 0, 0, 'dr', 1, ?2, '2026-06-15T00:00:00Z', '2026-06-15T00:00:00Z'
             )",
            rusqlite::params![valid_gstin("27", "BBPFU0939F"), device],
        )
        .unwrap();
        drop(conn);
        "seed-party-1".to_string()
    };

    let hsn_id = search_hsn_sac(database, Some("8471".into()), None).unwrap()[0]
        .id
        .clone();
    // The current writer targets the latest schema, so seed a pre-0027 item
    // with a raw insert that only names columns those migrations created.
    let has_item_columns = {
        let conn = database.0.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('items') WHERE name = 'category'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    };
    let item_id = if has_item_columns {
        create_item(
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
        .unwrap()
        .id
    } else {
        let conn = database.0.lock().unwrap();
        let device: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO items (
                id, name, sku, hsn_sac_id, unit_code, tax_rate_id,
                sale_price_paise, purchase_price_paise, is_service, track_stock,
                reorder_level, tax_inclusive, is_active, device_id, created_at, updated_at
             ) VALUES (
                'seed-item-1', 'Router X', 'RTR-X', ?1, 'NOS', 'tr-18',
                10000, 7000, 0, 1, 2, 0, 1, ?2,
                '2026-06-15T00:00:00Z', '2026-06-15T00:00:00Z'
             )",
            rusqlite::params![hsn_id, device],
        )
        .unwrap();
        drop(conn);
        "seed-item-1".to_string()
    };

    (setup.financial_year_id.unwrap(), party_id, item_id, hsn_id)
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
        warehouse_id: None,
        party_id: party_id.to_owned(),
        buyer_type: None,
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
        place_of_supply_state_code: None,
        is_reverse_charge: false,
        round_off_enabled: true,
        notes: Some("Deliver at gate 2".into()),
        idempotency_key: None,
        client_expected_grand_total: Some("999.99".into()), // Must be ignored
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
            item_id: item_id.to_owned(),
            quantity: "2.500".into(),
            unit_price: None,
            discount: PreviewDiscount::PercentBps(1000), // 10% -> 250.00 - 25.00 = 225.00 taxable + 18% GST (20.25 + 20.25 = 40.50) = 265.50 -> round-off +0.50 -> 266.00
            tax_inclusive: None,
            treatment: None,
            unit_code: None,
            scheme_discount_steps: None,
        }],
    }
}

#[test]
fn upgrade_from_v9_preserves_issued_sales_and_freezes_new_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("billing.sqlite");
    let mut old = Connection::open(&path).unwrap();
    db::migrations_prefix_for_test(9)
        .to_latest(&mut old)
        .unwrap();
    old.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;
         INSERT INTO device_info (singleton, device_id, created_at)
         VALUES (1, 'device-v9', '2026-06-15T00:00:00Z');",
    )
    .unwrap();
    let old = Database(std::sync::Mutex::new(old));
    let (fy_id, party_id, _item_id, _) = seed_master_data(&old);
    let legacy_id = "legacy-v9";
    // Model a v9 row directly: the current writer targets the v19 column set.
    {
        let conn = old.0.lock().unwrap();
        let series_id: String = conn
            .query_row(
                "SELECT id FROM document_series WHERE doc_type = 'sales_invoice' AND financial_year_id = ?1 LIMIT 1",
                [&fy_id],
                |r| r.get(0),
            )
            .unwrap();
        let business_id: String = conn
            .query_row("SELECT id FROM business_profile LIMIT 1", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO sales_invoices (
                id, doc_type, series_id, doc_number, doc_date, financial_year_id, business_id,
                party_id, supplier_state_code, supplier_registration_type, party_name_snapshot,
                place_of_supply_state_code, document_kind, tax_regime, status, issued_at,
                total_gross_paise, total_discount_paise, total_taxable_paise, total_cgst_paise,
                total_sgst_paise, total_tax_paise, round_off_paise, grand_total_paise,
                device_id, created_at, updated_at
             ) VALUES (
                ?1, 'sales_invoice', ?2, NULL, '2026-06-15', ?3, ?4,
                ?5, '27', 'regular', 'Buyer Corp',
                '27', 'tax_invoice', 'intra_state_sgst', 'draft', NULL,
                22500, 0, 22500, 2025, 2025, 4050, 50, 26600,
                'device-v9', '2026-06-15T00:00:00Z', '2026-06-15T00:00:00Z'
             )",
            rusqlite::params![legacy_id, series_id, fy_id, business_id, party_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sales_invoice_lines (
                id, invoice_id, line_no, item_id, item_name_snapshot, item_sku_snapshot,
                hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot, quantity_str,
                unit_price_paise, discount_kind, discount_value, discount_paise, gross_paise,
                taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                device_id, created_at, updated_at
             ) VALUES (
                'legacy-line-v9', ?1, 1, ?2, 'Legacy service', NULL,
                '', 'NOS', 1, '1.000',
                22500, 'none', 0, 0, 22500,
                22500, 1800, 0, 0, 'taxable',
                2025, 2025, 0, 0, 4050, 26550,
                'device-v9', '2026-06-15T00:00:00Z', '2026-06-15T00:00:00Z'
             )",
            rusqlite::params![legacy_id, _item_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE sales_invoices SET status = 'issued', doc_number = 'INV-0001',
                 issued_at = '2026-06-15T00:00:00Z' WHERE id = ?1",
            [legacy_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE document_series SET next_number = 2 WHERE id = ?1",
            [&series_id],
        )
        .unwrap();
    }

    let upgraded = db::open(&path).unwrap();
    let pending = create_sales_draft(&upgraded, draft_input(&fy_id, &party_id, &_item_id)).unwrap();
    let backups: Vec<_> = std::fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|ext| ext == "sqlite")
                && p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("billing.pre-migration-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
    let backup =
        Connection::open_with_flags(&backups[0], rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let legacy_state = |conn: &Connection| {
        conn.query_row(
            "SELECT status, doc_number, grand_total_paise FROM sales_invoices WHERE id = ?1",
            [&legacy_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .unwrap()
    };
    assert_eq!(schema_version(&backup), 9);
    assert_eq!(
        legacy_state(&backup),
        ("issued".into(), "INV-0001".into(), 26600)
    );
    assert_eq!(backup.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE name IN ('einvoice_address_snapshots', 'einvoice_registrations')",
        [], |r| r.get::<_, u32>(0),
    ).unwrap(), 0);

    {
        let conn = upgraded.0.lock().unwrap();
        assert_eq!(schema_version(&conn), fresh_schema_version(temp.path()));
        assert_eq!(legacy_state(&conn), legacy_state(&backup));
        assert_eq!(
            conn.query_row("SELECT count(*) FROM einvoice_address_snapshots", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
        assert!(conn.execute(
            "INSERT INTO einvoice_address_snapshots (id, invoice_id, business_id, seller_name, device_id, created_at, updated_at)
             SELECT 'backfill', id, business_id, 'Master Today', device_id, issued_at, issued_at
             FROM sales_invoices WHERE id = ?1",
            [&legacy_id],
        ).is_err());
        conn.execute(
            "UPDATE business_profile SET address_line1 = 'Issue-time seller address' WHERE id = ?1",
            [&pending.business_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE parties SET billing_address_line2 = 'Billing suite', shipping_pincode = '411005' WHERE id = ?1",
            [&party_id],
        ).unwrap();
        conn.execute_batch(
            "CREATE TEMP TRIGGER reject_snapshot_audit BEFORE INSERT ON audit_log
             WHEN NEW.entity = 'einvoice_address_snapshots'
             BEGIN SELECT RAISE(ABORT, 'injected audit failure'); END;",
        )
        .unwrap();
    }
    assert!(issue_sales_invoice(&upgraded, pending.id.clone()).is_err());
    {
        let conn = upgraded.0.lock().unwrap();
        conn.execute_batch("DROP TRIGGER reject_snapshot_audit")
            .unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM einvoice_address_snapshots", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }
    let issued = issue_sales_invoice(&upgraded, pending.id).unwrap();
    assert_eq!(issued.doc_number.as_deref(), Some("INV-0002"));

    let conn = upgraded.0.lock().unwrap();
    conn.execute(
        "UPDATE business_profile SET legal_name = 'New seller', address_line1 = 'New seller address', city = 'Mumbai', pincode = '400001' WHERE id = ?1",
        [&issued.business_id],
    ).unwrap();
    conn.execute(
        "UPDATE parties SET name = 'New buyer', billing_address_line1 = 'New buyer address',
            billing_address_line2 = NULL, billing_city = 'Mumbai', billing_pincode = '400002',
            shipping_pincode = NULL WHERE id = ?1",
        [&party_id],
    )
    .unwrap();
    let (id, values) = conn.query_row(
        "SELECT s.id, s.seller_name, s.seller_address_line1, s.seller_city, s.seller_pincode,
                i.party_name_snapshot, s.billing_address_line1, s.billing_address_line2, s.billing_city,
                s.billing_pincode, s.shipping_pincode, s.created_at, s.updated_at, s.device_id
         FROM einvoice_address_snapshots s JOIN sales_invoices i ON i.id = s.invoice_id
         WHERE s.invoice_id = ?1 AND s.business_id = ?2 AND s.created_at = i.issued_at",
        [&issued.id, &issued.business_id],
        |r| Ok((r.get::<_, String>(0)?, (1..14).map(|i| r.get::<_, String>(i)).collect::<rusqlite::Result<Vec<_>>>()?)),
    ).unwrap();
    assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
    assert_eq!(
        &values[..10],
        [
            "Tectune Enterprises",
            "Issue-time seller address",
            "Pune",
            "411001",
            "Buyer Corp",
            "10 FC Road",
            "Billing suite",
            "Pune",
            "411004",
            "411005"
        ]
    );
    assert_eq!(values[10], values[11]);
    assert_eq!(values[12], "device-v9");
    assert_eq!(conn.query_row(
        "SELECT count(*) FROM audit_log WHERE entity = 'einvoice_address_snapshots' AND entity_id = ?1
         AND action = 'create' AND json_extract(after_json, '$.invoice_id') = ?2",
        [&id, &issued.id], |r| r.get::<_, u32>(0),
    ).unwrap(), 1);
    for sql in [
        "UPDATE einvoice_address_snapshots SET seller_name = 'tamper' WHERE invoice_id = ?1",
        "DELETE FROM einvoice_address_snapshots WHERE invoice_id = ?1",
        "INSERT OR REPLACE INTO einvoice_address_snapshots SELECT * FROM einvoice_address_snapshots WHERE invoice_id = ?1",
        "UPDATE sales_invoices SET party_name_snapshot = 'tamper' WHERE id = ?1",
    ] {
        assert!(conn.execute(sql, [&issued.id]).is_err(), "{sql}");
    }
    assert_eq!(
        conn.query_row("SELECT count(*) FROM einvoice_registrations", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        0
    );
    // Exercise only the storage constraints: there is no registration writer.
    let register = "INSERT INTO einvoice_registrations (
        id, invoice_id, business_id, irn, ack_no, ack_date, signed_qr, device_id, created_at, updated_at
    ) SELECT ?1, id, ?2, 'test-irn', '000123', issued_at, 'test-qr', device_id, issued_at, issued_at
      FROM sales_invoices WHERE id = ?3";
    let registration_id = uuid::Uuid::now_v7().to_string();
    assert!(
        conn.execute(
            register,
            [
                registration_id.as_str(),
                "wrong-business",
                issued.id.as_str()
            ]
        )
        .is_err()
    );
    conn.execute(
        register,
        [&registration_id, &issued.business_id, &issued.id],
    )
    .unwrap();
    for sql in [
        "UPDATE einvoice_registrations SET irn = 'tamper' WHERE id = ?1",
        "DELETE FROM einvoice_registrations WHERE id = ?1",
        "INSERT OR REPLACE INTO einvoice_registrations SELECT * FROM einvoice_registrations WHERE id = ?1",
    ] {
        assert!(conn.execute(sql, [&registration_id]).is_err(), "{sql}");
    }
    assert_eq!(
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
            .get::<_, u32>(
            0
        ))
        .unwrap(),
        0,
    );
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
            is_prospect: None,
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
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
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

    let reloaded =
        gintee_lib::services::sales::get_sales_invoice(&database, issued.id.clone()).unwrap();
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
            workflow_status: None,
            party_id: Some(party_id.clone()),
            date_from: Some("2026-06-01".into()),
            date_to: Some("2026-06-30".into()),
            min_amount: Some("200.00".into()),
            max_amount: Some("300.00".into()),
            search: Some("INV-0001".into()),
            project_id: None,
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

    // Upgrading must take a pre-migration backup and retain device_info.
    let upgraded = db::open(&db_path).unwrap();
    assert!(
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains("pre-migration"))
    );
    {
        let conn = upgraded.0.lock().unwrap();
        assert_eq!(schema_version(&conn), fresh_schema_version(temp.path()));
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

#[test]
fn non_posting_commercial_sales_docs_issue_without_gl_or_stock_and_convert_to_invoice() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("commercial.sqlite")).unwrap();
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    for (doc_type, prefix) in [
        ("proforma_invoice", "PI-0001"),
        ("quotation", "QT-0001"),
        ("delivery_challan", "DC-0001"),
    ] {
        let mut inp = draft_input(&fy_id, &party_id, &item_id);
        inp.doc_type = doc_type.into();
        let draft = create_sales_draft(&database, inp).unwrap();
        let issued = issue_sales_invoice(&database, draft.id.clone()).unwrap();
        assert_eq!(issued.status, "issued");
        assert_eq!(issued.doc_type, doc_type);
        assert_eq!(issued.doc_number.as_deref(), Some(prefix));

        let conn = database.0.lock().unwrap();
        let mov_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE source_doc_id = ?1",
                [&issued.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mov_count, 0, "{doc_type} must not create stock movements");

        let je_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM journal_entries WHERE source_doc_id = ?1",
                [&issued.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(je_count, 0, "{doc_type} must not create journal entries");
        drop(conn);

        if doc_type == "quotation" {
            let converted = duplicate_sales_document_as_type(
                &database,
                issued.id,
                Some("sales_invoice".into()),
                "2026-06-15".into(),
                fy_id.clone(),
            )
            .unwrap();
            assert_eq!(converted.doc_type, "sales_invoice");
            assert_eq!(converted.status, "draft");
            let posted = issue_sales_invoice(&database, converted.id).unwrap();
            assert_eq!(posted.doc_number.as_deref(), Some("INV-0001"));
            let conn = database.0.lock().unwrap();
            let je_after: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM journal_entries WHERE source_doc_id = ?1",
                    [&posted.id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(je_after, 1, "converted sales invoice must post to ledger");
        }
    }
}

#[test]
fn layout_upgrade_preserves_legacy_evidence_and_snapshots_only_new_defaults() {
    use gintee_lib::services::invoice_templates::{
        LayoutDefaultOwner as Owner, LayoutDocument as Doc, LayoutId::*, get_document_layout,
        get_layout_default, set_layout_default,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layout.sqlite");
    let mut conn = Connection::open(&path).unwrap();
    db::migrations_prefix_for_test(16)
        .to_latest(&mut conn)
        .unwrap();
    conn.execute_batch("INSERT INTO device_info VALUES(1,'device','now')")
        .unwrap();
    let old = Database(std::sync::Mutex::new(conn));
    let (fy, party, item, _) = seed_master_data(&old);
    let (series_id, business_id) = {
        let conn = old.0.lock().unwrap();
        let series_id: String = conn
            .query_row(
                "SELECT id FROM document_series WHERE doc_type = 'sales_invoice' AND financial_year_id = ?1 LIMIT 1",
                [&fy],
                |r| r.get(0),
            )
            .unwrap();
        let business_id: String = conn
            .query_row("SELECT id FROM business_profile LIMIT 1", [], |r| r.get(0))
            .unwrap();
        (series_id, business_id)
    };
    let mut records = Vec::new();
    for (idx, (template, expected)) in [
        (Some("tax_gst_bill"), Some(TaxGstBill)),
        (Some("tax_invoice_format"), Some(TaxInvoiceFormat)),
        (Some("classic"), Some(Classic)),
        (Some("modern_blue"), Some(ModernBlue)),
        (Some("construction_work"), Some(ConstructionWork)),
        (Some("proforma_invoice"), Some(Proforma)),
        (Some("quotation"), Some(Quotation)),
        (Some("delivery_challan"), Some(DeliveryChallan)),
        (Some("unrecognized"), None),
        (None, None),
    ]
    .into_iter()
    .enumerate()
    {
        let doc_id = format!("legacy-doc-{idx}");
        let conn = old.0.lock().unwrap();
        conn.execute(
            "INSERT INTO sales_invoices (
                id, doc_type, series_id, doc_number, doc_date, financial_year_id, business_id,
                party_id, supplier_state_code, supplier_registration_type, party_name_snapshot,
                place_of_supply_state_code, document_kind, tax_regime, status,
                device_id, created_at, updated_at
             ) VALUES (
                ?1, 'sales_invoice', ?2, NULL, '2026-06-15', ?3, ?4,
                ?5, '27', 'regular', 'Buyer',
                '27', 'tax_invoice', 'intra_state_sgst', 'issued',
                'device', 'now', 'now'
             )",
            rusqlite::params![doc_id, series_id, fy, business_id, party],
        )
        .unwrap();
        if let Some(template) = template {
            conn.execute("INSERT INTO document_template_configs(id, doc_scope,doc_id,template_id,device_id,created_at,updated_at) VALUES(?1,'sales',?1,?2,'device','now','now')", [&doc_id,template]).unwrap();
        }
        records.push((doc_id, template, expected));
    }
    let first = records[0].0.clone();
    old.0.lock().unwrap().execute("INSERT INTO purchase_bills(id, doc_type,series_id,vendor_invoice_no,vendor_invoice_date,bill_date,financial_year_id,business_id,vendor_id,supplier_registration_type,vendor_name_snapshot,place_of_supply_state_code,buyer_state_code,tax_regime,status,device_id,created_at,updated_at) SELECT id,'purchase_order',series_id,'po',doc_date,doc_date,financial_year_id,business_id,party_id,'regular','Vendor','27','27','no_tax','posted',device_id,created_at,updated_at FROM sales_invoices WHERE id=?1", [&first]).unwrap();
    old.0.lock().unwrap().execute("INSERT INTO document_template_configs(id,doc_scope,doc_id,template_id,device_id,created_at,updated_at) VALUES('po','purchase',?1,'purchase_order','device','now','now')", [&first]).unwrap();
    drop(old);
    let db = db::open(&path).unwrap();
    let business = Owner::Business(business_id);
    let buyer = Owner::Party(party.clone());
    assert_eq!(get_layout_default(&db, business.clone()).unwrap(), None);
    set_layout_default(&db, business.clone(), Some(Classic)).unwrap();
    set_layout_default(&db, buyer.clone(), Some(ModernBlue)).unwrap();
    for (doc, template, expected) in &records {
        assert_eq!(
            get_document_layout(&db, Doc::Sales(doc.clone())).unwrap(),
            *expected
        );
        assert_eq!(
            gintee_lib::services::invoice_templates::get_document_template_config(
                &db,
                "sales".into(),
                doc.clone()
            )
            .unwrap()
            .map(|v| v.template_id),
            template.map(str::to_owned)
        );
    }
    assert_eq!(
        get_document_layout(&db, Doc::Purchase(first.clone())).unwrap(),
        Some(PurchaseOrder)
    );
    for table in ["sales_invoices", "purchase_bills"] {
        let conn = db.0.lock().unwrap();
        let cancel = format!(
            "UPDATE {table} SET status='cancelled', cancel_reason='test', cancelled_at='now'"
        );
        assert!(
            conn.execute(&format!("{cancel}, layout_id=NULL WHERE id=?1"), [&first])
                .is_err()
        );
        conn.execute(&format!("{cancel} WHERE id=?1"), [&first])
            .unwrap();
        assert!(
            conn.execute(
                &format!("UPDATE {table} SET layout_id=NULL WHERE id=?1"),
                [&first]
            )
            .is_err()
        );
    }
    let create = || {
        let doc = create_sales_draft(&db, draft_input(&fy, &party, &item)).unwrap();
        Doc::Sales(doc.id)
    };
    let new_doc = create();
    assert_eq!(
        get_document_layout(&db, new_doc.clone()).unwrap(),
        Some(ModernBlue)
    );
    set_layout_default(&db, buyer.clone(), Some(PurchaseOrder)).unwrap();
    assert_eq!(get_document_layout(&db, create()).unwrap(), Some(Classic));
    set_layout_default(&db, buyer.clone(), None).unwrap();
    set_layout_default(&db, business, None).unwrap();
    assert_eq!(get_layout_default(&db, buyer).unwrap(), None);
    assert_eq!(get_document_layout(&db, create()).unwrap(), None);
    assert_eq!(get_document_layout(&db, new_doc).unwrap(), Some(ModernBlue));
}

#[test]
fn p03_supply_type_validation_threshold_and_pos_reason() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("p03-validation.sqlite")).unwrap();
    let (fy_id, registered_party, item_id, _) = seed_master_data(&database);

    let unregistered = create_party(
        &database,
        PartyInput {
            is_prospect: None,
            name: "Walk-in buyer".into(),
            party_type: "customer".into(),
            gstin: None,
            pan: None,
            billing_address_line1: None,
            billing_address_line2: None,
            billing_city: None,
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
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let without_state = create_party(
        &database,
        PartyInput {
            is_prospect: None,
            name: "State-less buyer".into(),
            party_type: "customer".into(),
            gstin: None,
            pan: None,
            billing_address_line1: None,
            billing_address_line2: None,
            billing_city: None,
            billing_state_code: None,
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
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let mut b2b_missing_gstin = draft_input(&fy_id, &unregistered.id, &item_id);
    b2b_missing_gstin.supply_type = Some("b2b".into());
    b2b_missing_gstin.buyer_type = Some("registered".into());
    let err = create_sales_draft(&database, b2b_missing_gstin).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");

    let b2c_input = |party: &str, price: &str| {
        let mut input = draft_input(&fy_id, party, &item_id);
        input.supply_type = Some("b2c".into());
        input.buyer_type = Some("unregistered".into());
        input.place_of_supply_state_code = Some("27".into());
        input.round_off_enabled = false;
        input.lines[0].unit_price = Some(price.into());
        input.lines[0].quantity = "1.000".into();
        input.lines[0].tax_inclusive = Some(true);
        input.lines[0].discount = PreviewDiscount::None;
        input
    };

    // Exactly Rs 50,000 requires a buyer state; just below it does not.
    assert!(create_sales_draft(&database, b2c_input(&without_state.id, "49999.99")).is_ok());
    let err = create_sales_draft(&database, b2c_input(&without_state.id, "50000.00")).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(create_sales_draft(&database, b2c_input(&unregistered.id, "50000.00")).is_ok());

    // A POS override needs a reason when it differs from the Bill To state.
    let mut pos_override = draft_input(&fy_id, &registered_party, &item_id);
    pos_override.supply_type = Some("b2b".into());
    pos_override.buyer_type = Some("registered".into());
    pos_override.place_of_supply_state_code = Some("29".into());
    let err = create_sales_draft(&database, pos_override.clone()).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    pos_override.place_of_supply_reason = Some("Goods installed in Karnataka".into());
    assert!(create_sales_draft(&database, pos_override).is_ok());
}

#[test]
fn p03_receipt_on_issue_allocates_and_rolls_back_atomically() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("p03-receipt.sqlite")).unwrap();
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    let mut input = draft_input(&fy_id, &party_id, &item_id);
    input.supply_type = Some("b2b".into());
    input.received_now = Some("100.00".into());
    input.payment_mode = Some("cash".into());
    let draft = create_sales_draft(&database, input).unwrap();
    let issued = issue_sales_invoice(&database, draft.id.clone()).unwrap();
    assert_eq!(issued.received_now, "100.00");
    {
        let conn = database.0.lock().unwrap();
        assert!(
            conn.execute(
                "UPDATE sales_invoices SET supply_type = 'b2c', received_now_paise = 1 WHERE id = ?1",
                [&draft.id],
            )
            .is_err(),
            "P03 fields must be immutable after issue"
        );
    }

    {
        let conn = database.0.lock().unwrap();
        let (payment_type, amount): (String, i64) = conn
            .query_row(
                "SELECT payment_type, amount_paise FROM payments WHERE party_id = ?1",
                [&party_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(payment_type, "receipt");
        assert_eq!(amount, 10_000);
        let allocated: i64 = conn
            .query_row(
                "SELECT amount_paise FROM payment_allocations WHERE invoice_id = ?1 AND is_active = 1",
                [&draft.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(allocated, 10_000);
    }

    // Inject a failure after the invoice is marked issued but before commit.
    {
        let conn = database.0.lock().unwrap();
        conn.execute_batch(
            "CREATE TEMP TRIGGER reject_issue_receipt BEFORE INSERT ON payments
             BEGIN SELECT RAISE(ABORT, 'injected receipt failure'); END;",
        )
        .unwrap();
    }
    let mut failing = draft_input(&fy_id, &party_id, &item_id);
    failing.supply_type = Some("b2b".into());
    failing.received_now = Some("50.00".into());
    failing.payment_mode = Some("upi".into());
    let failing_draft = create_sales_draft(&database, failing).unwrap();
    assert!(issue_sales_invoice(&database, failing_draft.id.clone()).is_err());
    {
        let conn = database.0.lock().unwrap();
        conn.execute_batch("DROP TRIGGER reject_issue_receipt")
            .unwrap();
        let (status, doc_number): (String, Option<String>) = conn
            .query_row(
                "SELECT status, doc_number FROM sales_invoices WHERE id = ?1",
                [&failing_draft.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "draft");
        assert!(doc_number.is_none());
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM payments WHERE idempotency_key IS NULL AND amount_paise = 5000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }
}

#[test]
fn p03_last_sale_rates_returns_latest_issued_price_per_item() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("p03-rates.sqlite")).unwrap();
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    for (date, price) in [("2026-06-01", "100.00"), ("2026-06-10", "125.00")] {
        let mut input = draft_input(&fy_id, &party_id, &item_id);
        input.doc_date = date.into();
        input.supply_type = Some("b2b".into());
        input.lines[0].unit_price = Some(price.into());
        let draft = create_sales_draft(&database, input).unwrap();
        issue_sales_invoice(&database, draft.id).unwrap();
    }
    // A draft must not win the "last rate" lookup.
    let mut draft_input = draft_input(&fy_id, &party_id, &item_id);
    draft_input.doc_date = "2026-07-01".into();
    draft_input.supply_type = Some("b2b".into());
    draft_input.lines[0].unit_price = Some("999.00".into());
    create_sales_draft(&database, draft_input).unwrap();

    let rates = get_last_sale_rates(&database, party_id, vec![item_id]).unwrap();
    assert_eq!(rates.len(), 1);
    assert_eq!(rates[0].unit_price, "125.00");
    assert_eq!(rates[0].doc_date, "2026-06-10");
}

#[test]
fn p04_transport_snapshot_is_saved_and_frozen_at_issue() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("p04-transport.sqlite")).unwrap();
    let (fy_id, party_id, item_id, _) = seed_master_data(&database);

    let transport = InvoiceTransport {
        transporter_name: Some("Sagar Transport".into()),
        transporter_id: Some("27AAPFU0939F1ZV".into()),
        transport_mode: Some("road".into()),
        vehicle_no: Some("mh 12 ab 1234".into()),
        vehicle_type: Some("regular".into()),
        driver_name: Some("Ravi".into()),
        driver_mobile: Some("9876543210".into()),
        transport_doc_type: Some("lr".into()),
        transport_doc_no: Some("LR-001".into()),
        transport_doc_date: Some("2026-06-14".into()),
        dispatch_from: Some("Pune".into()),
        destination: Some("Bengaluru".into()),
        eway_bill_no: Some("123456789012".into()),
        eway_bill_valid_until: Some("2026-06-20".into()),
        supplier_ref: Some("SUP-1".into()),
        other_ref: Some("REF-1".into()),
        distance_km: Some(840),
    };
    let mut input = draft_input(&fy_id, &party_id, &item_id);
    input.supply_type = Some("b2b".into());
    input.transport = Some(transport.clone());
    let draft = create_sales_draft(&database, input).unwrap();
    let saved = get_sales_invoice(&database, draft.id.clone()).unwrap();
    let saved_transport = saved.transport.expect("transport snapshot");
    assert_eq!(saved_transport.vehicle_no.as_deref(), Some("MH12AB1234"));
    assert_eq!(saved_transport.distance_km, Some(840));
    assert_eq!(
        saved_transport.transporter_name.as_deref(),
        Some("Sagar Transport")
    );

    let issued = issue_sales_invoice(&database, draft.id.clone()).unwrap();
    assert_eq!(
        issued
            .transport
            .expect("issued transport")
            .destination
            .as_deref(),
        Some("Bengaluru")
    );
    {
        let conn = database.0.lock().unwrap();
        assert!(
            conn.execute(
                "UPDATE sales_invoice_transport SET vehicle_no = 'MH01AA0001' WHERE invoice_id = ?1",
                [&draft.id],
            )
            .is_err(),
            "transport must be immutable after issue"
        );
        assert!(
            conn.execute(
                "DELETE FROM sales_invoice_transport WHERE invoice_id = ?1",
                [&draft.id],
            )
            .is_err(),
            "transport snapshot must not be deleted after issue"
        );
    }
}

// ---------------------------------------------------------------------------
// P06 construction work billing
// ---------------------------------------------------------------------------

use gintee_lib::services::construction::{
    ConstructionInvoiceInput, ConstructionLineInput, ProjectInput, WorkOrderInput, create_project,
    create_work_order, get_construction_details, save_construction_details,
};

fn construction_bill(
    project_id: &str,
    work_order_id: &str,
    quantity: &str,
    contract_qty: Option<&str>,
    is_variation: bool,
) -> ConstructionInvoiceInput {
    ConstructionInvoiceInput {
        project_id: project_id.to_owned(),
        work_order_id: work_order_id.to_owned(),
        bill_type: "running".into(),
        bill_period_from: Some("2026-06-01".into()),
        bill_period_to: Some("2026-06-30".into()),
        role_preset: Some("contractor".into()),
        retention_percent: Some("10".into()),
        advance_recovery_amount: Some("0.00".into()),
        other_deduction_amount: Some("0.00".into()),
        other_deduction_label: None,
        labour_cess_percent: Some("0".into()),
        tds_info_amount: Some("0.00".into()),
        groups: vec![],
        lines: vec![ConstructionLineInput {
            line_no: 1,
            group_id: None,
            boq_item_no: Some("BOQ-1".into()),
            contract_qty: contract_qty.map(ToOwned::to_owned),
            this_bill_qty: Some(quantity.into()),
            is_variation,
        }],
    }
}

fn sales_input_with_qty(
    fy_id: &str,
    party_id: &str,
    item_id: &str,
    quantity: &str,
) -> SalesInvoiceInput {
    let mut input = draft_input(fy_id, party_id, item_id);
    input.lines[0].quantity = quantity.into();
    input.lines[0].unit_price = Some("100.00".into());
    input.lines[0].discount = PreviewDiscount::None;
    input
}

fn seed_construction(db: &Database, party: &str) -> (String, String) {
    let project = create_project(
        db,
        ProjectInput {
            name: "Site A".into(),
            party_id: party.into(),
            site_address: Some("Plot 7, Hinjawadi".into()),
            default_sac: Some("9954".into()),
            is_active: Some(true),
        },
    )
    .unwrap();
    let work_order = create_work_order(
        db,
        WorkOrderInput {
            project_id: project.id.clone(),
            wo_no: "WO-001".into(),
            wo_date: "2026-05-01".into(),
            contract_value: Some("1000.00".into()),
            approved_variations: Some("0.00".into()),
            notes: None,
        },
    )
    .unwrap();
    (project.id, work_order.id)
}

#[test]
fn construction_ra_numbering_and_previous_qty_across_three_bills() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy, party, item, _) = seed_master_data(&database);
    let (project_id, work_order_id) = seed_construction(&database, &party);

    let mut issued = Vec::new();
    for round in 1..=3 {
        let input = sales_input_with_qty(&fy, &party, &item, "30");
        let draft = create_sales_draft(&database, input).unwrap();
        save_construction_details(
            &database,
            draft.id.clone(),
            construction_bill(&project_id, &work_order_id, "30", Some("100"), false),
        )
        .unwrap();
        let bill = issue_sales_invoice(&database, draft.id).unwrap();
        let construction = bill.construction.as_ref().expect("construction snapshot");
        assert_eq!(construction.ra_no, Some(round));
        let detail = &construction.lines[0];
        assert_eq!(detail.previous_qty, format!("{}", (round - 1) * 30));
        assert_eq!(detail.this_bill_qty, "30");
        assert_eq!(detail.cumulative_qty, format!("{}", round * 30));
        issued.push(bill);
    }

    // The second and third bills saw the earlier issued quantities.
    let second = issued[1].construction.as_ref().unwrap();
    assert_eq!(second.lines[0].previous_qty, "30");
    assert_eq!(second.lines[0].cumulative_qty, "60");
    let third = issued[2].construction.as_ref().unwrap();
    assert_eq!(third.lines[0].previous_qty, "60");
    assert_eq!(third.lines[0].cumulative_qty, "90");
    assert_eq!(third.lines[0].percent_complete, "90");
}

#[test]
fn construction_cumulative_cap_and_variation_exception() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy, party, item, _) = seed_master_data(&database);
    let (project_id, work_order_id) = seed_construction(&database, &party);

    let first_draft =
        create_sales_draft(&database, sales_input_with_qty(&fy, &party, &item, "60")).unwrap();
    save_construction_details(
        &database,
        first_draft.id.clone(),
        construction_bill(&project_id, &work_order_id, "60", Some("100"), false),
    )
    .unwrap();
    issue_sales_invoice(&database, first_draft.id).unwrap();

    let second_draft =
        create_sales_draft(&database, sales_input_with_qty(&fy, &party, &item, "50")).unwrap();
    let blocked = save_construction_details(
        &database,
        second_draft.id.clone(),
        construction_bill(&project_id, &work_order_id, "50", Some("100"), false),
    );
    let error = blocked.unwrap_err();
    assert_eq!(error.code, "VALIDATION_ERROR");

    // The same quantity is accepted once the line is flagged as a variation.
    let saved = save_construction_details(
        &database,
        second_draft.id.clone(),
        construction_bill(&project_id, &work_order_id, "50", Some("100"), true),
    )
    .unwrap();
    assert_eq!(saved.lines[0].cumulative_qty, "110");
    let issued = issue_sales_invoice(&database, second_draft.id).unwrap();
    let construction = issued.construction.unwrap();
    assert_eq!(construction.ra_no, Some(2));
    assert!(construction.lines[0].is_variation);
    assert_eq!(construction.lines[0].cumulative_qty, "110");
}

#[test]
fn construction_gst_on_gross_with_deductions() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy, party, item, _) = seed_master_data(&database);
    let (project_id, work_order_id) = seed_construction(&database, &party);

    let draft =
        create_sales_draft(&database, sales_input_with_qty(&fy, &party, &item, "10")).unwrap();
    let mut details = construction_bill(&project_id, &work_order_id, "10", Some("100"), false);
    details.advance_recovery_amount = Some("50.00".into());
    details.other_deduction_amount = Some("25.00".into());
    details.other_deduction_label = Some("Site electricity".into());
    details.labour_cess_percent = Some("1".into());
    details.tds_info_amount = Some("20.00".into());
    save_construction_details(&database, draft.id.clone(), details).unwrap();
    let issued = issue_sales_invoice(&database, draft.id).unwrap();

    // GST is on the gross work value and is unaffected by deductions.
    assert_eq!(issued.total_taxable, "1000.00");
    assert_eq!(issued.total_tax, "180.00");
    assert_eq!(issued.grand_total, "1180.00");
    let deductions = &issued.construction.as_ref().unwrap().deductions;
    assert_eq!(deductions.retention_percent, "10");
    assert_eq!(deductions.retention_amount, "100.00");
    assert_eq!(deductions.advance_recovery_amount, "50.00");
    assert_eq!(deductions.other_deduction_amount, "25.00");
    assert_eq!(deductions.labour_cess_amount, "10.00");
    assert_eq!(deductions.tds_info_amount, "20.00");
    assert_eq!(deductions.total_deductions, "185.00");
    assert_eq!(deductions.net_payable, "995.00");
    assert!(!deductions.net_payable_in_words.is_empty());
}

#[test]
fn construction_posts_ledger_but_never_moves_stock_and_is_immutable() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy, party, item, _) = seed_master_data(&database);
    let (project_id, work_order_id) = seed_construction(&database, &party);

    let draft =
        create_sales_draft(&database, sales_input_with_qty(&fy, &party, &item, "5")).unwrap();
    save_construction_details(
        &database,
        draft.id.clone(),
        construction_bill(&project_id, &work_order_id, "5", Some("100"), false),
    )
    .unwrap();
    let issued = issue_sales_invoice(&database, draft.id.clone()).unwrap();

    {
        let conn = database.0.lock().unwrap();
        // No stock movement for the tracked item.
        let stock_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE item_id = ?1",
                [&item],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock_count, 0);
        // Ledger posting still happens.
        let journal_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM journal_entries
                 WHERE source_doc_type = 'sales_invoice' AND source_doc_id = ?1",
                [&draft.id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            journal_count > 0,
            "construction invoice must post to the ledger"
        );

        // Issued construction detail is frozen by the migration triggers.
        let detail_update = conn.execute(
            "UPDATE construction_line_details SET boq_item_no = 'TAMPER' WHERE invoice_id = ?1",
            [&draft.id],
        );
        assert!(detail_update.is_err());
        let header_update = conn.execute(
            "UPDATE construction_invoice_details SET retention_percent_bps = 0 WHERE invoice_id = ?1",
            [&draft.id],
        );
        assert!(header_update.is_err());
    }

    let frozen = get_construction_details(&database, issued.id)
        .unwrap()
        .unwrap();
    assert_eq!(frozen.lines[0].boq_item_no.as_deref(), Some("BOQ-1"));
    assert_eq!(frozen.deductions.retention_percent, "10");
}
