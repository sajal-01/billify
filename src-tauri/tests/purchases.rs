// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        payments::{
            PartyLedgerInput, PaymentAllocationInput, RecordPaymentInput, get_party_ledger,
            list_party_open_purchase_bills, record_payment,
        },
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, cancel_purchase_bill,
            check_vendor_invoice_duplicate, create_purchase_draft, list_purchase_bills,
            post_purchase_bill,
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

fn seed_vendor_and_item(db: &Database) -> (String, String, String, String) {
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

    let reg_vendor = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Mahalaxmi Suppliers".into(),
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

    let unreg_vendor = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Local Transport Co".into(),
            party_type: "vendor".into(),
            gstin: None,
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

    let hsn_id = search_hsn_sac(db, Some("8471".into()), None).unwrap()[0]
        .id
        .clone();
    // 100.00 + 18% GST = 118.00 per unit
    let item = create_item(
        db,
        ItemInput {
            name: "Raw PCB Board".into(),
            sku: Some("PCB-1".into()),
            hsn_sac_id: Some(hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "150.00".into(),
            purchase_price: "100.00".into(),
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

    (fy_id, reg_vendor.id, unreg_vendor.id, item.id)
}

#[test]
fn purchase_bills_itc_uniqueness_returns_rcm_and_vendor_payments() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, reg_vendor_id, unreg_vendor_id, item_id) = seed_vendor_and_item(&database);

    // 1. Blocked 17(5) line without reason fails validation
    let bad_itc = create_purchase_draft(
        &database,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "SUP-001".into(),
            vendor_invoice_date: "2026-06-10".into(),
            bill_date: "2026-06-12".into(),
            due_date: Some("2026-07-12".into()),
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: reg_vendor_id.clone(),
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
                item_id: item_id.clone(),
                quantity: "2.000".into(),
                unit_price: None,
                discount: PreviewDiscount::None,
                tax_inclusive: None,
                treatment: Some("taxable".into()),
                itc_eligibility: "blocked_17_5".into(),
                itc_reason: None,
                unit_code: None,
                batch_no: None,
                serial_no: None,
                expiry_date: None,
            }],
        },
    )
    .unwrap_err();
    assert_eq!(bad_itc.code, "VALIDATION_ERROR");

    // 2. Mixed ITC lines: line 1 eligible (10 * 100 = 1000 + 180 tax), line 2 blocked 17(5) (5 * 100 = 500 + 90 tax)
    let draft = create_purchase_draft(
        &database,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "SUP-2026-01".into(),
            vendor_invoice_date: "2026-06-10".into(),
            bill_date: "2026-06-12".into(),
            due_date: Some("2026-07-12".into()),
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: reg_vendor_id.clone(),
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
                    item_id: item_id.clone(),
                    quantity: "10.000".into(),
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
                PurchaseBillLineInput {
                    vendor_part_code: None,
                    required_by_date: None,
                    item_id: item_id.clone(),
                    quantity: "5.000".into(),
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: Some("taxable".into()),
                    itc_eligibility: "blocked_17_5".into(),
                    itc_reason: Some("Office pantry / employee welfare".into()),
                    unit_code: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                },
            ],
        },
    )
    .unwrap();
    assert_eq!(draft.eligible_itc, "180.00");
    assert_eq!(draft.blocked_itc_17_5, "90.00");
    assert_eq!(draft.vendor_payable, "1770.00");

    // Duplicate vendor invoice no for same vendor+FY rejected
    assert!(
        check_vendor_invoice_duplicate(
            &database,
            reg_vendor_id.clone(),
            fy_id.clone(),
            "sup-2026-01".into(),
            "purchase_bill".into(),
            None,
        )
        .unwrap()
    );

    let posted = post_purchase_bill(&database, draft.id.clone()).unwrap();
    assert_eq!(posted.status, "posted");
    assert_eq!(posted.doc_number.as_deref(), Some("PINV-0001"));

    // 3. Purchase return for 2 units (200 taxable + 36 GST = 236 payable reduction)
    let ret_draft = create_purchase_draft(
        &database,
        PurchaseBillInput {
            doc_type: "purchase_return".into(),
            linked_bill_id: Some(posted.id.clone()),
            return_reason: Some("Damaged boards returned".into()),
            series_id: None,
            vendor_invoice_no: "DN-SUP-01".into(),
            vendor_invoice_date: "2026-06-15".into(),
            bill_date: "2026-06-15".into(),
            due_date: None,
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: reg_vendor_id.clone(),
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
                item_id: item_id.clone(),
                quantity: "2.000".into(),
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
            }],
        },
    )
    .unwrap();
    let ret_posted = post_purchase_bill(&database, ret_draft.id).unwrap();
    assert_eq!(ret_posted.vendor_payable, "236.00");

    // Net open payable on posted bill = 1770 - 236 = 1534.00
    let open_bills =
        list_party_open_purchase_bills(&database, reg_vendor_id.clone(), None).unwrap();
    assert_eq!(open_bills.len(), 1);
    assert_eq!(open_bills[0].outstanding_amount, "1534.00");

    // 4. Outgoing vendor payment allocated directly to posted purchase bill
    let pay = record_payment(
        &database,
        RecordPaymentInput {
            payment_type: "payment".into(),
            party_id: reg_vendor_id.clone(),
            financial_year_id: fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-20".into(),
            mode: "bank".into(),
            reference: Some("NEFT-VND-1".into()),
            bank_account: Some("HDFC Main".into()),
            cheque_number: None,
            cheque_date: None,
            amount: "1000.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: posted.id.clone(),
                cash_amount: "950.00".into(),
                tds_amount: Some("50.00".into()),
                discount_allowed: None,
            }],
        },
    )
    .unwrap();
    assert_eq!(pay.doc_number, "PAY-0001");
    assert_eq!(pay.unallocated_amount, "50.00");

    // Cancelling bill with active payment allocation must fail
    let cancel_err = cancel_purchase_bill(&database, posted.id, "Mistake".into()).unwrap_err();
    assert_eq!(cancel_err.code, "CONFLICT");

    // Vendor ledger: -1770 (bill) + 236 (return) + 1000 (payment) + 50 (TDS) = -484 (484.00 CR)
    // Open bills due = 1534 - 1000 = 534.00
    let ledger = get_party_ledger(
        &database,
        PartyLedgerInput {
            party_id: reg_vendor_id,
            from_date: None,
            to_date: None,
            project_id: None,
        },
    )
    .unwrap();
    assert_eq!(ledger.closing_balance, "484.00");
    assert_eq!(ledger.closing_balance_type, "cr");
    assert_eq!(ledger.open_bills_due, "534.00");

    // 5. Reverse-charge purchase from unregistered vendor: self-assessed tax = 180, vendor_payable = 1000.00 (ex-tax!)
    let rcm_draft = create_purchase_draft(
        &database,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "RCM-01".into(),
            vendor_invoice_date: "2026-06-22".into(),
            bill_date: "2026-06-22".into(),
            due_date: None,
            financial_year_id: fy_id,
            warehouse_id: None,
            vendor_id: unreg_vendor_id,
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
                item_id,
                quantity: "10.000".into(),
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
            }],
        },
    )
    .unwrap();
    let rcm_posted = post_purchase_bill(&database, rcm_draft.id).unwrap();
    assert_eq!(rcm_posted.total_tax, "180.00");
    assert_eq!(rcm_posted.eligible_itc, "180.00");
    assert_eq!(rcm_posted.vendor_payable, "1000.00");

    let list = list_purchase_bills(
        &database,
        billify_lib::services::purchases::ListPurchaseBillsInput {
            financial_year_id: None,
            doc_type: None,
            status: None,
            vendor_id: None,
            date_from: None,
            date_to: None,
            search: None,
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(list.total, 3);

    for (direction, offset, expected) in [("asc", 1, "1000.00"), ("desc", 0, "1770.00")] {
        let page = list_purchase_bills(
            &database,
            billify_lib::services::purchases::ListPurchaseBillsInput {
                financial_year_id: None,
                doc_type: None,
                status: None,
                vendor_id: None,
                date_from: None,
                date_to: None,
                search: None,
                sort_by: Some("vendor_payable".into()),
                sort_dir: Some(direction.into()),
                limit: Some(1),
                offset: Some(offset),
            },
        )
        .unwrap();
        assert_eq!(page.items[0].vendor_payable, expected);
    }
}

#[test]
fn purchase_order_issues_without_stock_or_gl_and_converts_to_purchase_bill() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("po.sqlite")).unwrap();
    let (fy_id, reg_vendor_id, _, item_id) = seed_vendor_and_item(&database);

    use billify_lib::services::invoice_templates::{
        LayoutDefaultOwner, LayoutDocument, LayoutId, get_document_layout, set_layout_default,
    };
    set_layout_default(
        &database,
        LayoutDefaultOwner::Party(reg_vendor_id.clone()),
        Some(LayoutId::PurchaseOrder),
    )
    .unwrap();
    let po_draft = create_purchase_draft(
        &database,
        PurchaseBillInput {
            doc_type: "purchase_order".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: String::new(),
            vendor_invoice_date: String::new(),
            bill_date: "2026-07-01".into(),
            due_date: Some("2026-07-15".into()),
            financial_year_id: fy_id.clone(),
            warehouse_id: None,
            vendor_id: reg_vendor_id,
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: Some("Deliver to warehouse".into()),
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                vendor_part_code: None,
                required_by_date: None,
                item_id,
                quantity: "5.000".into(),
                unit_price: Some("200.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: None,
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
    assert_eq!(
        get_document_layout(&database, LayoutDocument::Purchase(po_draft.id.clone())).unwrap(),
        Some(LayoutId::PurchaseOrder)
    );
    let posted_po = post_purchase_bill(&database, po_draft.id).unwrap();
    assert_eq!(posted_po.doc_type, "purchase_order");
    assert_eq!(posted_po.doc_number.as_deref(), Some("PO-0001"));

    {
        let conn = database.0.lock().unwrap();
        let mov_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE source_doc_id = ?1",
                [&posted_po.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            mov_count, 0,
            "purchase_order must not create stock movements"
        );

        let je_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM journal_entries WHERE source_doc_id = ?1",
                [&posted_po.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            je_count, 0,
            "purchase_order must not create journal entries"
        );
    }

    let converted = billify_lib::services::purchases::duplicate_purchase_as_doc_type(
        &database,
        posted_po.id,
        Some("purchase_bill".into()),
        "2026-07-02".into(),
        fy_id,
    )
    .unwrap();
    assert_eq!(converted.doc_type, "purchase_bill");
    assert_eq!(converted.status, "draft");
}
