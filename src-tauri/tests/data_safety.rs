// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

#[path = "support/operational_fixture.rs"]
mod operational_fixture;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{CreateHsnSacInput, ItemInput, create_hsn_sac, create_item},
        data_safety::{apply_pending_restore, backup_to_path, export_all_data, stage_restore},
        gst_preview::PreviewDiscount,
        inventory::{OpeningStockInput, set_opening_stock},
        invoice_templates::{SaveDocumentTemplateConfigInput, save_document_template_config},
        manufacturing::{
            BomComponentInput, BomInput, CompleteProductionOrderInput, ProductionOrderInput,
            StartProductionOrderInput, complete_production_order, create_bom,
            create_production_order_draft, start_production_order,
        },
        payments::{PaymentAllocationInput, RecordPaymentInput, record_payment},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        rcm_self_invoice::{GenerateRcmSelfInvoiceInput, generate},
        reports::{ReportInput, ReportKind, get_operational_report},
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, issue_sales_invoice,
        },
        setup::{get_business_settings, upload_business_logo},
    },
};
use billing_core::{
    accounting::system_accounts::INVENTORY,
    parse_money,
    stock::{parse_quantity_thousandths, stock_valuation_paise},
};
use operational_fixture::{AS_OF, FY_START, Fixture};
use rusqlite::params;
use serde_json::Value;
use sha2::{Digest, Sha256};

// Compare domain tables exactly; backup/restore bookkeeping may legitimately add rows elsewhere.
const BUSINESS_TABLES: &[&str] = &[
    "business_profile",
    "financial_years",
    "document_series",
    "items",
    "item_units",
    "item_barcodes",
    "hsn_rate_history",
    "parties",
    "sales_invoices",
    "sales_invoice_lines",
    "purchase_bills",
    "purchase_bill_lines",
    "rcm_self_invoices",
    "rcm_self_invoice_lines",
    "payments",
    "payment_allocations",
    "warehouses",
    "stock_movements",
    "boms",
    "bom_components",
    "production_orders",
    "production_order_components",
    "accounts",
    "journal_entries",
    "journal_lines",
    "document_template_configs",
    "einvoice_registrations",
    "einvoice_portal_cancellations",
];

fn seed_business(f: &Fixture) {
    let customer = f.party("Customer A", "customer", "27", "BBACO1234F", "0.00");
    let vendor = f.party("Vendor B", "vendor", "27", "CCACO1234F", "0.00");
    let raw = f.item("Steel", 0);
    let finished = f.item("Frame", 0);
    set_opening_stock(
        &f.db,
        OpeningStockInput {
            item_id: raw.clone(),
            warehouse_id: None,
            as_of_date: FY_START.into(),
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
    let purchase = create_purchase_draft(
        &f.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "VB-1".into(),
            vendor_invoice_date: "2026-04-05".into(),
            bill_date: "2026-04-05".into(),
            due_date: Some("2026-04-15".into()),
            financial_year_id: f.fy.clone(),
            warehouse_id: None,
            vendor_id: vendor,
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                vendor_part_code: None,
                required_by_date: None,
                item_id: raw.clone(),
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
            }],
        },
    )
    .unwrap();
    post_purchase_bill(&f.db, purchase.id).unwrap();

    // A posted reverse-charge bill plus its generated self-invoice, so backup
    // coverage exercises the RCM tables as well.
    let rcm_vendor = f.party("RCM Supplier", "vendor", "27", "", "0.00");
    let rcm_hsn = create_hsn_sac(
        &f.db,
        CreateHsnSacInput {
            code: "998314".into(),
            description: "RCM service".into(),
            item_type: "services".into(),
            default_rate_id: Some("tr-18".into()),
        },
    )
    .unwrap();
    let rcm_service = create_item(
        &f.db,
        ItemInput {
            name: "RCM service".into(),
            sku: None,
            hsn_sac_id: Some(rcm_hsn.id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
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
    .unwrap()
    .id;
    let rcm_purchase = create_purchase_draft(
        &f.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "VB-RCM-1".into(),
            vendor_invoice_date: "2026-04-06".into(),
            bill_date: "2026-04-06".into(),
            due_date: None,
            financial_year_id: f.fy.clone(),
            warehouse_id: None,
            vendor_id: rcm_vendor,
            supplier_registration_type: Some("unregistered".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: true,
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                vendor_part_code: None,
                required_by_date: None,
                item_id: rcm_service,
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
    post_purchase_bill(&f.db, rcm_purchase.id.clone()).unwrap();
    generate(
        &f.db,
        GenerateRcmSelfInvoiceInput {
            purchase_bill_id: rcm_purchase.id,
            supply_type: "RCMDOM".into(),
            origin_country_code: None,
        },
    )
    .unwrap();

    let sale = create_sales_draft(
        &f.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-10".into(),
            due_date: Some("2026-04-20".into()),
            financial_year_id: f.fy.clone(),
            warehouse_id: None,
            party_id: customer.clone(),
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
            round_off_enabled: false,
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
                item_id: raw.clone(),
                quantity: "2".into(),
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
    let sale = issue_sales_invoice(&f.db, sale.id).unwrap();
    record_payment(
        &f.db,
        RecordPaymentInput {
            financial_year_id: f.fy.clone(),
            party_id: customer,
            series_id: None,
            payment_type: "receipt".into(),
            payment_date: "2026-04-15".into(),
            mode: "upi".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "100.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: sale.id.clone(),
                cash_amount: "100.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap();
    save_document_template_config(
        &f.db,
        SaveDocumentTemplateConfigInput {
            doc_scope: "sales".into(),
            doc_id: sale.id,
            template_id: "tax_gst_bill".into(),
            accent_color: Some("#1E293B".into()),
            document_title: Some("TAX INVOICE".into()),
            meta_json: "{}".into(),
            logo_mode: "default".into(),
            logo_data_url: None,
            signature_mode: "default".into(),
            signature_data_url: None,
        },
    )
    .unwrap();

    create_bom(
        &f.db,
        BomInput {
            finished_item_id: finished.clone(),
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: raw,
                qty: "1".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap();
    let order = create_production_order_draft(
        &f.db,
        ProductionOrderInput {
            finished_item_id: finished,
            bom_id: None,
            series_id: None,
            financial_year_id: f.fy.clone(),
            warehouse_id: None,
            planned_qty: "3".into(),
            start_date: "2026-04-16".into(),
            labour_cost: "0.00".into(),
            overhead_cost: "0.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    start_production_order(
        &f.db,
        StartProductionOrderInput {
            id: order.id.clone(),
            allow_negative_stock_warning: false,
        },
    )
    .unwrap();
    let order = complete_production_order(
        &f.db,
        CompleteProductionOrderInput {
            id: order.id,
            produced_qty: None,
            completion_date: "2026-04-17".into(),
            labour_cost: None,
            overhead_cost: None,
            wastage_qty: None,
            wastage_notes: None,
            allow_negative_stock_warning: false,
            component_batches: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    assert_eq!(order.status, "completed");
}

fn row_counts(db: &Database) -> BTreeMap<String, u64> {
    let conn = db.0.lock().unwrap();
    let mut tables = conn
        .prepare(
            "SELECT name FROM main.sqlite_schema WHERE type = 'table'
             AND substr(name, 1, 7) COLLATE NOCASE <> 'sqlite_'",
        )
        .unwrap();
    tables
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|name| {
            let name = name.unwrap();
            let table = name.replace('"', "\"\"");
            let count = conn
                .query_row(
                    &format!("SELECT count(*) FROM main.\"{table}\""),
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap();
            (name, u64::try_from(count).unwrap())
        })
        .collect()
}

fn business_counts(db: &Database) -> BTreeMap<String, u64> {
    let counts = row_counts(db);
    BUSINESS_TABLES
        .iter()
        .map(|&table| (table.to_owned(), counts[table]))
        .collect()
}

fn audit_ids(db: &Database) -> BTreeSet<String> {
    let conn = db.0.lock().unwrap();
    let mut query = conn.prepare("SELECT id FROM audit_log").unwrap();
    query
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn assert_stock_reconciles(db: &Database, fy: &str) {
    let report = get_operational_report(
        db,
        ReportInput {
            kind: ReportKind::Stock,
            financial_year_id: Some(fy.into()),
            date_from: Some(FY_START.into()),
            date_to: Some(AS_OF.into()),
            page: 0,
        },
    )
    .unwrap();
    assert!(!report.has_more);
    let index = |label| {
        report
            .columns
            .iter()
            .position(|col| col.label == label)
            .unwrap()
    };
    let mut reported = BTreeMap::new();
    for row in report.rows {
        assert!(
            reported
                .insert(
                    row[index("Item")].clone(),
                    (
                        parse_quantity_thousandths(&row[index("Quantity")]).unwrap(),
                        parse_money(&row[index("Ledger value")]).unwrap(),
                    ),
                )
                .is_none(),
            "fixture uses one warehouse per item"
        );
    }

    let conn = db.0.lock().unwrap();
    let mut query = conn
        .prepare(
            "SELECT i.name, m.direction, m.quantity_thousandths, m.unit_cost_paise
         FROM stock_movements m JOIN items i ON i.id = m.item_id
         WHERE m.movement_date <= ?1",
        )
        .unwrap();
    let mut ledger: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for movement in query
        .query_map([AS_OF], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
                row.get(3)?,
            ))
        })
        .unwrap()
    {
        let (item, direction, quantity, cost) = movement.unwrap();
        let sign = match direction.as_str() {
            "in" => 1,
            "out" => -1,
            other => panic!("unexpected stock direction: {other}"),
        };
        let (qty, value) = ledger.entry(item).or_default();
        *qty += sign * quantity;
        *value += sign * stock_valuation_paise(quantity, cost);
    }
    // Steel: opening 10 + purchase 5 - sale 2 - production consumption 3.
    assert_eq!(
        ledger,
        BTreeMap::from([
            ("Frame".into(), (3_000, 30_000)),
            ("Steel".into(), (10_000, 100_000)),
        ])
    );
    assert_eq!(reported, ledger);
    let inventory: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(l.debit_paise - l.credit_paise), 0)
         FROM journal_lines l JOIN journal_entries j ON j.id = l.journal_entry_id
         WHERE l.account_id = ?1 AND j.financial_year_id = ?2
           AND j.entry_date BETWEEN ?3 AND ?4",
            params![INVENTORY, fy, FY_START, AS_OF],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        inventory,
        reported.values().map(|(_, value)| value).sum::<i64>()
    );
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => panic!("could not read {}: {error}", dir.display()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            files.extend(files_under(&entry.path()));
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
    files.sort();
    files
}

#[test]
fn staged_restore_applies_after_reopen_and_does_not_replay() {
    let f = Fixture::new();
    seed_business(&f);
    let logos = f.dir.path().join("logos");
    fs::create_dir(&logos).unwrap();
    let legacy_logo = logos.join("business-logo.png");
    fs::write(&legacy_logo, b"\x89PNG\r\n\x1a\nold").unwrap();
    f.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE business_profile SET logo_path='logos/business-logo.png'",
            [],
        )
        .unwrap();
    let expected_logo = get_business_settings(&f.db, f.dir.path())
        .unwrap()
        .profile
        .logo_data_url
        .unwrap();
    let expected = business_counts(&f.db);
    for (table, count) in &expected {
        // The operational fixture does not exercise the IRN import path, so the
        // e-invoice tables are exported and restored while empty. Their count
        // parity is still checked below.
        if matches!(
            table.as_str(),
            "einvoice_registrations"
                | "einvoice_portal_cancellations"
                | "item_units"
                | "item_barcodes"
                | "hsn_rate_history"
        ) {
            continue;
        }
        assert!(*count > 0, "fixture did not populate {table}");
    }
    let expected_audit = audit_ids(&f.db);
    assert!(!expected_audit.is_empty());
    assert_stock_reconciles(&f.db, &f.fy);

    let backup_dir = tempfile::tempdir().unwrap();
    let target = backup_dir.path().join("business.billify");
    let password = || Some("example lengthy backup passphrase".to_owned());
    backup_to_path(&f.db, f.dir.path(), &target, password()).unwrap();
    fs::remove_file(legacy_logo).unwrap();
    let new_logo = upload_business_logo(&f.db, f.dir.path(), b"\x89PNG\r\n\x1a\nnew").unwrap();
    assert_ne!(new_logo, expected_logo);
    f.item("Local item added after backup", 0);
    let live = business_counts(&f.db);
    assert_eq!(live["items"], expected["items"] + 1);
    let live_audit = audit_ids(&f.db);
    let safety_dir = f.dir.path().join("backups/safety");
    let safety_before = files_under(&safety_dir);

    stage_restore(
        &f.db,
        f.dir.path(),
        File::open(&target).unwrap(),
        password(),
    )
    .unwrap();
    assert_eq!(business_counts(&f.db), live);
    assert!(live_audit.is_subset(&audit_ids(&f.db)));
    // Startup must use the staged copy, not reopen the original package.
    fs::remove_file(&target).unwrap();

    let Fixture { db, dir, fy, .. } = f;
    let pending = dir.path().join("pending-restore");
    let replay_operation = fs::read(pending.join("operation")).unwrap();
    let replay_bundle = fs::read(pending.join("snapshot.billify")).unwrap();
    let db_path = dir.path().join("billing.sqlite");
    drop(db);
    let db = db::open(&db_path).unwrap();
    assert_eq!(business_counts(&db), live);
    assert!(apply_pending_restore(&db, dir.path()).unwrap());
    assert_eq!(business_counts(&db), expected);
    assert_eq!(
        get_business_settings(&db, dir.path())
            .unwrap()
            .profile
            .logo_data_url,
        Some(expected_logo)
    );
    let restored_audit = audit_ids(&db);
    assert!(expected_audit.is_subset(&restored_audit));
    assert_stock_reconciles(&db, &fy);
    let safety_after = files_under(&safety_dir);
    let new_safety: Vec<_> = safety_after
        .iter()
        .filter(|path| !safety_before.contains(path))
        .collect();
    assert_eq!(new_safety.len(), 1, "expected a pre-restore recovery file");
    assert!(new_safety[0].metadata().unwrap().len() > 0);

    // Simulate an interruption after the SQLite commit but before marker cleanup.
    fs::create_dir(&pending).unwrap();
    fs::write(pending.join("operation"), replay_operation).unwrap();
    fs::write(pending.join("snapshot.billify"), replay_bundle).unwrap();
    // A stale pending restore must not overwrite work recorded after the first apply.
    assert_eq!(
        db.0.lock()
            .unwrap()
            .execute(
                "UPDATE items SET name = 'Steel after restore' WHERE name = 'Steel'",
                [],
            )
            .unwrap(),
        1
    );
    drop(db);
    let db = db::open(&db_path).unwrap();
    assert!(!apply_pending_restore(&db, dir.path()).unwrap());
    let name: String =
        db.0.lock()
            .unwrap()
            .query_row(
                "SELECT name FROM items WHERE name = 'Steel after restore'",
                [],
                |row| row.get(0),
            )
            .unwrap();
    assert_eq!(name, "Steel after restore");
    assert_eq!(files_under(&safety_dir), safety_after);
}

fn newer_plain_bundle(bundle: &[u8], schema_version: u32) -> Vec<u8> {
    // Bundle v1 plain framing: magic + mode, u32 metadata length, u64 DB length,
    // JSON, SQLite payload, then SHA-256 of the preceding bytes.
    assert_eq!(&bundle[..9], b"BILLIFY\x01\0");
    let metadata_len = u32::from_be_bytes(bundle[9..13].try_into().unwrap()) as usize;
    let payload_start = 21 + metadata_len;
    let mut metadata: Value = serde_json::from_slice(&bundle[21..payload_start]).unwrap();
    metadata["schema_version"] = schema_version.into();
    let metadata = serde_json::to_vec(&metadata).unwrap();
    let mut newer = bundle[..9].to_vec();
    newer.extend_from_slice(&u32::try_from(metadata.len()).unwrap().to_be_bytes());
    newer.extend_from_slice(&bundle[13..21]);
    newer.extend_from_slice(&metadata);
    newer.extend_from_slice(&bundle[payload_start..bundle.len() - 32]);
    let checksum = Sha256::digest(&newer);
    newer.extend_from_slice(&checksum);
    newer
}

#[test]
fn invalid_packages_never_leave_an_applicable_restore() {
    let f = Fixture::new();
    let backup_dir = tempfile::tempdir().unwrap();
    let target = backup_dir.path().join("business.billify");
    backup_to_path(&f.db, f.dir.path(), &target, None).unwrap();
    f.item("Current item", 0);
    let current = business_counts(&f.db);
    let current_audit = audit_ids(&f.db);
    let bundle = fs::read(target).unwrap();
    let mut corrupted = bundle.clone();
    // Change the checksum, keeping the format and the SQLite payload intact.
    *corrupted.last_mut().unwrap() ^= 1;
    let schema: u32 =
        f.db.0
            .lock()
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
    let newer = newer_plain_bundle(&bundle, schema + 1);
    for (label, bytes, code) in [
        ("corrupt", corrupted.as_slice(), "INVALID_BACKUP"),
        ("truncated", &bundle[..bundle.len() - 33], "INVALID_BACKUP"),
        ("newer schema", newer.as_slice(), "BACKUP_SCHEMA_TOO_NEW"),
    ] {
        let error = stage_restore(&f.db, f.dir.path(), bytes, None).expect_err(label);
        assert_eq!(error.code, code, "{label}");
        assert_eq!(business_counts(&f.db), current, "{label}");
        assert!(current_audit.is_subset(&audit_ids(&f.db)), "{label}");
        assert!(
            !apply_pending_restore(&f.db, f.dir.path()).unwrap(),
            "{label}"
        );
        assert_eq!(business_counts(&f.db), current, "{label}");
    }
}

#[test]
fn portable_export_lists_every_table_and_writes_both_formats() {
    let f = Fixture::new();
    seed_business(&f);
    let expected = row_counts(&f.db);
    let destination = tempfile::tempdir().unwrap();
    let target = destination
        .path()
        .join("2026-12-02_15-30-00 billify-data.zip");
    export_all_data(&f.db, f.dir.path(), &target).unwrap();
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 1);
    assert!(!f.dir.path().join("exports").exists());

    let mut zip = zip::ZipArchive::new(File::open(&target).unwrap()).unwrap();
    let manifest: Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    let mut entries = BTreeSet::from(["manifest.json"]);
    assert_eq!(manifest["format_version"].as_u64(), Some(1));
    let mut exported = BTreeSet::new();
    for table in manifest["tables"].as_array().unwrap() {
        let name = table["name"].as_str().unwrap();
        assert!(exported.insert(name), "duplicate table {name}");
        let count = table["row_count"].as_u64().unwrap();
        if BUSINESS_TABLES.contains(&name) {
            assert_eq!(count, expected[name], "{name}");
        } else if name == "audit_log" {
            assert!(count >= expected[name]);
        }
        let json_name = table["json_file"].as_str().unwrap();
        assert!(entries.insert(json_name));
        let json: Value = serde_json::from_reader(zip.by_name(json_name).unwrap()).unwrap();
        assert_eq!(json["columns"], table["columns"], "{name}");
        assert_eq!(
            json["rows"].as_array().unwrap().len() as u64,
            count,
            "{name}"
        );
        let csv_name = table["csv_file"].as_str().unwrap();
        assert!(entries.insert(csv_name));
        let mut csv = String::new();
        zip.by_name(csv_name)
            .unwrap()
            .read_to_string(&mut csv)
            .unwrap();
        assert!(!csv.is_empty(), "{name}");
    }
    assert_eq!(exported, expected.keys().map(String::as_str).collect());
    assert_eq!(zip.len(), entries.len());

    assert!(stage_restore(&f.db, f.dir.path(), File::open(target).unwrap(), None).is_err());
    let conn = f.db.0.lock().unwrap();
    let audit: String = conn
        .query_row(
            "SELECT after_json FROM audit_log WHERE entity = 'data_export' AND action = 'create'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&audit).unwrap(),
        manifest["source_snapshot"]
    );
}

#[test]
fn portable_export_rejects_invalid_or_existing_destinations() {
    let f = Fixture::new();
    let destination = tempfile::tempdir().unwrap();
    let original = destination.path().join("existing.zip");
    fs::write(&original, b"keep me").unwrap();
    assert_eq!(
        export_all_data(&f.db, f.dir.path(), &original)
            .unwrap_err()
            .code,
        "DESTINATION_EXISTS"
    );
    assert_eq!(fs::read(&original).unwrap(), b"keep me");
    for target in [
        PathBuf::from("relative.zip"),
        destination.path().join("wrong.billify"),
        destination.path().join("missing").join("export.zip"),
        destination.path().join("stream:export.zip"),
    ] {
        assert_eq!(
            export_all_data(&f.db, f.dir.path(), &target)
                .unwrap_err()
                .code,
            "INVALID_DESTINATION"
        );
        assert!(!target.exists());
    }
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 1);
    let conn = f.db.0.lock().unwrap();
    let exports: i64 = conn
        .query_row(
            "SELECT count(*) FROM audit_log WHERE entity = 'data_export'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(exports, 0);
}
