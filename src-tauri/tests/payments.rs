// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        payments::{
            AgeingQueryInput, ListPaymentsInput, PartyLedgerInput, PaymentAllocationInput,
            RecordPaymentInput, edit_payment_allocations, get_outstanding_ageing, get_party_ledger,
            list_party_open_invoices, list_payments, record_payment, reverse_payment,
            update_cheque_status,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, get_sales_invoice,
            issue_sales_invoice,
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

fn seed_party_and_invoices(db: &Database) -> (String, String, String, String) {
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

    let party = create_party(
        db,
        PartyInput {
            is_prospect: None,
            name: "Apex Buyers".into(),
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
            credit_days: 15,
            credit_limit: "0.00".into(),
            opening_balance: "100.00".into(),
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
            name: "Router X".into(),
            sku: Some("RTR-X".into()),
            hsn_sac_id: Some(hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "70.00".into(),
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

    let make_inv = |doc_date: &str, due_date: &str, qty: &str| {
        let draft = create_sales_draft(
            db,
            SalesInvoiceInput {
                doc_type: "sales_invoice".into(),
                linked_invoice_id: None,
                note_reason: None,
                series_id: None,
                doc_date: doc_date.into(),
                due_date: Some(due_date.into()),
                financial_year_id: fy_id.clone(),
                warehouse_id: None,
                party_id: party.id.clone(),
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
                    item_id: item.id.clone(),
                    quantity: qty.into(),
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: Some("taxable".into()),
                    unit_code: None,
                    scheme_discount_steps: None,
                }],
            },
        )
        .unwrap();
        issue_sales_invoice(db, draft.id).unwrap()
    };

    // Inv1: 590.00 due 2026-04-20; Inv2: 1180.00 due 2026-06-25
    let inv1 = make_inv("2026-04-10", "2026-04-20", "5.000");
    let inv2 = make_inv("2026-06-10", "2026-06-25", "10.000");
    (fy_id, party.id, inv1.id, inv2.id)
}

#[test]
fn receipts_allocations_advances_tds_edits_and_triggers() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, party_id, inv1_id, inv2_id) = seed_party_and_invoices(&database);

    // Reject over-allocation exceeding invoice due
    let over_err = record_payment(
        &database,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: party_id.clone(),
            financial_year_id: fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-15".into(),
            mode: "upi".into(),
            reference: Some("UTR1".into()),
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "700.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: inv1_id.clone(),
                cash_amount: "650.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap_err();
    assert_eq!(over_err.code, "VALIDATION_ERROR");

    // Partial + TDS + discount + unallocated advance on one receipt:
    // Payment amount = 1000.00; Inv1 gets 550 cash + 30 TDS + 10 disc (= 590 full settle!)
    // Remaining unallocated advance = 450.00
    let p1 = record_payment(
        &database,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: party_id.clone(),
            financial_year_id: fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-15".into(),
            mode: "bank".into(),
            reference: Some("NEFT-9988".into()),
            bank_account: Some("HDFC Main".into()),
            cheque_number: None,
            cheque_date: None,
            amount: "1000.00".into(),
            notes: Some("Part settlement + advance".into()),
            idempotency_key: Some("idem-pay-1".into()),
            allocations: vec![PaymentAllocationInput {
                invoice_id: inv1_id.clone(),
                cash_amount: "550.00".into(),
                tds_amount: Some("30.00".into()),
                discount_allowed: Some("10.00".into()),
            }],
        },
    )
    .unwrap();
    assert_eq!(p1.doc_number, "RCPT-0001");
    assert_eq!(p1.allocated_amount, "550.00");
    assert_eq!(p1.unallocated_amount, "450.00");
    assert_eq!(p1.tds_amount, "30.00");
    assert_eq!(p1.discount_allowed, "10.00");

    // The invoice DTO exposes settled cash + TDS + discount and the remainder.
    let inv1_after_receipt = get_sales_invoice(&database, inv1_id.clone()).unwrap();
    assert_eq!(inv1_after_receipt.settled_amount, "590.00");
    assert_eq!(inv1_after_receipt.balance_due, "0.00");
    let inv2_before_advance = get_sales_invoice(&database, inv2_id.clone()).unwrap();
    assert_eq!(inv2_before_advance.settled_amount, "0.00");
    assert_eq!(inv2_before_advance.balance_due, "1180.00");

    // Idempotency returns same payment without duplicate numbering
    let p1_dup = record_payment(
        &database,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: party_id.clone(),
            financial_year_id: fy_id,
            series_id: None,
            payment_date: "2026-06-15".into(),
            mode: "bank".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "1000.00".into(),
            notes: None,
            idempotency_key: Some("idem-pay-1".into()),
            allocations: vec![],
        },
    )
    .unwrap();
    assert_eq!(p1_dup.id, p1.id);

    // Inv1 is settled; only Inv2 (1180.00) remains open
    let open = list_party_open_invoices(&database, party_id.clone(), None).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, inv2_id);
    assert_eq!(open[0].outstanding_amount, "1180.00");

    // Edit allocations to also allocate the 450.00 advance against Inv2
    let edited = edit_payment_allocations(
        &database,
        p1.id.clone(),
        vec![
            PaymentAllocationInput {
                invoice_id: inv1_id,
                cash_amount: "550.00".into(),
                tds_amount: Some("30.00".into()),
                discount_allowed: Some("10.00".into()),
            },
            PaymentAllocationInput {
                invoice_id: inv2_id.clone(),
                cash_amount: "450.00".into(),
                tds_amount: None,
                discount_allowed: None,
            },
        ],
    )
    .unwrap();
    assert_eq!(edited.allocated_amount, "1000.00");
    assert_eq!(edited.unallocated_amount, "0.00");

    let inv2_after_advance = get_sales_invoice(&database, inv2_id.clone()).unwrap();
    assert_eq!(inv2_after_advance.settled_amount, "450.00");
    assert_eq!(inv2_after_advance.balance_due, "730.00");

    let open_after = list_party_open_invoices(&database, party_id.clone(), None).unwrap();
    assert_eq!(open_after[0].outstanding_amount, "730.00");

    // SQLite triggers block hard DELETE and direct amount UPDATE
    {
        let conn = database.0.lock().unwrap();
        assert!(
            conn.execute("DELETE FROM payments WHERE id = ?1", [&p1.id])
                .is_err()
        );
        assert!(
            conn.execute(
                "DELETE FROM payment_allocations WHERE payment_id = ?1",
                [&p1.id]
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE payments SET amount_paise = 500 WHERE id = ?1",
                [&p1.id]
            )
            .is_err()
        );
    }

    // Party ledger reconciles opening (100 Dr) + Inv1 (590) + Inv2 (1180) - Receipt (1000) - Adj (40) = 830.00 Dr
    let ledger = get_party_ledger(
        &database,
        PartyLedgerInput {
            party_id,
            from_date: None,
            to_date: None,
            project_id: None,
        },
    )
    .unwrap();
    assert_eq!(ledger.period_opening_balance, "100.00");
    assert_eq!(ledger.total_debits, "1770.00");
    assert_eq!(ledger.total_credits, "1040.00");
    assert_eq!(ledger.closing_balance, "830.00");
    assert_eq!(ledger.closing_balance_type, "dr");
    assert_eq!(ledger.open_invoices_due, "730.00");
    assert_eq!(ledger.unallocated_advance, "0.00");
}

#[test]
fn sorts_payment_register_by_unallocated_amount_before_pagination() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, party_id, inv1_id, _) = seed_party_and_invoices(&database);
    let record = |amount: &str, allocations| {
        record_payment(
            &database,
            RecordPaymentInput {
                payment_type: "receipt".into(),
                party_id: party_id.clone(),
                financial_year_id: fy_id.clone(),
                series_id: None,
                payment_date: "2026-06-20".into(),
                mode: "cash".into(),
                reference: None,
                bank_account: None,
                cheque_number: None,
                cheque_date: None,
                amount: amount.into(),
                notes: None,
                idempotency_key: None,
                allocations,
            },
        )
        .unwrap()
    };
    let advance = record("50.00", vec![]);
    let allocated = record(
        "100.00",
        vec![PaymentAllocationInput {
            invoice_id: inv1_id,
            cash_amount: "100.00".into(),
            tds_amount: None,
            discount_allowed: None,
        }],
    );
    for (direction, offset, expected_id) in [
        ("asc", 0, &allocated.id),
        ("asc", 1, &advance.id),
        ("desc", 0, &advance.id),
    ] {
        let page = list_payments(
            &database,
            ListPaymentsInput {
                financial_year_id: Some(fy_id.clone()),
                party_id: Some(party_id.clone()),
                payment_type: None,
                mode: None,
                status: None,
                date_from: None,
                date_to: None,
                unallocated_only: None,
                search: None,
                sort_by: Some("unallocated_amount".into()),
                sort_dir: Some(direction.into()),
                limit: Some(1),
                offset: Some(offset),
            },
        )
        .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(&page.items[0].id, expected_id);
    }
}

#[test]
fn reversals_cheques_historical_ageing_and_ledger_slices() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let (fy_id, party_id, inv1_id, _inv2_id) = seed_party_and_invoices(&database);

    // Cheque receipt on 2026-06-20 settling Inv1 (590.00)
    let chq = record_payment(
        &database,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: party_id.clone(),
            financial_year_id: fy_id,
            series_id: None,
            payment_date: "2026-06-20".into(),
            mode: "cheque".into(),
            reference: Some("CHQ-441122".into()),
            bank_account: Some("SBI CC".into()),
            cheque_number: Some("441122".into()),
            cheque_date: Some("2026-06-20".into()),
            amount: "590.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: inv1_id,
                cash_amount: "590.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap();
    assert_eq!(chq.cheque_status.as_deref(), Some("pending"));

    let cleared = update_cheque_status(&database, chq.id.clone(), "cleared".into()).unwrap();
    assert_eq!(cleared.cheque_status.as_deref(), Some("cleared"));

    // Bounce / Reverse cheque on 2026-07-05
    let reversed = reverse_payment(
        &database,
        chq.id,
        "2026-07-05".into(),
        "Cheque returned dishonoured".into(),
        true,
    )
    .unwrap();
    assert_eq!(reversed.status, "reversed");
    assert_eq!(reversed.cheque_status.as_deref(), Some("bounced"));

    // List payments shows both original reversed row and new reversal row (RCPT-0001 and RCPT-0002)
    let list = list_payments(
        &database,
        ListPaymentsInput {
            financial_year_id: None,
            party_id: Some(party_id.clone()),
            payment_type: None,
            mode: None,
            status: None,
            date_from: None,
            date_to: None,
            unallocated_only: None,
            search: None,
            sort_by: Some("payment_date".into()),
            sort_dir: Some("asc".into()),
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(list.total, 2);
    assert!(list.items[1].is_reversal);

    // Historical ageing on 2026-06-30 (after cheque receipt, BEFORE reversal on 2026-07-05):
    // Inv1 was settled as of 2026-06-30 -> only Inv2 (1180.00, 5 days past 2026-06-25 due) in 0-30 bucket!
    let ageing_mid = get_outstanding_ageing(
        &database,
        AgeingQueryInput {
            as_of_date: "2026-06-30".into(),
            party_id: Some(party_id.clone()),
            financial_year_id: None,
        },
    )
    .unwrap();
    assert_eq!(ageing_mid.total_invoiced_outstanding, "1180.00");
    assert_eq!(ageing_mid.days_0_30, "1180.00");

    // Current ageing on 2026-07-26 (AFTER reversal on 2026-07-05):
    // Inv1 due 2026-04-20 is restored -> 97 days past due -> 90+ bucket (590.00)!
    // Inv2 due 2026-06-25 -> 31 days past due -> 31-60 bucket (1180.00)!
    let ageing_now = get_outstanding_ageing(
        &database,
        AgeingQueryInput {
            as_of_date: "2026-07-26".into(),
            party_id: Some(party_id.clone()),
            financial_year_id: None,
        },
    )
    .unwrap();
    assert_eq!(ageing_now.days_31_60, "1180.00");
    assert_eq!(ageing_now.days_90_plus, "590.00");
    assert_eq!(ageing_now.total_invoiced_outstanding, "1770.00");

    // Ledger slice [2026-06-01 .. 2026-07-31] carries opening (100) + Inv1 (590) = 690.00 Dr forward
    let ledger = get_party_ledger(
        &database,
        PartyLedgerInput {
            party_id,
            from_date: Some("2026-06-01".into()),
            to_date: Some("2026-07-31".into()),
            project_id: None,
        },
    )
    .unwrap();
    assert_eq!(ledger.period_opening_balance, "690.00");
    assert_eq!(ledger.closing_balance, "1870.00");
    assert_eq!(ledger.open_invoices_due, "1770.00");
}
