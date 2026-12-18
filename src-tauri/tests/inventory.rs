// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{
            ItemInput, ItemUnitInput, SetHsnRateInput, create_item, search_hsn_sac, set_hsn_rate,
        },
        gst_preview::PreviewDiscount,
        inventory::{
            ItemStockLedgerInput, ListStockSummaryInput, OpeningStockInput, OutwardCostMode,
            RecordStockMovementParams, StockAdjustmentInput, UpdateItemTrackingFlagsInput,
            create_stock_adjustment, get_current_wac, get_item_stock_ledger, get_low_stock_items,
            get_negative_stock_policy, get_stock_on_hand, get_stock_summary, list_warehouses,
            post_stock_movements, record_stock_movement_tx, set_negative_stock_policy,
            set_opening_stock, update_item_tracking_flags,
        },
        parties::{PartyInput, create_party},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, cancel_purchase_bill, create_purchase_draft,
            post_purchase_bill,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::{
    gstin::compute_gstin_checksum,
    stock::{StockDirection, parse_quantity_thousandths},
};
use std::{sync::Arc, thread};

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

struct Seeded {
    fy_id: String,
    customer_id: String,
    vendor_id: String,
    tracked_item_id: String,
    untracked_item_id: String,
    service_item_id: String,
}

fn seed_all(db: &Database) -> Seeded {
    let biz_pan = "AAPFU0939F";
    let setup = complete_setup(
        db,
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
    let fy_id = setup.financial_year_id.unwrap();

    let customer = create_party(
        db,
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

    let vendor = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Omega Components".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "VDPFU0939F")),
            pan: None,
            billing_address_line1: Some("Chakan".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("410501".into()),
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

    let hsn_goods = search_hsn_sac(db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();
    let sac_srv = search_hsn_sac(db, Some("9983".into()), Some("services".into())).unwrap()[0]
        .id
        .clone();

    let tracked = create_item(
        db,
        ItemInput {
            name: "Industrial Controller".into(),
            sku: Some("CTRL-01".into()),
            hsn_sac_id: Some(hsn_goods.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "500.00".into(),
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

    let untracked = create_item(
        db,
        ItemInput {
            name: "Consumable Bolts".into(),
            sku: Some("BLT-00".into()),
            hsn_sac_id: Some(hsn_goods),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "10.00".into(),
            purchase_price: "5.00".into(),
            is_service: false,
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

    let service = create_item(
        db,
        ItemInput {
            name: "Installation Fee".into(),
            sku: None,
            hsn_sac_id: Some(sac_srv),
            unit_code: "OTH".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "1500.00".into(),
            purchase_price: "0.00".into(),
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

    Seeded {
        fy_id,
        customer_id: customer.id,
        vendor_id: vendor.id,
        tracked_item_id: tracked.id,
        untracked_item_id: untracked.id,
        service_item_id: service.id,
    }
}

#[test]
fn ledger_reconciliation_sales_purchases_returns_and_cancel_flows() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    let warehouses = list_warehouses(&db).unwrap();
    // 0021 seeds an "At Party / In Transit" location for returnable challans.
    let defaults: Vec<_> = warehouses.iter().filter(|w| w.is_default).collect();
    assert_eq!(defaults.len(), 1);
    assert_eq!(defaults[0].code, "MAIN");
    assert!(warehouses.iter().any(|w| w.code == "AT-PARTY"));

    // 1. Opening stock: 10 units @ 100.00
    let opening = set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "10".into(),
            unit_cost: Some("100.00".into()),
            notes: Some("Initial count".into()),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(opening.movement.running_stock, "10");
    assert_eq!(opening.movement.running_wac, "100.00");

    // Duplicate opening stock must be rejected
    assert_eq!(
        set_opening_stock(
            &db,
            OpeningStockInput {
                item_id: s.tracked_item_id.clone(),
                warehouse_id: None,
                as_of_date: "2026-04-01".into(),
                quantity: "5".into(),
                unit_cost: None,
                notes: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
            },
        )
        .unwrap_err()
        .code,
        "CONFLICT"
    );

    // 2. Purchase Bill: +10 units @ 200.00 (eligible ITC -> cost is 200.00 taxable)
    // Also includes untracked & service lines which must NOT create stock movements.
    let pb1_draft = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "V-001".into(),
            vendor_invoice_date: "2026-04-10".into(),
            bill_date: "2026-04-10".into(),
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
            lines: vec![
                PurchaseBillLineInput {
                    vendor_part_code: None,
                    required_by_date: None,
                    item_id: s.tracked_item_id.clone(),
                    quantity: "10".into(),
                    unit_price: Some("200.00".into()),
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
                    item_id: s.untracked_item_id.clone(),
                    quantity: "50".into(),
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: Some("taxable".into()),
                    itc_eligibility: "eligible".into(),
                    itc_reason: None,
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

    let summary_after_pb1 = get_stock_summary(
        &db,
        ListStockSummaryInput {
            search: None,
            warehouse_id: None,
            low_stock_only: Some(false),
            include_untracked: Some(false),
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(summary_after_pb1.items.len(), 1);
    assert_eq!(summary_after_pb1.items[0].current_stock, "20");
    // (10*100 + 10*200) / 20 = 150.00
    assert_eq!(summary_after_pb1.items[0].wac_cost, "150.00");
    assert_eq!(summary_after_pb1.items[0].stock_value, "3000.00");

    // 3. Sales Invoice: -5 units (service line ignored in stock)
    let si1_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-15".into(),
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
            lines: vec![
                SalesInvoiceLineInput {
                    is_optional: None,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: None,
                    item_id: s.tracked_item_id.clone(),
                    quantity: "5".into(),
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: None,
                    unit_code: None,
                    scheme_discount_steps: None,
                },
                SalesInvoiceLineInput {
                    is_optional: None,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: None,
                    item_id: s.service_item_id.clone(),
                    quantity: "1".into(),
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: None,
                    unit_code: None,
                    scheme_discount_steps: None,
                },
            ],
        },
    )
    .unwrap();
    let si1 = issue_sales_invoice(&db, si1_draft.id).unwrap();

    let ledger_after_si1 = get_item_stock_ledger(
        &db,
        ItemStockLedgerInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(ledger_after_si1.item.current_stock, "15");
    assert_eq!(ledger_after_si1.item.wac_cost, "150.00");

    // 4. Cancel Sales Invoice -> restores +5 -> back to 20 units
    cancel_sales_invoice(&db, si1.id.clone(), "Customer cancelled order".into()).unwrap();
    let ledger_after_si_cancel = get_item_stock_ledger(
        &db,
        ItemStockLedgerInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(ledger_after_si_cancel.item.current_stock, "20");
    assert_eq!(ledger_after_si_cancel.item.wac_cost, "150.00");

    // 5. Post a second purchase bill (+10 @ 300.00 -> 30 @ 200.00) and cancel it (back to 20 @ 150.00)
    let pb2_draft = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "V-002".into(),
            vendor_invoice_date: "2026-04-16".into(),
            bill_date: "2026-04-16".into(),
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
                item_id: s.tracked_item_id.clone(),
                quantity: "10".into(),
                unit_price: Some("300.00".into()),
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
    let pb2 = post_purchase_bill(&db, pb2_draft.id).unwrap();
    let after_pb2 = get_item_stock_ledger(
        &db,
        ItemStockLedgerInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(after_pb2.item.current_stock, "30");
    assert_eq!(after_pb2.item.wac_cost, "200.00");

    cancel_purchase_bill(&db, pb2.id, "Duplicate entry".into()).unwrap();
    let after_pb2_cancel = get_item_stock_ledger(
        &db,
        ItemStockLedgerInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(after_pb2_cancel.item.current_stock, "20");
    assert_eq!(after_pb2_cancel.item.wac_cost, "150.00");

    // 6. Purchase Return (-5 @ 200.00 against pb1) -> 15 units @ 133.33
    let pret_draft = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_return".into(),
            linked_bill_id: Some(pb1.id),
            return_reason: Some("Defective units".into()),
            series_id: None,
            vendor_invoice_no: "DN-V01".into(),
            vendor_invoice_date: "2026-04-18".into(),
            bill_date: "2026-04-18".into(),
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
                item_id: s.tracked_item_id.clone(),
                quantity: "5".into(),
                unit_price: Some("200.00".into()),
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
    post_purchase_bill(&db, pret_draft.id).unwrap();

    // 7. Re-issue sales invoice (3 units) -> 12, then credit note (+1) -> 13, then adjustment (-9) -> 4 (low stock!)
    let si2_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-20".into(),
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
                item_id: s.tracked_item_id.clone(),
                quantity: "3".into(),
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
    let si2 = issue_sales_invoice(&db, si2_draft.id).unwrap();

    let cn_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "credit_note".into(),
            linked_invoice_id: Some(si2.id),
            note_reason: Some("1 unit returned by buyer".into()),
            series_id: None,
            doc_date: "2026-04-21".into(),
            due_date: None,
            financial_year_id: s.fy_id,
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
                item_id: s.tracked_item_id.clone(),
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
    issue_sales_invoice(&db, cn_draft.id).unwrap();

    create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-22".into(),
            direction: "out".into(),
            quantity: "9".into(),
            unit_cost: None,
            reason: "Damaged during shelf inspection".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let low = get_low_stock_items(&db, None).unwrap();
    assert_eq!(low.len(), 1);
    assert_eq!(low[0].current_stock, "4");
    assert!(low[0].is_low_stock);

    // Reconcile movement ledger directly via SQL vs service
    {
        let conn = db.0.lock().unwrap();
        let sum_thou: i64 = conn
            .query_row(
                "SELECT SUM(CASE WHEN direction='in' THEN quantity_thousandths ELSE -quantity_thousandths END)
                 FROM stock_movements WHERE item_id = ?1",
                [&s.tracked_item_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sum_thou, parse_quantity_thousandths("4").unwrap());

        // Untracked & service items must have zero movements
        let non_tracked_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE item_id IN (?1, ?2)",
                [&s.untracked_item_id, &s.service_item_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(non_tracked_count, 0);

        // Append-only triggers block UPDATE and DELETE
        let mov_id: String = conn
            .query_row("SELECT id FROM stock_movements LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert!(
            conn.execute(
                "UPDATE stock_movements SET quantity_thousandths = 999 WHERE id = ?1",
                [&mov_id],
            )
            .is_err()
        );
        assert!(
            conn.execute("DELETE FROM stock_movements WHERE id = ?1", [&mov_id])
                .is_err()
        );
    }
}

#[test]
fn negative_stock_policy_block_warn_and_allow() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    // Default policy is 'warn'
    assert_eq!(get_negative_stock_policy(&db).unwrap().policy, "warn");

    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "5".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    // Under 'warn', issuing 7 units goes to -2 with warning on adjustment
    let adj_warn = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-02".into(),
            direction: "out".into(),
            quantity: "7".into(),
            unit_cost: None,
            reason: "Urgent dispatch".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(adj_warn.movement.running_stock, "-2");
    assert!(adj_warn.warning.is_some());

    // Switch to 'block'
    let p_block = set_negative_stock_policy(&db, "block".into()).unwrap();
    assert_eq!(p_block.policy, "block");

    // Creating and issuing a sales invoice for 1 unit must fail with INSUFFICIENT_STOCK and roll back cleanly
    let si_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-05".into(),
            due_date: None,
            financial_year_id: s.fy_id,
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
                item_id: s.tracked_item_id.clone(),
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
    let issue_err = issue_sales_invoice(&db, si_draft.id.clone()).unwrap_err();
    assert_eq!(issue_err.code, "INSUFFICIENT_STOCK");

    // Invoice must still be draft with no doc_number
    {
        let conn = db.0.lock().unwrap();
        let (status, doc_no): (String, Option<String>) = conn
            .query_row(
                "SELECT status, doc_number FROM sales_invoices WHERE id = ?1",
                [&si_draft.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "draft");
        assert!(doc_no.is_none());
    }

    // Switch to 'allow' -> outward adjustment succeeds cleanly with no warning
    set_negative_stock_policy(&db, "allow".into()).unwrap();
    let adj_allow = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-06".into(),
            direction: "out".into(),
            quantity: "3".into(),
            unit_cost: None,
            reason: "Override dispatch".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(adj_allow.movement.running_stock, "-5");
    assert!(adj_allow.warning.is_none());
}

#[test]
fn concurrent_stock_adjustments_preserve_exact_running_balance() {
    let temp = tempfile::tempdir().unwrap();
    let db = Arc::new(db::open(&temp.path().join("billing.sqlite")).unwrap());
    let s = seed_all(&db);

    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "100".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let mut handles = Vec::new();
    for worker in 0..4 {
        let db_cl = Arc::clone(&db);
        let item_cl = s.tracked_item_id.clone();
        handles.push(thread::spawn(move || {
            for step in 0..5 {
                let dir = if (worker + step) % 2 == 0 {
                    "in"
                } else {
                    "out"
                };
                create_stock_adjustment(
                    &db_cl,
                    StockAdjustmentInput {
                        item_id: item_cl.clone(),
                        warehouse_id: None,
                        movement_date: "2026-04-10".into(),
                        direction: dir.into(),
                        quantity: "2.5".into(),
                        unit_cost: Some("100.00".into()),
                        reason: format!("Worker {worker} step {step}"),
                        batch_no: None,
                        serial_no: None,
                        expiry_date: None,
                        idempotency_key: None,
                    },
                )
                .unwrap();
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    // 4 workers * 5 ops = 20 ops: 10 in (+25) + 10 out (-25) => exact 100 net
    let ledger = get_item_stock_ledger(
        &db,
        ItemStockLedgerInput {
            item_id: s.tracked_item_id,
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap();
    assert_eq!(ledger.total, 21); // 1 opening + 20 adjustments
    assert_eq!(ledger.item.current_stock, "100");
    assert_eq!(ledger.movements[0].running_stock, "100");
}

#[test]
fn item_tracking_flags_and_batch_serial_expiry_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    // Service cannot enable tracking flags
    assert!(
        update_item_tracking_flags(
            &db,
            UpdateItemTrackingFlagsInput {
                item_id: s.service_item_id,
                track_batch: true,
                track_serial: false,
                has_expiry: false,
            },
        )
        .is_err()
    );

    let updated = update_item_tracking_flags(
        &db,
        UpdateItemTrackingFlagsInput {
            item_id: s.tracked_item_id.clone(),
            track_batch: true,
            track_serial: true,
            has_expiry: true,
        },
    )
    .unwrap();
    assert!(updated.track_batch);
    assert!(updated.track_serial);
    assert!(updated.has_expiry);

    let res = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id,
            warehouse_id: None,
            movement_date: "2026-04-05".into(),
            direction: "in".into(),
            quantity: "2".into(),
            unit_cost: Some("125.00".into()),
            reason: "Batch intake".into(),
            batch_no: Some("BATCH-26A".into()),
            serial_no: Some("SN-001".into()),
            expiry_date: Some("2028-04-05".into()),
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(res.movement.batch_no.as_deref(), Some("BATCH-26A"));
    assert_eq!(res.movement.serial_no.as_deref(), Some("SN-001"));
    assert_eq!(res.movement.expiry_date.as_deref(), Some("2028-04-05"));
}

#[test]
fn transactional_helpers_unit_costs_fy_lock_and_audit_log() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    // 1. Inside a transaction, get_stock_on_hand and get_current_wac start at 0,
    // and record_stock_movement_tx returns both movement unit_cost_paise and running_wac_paise.
    {
        let mut conn = db.0.lock().unwrap();
        let dev_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let tx = conn.transaction().unwrap();
        assert_eq!(get_stock_on_hand(&tx, &s.tracked_item_id).unwrap(), 0);
        assert_eq!(get_current_wac(&tx, &s.tracked_item_id).unwrap(), 0);

        let rec_in = record_stock_movement_tx(
            &tx,
            RecordStockMovementParams {
                item_id: &s.tracked_item_id,
                warehouse_id: None,
                movement_date: "2026-04-01",
                direction: StockDirection::In,
                quantity_thousandths: 10_000,
                source_doc_type: "opening_stock",
                source_doc_id: None,
                source_line_id: None,
                unit_cost_paise: 10_000,
                outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                reason: Some("Tx helper test"),
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
                device_id: &dev_id,
                now: "2026-04-01T00:00:00Z",
            },
        )
        .unwrap();
        assert_eq!(rec_in.unit_cost_paise, 10_000);
        assert_eq!(rec_in.running_wac_paise, 10_000);
        assert_eq!(get_stock_on_hand(&tx, &s.tracked_item_id).unwrap(), 10_000);
        assert_eq!(get_current_wac(&tx, &s.tracked_item_id).unwrap(), 10_000);

        let rec_out = &post_stock_movements(
            &tx,
            &[RecordStockMovementParams {
                item_id: &s.tracked_item_id,
                warehouse_id: None,
                movement_date: "2026-04-02",
                direction: StockDirection::Out,
                quantity_thousandths: 4_000,
                source_doc_type: "adjustment",
                source_doc_id: None,
                source_line_id: None,
                unit_cost_paise: 0,
                outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                reason: Some("Out at WAC"),
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
                device_id: &dev_id,
                now: "2026-04-02T00:00:00Z",
            }],
        )
        .unwrap()[0];
        assert_eq!(rec_out.unit_cost_paise, 10_000);
        assert_eq!(rec_out.running_wac_paise, 10_000);
        assert_eq!(get_stock_on_hand(&tx, &s.tracked_item_id).unwrap(), 6_000);
        assert_eq!(get_current_wac(&tx, &s.tracked_item_id).unwrap(), 10_000);
        tx.commit().unwrap();
    }

    // 2. Document stock mutations (sales invoice + purchase bill) also emit audit_log rows
    let si_draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-10".into(),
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
                item_id: s.tracked_item_id.clone(),
                quantity: "2".into(),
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
    issue_sales_invoice(&db, si_draft.id).unwrap();

    {
        let conn = db.0.lock().unwrap();
        let mov_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
            .unwrap();
        let audit_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'stock_movements'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mov_count, 3);
        assert_eq!(audit_count, mov_count);

        // Lock FY 2026-27
        conn.execute(
            "UPDATE financial_years SET is_locked = 1 WHERE id = ?1",
            [&s.fy_id],
        )
        .unwrap();
    }

    // 3. Direct stock writes (adjustments & opening stock) inside a locked FY are rejected with FY_LOCKED
    let fresh_tracked = create_item(
        &db,
        ItemInput {
            name: "Fresh Tracked Item".into(),
            sku: Some("FRSH-1".into()),
            hsn_sac_id: None,
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-nil".into()),
            sale_price: "50.00".into(),
            purchase_price: "30.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 1,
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

    let locked_adj = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id,
            warehouse_id: None,
            movement_date: "2026-04-15".into(),
            direction: "in".into(),
            quantity: "1".into(),
            unit_cost: Some("100.00".into()),
            reason: "Blocked by FY lock".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap_err();
    assert_eq!(locked_adj.code, "FY_LOCKED");

    let locked_opening = set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: fresh_tracked.id,
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "5".into(),
            unit_cost: None,
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap_err();
    assert_eq!(locked_opening.code, "FY_LOCKED");
}

#[test]
fn carton_to_piece_issue_reconciles_in_base_units_and_keeps_old_rate() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    // Base unit PCS; 1 CTN = 24 PCS.
    let mut input = ItemInput {
        name: "Carton Item".into(),
        sku: Some("CTN-01".into()),
        hsn_sac_id: Some(
            search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
                .id
                .clone(),
        ),
        unit_code: "PCS".into(),
        tax_rate_id: Some("tr-18".into()),
        sale_price: "10.00".into(),
        purchase_price: "8.00".into(),
        is_service: false,
        track_stock: true,
        reorder_level: 0,
        tax_inclusive: false,
        category: None,
        brand: None,
        mrp: None,
        mrp_inclusive: None,
        alternate_units: Some(vec![ItemUnitInput {
            unit_code: "CTN".into(),
            conversion_ratio_thousandths: 24_000,
        }]),
        barcodes: None,
        parent_item_id: None,
        variant_attributes: None,
    };
    input.sku = Some("CTN-01".into());
    let carton_item = create_item(&db, input).unwrap();

    // Buy 5 cartons -> 120 pieces on hand.
    let line = |qty: &str, unit: &str| SalesInvoiceLineInput {
        item_id: carton_item.id.clone(),
        quantity: qty.into(),
        unit_code: Some(unit.into()),
        unit_price: None,
        discount: PreviewDiscount::None,
        tax_inclusive: None,
        treatment: None,
        is_optional: None,
        packages: None,
        gross_weight: None,
        net_weight: None,
        batch_no: None,
        serial_no: None,
        expiry_date: None,
        condition_note: None,
        scheme_discount_steps: None,
    };
    let purchase = create_purchase_draft(
        &db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "CTN-BUY-1".into(),
            vendor_invoice_date: "2026-04-10".into(),
            bill_date: "2026-04-10".into(),
            due_date: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            vendor_id: s.vendor_id.clone(),
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                item_id: carton_item.id.clone(),
                quantity: "5".into(),
                unit_code: Some("CTN".into()),
                unit_price: None,
                discount: PreviewDiscount::None,
                tax_inclusive: None,
                treatment: None,
                itc_eligibility: "eligible".into(),
                itc_reason: None,
                vendor_part_code: None,
                required_by_date: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap();
    post_purchase_bill(&db, purchase.id).unwrap();
    assert_eq!(
        get_stock_on_hand(&db.0.lock().unwrap(), &carton_item.id).unwrap(),
        120_000,
        "5 cartons must be 120 pieces in base units"
    );

    // Sell 2 cartons and 7 pieces.
    let draft = create_sales_draft(
        &db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-05-01".into(),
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
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: vec![line("2", "CTN"), line("7", "PCS")],
        },
    )
    .unwrap();
    let issued = issue_sales_invoice(&db, draft.id).unwrap();
    let line_ratio: (String, i64, i64) = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT unit_code_snapshot, unit_conversion_ratio_thousandths, base_quantity_thousandths
             FROM sales_invoice_lines WHERE invoice_id = ?1 AND line_no = 1",
            [&issued.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    };
    assert_eq!(line_ratio, ("CTN".to_string(), 24_000, 48_000));

    // 120 - 48 - 7 = 65 pieces remain, with no rounding drift.
    assert_eq!(
        get_stock_on_hand(&db.0.lock().unwrap(), &carton_item.id).unwrap(),
        65_000
    );

    // A later GST rate change must not rewrite the issued line's snapshot.
    set_hsn_rate(
        &db,
        SetHsnRateInput {
            hsn_sac_id: carton_item.hsn_sac_id.clone().unwrap(),
            tax_rate_id: "tr-5".into(),
            effective_from: "2026-06-01".into(),
        },
    )
    .unwrap();
    let rate_after: i64 = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT gst_rate_bps FROM sales_invoice_lines WHERE invoice_id = ?1",
            [&issued.id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        rate_after, 1800,
        "an issued line keeps its original GST rate"
    );
}

// ============================================================================
// B04: multiple godowns and transfers
// ============================================================================

use billify_lib::services::inventory::{
    ListStockTransfersInput, StockTransferInput, StockTransferLineInput, WarehouseInput,
    cancel_stock_transfer, create_stock_transfer, create_warehouse, list_stock_transfers,
    set_warehouse_active, update_warehouse,
};

fn create_test_godown(db: &Database, code: &str, policy: Option<&str>) -> String {
    create_warehouse(
        db,
        WarehouseInput {
            name: format!("Godown {code}"),
            code: code.into(),
            address: None,
            gstin: None,
            negative_stock_policy: policy.map(str::to_owned),
            is_default: false,
        },
    )
    .unwrap()
    .id
}

#[test]
fn godown_master_validates_and_blocks_default_deactivation() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let _ = seed_all(&db);

    let wh_a = create_test_godown(&db, "BLR", Some("block"));
    let created = list_warehouses(&db).unwrap();
    let row = created.iter().find(|w| w.id == wh_a).unwrap();
    assert_eq!(row.negative_stock_policy.as_deref(), Some("block"));

    // Invalid policy and GSTIN are rejected with human-readable field errors.
    let bad_policy = create_warehouse(
        &db,
        WarehouseInput {
            name: "Bad".into(),
            code: "BAD".into(),
            address: None,
            gstin: None,
            negative_stock_policy: Some("nonsense".into()),
            is_default: false,
        },
    )
    .unwrap_err();
    assert_eq!(bad_policy.code, "VALIDATION_ERROR");

    let bad_gstin = create_warehouse(
        &db,
        WarehouseInput {
            name: "Bad GSTIN".into(),
            code: "BADG".into(),
            address: None,
            gstin: Some("27AAAAA0000A1Z0".into()),
            negative_stock_policy: None,
            is_default: false,
        },
    )
    .unwrap_err();
    assert_eq!(bad_gstin.code, "VALIDATION_ERROR");

    // Renaming keeps the godown but the default cannot be deactivated.
    let renamed = update_warehouse(
        &db,
        wh_a.clone(),
        WarehouseInput {
            name: "Bengaluru Branch".into(),
            code: "BLR".into(),
            address: Some("Whitefield".into()),
            gstin: None,
            negative_stock_policy: Some("warn".into()),
            is_default: false,
        },
    )
    .unwrap();
    assert_eq!(renamed.name, "Bengaluru Branch");

    let default_id = list_warehouses(&db)
        .unwrap()
        .into_iter()
        .find(|w| w.is_default)
        .unwrap()
        .id;
    let deactivate = set_warehouse_active(&db, default_id, false).unwrap_err();
    assert_eq!(deactivate.code, "VALIDATION_ERROR");

    set_warehouse_active(&db, wh_a, false).unwrap();
    let after = list_warehouses(&db).unwrap();
    assert!(
        !after.iter().any(|w| w.code == "BLR"),
        "inactive godown is hidden"
    );
}

#[test]
fn per_godown_negative_stock_policy_overrides_business_setting() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);
    // Business policy allows negative stock by default in the seeded settings.
    set_negative_stock_policy(&db, "allow".into()).unwrap();
    let strict = create_test_godown(&db, "STRICT", Some("block"));

    let opening = set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: Some(strict.clone()),
            as_of_date: "2026-04-01".into(),
            quantity: "2".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(opening.movement.warehouse_id, strict);

    // The strict godown blocks the overdraft even though the business allows it.
    let blocked = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: Some(strict.clone()),
            movement_date: "2026-04-02".into(),
            direction: "out".into(),
            quantity: "5".into(),
            unit_cost: None,
            reason: "Overdraw".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap_err();
    assert_eq!(blocked.code, "INSUFFICIENT_STOCK");

    // The same item in the permissive default godown can go negative.
    let default_overdraw = create_stock_adjustment(
        &db,
        StockAdjustmentInput {
            item_id: s.tracked_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-02".into(),
            direction: "out".into(),
            quantity: "1".into(),
            unit_cost: None,
            reason: "Default overdraw".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    assert_eq!(default_overdraw.movement.running_stock, "-1");
}

#[test]
fn stock_transfer_moves_between_godowns_and_reverses_on_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);

    // 10 units @ 100.00 in the default godown.
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: s.tracked_item_id.clone(),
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
    let default_id = list_warehouses(&db)
        .unwrap()
        .into_iter()
        .find(|w| w.is_default)
        .unwrap()
        .id;
    let dest = create_test_godown(&db, "DEST", None);

    let valuation_before: i64 = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT SUM(CASE WHEN direction='in' THEN 1 ELSE -1 END * quantity_thousandths * unit_cost_paise) FROM stock_movements",
            [],
            |r| r.get::<_, Option<i64>>(0),
        )
        .unwrap()
        .unwrap_or(0)
    };

    let transfer = create_stock_transfer(
        &db,
        StockTransferInput {
            transfer_date: "2026-04-05".into(),
            financial_year_id: s.fy_id.clone(),
            from_warehouse_id: default_id.clone(),
            to_warehouse_id: dest.clone(),
            notes: Some("Move to branch".into()),
            lines: vec![StockTransferLineInput {
                item_id: s.tracked_item_id.clone(),
                quantity: "4".into(),
                unit_code: None,
                batch_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap();
    assert_eq!(transfer.status, "posted");
    assert_eq!(transfer.transfer_no, "TRF-0001");
    assert_eq!(transfer.lines.len(), 1);

    let summary = get_stock_summary(
        &db,
        ListStockSummaryInput {
            search: None,
            warehouse_id: Some(default_id.clone()),
            low_stock_only: None,
            include_untracked: None,
            limit: Some(50),
            offset: None,
        },
    )
    .unwrap();
    let src_row = summary
        .items
        .iter()
        .find(|i| i.item_id == s.tracked_item_id)
        .unwrap();
    assert_eq!(src_row.current_stock, "6");

    let dest_summary = get_stock_summary(
        &db,
        ListStockSummaryInput {
            search: None,
            warehouse_id: Some(dest.clone()),
            low_stock_only: None,
            include_untracked: None,
            limit: Some(50),
            offset: None,
        },
    )
    .unwrap();
    let dest_row = dest_summary
        .items
        .iter()
        .find(|i| i.item_id == s.tracked_item_id)
        .unwrap();
    assert_eq!(dest_row.current_stock, "4");

    // Total godown quantity is conserved and valuation does not change.
    let listed = list_stock_transfers(
        &db,
        ListStockTransfersInput {
            financial_year_id: Some(s.fy_id.clone()),
            warehouse_id: None,
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(listed.total, 1);

    let valuation_after: i64 = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT SUM(CASE WHEN direction='in' THEN 1 ELSE -1 END * quantity_thousandths * unit_cost_paise) FROM stock_movements",
            [],
            |r| r.get::<_, Option<i64>>(0),
        )
        .unwrap()
        .unwrap_or(0)
    };
    // A transfer carries the source WAC, so the signed sum of costed quantity is
    // unchanged (out at 100.00 + in at 100.00 net to zero).
    assert_eq!(valuation_after, valuation_before);

    let cancelled = cancel_stock_transfer(&db, transfer.id.clone(), "Wrong godown".into()).unwrap();
    assert_eq!(cancelled.status, "cancelled");

    let restored = get_stock_summary(
        &db,
        ListStockSummaryInput {
            search: None,
            warehouse_id: Some(default_id),
            low_stock_only: None,
            include_untracked: None,
            limit: Some(50),
            offset: None,
        },
    )
    .unwrap();
    let restored_row = restored
        .items
        .iter()
        .find(|i| i.item_id == s.tracked_item_id)
        .unwrap();
    assert_eq!(
        restored_row.current_stock, "10",
        "cancel restores source stock"
    );

    // A cancelled transfer cannot be cancelled twice.
    match cancel_stock_transfer(&db, transfer.id.clone(), "again".into()) {
        Err(e) => assert_eq!(e.code, "INVALID_STATE"),
        Ok(_) => panic!("double cancel must fail"),
    }
}

#[test]
fn stock_transfer_across_gstin_godowns_is_blocked() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);
    let other_gstin = valid_gstin("29", "AAPFU0939F");
    let foreign = create_warehouse(
        &db,
        WarehouseInput {
            name: "Karnataka godown".into(),
            code: "KA".into(),
            address: None,
            gstin: Some(other_gstin),
            negative_stock_policy: None,
            is_default: false,
        },
    )
    .unwrap()
    .id;
    let default_id = list_warehouses(&db)
        .unwrap()
        .into_iter()
        .find(|w| w.is_default)
        .unwrap()
        .id;

    let err = create_stock_transfer(
        &db,
        StockTransferInput {
            transfer_date: "2026-04-05".into(),
            financial_year_id: s.fy_id.clone(),
            from_warehouse_id: default_id,
            to_warehouse_id: foreign,
            notes: None,
            lines: vec![StockTransferLineInput {
                item_id: s.tracked_item_id,
                quantity: "1".into(),
                unit_code: None,
                batch_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(err.message.contains("different GSTIN"));
}

#[test]
fn godown_quantities_sum_to_total_stock() {
    let temp = tempfile::tempdir().unwrap();
    let db = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let s = seed_all(&db);
    let default_id = list_warehouses(&db)
        .unwrap()
        .into_iter()
        .find(|w| w.is_default)
        .unwrap()
        .id;
    let second = create_test_godown(&db, "SECOND", None);

    for (wh, qty) in [(None, "7"), (Some(second.clone()), "3")] {
        set_opening_stock(
            &db,
            OpeningStockInput {
                item_id: s.tracked_item_id.clone(),
                warehouse_id: wh,
                as_of_date: "2026-04-01".into(),
                quantity: qty.into(),
                unit_cost: Some("100.00".into()),
                notes: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
            },
        )
        .unwrap();
    }

    let per_godown = |wh: &str| -> i64 {
        get_stock_summary(
            &db,
            ListStockSummaryInput {
                search: None,
                warehouse_id: Some(wh.into()),
                low_stock_only: None,
                include_untracked: None,
                limit: Some(50),
                offset: None,
            },
        )
        .unwrap()
        .items
        .iter()
        .find(|i| i.item_id == s.tracked_item_id)
        .unwrap()
        .current_stock
        .parse::<f64>()
        .unwrap() as i64
    };
    let total: i64 = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT SUM(CASE WHEN direction='in' THEN quantity_thousandths ELSE -quantity_thousandths END) FROM stock_movements WHERE item_id = ?1",
            [&s.tracked_item_id],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(per_godown(&default_id) + per_godown(&second), 10);
    assert_eq!(total, 10_000);
}
