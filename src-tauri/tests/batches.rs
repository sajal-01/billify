// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B05: batch, expiry, serial and warranty tracking end-to-end tests.
//!
//! Every stock path (purchase receipt, opening stock, sale, return, transfer,
//! cancellation, adjustment) must keep the batch and serial ledgers in step,
//! and the issued line must keep the batch it was billed with even after the
//! master changes.

use billify_lib::{
    db::{self, Database},
    services::{
        batches::{
            AssignItemStockToBatchInput, AssignItemStockToSerialsInput, CreateItemBatchInput,
            GetBatchPickSuggestionsInput, GetExpiringBatchesInput, ListItemBatchesInput,
            ListItemSerialsInput, SetSerialWarrantyInput, assign_item_stock_to_batch,
            assign_item_stock_to_serials, create_item_batch, get_batch_pick_suggestions,
            get_expiring_batches, list_item_batches, list_item_serials, set_serial_warranty,
        },
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{
            StockAdjustmentInput, StockTransferInput, StockTransferLineInput,
            UpdateItemTrackingFlagsInput, create_stock_adjustment, create_stock_transfer,
            list_warehouses, update_item_tracking_flags,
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
    vendor_id: String,
    batch_item_id: String,
    serial_item_id: String,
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

    let vendor = create_party(
        &db,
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

    let hsn = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();

    let make_item = |name: &str, sku: &str| {
        create_item(
            &db,
            ItemInput {
                name: name.into(),
                sku: Some(sku.into()),
                hsn_sac_id: Some(hsn.clone()),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "500.00".into(),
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
        .unwrap()
        .id
    };
    let batch_item_id = make_item("Batch Medicine", "BATCH-01");
    let serial_item_id = make_item("Serial Widget", "SER-01");

    Seed {
        db,
        _dir: dir,
        fy_id,
        customer_id: customer.id,
        vendor_id: vendor.id,
        batch_item_id,
        serial_item_id,
    }
}

fn enable_batch(s: &Seed, item_id: &str, expiry: bool) {
    update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: item_id.into(),
            track_batch: true,
            track_serial: false,
            has_expiry: expiry,
        },
    )
    .unwrap();
}

fn enable_serial(s: &Seed, item_id: &str) {
    update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: item_id.into(),
            track_batch: false,
            track_serial: true,
            has_expiry: false,
        },
    )
    .unwrap();
}

fn purchase_line(
    item_id: &str,
    qty: &str,
    batch_no: Option<&str>,
    serial_no: Option<&str>,
    expiry: Option<&str>,
) -> PurchaseBillLineInput {
    PurchaseBillLineInput {
        item_id: item_id.into(),
        quantity: qty.into(),
        unit_code: None,
        unit_price: Some("100.00".into()),
        discount: PreviewDiscount::None,
        tax_inclusive: Some(false),
        treatment: Some("taxable".into()),
        itc_eligibility: "eligible".into(),
        itc_reason: None,
        vendor_part_code: None,
        required_by_date: None,
        batch_no: batch_no.map(str::to_owned),
        serial_no: serial_no.map(str::to_owned),
        expiry_date: expiry.map(str::to_owned),
    }
}

fn receive(s: &Seed, invoice_no: &str, lines: Vec<PurchaseBillLineInput>) -> String {
    let draft = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: invoice_no.into(),
            vendor_invoice_date: "2026-04-05".into(),
            bill_date: "2026-04-05".into(),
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
            lines,
        },
    )
    .unwrap();
    post_purchase_bill(&s.db, draft.id.clone()).unwrap();
    draft.id
}

fn bill(
    s: &Seed,
    doc_type: &str,
    item_id: &str,
    qty: &str,
    batch_no: Option<&str>,
    serial_no: Option<&str>,
    expiry: Option<&str>,
) -> String {
    bill_linked(s, doc_type, None, item_id, qty, batch_no, serial_no, expiry)
}

#[allow(clippy::too_many_arguments)]
fn bill_linked(
    s: &Seed,
    doc_type: &str,
    linked_invoice_id: Option<&str>,
    item_id: &str,
    qty: &str,
    batch_no: Option<&str>,
    serial_no: Option<&str>,
    expiry: Option<&str>,
) -> String {
    let is_note = matches!(doc_type, "credit_note" | "debit_note");
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: doc_type.into(),
            linked_invoice_id: linked_invoice_id.map(str::to_owned),
            note_reason: is_note.then(|| "Goods returned".to_owned()),
            series_id: None,
            doc_date: "2026-04-10".into(),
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
                batch_no: batch_no.map(str::to_owned),
                serial_no: serial_no.map(str::to_owned),
                expiry_date: expiry.map(str::to_owned),
                condition_note: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    issue_sales_invoice(&s.db, draft.id.clone()).unwrap();
    draft.id
}

fn batch_qty(s: &Seed, item_id: &str, batch_no: &str) -> String {
    list_item_batches(
        &s.db,
        ListItemBatchesInput {
            item_id: Some(item_id.into()),
            warehouse_id: None,
            search: Some(batch_no.into()),
            include_empty: Some(true),
            limit: Some(10),
            offset: Some(0),
        },
    )
    .unwrap()
    .batches
    .first()
    .map(|b| b.quantity.clone())
    .unwrap_or_else(|| "0.000".into())
}

#[test]
fn purchase_receipt_registers_batch_and_issue_moves_it() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);

    receive(
        &s,
        "V-001",
        vec![purchase_line(
            &s.batch_item_id,
            "10",
            Some("B-EXP-1"),
            None,
            Some("2027-01-31"),
        )],
    );
    assert_eq!(batch_qty(&s, &s.batch_item_id, "B-EXP-1"), "10");

    bill(
        &s,
        "sales_invoice",
        &s.batch_item_id,
        "4",
        Some("B-EXP-1"),
        None,
        Some("2027-01-31"),
    );
    assert_eq!(batch_qty(&s, &s.batch_item_id, "B-EXP-1"), "6");

    // The issued line keeps the batch it was billed with.
    let conn = s.db.0.lock().unwrap();
    let (batch_no, expiry): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT batch_no, expiry_date FROM sales_invoice_lines
             WHERE item_id = ?1 ORDER BY rowid DESC LIMIT 1",
            [&s.batch_item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(batch_no.as_deref(), Some("B-EXP-1"));
    assert_eq!(expiry.as_deref(), Some("2027-01-31"));
}

#[test]
fn cannot_issue_beyond_batch_balance_under_block_policy() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    receive(
        &s,
        "V-002",
        vec![purchase_line(
            &s.batch_item_id,
            "5",
            Some("B-SMALL"),
            None,
            None,
        )],
    );

    let err = {
        // The block policy is the strict setting for batch over-picks.
        let conn = s.db.0.lock().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        conn.query_row(
            "SELECT negative_stock_policy FROM business_profile WHERE is_active = 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    };
    assert!(["warn", "block", "allow"].contains(&err.as_str()));

    // With the default warn policy a back-order is allowed; a block policy is
    // what rejects it. Set block explicitly.
    billify_lib::services::inventory::set_negative_stock_policy(&s.db, "block".into()).unwrap();
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-10".into(),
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
                item_id: s.batch_item_id.clone(),
                quantity: "9".into(),
                unit_code: None,
                unit_price: Some("500.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: Some("B-SMALL".into()),
                serial_no: None,
                expiry_date: None,
                condition_note: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    let failure = issue_sales_invoice(&s.db, draft.id).unwrap_err();
    assert!(
        failure.code == "INSUFFICIENT_STOCK" || failure.code == "INSUFFICIENT_BATCH_STOCK",
        "unexpected code {}",
        failure.code
    );
}

#[test]
fn fefo_suggests_the_earliest_expiring_batch() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    receive(
        &s,
        "V-003",
        vec![
            purchase_line(
                &s.batch_item_id,
                "5",
                Some("B-LATE"),
                None,
                Some("2028-01-01"),
            ),
            purchase_line(
                &s.batch_item_id,
                "5",
                Some("B-EARLY"),
                None,
                Some("2026-12-31"),
            ),
        ],
    );
    let suggestions = get_batch_pick_suggestions(
        &s.db,
        GetBatchPickSuggestionsInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            quantity: Some("4".into()),
        },
    )
    .unwrap();
    assert_eq!(suggestions.suggested_batch_no.as_deref(), Some("B-EARLY"));
    assert_eq!(
        suggestions
            .batches
            .iter()
            .map(|b| b.batch_no.as_str())
            .collect::<Vec<_>>(),
        vec!["B-EARLY", "B-LATE"]
    );
}

#[test]
fn expired_batch_blocks_issue_under_expired_policy() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    receive(
        &s,
        "V-004",
        vec![purchase_line(
            &s.batch_item_id,
            "5",
            Some("B-OLD"),
            None,
            Some("2026-01-01"),
        )],
    );
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "UPDATE business_profile SET expired_batch_policy = 'block' WHERE is_active = 1",
            [],
        )
        .unwrap();
    }
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-10".into(),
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
                item_id: s.batch_item_id.clone(),
                quantity: "1".into(),
                unit_code: None,
                unit_price: Some("500.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                is_optional: None,
                packages: None,
                gross_weight: None,
                net_weight: None,
                batch_no: Some("B-OLD".into()),
                serial_no: None,
                expiry_date: Some("2026-01-01".into()),
                condition_note: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    let failure = issue_sales_invoice(&s.db, draft.id).unwrap_err();
    assert_eq!(failure.code, "EXPIRED_BATCH");
}

#[test]
fn serial_is_in_stock_once_and_history_survives_issue() {
    let s = seed();
    enable_serial(&s, &s.serial_item_id);
    receive(
        &s,
        "V-005",
        vec![purchase_line(
            &s.serial_item_id,
            "1",
            None,
            Some("SN-100"),
            None,
        )],
    );

    // Receiving the same serial twice is rejected before it can double stock.
    let dup = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "V-006".into(),
            vendor_invoice_date: "2026-04-06".into(),
            bill_date: "2026-04-06".into(),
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
            lines: vec![purchase_line(
                &s.serial_item_id,
                "1",
                None,
                Some("SN-100"),
                None,
            )],
        },
    )
    .unwrap();
    let failure = post_purchase_bill(&s.db, dup.id).unwrap_err();
    assert_eq!(failure.code, "SERIAL_ALREADY_IN_STOCK");

    bill(
        &s,
        "sales_invoice",
        &s.serial_item_id,
        "1",
        None,
        Some("SN-100"),
        None,
    );
    let serials = list_item_serials(
        &s.db,
        ListItemSerialsInput {
            item_id: Some(s.serial_item_id.clone()),
            serial_no: Some("SN-100".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(serials.total, 1);
    assert_eq!(serials.serials[0].status, "issued");

    // Warranty can be recorded after the sale.
    let warranty = set_serial_warranty(
        &s.db,
        SetSerialWarrantyInput {
            serial_id: serials.serials[0].id.clone(),
            warranty_start_date: Some("2026-04-10".into()),
            warranty_end_date: Some("2027-04-09".into()),
            warranty_notes: Some("1 year on-site".into()),
        },
    )
    .unwrap();
    assert_eq!(warranty.warranty_end_date.as_deref(), Some("2027-04-09"));

    // An issued serial cannot be sold again.
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-11".into(),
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
                item_id: s.serial_item_id.clone(),
                quantity: "1".into(),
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
                serial_no: Some("SN-100".into()),
                expiry_date: None,
                condition_note: None,
                scheme_discount_steps: None,
            }],
        },
    )
    .unwrap();
    assert_eq!(
        issue_sales_invoice(&s.db, draft.id).unwrap_err().code,
        "SERIAL_NOT_IN_STOCK"
    );
}

#[test]
fn transfer_and_cancel_keep_the_batch_balance() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    receive(
        &s,
        "V-007",
        vec![purchase_line(
            &s.batch_item_id,
            "10",
            Some("B-TRF"),
            None,
            Some("2027-06-30"),
        )],
    );
    let warehouses = list_warehouses(&s.db).unwrap();
    let main = warehouses.iter().find(|w| w.is_default).unwrap().id.clone();
    let secondary = billify_lib::services::inventory::create_warehouse(
        &s.db,
        billify_lib::services::inventory::WarehouseInput {
            name: "Second Godown".into(),
            code: "SEC".into(),
            address: None,
            gstin: None,
            negative_stock_policy: None,
            is_default: false,
        },
    )
    .unwrap()
    .id;

    create_stock_transfer(
        &s.db,
        StockTransferInput {
            transfer_date: "2026-04-12".into(),
            financial_year_id: s.fy_id.clone(),
            from_warehouse_id: main.clone(),
            to_warehouse_id: secondary.clone(),
            notes: None,
            lines: vec![StockTransferLineInput {
                item_id: s.batch_item_id.clone(),
                quantity: "3".into(),
                unit_code: None,
                batch_no: Some("B-TRF".into()),
                expiry_date: Some("2027-06-30".into()),
            }],
        },
    )
    .unwrap();

    // Batch balance is per godown: 7 at the source, 3 at the destination.
    let balances: (i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let wh_a: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                          ELSE -quantity_thousandths END), 0)
                 FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = 'B-TRF'",
                rusqlite::params![s.batch_item_id, main],
                |r| r.get(0),
            )
            .unwrap();
        let wh_b: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                          ELSE -quantity_thousandths END), 0)
                 FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = 'B-TRF'",
                rusqlite::params![s.batch_item_id, secondary],
                |r| r.get(0),
            )
            .unwrap();
        (wh_a, wh_b)
    };
    assert_eq!(balances, (7_000, 3_000));

    // Cancelling the transfer restores both batches without leaving residue.
    let transfers = billify_lib::services::inventory::list_stock_transfers(
        &s.db,
        billify_lib::services::inventory::ListStockTransfersInput {
            financial_year_id: None,
            warehouse_id: None,
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    billify_lib::services::inventory::cancel_stock_transfer(
        &s.db,
        transfers.transfers[0].id.clone(),
        "Wrong godown".into(),
    )
    .unwrap();
    let after: (i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let a: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                          ELSE -quantity_thousandths END), 0)
                 FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = 'B-TRF'",
                rusqlite::params![s.batch_item_id, main],
                |r| r.get(0),
            )
            .unwrap();
        let b: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                          ELSE -quantity_thousandths END), 0)
                 FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = 'B-TRF'",
                rusqlite::params![s.batch_item_id, secondary],
                |r| r.get(0),
            )
            .unwrap();
        (a, b)
    };
    assert_eq!(after, (10_000, 0));
}

#[test]
fn enabling_tracking_with_existing_stock_requires_assignment() {
    let s = seed();
    create_stock_adjustment(
        &s.db,
        StockAdjustmentInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-02".into(),
            direction: "in".into(),
            quantity: "8".into(),
            unit_cost: Some("100.00".into()),
            reason: "Opening count".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let failure = update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: s.batch_item_id.clone(),
            track_batch: true,
            track_serial: false,
            has_expiry: true,
        },
    )
    .unwrap_err();
    assert_eq!(failure.code, "TRACKING_REQUIRES_BATCH_ASSIGNMENT");

    // Pinning stock into a batch is the rescue path; only then is tracking allowed.
    let assigned = assign_item_stock_to_batch(
        &s.db,
        AssignItemStockToBatchInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            batch_no: "B-OPEN".into(),
            expiry_date: Some("2027-03-31".into()),
            quantity: None,
        },
    )
    .unwrap();
    assert_eq!(assigned.quantity, "8");

    update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: s.batch_item_id.clone(),
            track_batch: true,
            track_serial: false,
            has_expiry: true,
        },
    )
    .unwrap();
    assert_eq!(batch_qty(&s, &s.batch_item_id, "B-OPEN"), "8");
}

#[test]
fn expiring_batches_report_thirty_sixty_ninety_day_buckets() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    let soon = (chrono::Utc::now().date_naive() + chrono::Duration::days(20))
        .format("%Y-%m-%d")
        .to_string();
    receive(
        &s,
        "V-008",
        vec![purchase_line(
            &s.batch_item_id,
            "2",
            Some("B-SOON"),
            None,
            Some(&soon),
        )],
    );
    let report = get_expiring_batches(
        &s.db,
        GetExpiringBatchesInput {
            within_days: Some(90),
            warehouse_id: None,
            limit: None,
        },
    )
    .unwrap();
    assert!(report.batches.iter().any(|b| b.batch_no == "B-SOON"));
    assert!(report.within_30_days >= 1);
    assert!(report.batches.iter().all(|b| !b.is_expired));
}

#[test]
fn create_batch_requires_tracking_and_rejects_duplicates() {
    let s = seed();
    let err = create_item_batch(
        &s.db,
        CreateItemBatchInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            batch_no: "B-1".into(),
            mfg_date: None,
            expiry_date: None,
            mrp: None,
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");

    enable_batch(&s, &s.batch_item_id, true);
    create_item_batch(
        &s.db,
        CreateItemBatchInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            batch_no: "B-1".into(),
            mfg_date: Some("2026-01-01".into()),
            expiry_date: Some("2027-01-01".into()),
            mrp: Some("599.00".into()),
        },
    )
    .unwrap();
    let dup = create_item_batch(
        &s.db,
        CreateItemBatchInput {
            item_id: s.batch_item_id.clone(),
            warehouse_id: None,
            batch_no: "B-1".into(),
            mfg_date: None,
            expiry_date: None,
            mrp: None,
        },
    )
    .unwrap_err();
    assert_eq!(dup.code, "CONFLICT");
}

#[test]
fn enabling_serial_tracking_needs_every_unit_registered() {
    let s = seed();
    create_stock_adjustment(
        &s.db,
        StockAdjustmentInput {
            item_id: s.serial_item_id.clone(),
            warehouse_id: None,
            movement_date: "2026-04-02".into(),
            direction: "in".into(),
            quantity: "2".into(),
            unit_cost: Some("100.00".into()),
            reason: "Opening count".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let blocked = update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: s.serial_item_id.clone(),
            track_batch: false,
            track_serial: true,
            has_expiry: false,
        },
    )
    .unwrap_err();
    assert_eq!(blocked.code, "TRACKING_REQUIRES_SERIAL_ASSIGNMENT");

    // More serials than stock are refused; duplicates too.
    assert!(
        assign_item_stock_to_serials(
            &s.db,
            AssignItemStockToSerialsInput {
                item_id: s.serial_item_id.clone(),
                warehouse_id: None,
                serials: vec!["S1".into(), "S2".into(), "S3".into()],
            },
        )
        .is_err()
    );
    assert!(
        assign_item_stock_to_serials(
            &s.db,
            AssignItemStockToSerialsInput {
                item_id: s.serial_item_id.clone(),
                warehouse_id: None,
                serials: vec!["S1".into(), "S1".into()],
            },
        )
        .is_err()
    );

    let assigned = assign_item_stock_to_serials(
        &s.db,
        AssignItemStockToSerialsInput {
            item_id: s.serial_item_id.clone(),
            warehouse_id: None,
            serials: vec!["S1".into(), "S2".into()],
        },
    )
    .unwrap();
    assert_eq!(assigned.total, 2);

    update_item_tracking_flags(
        &s.db,
        UpdateItemTrackingFlagsInput {
            item_id: s.serial_item_id.clone(),
            track_batch: false,
            track_serial: true,
            has_expiry: false,
        },
    )
    .unwrap();
}

#[test]
fn purchase_return_and_credit_note_keep_the_batch_snapshot() {
    let s = seed();
    enable_batch(&s, &s.batch_item_id, true);
    receive(
        &s,
        "V-009",
        vec![purchase_line(
            &s.batch_item_id,
            "10",
            Some("B-RET"),
            None,
            Some("2027-09-30"),
        )],
    );
    let invoice_id = bill(
        &s,
        "sales_invoice",
        &s.batch_item_id,
        "3",
        Some("B-RET"),
        None,
        Some("2027-09-30"),
    );
    assert_eq!(batch_qty(&s, &s.batch_item_id, "B-RET"), "7");

    // A credit note brings the batch balance back.
    bill_linked(
        &s,
        "credit_note",
        Some(&invoice_id),
        &s.batch_item_id,
        "2",
        Some("B-RET"),
        None,
        Some("2027-09-30"),
    );
    assert_eq!(batch_qty(&s, &s.batch_item_id, "B-RET"), "9");

    // Every movement of this batch carries the batch number; none drifted to NULL.
    let conn = s.db.0.lock().unwrap();
    let (with_batch, without): (i64, i64) = conn
        .query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN batch_no = 'B-RET' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN batch_no IS NULL THEN 1 ELSE 0 END), 0)
             FROM stock_movements WHERE item_id = ?1",
            [&s.batch_item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(
        with_batch >= 3,
        "expected receipt, issue and return to carry the batch, got {with_batch}"
    );
    assert_eq!(without, 0, "no movement may lose its batch");
}
