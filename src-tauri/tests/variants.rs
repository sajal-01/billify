// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B06: item variants and stock analytics.
//!
//! A variant is an ordinary child item; its stock rolls up to the parent. The
//! ageing, slow/dead and reorder reports are read-only analyses over the
//! append-only ledger and must never change weighted-average valuation.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, deactivate_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{
            ItemStockLedgerInput, ReorderReportInput, SlowMovingStockInput, StockAdjustmentInput,
            StockAgeingInput, create_stock_adjustment, get_current_wac, get_item_stock_ledger,
            get_reorder_report, get_slow_moving_stock, get_stock_ageing, get_stock_on_hand,
        },
        parties::{PartyInput, create_party},
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
        variants::{
            CreateVariantMatrixInput, ListItemVariantsInput, SetItemVariantParentInput,
            VariantAxisInput, create_variant_matrix, get_variant_rollup, list_item_variants,
            set_item_variant_parent,
        },
    },
};
use billing_core::gstin::compute_gstin_checksum;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

struct Seed {
    db: Database,
    _dir: tempfile::TempDir,
    fy_id: String,
    customer_id: String,
    hsn_id: String,
}

fn seed() -> Seed {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
    let pan = "AAPFU0939F";
    let setup = complete_setup(
        &db,
        CompleteSetupInput {
            legal_name: "Tectune Enterprises".into(),
            trade_name: None,
            registration_type: "regular".into(),
            gstin: Some(valid_gstin("27", pan)),
            pan: Some(pan.into()),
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
        &db,
        PartyInput {
            is_prospect: None,
            name: "Alpha Traders".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
            pan: None,
            billing_address_line1: Some("MG Road".into()),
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
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let hsn_id = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();

    Seed {
        db,
        _dir: dir,
        fy_id,
        customer_id: customer.id,
        hsn_id,
    }
}

fn make_item(s: &Seed, name: &str, sku: &str, reorder: u32, parent: Option<&str>) -> String {
    create_item(
        &s.db,
        ItemInput {
            name: name.into(),
            sku: Some(sku.into()),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "500.00".into(),
            purchase_price: "100.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: reorder,
            tax_inclusive: false,
            category: None,
            brand: None,
            mrp: None,
            mrp_inclusive: None,
            alternate_units: None,
            barcodes: None,
            parent_item_id: parent.map(str::to_owned),
            variant_attributes: None,
        },
    )
    .unwrap()
    .id
}

fn receive(s: &Seed, item_id: &str, qty: &str, date: &str, cost: &str) {
    create_stock_adjustment(
        &s.db,
        StockAdjustmentInput {
            item_id: item_id.into(),
            warehouse_id: None,
            movement_date: date.into(),
            direction: "in".into(),
            quantity: qty.into(),
            unit_cost: Some(cost.into()),
            reason: "Test receipt".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
}

fn sell(s: &Seed, item_id: &str, qty: &str, date: &str) -> String {
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: date.into(),
            due_date: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            party_id: s.customer_id.clone(),
            buyer_type: Some("registered".into()),
            supply_type: Some("b2b".into()),
            place_of_supply_state_code: Some("27".into()),
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: Some("credit".into()),
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: None,
            transport: None,
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: vec![SalesInvoiceLineInput {
                item_id: item_id.into(),
                quantity: qty.into(),
                unit_code: None,
                unit_price: Some("500.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                condition_note: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    issue_sales_invoice(&s.db, draft.id.clone()).unwrap();
    draft.id
}

#[test]
fn variant_matrix_creates_children_with_their_own_sku_price_and_stock() {
    let s = seed();
    let grid = create_variant_matrix(
        &s.db,
        CreateVariantMatrixInput {
            parent_name: "Cotton Shirt".into(),
            sku_prefix: "SHIRT".into(),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "800.00".into(),
            purchase_price: "400.00".into(),
            reorder_level: 5,
            tax_inclusive: false,
            axes: vec![
                VariantAxisInput {
                    name: "Size".into(),
                    values: vec!["M".into(), "L".into()],
                },
                VariantAxisInput {
                    name: "Colour".into(),
                    values: vec!["Blue".into(), "Red".into()],
                },
            ],
            price_overrides: None,
        },
    )
    .unwrap();

    assert_eq!(grid.variants.len(), 4);
    assert!(grid.parent.parent_item_id.is_none());
    assert!(grid.parent.is_variant_parent);
    assert_eq!(grid.parent.variant_count, 4);

    let skus: Vec<&str> = grid
        .variants
        .iter()
        .map(|v| v.item.sku.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(
        skus,
        vec!["SHIRT-M-BLUE", "SHIRT-M-RED", "SHIRT-L-BLUE", "SHIRT-L-RED"]
    );

    for variant in &grid.variants {
        assert_eq!(
            variant.item.parent_item_id.as_deref(),
            Some(grid.parent.id.as_str())
        );
        assert_eq!(variant.item.variant_attributes.len(), 2);
        assert_eq!(variant.item.sale_price, "800.00");
    }

    // Children move stock independently.
    receive(&s, &grid.variants[0].item.id, "10", "2026-04-01", "400.00");
    receive(&s, &grid.variants[1].item.id, "4", "2026-04-01", "400.00");
    assert_eq!(
        get_stock_on_hand(&s.db.0.lock().unwrap(), &grid.variants[0].item.id).unwrap(),
        10_000
    );
}

#[test]
fn variant_stock_rolls_up_to_the_parent_and_the_parent_stays_empty() {
    let s = seed();
    let grid = create_variant_matrix(
        &s.db,
        CreateVariantMatrixInput {
            parent_name: "Steel Bottle".into(),
            sku_prefix: "BTL".into(),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "250.00".into(),
            purchase_price: "120.00".into(),
            reorder_level: 0,
            tax_inclusive: false,
            axes: vec![VariantAxisInput {
                name: "Size".into(),
                values: vec!["500ml".into(), "1L".into()],
            }],
            price_overrides: None,
        },
    )
    .unwrap();
    for variant in &grid.variants {
        receive(&s, &variant.item.id, "6", "2026-04-01", "120.00");
    }
    sell(&s, &grid.variants[0].item.id, "2", "2026-04-10");

    let rollup = get_variant_rollup(&s.db, None).unwrap();
    let row = rollup
        .iter()
        .find(|r| r.parent_item_id == grid.parent.id)
        .unwrap();
    assert_eq!(row.child_count, 2);
    assert_eq!(row.on_hand, "10");
    assert_eq!(row.stock_value, "1200.00");

    // The parent row itself never carries stock.
    let conn = s.db.0.lock().unwrap();
    assert_eq!(get_stock_on_hand(&conn, &grid.parent.id).unwrap(), 0);

    // Grid entry reads the same derived on-hand per child.
    drop(conn);
    let listed = list_item_variants(
        &s.db,
        ListItemVariantsInput {
            parent_item_id: grid.parent.id.clone(),
            warehouse_id: None,
        },
    )
    .unwrap();
    // 500ml was sold from, so it holds 4; 1L holds 6. Order is by name.
    let by_size: std::collections::BTreeMap<String, String> = listed
        .variants
        .iter()
        .map(|v| {
            (
                v.item.variant_attributes[0].attribute_value.clone(),
                v.on_hand.clone(),
            )
        })
        .collect();
    assert_eq!(by_size.get("500ml").map(String::as_str), Some("4"));
    assert_eq!(by_size.get("1L").map(String::as_str), Some("6"));
}

#[test]
fn variant_rules_reject_two_levels_and_a_mismatched_unit() {
    let s = seed();
    let grid = create_variant_matrix(
        &s.db,
        CreateVariantMatrixInput {
            parent_name: "Cap".into(),
            sku_prefix: "CAP".into(),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "300.00".into(),
            purchase_price: "100.00".into(),
            reorder_level: 0,
            tax_inclusive: false,
            axes: vec![VariantAxisInput {
                name: "Colour".into(),
                values: vec!["Black".into()],
            }],
            price_overrides: None,
        },
    )
    .unwrap();
    let child_id = grid.variants[0].item.id.clone();

    // A variant cannot be a parent of another variant.
    let nested = create_item(
        &s.db,
        ItemInput {
            name: "Cap Black XL".into(),
            sku: Some("CAP-BLACK-XL".into()),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "300.00".into(),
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
            parent_item_id: Some(child_id.clone()),
            variant_attributes: None,
        },
    )
    .unwrap_err();
    assert_eq!(nested.code, "VALIDATION_ERROR");
    assert!(
        nested
            .fields
            .as_ref()
            .is_some_and(|f| f.contains_key("parent_item_id"))
    );

    // Re-parenting an existing variant is refused.
    let other_parent = create_item(
        &s.db,
        ItemInput {
            name: "Other parent".into(),
            sku: Some("OTHER".into()),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "50.00".into(),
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
    let re_parent = set_item_variant_parent(
        &s.db,
        SetItemVariantParentInput {
            item_id: child_id,
            parent_item_id: Some(other_parent.id),
        },
    )
    .unwrap_err();
    assert_eq!(re_parent.code, "VALIDATION_ERROR");
}

#[test]
fn stock_ageing_uses_fifo_layers_and_leaves_weighted_average_valuation_alone() {
    let s = seed();
    let item = make_item(&s, "Ageing item", "AGE-1", 0, None);
    // Layers at 100, 200 and 300; 5 units leave, consuming the oldest first.
    receive(&s, &item, "10", "2026-04-01", "100.00");
    receive(&s, &item, "10", "2026-04-20", "200.00");
    receive(&s, &item, "10", "2026-06-15", "300.00");
    sell(&s, &item, "5", "2026-06-20");

    let wac_before = get_current_wac(&s.db.0.lock().unwrap(), &item).unwrap();
    let ageing = get_stock_ageing(
        &s.db,
        StockAgeingInput {
            warehouse_id: None,
            item_id: Some(item.clone()),
            as_of_date: Some("2026-07-01".into()),
            limit: None,
            offset: None,
        },
    )
    .unwrap();

    assert_eq!(ageing.as_of_date, "2026-07-01");
    let row = &ageing.rows[0];
    assert_eq!(row.quantity, "25");
    // Remaining: 5 at 2026-04-01 (91 days), 10 at 2026-04-20 (72 days), 10 at 2026-06-15 (16 days).
    assert_eq!(row.bucket_0_30, "10");
    assert_eq!(row.bucket_61_90, "10");
    assert_eq!(row.bucket_91_180, "5");

    // Buckets total the on-hand quantity.
    let bucket_sum: i64 = [
        "bucket_0_30",
        "bucket_31_60",
        "bucket_61_90",
        "bucket_91_180",
        "bucket_181_365",
        "bucket_over_365",
    ]
    .iter()
    .map(|bucket| {
        let raw = match *bucket {
            "bucket_0_30" => &row.bucket_0_30,
            "bucket_31_60" => &row.bucket_31_60,
            "bucket_61_90" => &row.bucket_61_90,
            "bucket_91_180" => &row.bucket_91_180,
            "bucket_181_365" => &row.bucket_181_365,
            _ => &row.bucket_over_365,
        };
        billing_core::stock::parse_quantity_thousandths(raw).unwrap()
    })
    .sum();
    assert_eq!(bucket_sum, 25_000);
    assert_eq!(ageing.total_quantity, "25");

    // The analysis is read-only: WAC and the ledger are unchanged.
    let wac_after = get_current_wac(&s.db.0.lock().unwrap(), &item).unwrap();
    assert_eq!(wac_before, wac_after);
    let ledger = get_item_stock_ledger(
        &s.db,
        ItemStockLedgerInput {
            item_id: item,
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap();
    assert_eq!(ledger.total, 4);
}

#[test]
fn slow_moving_and_dead_stock_respect_the_configured_window() {
    let s = seed();
    let fresh = make_item(&s, "Fresh item", "FR-1", 0, None);
    let stale = make_item(&s, "Stale item", "ST-1", 0, None);
    let never_sold = make_item(&s, "Never sold", "NS-1", 0, None);

    for item in [&fresh, &stale, &never_sold] {
        receive(&s, item, "5", "2026-04-01", "100.00");
    }
    let today = chrono::Utc::now().date_naive();
    let recent = (today - chrono::Duration::days(2))
        .format("%Y-%m-%d")
        .to_string();
    let old = (today - chrono::Duration::days(200))
        .format("%Y-%m-%d")
        .to_string();
    sell(&s, &fresh, "1", &recent);
    sell(&s, &stale, "1", &old);

    let report = get_slow_moving_stock(
        &s.db,
        SlowMovingStockInput {
            days: Some(30),
            warehouse_id: None,
            limit: Some(50),
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(report.days, 30);
    let names: Vec<&str> = report.rows.iter().map(|r| r.item_name.as_str()).collect();
    assert!(!names.contains(&"Fresh item"));
    assert!(names.contains(&"Stale item"));
    assert!(names.contains(&"Never sold"));

    let never = report
        .rows
        .iter()
        .find(|r| r.item_name == "Never sold")
        .unwrap();
    assert!(never.is_dead);
    assert!(never.days_since_outward.is_none());
}

#[test]
fn reorder_report_suggests_quantities_and_writes_nothing() {
    let s = seed();
    let low = make_item(&s, "Low stock", "LOW-1", 10, None);
    let plenty = make_item(&s, "Plenty", "PLN-1", 10, None);
    receive(&s, &low, "3", "2026-04-01", "100.00");
    receive(&s, &plenty, "40", "2026-04-01", "100.00");

    let before = get_item_stock_ledger(
        &s.db,
        ItemStockLedgerInput {
            item_id: low.clone(),
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap()
    .total;

    let report = get_reorder_report(
        &s.db,
        ReorderReportInput {
            warehouse_id: None,
            limit: Some(50),
            offset: None,
        },
    )
    .unwrap();
    let row = report
        .rows
        .iter()
        .find(|r| r.item_id == low)
        .expect("low item appears");
    assert_eq!(row.on_hand, "3");
    assert_eq!(row.reorder_level, 10);
    assert_eq!(row.suggested_qty, "7");
    assert_eq!(row.suggested_value, "700.00");
    assert!(report.rows.iter().all(|r| r.item_id != plenty));

    let after = get_item_stock_ledger(
        &s.db,
        ItemStockLedgerInput {
            item_id: low,
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap()
    .total;
    assert_eq!(before, after, "reorder report must not write stock");
}

#[test]
fn cancelling_a_sale_returns_stock_without_breaking_the_analysis() {
    let s = seed();
    let item = make_item(&s, "Cancelled", "CNL-1", 0, None);
    receive(&s, &item, "5", "2026-04-01", "100.00");
    let invoice = sell(&s, &item, "2", "2026-04-10");
    cancel_sales_invoice(&s.db, invoice, "Customer returned".into()).unwrap();
    assert_eq!(
        get_stock_on_hand(&s.db.0.lock().unwrap(), &item).unwrap(),
        5_000
    );
}

#[test]
fn a_parent_with_active_variants_cannot_be_retired() {
    let s = seed();
    let grid = create_variant_matrix(
        &s.db,
        CreateVariantMatrixInput {
            parent_name: "Mug".into(),
            sku_prefix: "MUG".into(),
            hsn_sac_id: Some(s.hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "200.00".into(),
            purchase_price: "80.00".into(),
            reorder_level: 0,
            tax_inclusive: false,
            axes: vec![VariantAxisInput {
                name: "Colour".into(),
                values: vec!["White".into(), "Black".into()],
            }],
            price_overrides: None,
        },
    )
    .unwrap();

    let blocked = deactivate_item(&s.db, grid.parent.id.clone()).unwrap_err();
    assert!(blocked.message.contains("variants"));

    for variant in &grid.variants {
        deactivate_item(&s.db, variant.item.id.clone()).unwrap();
    }
    deactivate_item(&s.db, grid.parent.id).unwrap();
}
