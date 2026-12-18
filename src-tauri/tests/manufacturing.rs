// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        AppError,
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{
            ItemStockLedgerInput, OpeningStockInput, StockAdjustmentInput, create_stock_adjustment,
            get_current_wac, get_item_stock_ledger, get_stock_on_hand, set_negative_stock_policy,
            set_opening_stock,
        },
        manufacturing::{
            BomComponentInput, BomInput, CancelProductionOrderInput, CompleteProductionOrderInput,
            ListBomsInput, ListProductionOrdersInput, ProductionOrderInput,
            StartProductionOrderInput, cancel_production_order, check_production_feasibility,
            complete_production_order, complete_production_order_with_hook, create_bom,
            create_production_order_draft, get_production_order, list_boms, list_production_orders,
            set_bom_active, start_production_order, update_bom, update_production_order_draft,
        },
        parties::{PartyInput, create_party},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::{
    gstin::compute_gstin_checksum,
    stock::{parse_quantity_thousandths, stock_valuation_paise},
};
use proptest::prelude::*;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

struct MfgSeed {
    fy_id: String,
    customer_id: String,
    vendor_id: String,
    finished_id: String,
    raw_a_id: String,
    raw_b_id: String,
    zero_cost_raw_id: String,
}

fn seed_mfg(db: &Database) -> MfgSeed {
    let biz_pan = "AAPFU0939F";
    let setup = complete_setup(
        db,
        CompleteSetupInput {
            legal_name: "Tectune Manufacturing Pvt Ltd".into(),
            trade_name: None,
            registration_type: "regular".into(),
            gstin: Some(valid_gstin("27", biz_pan)),
            pan: Some(biz_pan.into()),
            address_line1: Some("MIDC Chakan".into()),
            address_line2: None,
            city: Some("Pune".into()),
            state_code: "27".into(),
            pincode: Some("410501".into()),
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

    let customer = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Buyer Ind".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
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
            opening_balance: "0.00".into(),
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
            name: "Raw Material Vendor".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "VDPFU0939F")),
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
            opening_balance: "0.00".into(),
            opening_balance_type: "cr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

    let hsn_id = search_hsn_sac(db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();

    let finished = create_item(
        db,
        ItemInput {
            name: "Control Panel".into(),
            sku: Some("FG-PNL".into()),
            hsn_sac_id: Some(hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "2500.00".into(),
            purchase_price: "0.00".into(),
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

    let raw_a = create_item(
        db,
        ItemInput {
            name: "Steel Sheet".into(),
            sku: Some("RM-STL".into()),
            hsn_sac_id: Some(hsn_id.clone()),
            unit_code: "KGS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "150.00".into(),
            purchase_price: "100.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 5,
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

    let raw_b = create_item(
        db,
        ItemInput {
            name: "Copper Busbar".into(),
            sku: Some("RM-CPR".into()),
            hsn_sac_id: Some(hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "80.00".into(),
            purchase_price: "50.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 5,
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

    let zero_cost_raw = create_item(
        db,
        ItemInput {
            name: "Unpriced Screw".into(),
            sku: Some("RM-ZERO".into()),
            hsn_sac_id: Some(hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "5.00".into(),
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

    MfgSeed {
        fy_id: setup.financial_year_id.unwrap(),
        customer_id: customer.id,
        vendor_id: vendor.id,
        finished_id: finished.id,
        raw_a_id: raw_a.id,
        raw_b_id: raw_b.id,
        zero_cost_raw_id: zero_cost_raw.id,
    }
}

#[test]
fn bom_versioning_self_ref_index_and_production_rollup_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_mfg(&db);

    // Self-reference BOM is rejected
    let self_err = create_bom(
        &db,
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: s.finished_id.clone(),
                qty: "1".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap_err();
    assert_eq!(self_err.code, "VALIDATION_ERROR");

    // Seed raw_a stock via purchase/opening (WAC = 100.00), leave raw_b at WAC 0 (fallback purchase_price = 50.00!)
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.raw_a_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "50".into(),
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
            item_id: s.raw_b_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-01".into(),
            direction: "in".into(),
            quantity: "50".into(),
            unit_cost: Some("0.00".into()),
            reason: "Zero-cost inward to trigger purchase_price fallback".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    // Create BOM v1 (unused -> update_bom edits in-place)
    let bom_v1 = create_bom(
        &db,
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: Some("v1 notes".into()),
            components: vec![
                BomComponentInput {
                    component_item_id: s.raw_a_id.clone(),
                    qty: "2".into(),
                    scrap_bp: 500, // 5% scrap => 2 * 1.05 = 2.1 per unit
                },
                BomComponentInput {
                    component_item_id: s.raw_b_id.clone(),
                    qty: "1".into(),
                    scrap_bp: 0,
                },
            ],
        },
    )
    .unwrap();
    assert_eq!(bom_v1.version, 1);
    assert!(bom_v1.is_active);

    let edited_v1 = update_bom(
        &db,
        bom_v1.id.clone(),
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: Some("v1 updated".into()),
            components: vec![
                BomComponentInput {
                    component_item_id: s.raw_a_id.clone(),
                    qty: "2".into(),
                    scrap_bp: 500,
                },
                BomComponentInput {
                    component_item_id: s.raw_b_id.clone(),
                    qty: "1".into(),
                    scrap_bp: 0,
                },
            ],
        },
    )
    .unwrap();
    assert_eq!(edited_v1.id, bom_v1.id);
    assert_eq!(edited_v1.version, 1);

    // Feasibility check for 3 units: raw_a req = 2 * 3 * 1.05 = 6.3, cost = 6.3*100 + 3*50 = 630 + 150 = 780.00
    let feas = check_production_feasibility(&db, s.finished_id.clone(), "3".into()).unwrap();
    assert!(feas.can_produce);
    assert!(feas.cost_estimated);
    assert_eq!(feas.components[0].required_qty, "6.3");
    assert_eq!(feas.estimated_components_cost, "780.00");

    // Draft -> edit -> start -> complete (on actual produced_qty = 3 vs planned = 2!)
    let draft = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: s.finished_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            planned_qty: "2".into(),
            start_date: "2026-04-10".into(),
            labour_cost: "200.00".into(),
            overhead_cost: "20.00".into(),
            notes: Some("Batch 1".into()),
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    assert_eq!(draft.status, "draft");
    assert!(draft.doc_number.is_none());

    // Now that bom_v1 is referenced by an order, editing BOM creates v2 and deactivates v1!
    let bom_v2 = update_bom(
        &db,
        bom_v1.id.clone(),
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: Some("v2".into()),
            components: vec![BomComponentInput {
                component_item_id: s.raw_a_id.clone(),
                qty: "3".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap();
    assert_eq!(bom_v2.version, 2);
    assert!(bom_v2.is_active);
    let boms_list = list_boms(
        &db,
        ListBomsInput {
            search: None,
            active_only: Some(true),
            finished_item_id: Some(s.finished_id.clone()),
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(boms_list.items.len(), 1);
    assert_eq!(boms_list.items[0].version, 2);

    // Reactivating v1 cleanly deactivates v2 (enforcing one-active-BOM invariant)
    let reactivated_v1 = set_bom_active(&db, bom_v1.id.clone(), true).unwrap();
    assert!(reactivated_v1.is_active);

    let updated_draft = update_production_order_draft(
        &db,
        draft.id.clone(),
        ProductionOrderInput {
            finished_item_id: s.finished_id.clone(),
            bom_id: Some(bom_v1.id.clone()),
            series_id: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            planned_qty: "2".into(),
            start_date: "2026-04-10".into(),
            labour_cost: "200.00".into(),
            overhead_cost: "20.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();

    // Start order -> allocates PROD-0001 with ZERO stock movements
    let started = start_production_order(
        &db,
        StartProductionOrderInput {
            id: updated_draft.id.clone(),
            allow_negative_stock_warning: false,
        },
    )
    .unwrap();
    assert_eq!(started.status, "in_progress");
    assert_eq!(started.doc_number.as_deref(), Some("PROD-0001"));
    assert_eq!(
        get_item_stock_ledger(
            &db,
            ItemStockLedgerInput {
                item_id: s.finished_id.clone(),
                warehouse_id: None,
                from_date: None,
                to_date: None,
                limit: None,
                offset: None,
            },
        )
        .unwrap()
        .total,
        0
    );

    // Complete with ACTUAL produced_qty = 3 (components cost 780 + labour 200 + overhead 20 = 1000.00)
    // unit_cost = 1000.00 / 3 = 333.33, remainder = 0.01
    let completed = complete_production_order(
        &db,
        CompleteProductionOrderInput {
            id: started.id.clone(),
            produced_qty: Some("3".into()),
            completion_date: "2026-04-12".into(),
            labour_cost: None,
            overhead_cost: None,
            wastage_qty: Some("0.2".into()),
            wastage_notes: Some("Edge trimmings".into()),
            allow_negative_stock_warning: false,
            component_batches: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    assert_eq!(completed.status, "completed");
    assert!(completed.cost_estimated);
    assert_eq!(completed.total_cost, "1000.00");
    assert_eq!(completed.unit_cost, "333.33");
    assert_eq!(completed.rounding_remainder, "0.01");
    assert_eq!(completed.wastage_qty.as_deref(), Some("0.2"));

    // Verify stock balances after completion: raw_a = 50 - 6.3 = 43.7; raw_b = 50 - 3 = 47; fg = 3 @ 333.33
    {
        let conn = db.0.lock().unwrap();
        assert_eq!(get_stock_on_hand(&conn, &s.raw_a_id).unwrap(), 43_700);
        assert_eq!(get_stock_on_hand(&conn, &s.raw_b_id).unwrap(), 47_000);
        assert_eq!(get_stock_on_hand(&conn, &s.finished_id).unwrap(), 3_000);
        assert_eq!(get_current_wac(&conn, &s.finished_id).unwrap(), 33_333);

        // Immutability triggers on completed orders & component snapshots & used BOMs
        assert!(
            conn.execute(
                "UPDATE production_orders SET labour_cost_paise = 999 WHERE id = ?1",
                [&completed.id],
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "DELETE FROM production_orders WHERE id = ?1",
                [&completed.id]
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE production_order_components SET line_cost_paise = 1 WHERE production_order_id = ?1",
                [&completed.id],
            )
            .is_err()
        );
        assert!(
            conn.execute("DELETE FROM boms WHERE id = ?1", [&bom_v1.id])
                .is_err()
        );
    }

    // Check list filter
    let orders_list = list_production_orders(
        &db,
        ListProductionOrdersInput {
            financial_year_id: Some(s.fy_id.clone()),
            status: Some("completed".into()),
            finished_item_id: None,
            date_from: None,
            date_to: None,
            search: Some("PROD-0001".into()),
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(orders_list.total, 1);

    // Zero-cost component blocks completion with AppError pointing at offending component
    let zero_bom = create_bom(
        &db,
        BomInput {
            finished_item_id: s.raw_a_id,
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: s.zero_cost_raw_id,
                qty: "1".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap();
    let zero_po = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: zero_bom.finished_item_id,
            bom_id: Some(zero_bom.id),
            series_id: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            planned_qty: "1".into(),
            start_date: "2026-04-15".into(),
            labour_cost: "0.00".into(),
            overhead_cost: "0.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    set_negative_stock_policy(&db, "allow".into()).unwrap();
    let zero_started = start_production_order(
        &db,
        StartProductionOrderInput {
            id: zero_po.id,
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();
    let zero_err = complete_production_order(
        &db,
        CompleteProductionOrderInput {
            id: zero_started.id,
            produced_qty: None,
            completion_date: "2026-04-15".into(),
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
    .unwrap_err();
    assert_eq!(zero_err.code, "VALIDATION_ERROR");
    assert!(
        zero_err
            .fields
            .unwrap()
            .contains_key("components.0.component_item_id")
    );
}

#[test]
fn mid_completion_failure_rolls_back_all_movements_and_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_mfg(&db);

    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.raw_a_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "20".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    create_bom(
        &db,
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: s.raw_a_id.clone(),
                qty: "2".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap();

    let draft = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: s.finished_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: s.fy_id,
            warehouse_id: None,
            planned_qty: "5".into(),
            start_date: "2026-04-10".into(),
            labour_cost: "0.00".into(),
            overhead_cost: "0.00".into(),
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
            allow_negative_stock_warning: false,
        },
    )
    .unwrap();

    let hook = |_: &rusqlite::Connection| -> Result<(), AppError> {
        Err(AppError {
            code: "INJECTED_FAILURE".into(),
            message: "Simulated crash right before commit".into(),
            fields: None,
        })
    };
    let err = complete_production_order_with_hook(
        &db,
        CompleteProductionOrderInput {
            id: started.id.clone(),
            produced_qty: None,
            completion_date: "2026-04-11".into(),
            labour_cost: None,
            overhead_cost: None,
            wastage_qty: None,
            wastage_notes: None,
            allow_negative_stock_warning: false,
            component_batches: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
        Some(&hook),
    )
    .unwrap_err();
    assert_eq!(err.code, "INJECTED_FAILURE");

    // Verify ZERO partial stock movements, ZERO snapshots, order still in_progress
    let after = get_production_order(&db, started.id.clone()).unwrap();
    assert_eq!(after.status, "in_progress");
    let conn = db.0.lock().unwrap();
    assert_eq!(get_stock_on_hand(&conn, &s.raw_a_id).unwrap(), 20_000);
    assert_eq!(get_stock_on_hand(&conn, &s.finished_id).unwrap(), 0);
    let snap_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM production_order_components WHERE production_order_id = ?1",
            [&started.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(snap_count, 0);
}

#[test]
fn negative_stock_policy_start_complete_cancel_and_fy_lock() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_mfg(&db);

    create_bom(
        &db,
        BomInput {
            finished_item_id: s.finished_id.clone(),
            notes: None,
            components: vec![BomComponentInput {
                component_item_id: s.raw_a_id.clone(),
                qty: "2".into(),
                scrap_bp: 0,
            }],
        },
    )
    .unwrap();

    // Only 3 units raw_a in stock (need 4 to make 2 finished units)
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.raw_a_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "3".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let draft1 = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: s.finished_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            planned_qty: "2".into(),
            start_date: "2026-04-10".into(),
            labour_cost: "0.00".into(),
            overhead_cost: "0.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();

    // 1. Policy = BLOCK: cannot start
    set_negative_stock_policy(&db, "block".into()).unwrap();
    assert_eq!(
        start_production_order(
            &db,
            StartProductionOrderInput {
                id: draft1.id.clone(),
                allow_negative_stock_warning: true,
            },
        )
        .unwrap_err()
        .code,
        "INSUFFICIENT_STOCK"
    );

    // 2. Policy = WARN: requires confirmation flag on start AND complete
    set_negative_stock_policy(&db, "warn".into()).unwrap();
    assert_eq!(
        start_production_order(
            &db,
            StartProductionOrderInput {
                id: draft1.id.clone(),
                allow_negative_stock_warning: false,
            },
        )
        .unwrap_err()
        .code,
        "NEGATIVE_STOCK_WARNING"
    );
    let started1 = start_production_order(
        &db,
        StartProductionOrderInput {
            id: draft1.id.clone(),
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();

    // Also test complete under BLOCK (if policy switched after start)
    set_negative_stock_policy(&db, "block".into()).unwrap();
    assert_eq!(
        complete_production_order(
            &db,
            CompleteProductionOrderInput {
                id: started1.id.clone(),
                produced_qty: None,
                completion_date: "2026-04-12".into(),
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
        .unwrap_err()
        .code,
        "INSUFFICIENT_STOCK"
    );

    // Switch back to WARN: fails without confirm, succeeds with confirm
    set_negative_stock_policy(&db, "warn".into()).unwrap();
    assert_eq!(
        complete_production_order(
            &db,
            CompleteProductionOrderInput {
                id: started1.id.clone(),
                produced_qty: None,
                completion_date: "2026-04-12".into(),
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
        .unwrap_err()
        .code,
        "NEGATIVE_STOCK_WARNING"
    );
    let completed1 = complete_production_order(
        &db,
        CompleteProductionOrderInput {
            id: started1.id.clone(),
            produced_qty: None,
            completion_date: "2026-04-12".into(),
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
    assert_eq!(completed1.status, "completed");

    // Sell 1 finished unit (1 remaining out of 2 produced)
    let inv = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-14".into(),
            due_date: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            party_id: s.customer_id,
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
                item_id: s.finished_id.clone(),
                quantity: "1".into(),
                unit_price: None,
                discount: PreviewDiscount::None,
                tax_inclusive: None,
                treatment: None,
                unit_code: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    issue_sales_invoice(&db, inv.id).unwrap();

    // Now cancel completed1 (reversing +2 finished goods when only 1 remains!):
    // BLOCK -> fails
    set_negative_stock_policy(&db, "block".into()).unwrap();
    assert_eq!(
        cancel_production_order(
            &db,
            CancelProductionOrderInput {
                id: completed1.id.clone(),
                reason: "Quality defect".into(),
                cancellation_date: None,
                allow_negative_stock_warning: true,
            },
        )
        .unwrap_err()
        .code,
        "INSUFFICIENT_STOCK"
    );

    // WARN -> fails without confirm, succeeds with confirm (or ALLOW)
    set_negative_stock_policy(&db, "warn".into()).unwrap();
    assert_eq!(
        cancel_production_order(
            &db,
            CancelProductionOrderInput {
                id: completed1.id.clone(),
                reason: "Quality defect".into(),
                cancellation_date: None,
                allow_negative_stock_warning: false,
            },
        )
        .unwrap_err()
        .code,
        "NEGATIVE_STOCK_WARNING"
    );
    let cancelled1 = cancel_production_order(
        &db,
        CancelProductionOrderInput {
            id: completed1.id.clone(),
            reason: "Quality defect".into(),
            cancellation_date: None,
            allow_negative_stock_warning: true,
        },
    )
    .unwrap();
    assert_eq!(cancelled1.status, "cancelled");
    assert_eq!(cancelled1.doc_number, completed1.doc_number);

    // Raw material stock restored back to 3; finished stock = -1 (2 - 1 sold - 2 reversed)
    // Cancelled order is permanently immutable
    {
        let conn = db.0.lock().unwrap();
        assert_eq!(get_stock_on_hand(&conn, &s.raw_a_id).unwrap(), 3_000);
        assert_eq!(get_stock_on_hand(&conn, &s.finished_id).unwrap(), -1_000);
        assert!(
            conn.execute(
                "UPDATE production_orders SET notes = 'tamper' WHERE id = ?1",
                [&cancelled1.id],
            )
            .is_err()
        );
    }

    // 3. Policy = ALLOW: second order starts and completes silently without warning flag, and respects FY lock
    set_negative_stock_policy(&db, "allow".into()).unwrap();
    let draft2 = create_production_order_draft(
        &db,
        ProductionOrderInput {
            finished_item_id: s.finished_id.clone(),
            bom_id: None,
            series_id: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            planned_qty: "1".into(),
            start_date: "2026-04-20".into(),
            labour_cost: "0.00".into(),
            overhead_cost: "0.00".into(),
            notes: None,
            idempotency_key: None,
            finished_batch_no: None,
            finished_expiry_date: None,
        },
    )
    .unwrap();
    let started2 = start_production_order(
        &db,
        StartProductionOrderInput {
            id: draft2.id,
            allow_negative_stock_warning: false,
        },
    )
    .unwrap();

    // Lock FY -> complete fails with FY_LOCKED
    {
        let conn = db.0.lock().unwrap();
        conn.execute(
            "UPDATE financial_years SET is_locked = 1 WHERE id = ?1",
            [&s.fy_id],
        )
        .unwrap();
    }
    assert_eq!(
        complete_production_order(
            &db,
            CompleteProductionOrderInput {
                id: started2.id,
                produced_qty: None,
                completion_date: "2026-04-21".into(),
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
        .unwrap_err()
        .code,
        "FY_LOCKED"
    );
}

#[derive(Debug, Clone)]
enum RandOp {
    PurchaseRawA(u32),
    Produce(u32, bool), // qty, cancel_after
    SellFinished(u32),
}

fn rand_op_strategy() -> impl Strategy<Value = RandOp> {
    prop_oneof![
        (1u32..8).prop_map(RandOp::PurchaseRawA),
        (1u32..4, any::<bool>()).prop_map(|(q, c)| RandOp::Produce(q, c)),
        (1u32..3).prop_map(RandOp::SellFinished),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn random_sequence_ledger_and_valuation_reconcile(
        ops in proptest::collection::vec(rand_op_strategy(), 2..8),
    ) {
        let temp = tempfile::tempdir().unwrap();
        let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
        let s = seed_mfg(&db);
        set_negative_stock_policy(&db, "allow".into()).unwrap();

        create_bom(
            &db,
            BomInput {
                finished_item_id: s.finished_id.clone(),
                notes: None,
                components: vec![BomComponentInput {
                    component_item_id: s.raw_a_id.clone(),
                    qty: "2".into(),
                    scrap_bp: 500,
                }],
            },
        ).unwrap();

        for (step, op) in ops.into_iter().enumerate() {
            let date = format!("2026-05-{:02}", (step % 25) + 1);
            match op {
                RandOp::PurchaseRawA(qty) => {
                    let draft = create_purchase_draft(
                        &db,
                        PurchaseBillInput {
                            doc_type: "purchase_bill".into(),
                            linked_bill_id: None,
                            return_reason: None,
                            series_id: None,
                            vendor_invoice_no: format!("VI-{step}"),
                            vendor_invoice_date: date.clone(),
                            bill_date: date,
                            due_date: None,
                            financial_year_id: s.fy_id.clone(),
                            warehouse_id: None,
                            vendor_id: s.vendor_id.clone(),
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
                                item_id: s.raw_a_id.clone(),
                                quantity: qty.to_string(),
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
                    ).unwrap();
                    post_purchase_bill(&db, draft.id).unwrap();
                }
                RandOp::Produce(qty, cancel_after) => {
                    let draft = create_production_order_draft(
                        &db,
                        ProductionOrderInput {
                            finished_item_id: s.finished_id.clone(),
                            bom_id: None,
                            series_id: None,
                            financial_year_id: s.fy_id.clone(),
                            warehouse_id: None,
                            planned_qty: qty.to_string(),
                            start_date: date.clone(),
                            labour_cost: "10.00".into(),
                            overhead_cost: "5.00".into(),
                            notes: None,
                            idempotency_key: None,
                            finished_batch_no: None,
                            finished_expiry_date: None,
                        },
                    ).unwrap();
                    let started = start_production_order(
                        &db,
                        StartProductionOrderInput {
                            id: draft.id,
                            allow_negative_stock_warning: true,
                        },
                    ).unwrap();
                    let completed = complete_production_order(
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
                    ).unwrap();
                    if cancel_after {
                        cancel_production_order(
                            &db,
                            CancelProductionOrderInput {
                                id: completed.id,
                                reason: "Prop cancel".into(),
                                cancellation_date: Some(date),
                                allow_negative_stock_warning: true,
                            },
                        ).unwrap();
                    }
                }
                RandOp::SellFinished(qty) => {
                    let draft = create_sales_draft(
                        &db,
                        SalesInvoiceInput {
                            doc_type: "sales_invoice".into(),
                            linked_invoice_id: None,
                            note_reason: None,
                            series_id: None,
                            doc_date: date,
                            due_date: None,
                            financial_year_id: s.fy_id.clone(),
                            warehouse_id: None,
                            party_id: s.customer_id.clone(),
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
                                item_id: s.finished_id.clone(),
                                quantity: qty.to_string(),
                                unit_price: None,
                                discount: PreviewDiscount::None,
                                tax_inclusive: None,
                                treatment: None,
    unit_code: None,
                                scheme_discount_steps: None,
                            }],
                        },
                    ).unwrap();
                    issue_sales_invoice(&db, draft.id).unwrap();
                }
            }
        }

        let conn = db.0.lock().unwrap();
        for item_id in [&s.raw_a_id, &s.finished_id] {
            let sum_mov: i64 = conn
                .query_row(
                    "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths ELSE -quantity_thousandths END), 0)
                     FROM stock_movements WHERE item_id = ?1",
                    [item_id],
                    |r| r.get(0),
                )
                .unwrap();
            let on_hand = get_stock_on_hand(&conn, item_id).unwrap();
            let wac = get_current_wac(&conn, item_id).unwrap();
            prop_assert_eq!(sum_mov, on_hand);
            if on_hand <= 0 {
                prop_assert_eq!(stock_valuation_paise(on_hand, wac), 0);
            } else {
                prop_assert!(stock_valuation_paise(on_hand, wac) >= 0);
            }
        }
        let _ = parse_quantity_thousandths("1");
    }
}
