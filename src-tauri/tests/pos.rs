// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B08: POS counter billing.
//!
//! The counter reuses the ordinary issue path, so these tests prove the
//! properties the prompt asks for rather than a second billing engine:
//! one atomic commit, split tenders as real receipts, idempotency, the
//! walk-in exclusions, and held carts that never touch stock or numbering.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{OpeningStockInput, set_opening_stock},
        parties::{PartyInput, create_party},
        payments::{
            AgeingQueryInput, ListPaymentsInput, RecordPaymentInput, get_outstanding_ageing,
            list_payments, record_payment,
        },
        pos::{
            HoldCartInput, PosCheckoutInput, PosTenderInput, WALKIN_PARTY_ID, checkout, hold_cart,
            list_held_carts, upi_qr,
        },
        pricing::{CreditCheckInput, get_credit_check},
        sales::{SalesInvoiceLineInput, get_sales_invoice},
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;
use rusqlite::OptionalExtension;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

struct Seed {
    db: Database,
    _dir: tempfile::TempDir,
    fy_id: String,
    item_id: String,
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
            bank_name: Some("HDFC".into()),
            bank_account_no: None,
            bank_ifsc: None,
            bank_branch: None,
            bank_upi_id: Some("tectune@hdfcbank".into()),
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

    let hsn = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();
    let item_id = create_item(
        &db,
        ItemInput {
            name: "Widget".into(),
            sku: Some("WDG-1".into()),
            hsn_sac_id: Some(hsn),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "60.00".into(),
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
    .id;
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "1000".into(),
            unit_cost: Some("60.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    Seed {
        db,
        _dir: dir,
        fy_id,
        item_id,
    }
}

fn line(item_id: &str, qty: &str) -> SalesInvoiceLineInput {
    SalesInvoiceLineInput {
        item_id: item_id.to_owned(),
        quantity: qty.into(),
        unit_code: None,
        unit_price: None,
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
    }
}

fn tender(mode: &str, amount: &str) -> PosTenderInput {
    PosTenderInput {
        mode: mode.into(),
        amount: amount.into(),
        reference: None,
    }
}

fn checkout_input(
    s: &Seed,
    key: &str,
    qty: &str,
    tenders: Vec<PosTenderInput>,
) -> PosCheckoutInput {
    PosCheckoutInput {
        idempotency_key: key.into(),
        doc_date: "2026-05-20".into(),
        financial_year_id: s.fy_id.clone(),
        party_id: None,
        warehouse_id: None,
        series_id: None,
        lines: vec![line(&s.item_id, qty)],
        tenders,
        notes: None,
    }
}

fn count(db: &Database, sql: &str) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

// ---------------------------------------------------------------------------
// Checkout
// ---------------------------------------------------------------------------

#[test]
fn a_single_cash_tender_issues_the_bill_and_records_one_receipt() {
    let s = seed();
    // 1 × 100.00 + 18% intra-state tax = 118.00.
    let result = checkout(
        &s.db,
        checkout_input(&s, "key-1", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();

    assert_eq!(result.invoice.status, "issued");
    assert_eq!(result.grand_total, "118.00");
    assert_eq!(result.tendered, "118.00");
    assert_eq!(result.change_due, "0.00");
    assert_eq!(result.credit_due, "0.00");
    assert!(result.is_walkin, "an unnamed counter sale is walk-in");
    assert_eq!(result.invoice.party_id, WALKIN_PARTY_ID);
    assert_eq!(result.invoice.buyer_type, "unregistered");
    assert_eq!(result.tenders.len(), 1);
    assert_eq!(result.tenders[0].mode, "cash");

    // The receipt is a real row in the ordinary payments register.
    let payments = list_payments(
        &s.db,
        ListPaymentsInput {
            financial_year_id: Some(s.fy_id.clone()),
            party_id: Some(WALKIN_PARTY_ID.into()),
            payment_type: None,
            mode: None,
            status: None,
            date_from: None,
            date_to: None,
            unallocated_only: None,
            search: None,
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(payments.total, 1);
    assert_eq!(payments.items[0].amount, "118.00");

    // Stock moved exactly once, through the normal issue hook.
    let on_hand: i64 = {
        let conn = s.db.0.lock().unwrap();
        conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN quantity_thousandths
                                      ELSE -quantity_thousandths END), 0)
             FROM stock_movements WHERE item_id = ?1",
            [&s.item_id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(on_hand, 999_000, "1000 - 1 in thousandths");
}

#[test]
fn split_tender_writes_each_mode_as_its_own_receipt_and_shows_change() {
    let s = seed();
    let result = checkout(
        &s.db,
        checkout_input(
            &s,
            "split-1",
            "1",
            // Tender more than the bill: 100 cash + 50 UPI = 150 on a 118 bill.
            vec![tender("cash", "100.00"), tender("upi", "50.00")],
        ),
    )
    .unwrap();

    assert_eq!(result.grand_total, "118.00");
    assert_eq!(result.tendered, "150.00");
    assert_eq!(result.change_due, "32.00");
    assert_eq!(result.credit_due, "0.00");
    assert_eq!(result.tenders.len(), 2, "one receipt per mode");
    assert_eq!(result.tenders[0].mode, "cash");
    assert_eq!(result.tenders[1].mode, "upi");

    // Both payments exist and together allocate no more than the bill total.
    let (paid, allocated): (i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let paid = conn
            .query_row(
                "SELECT COALESCE(SUM(amount_paise), 0) FROM payments
                 WHERE party_id = ?1 AND payment_type = 'receipt'",
                [WALKIN_PARTY_ID],
                |r| r.get(0),
            )
            .unwrap();
        let allocated = conn
            .query_row(
                "SELECT COALESCE(SUM(amount_paise), 0) FROM payment_allocations
                 WHERE payment_id IN (SELECT id FROM payments WHERE party_id = ?1)",
                [WALKIN_PARTY_ID],
                |r| r.get(0),
            )
            .unwrap();
        (paid, allocated)
    };
    assert_eq!(paid, 15_000, "receipts record what was handed over");
    assert_eq!(allocated, 11_800, "the bill is settled, never over-settled");
}

#[test]
fn a_repeated_idempotency_key_bills_once() {
    let s = seed();
    let first = checkout(
        &s.db,
        checkout_input(&s, "same-key", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();
    let second = checkout(
        &s.db,
        checkout_input(&s, "same-key", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();

    assert_eq!(first.invoice.id, second.invoice.id, "same bill is returned");
    assert_eq!(
        count(&s.db, "SELECT COUNT(*) FROM sales_invoices"),
        1,
        "no second bill"
    );
    assert_eq!(
        count(&s.db, "SELECT COUNT(*) FROM payments"),
        1,
        "no second receipt"
    );
}

#[test]
fn a_failing_tender_rolls_the_whole_sale_back() {
    let s = seed();
    // An unknown mode fails after the draft and issue have been attempted,
    // which is exactly the case that must not leave a half-sale behind.
    let error = checkout(
        &s.db,
        checkout_input(&s, "bad-1", "1", vec![tender("bitcoin", "118.00")]),
    )
    .unwrap_err();
    assert_eq!(error.code, "VALIDATION_ERROR");

    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM sales_invoices"), 0);
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM payments"), 0);
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM pos_checkouts"), 0);
    // The number was never consumed by a rolled-back sale.
    let next: i64 = {
        let conn = s.db.0.lock().unwrap();
        conn.query_row(
            "SELECT next_number FROM document_series WHERE doc_type = 'sales_invoice'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(next, 1);
}

#[test]
fn a_zero_tender_is_refused() {
    let s = seed();
    let error = checkout(
        &s.db,
        checkout_input(&s, "zero-1", "1", vec![tender("cash", "0")]),
    )
    .unwrap_err();
    assert_eq!(error.code, "VALIDATION_ERROR");
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM sales_invoices"), 0);
}

// ---------------------------------------------------------------------------
// Walk-in rules
// ---------------------------------------------------------------------------

#[test]
fn a_walkin_sale_cannot_be_on_credit() {
    let s = seed();
    let error = checkout(
        &s.db,
        checkout_input(&s, "credit-1", "1", vec![tender("credit", "118.00")]),
    )
    .unwrap_err();
    assert_eq!(error.code, "VALIDATION_ERROR");
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM sales_invoices"), 0);
}

#[test]
fn the_cashier_can_switch_a_walkin_sale_to_a_named_party() {
    let s = seed();
    let party = create_party(
        &s.db,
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
            billing_pincode: None,
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone: None,
            email: None,
            credit_days: 30,
            credit_limit: "0.00".into(),
            price_list_id: None,
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party
    .id;

    let mut input = checkout_input(&s, "named-1", "1", vec![tender("cash", "118.00")]);
    input.party_id = Some(party.clone());
    let result = checkout(&s.db, input).unwrap();

    assert!(!result.is_walkin);
    assert_eq!(result.invoice.party_id, party);
    assert_eq!(
        result.invoice.buyer_type, "registered",
        "a named, registered buyer is a B2B sale"
    );
}

#[test]
fn the_walkin_party_is_excluded_from_credit_checks_and_ageing() {
    let s = seed();
    let bill = checkout(
        &s.db,
        checkout_input(&s, "walkin-1", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();

    // A credit check on the walk-in party never blocks, whatever its balance.
    let check = get_credit_check(
        &s.db,
        CreditCheckInput {
            party_id: WALKIN_PARTY_ID.into(),
            document_total: "999999.00".into(),
        },
    )
    .unwrap();
    assert!(!check.exceeded, "the walk-in party is never credit-blocked");
    assert_eq!(check.overdue_invoices, 0);

    // Ageing does not list the walk-in party even though it has an issued bill.
    let ageing = get_outstanding_ageing(
        &s.db,
        AgeingQueryInput {
            as_of_date: "2026-05-20".into(),
            party_id: None,
            financial_year_id: None,
        },
    )
    .unwrap();
    assert!(
        ageing.parties.iter().all(|p| p.party_id != WALKIN_PARTY_ID),
        "walk-in must not appear in ageing"
    );
    assert!(!bill.invoice.id.is_empty());
}

// ---------------------------------------------------------------------------
// Outstanding calculation
// ---------------------------------------------------------------------------

#[test]
fn a_receipt_reduces_the_party_outstanding() {
    // Guards the walk-in exclusion from the other side: for a real party, a
    // posted receipt must actually reduce what is owed.
    let s = seed();
    let party = create_party(
        &s.db,
        PartyInput {
            is_prospect: None,
            name: "Beta Stores".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "CCPFU0939F")),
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
            credit_days: 30,
            credit_limit: "1000.00".into(),
            price_list_id: None,
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party
    .id;

    let mut input = checkout_input(&s, "named-outstanding", "1", vec![tender("cash", "118.00")]);
    input.party_id = Some(party.clone());
    // Pay nothing now: this creates a credit bill we can then settle.
    input.tenders = vec![tender("cash", "1.00")];
    let bill = checkout(&s.db, input).unwrap();
    let invoice_number = bill.invoice.doc_number.clone().unwrap();

    let before = get_credit_check(
        &s.db,
        CreditCheckInput {
            party_id: party.clone(),
            document_total: "0.00".into(),
        },
    )
    .unwrap();
    assert_eq!(before.outstanding, "117.00", "118 billed, 1 received");

    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: party.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-20".into(),
            mode: "cash".into(),
            reference: Some(format!("Settlement of {invoice_number}")),
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "117.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![billify_lib::services::payments::PaymentAllocationInput {
                invoice_id: bill.invoice.id.clone(),
                cash_amount: "117.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap();

    let after = get_credit_check(
        &s.db,
        CreditCheckInput {
            party_id: party,
            document_total: "0.00".into(),
        },
    )
    .unwrap();
    assert_eq!(
        after.outstanding, "0.00",
        "a receipt must reduce outstanding"
    );
}

// ---------------------------------------------------------------------------
// Held carts
// ---------------------------------------------------------------------------

#[test]
fn holding_a_cart_creates_no_invoice_and_no_stock_movement() {
    let s = seed();
    let held = hold_cart(
        &s.db,
        HoldCartInput {
            label: "Counter 1".into(),
            party_id: None,
            item_count: 2,
            running_total: "236.00".into(),
            cart_json: r#"[{"item_id":"x","quantity":"2"}]"#.into(),
        },
    )
    .unwrap();

    assert_eq!(held.label, "Counter 1");
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM sales_invoices"), 0);
    assert_eq!(count(&s.db, "SELECT COUNT(*) FROM stock_movements"), 1);
    // The only movement is the opening stock, not a sale.
    assert_eq!(list_held_carts(&s.db).unwrap().len(), 1);
}

#[test]
fn a_held_cart_rejects_an_empty_name_or_bad_total() {
    let s = seed();
    assert!(
        hold_cart(
            &s.db,
            HoldCartInput {
                label: "  ".into(),
                party_id: None,
                item_count: 1,
                running_total: "10.00".into(),
                cart_json: "[]".into(),
            },
        )
        .is_err()
    );
    assert!(
        hold_cart(
            &s.db,
            HoldCartInput {
                label: "Cart".into(),
                party_id: None,
                item_count: 1,
                running_total: "not-money".into(),
                cart_json: "[]".into(),
            },
        )
        .is_err()
    );
}

// ---------------------------------------------------------------------------
// UPI
// ---------------------------------------------------------------------------

#[test]
fn the_upi_qr_reads_the_exact_amount_and_writes_nothing() {
    let s = seed();
    let bill = checkout(
        &s.db,
        checkout_input(&s, "upi-1", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();
    let payments_before = count(&s.db, "SELECT COUNT(*) FROM payments");

    let qr = upi_qr(&s.db, bill.invoice.id.clone()).unwrap();
    assert_eq!(qr.upi_id, "tectune@hdfcbank");
    assert_eq!(qr.amount, "118.00");
    assert_eq!(qr.doc_number, bill.invoice.doc_number);

    // Rendering the QR must never record a payment; only a confirmed tender does.
    assert_eq!(
        count(&s.db, "SELECT COUNT(*) FROM payments"),
        payments_before,
        "asking for the QR creates no receipt"
    );
}

#[test]
fn the_upi_qr_requires_a_configured_upi_id() {
    let s = seed();
    let bill = checkout(
        &s.db,
        checkout_input(&s, "upi-2", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute("UPDATE business_profile SET bank_upi_id = NULL", [])
            .unwrap();
    }
    assert!(upi_qr(&s.db, bill.invoice.id.clone()).is_err());
}

#[test]
fn an_issued_pos_bill_stays_immutable() {
    // The ordinary immutability triggers must still hold for a counter sale.
    let s = seed();
    let bill = checkout(
        &s.db,
        checkout_input(&s, "immutable-1", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();
    let conn = s.db.0.lock().unwrap();
    let tamper = conn.execute(
        "UPDATE sales_invoices SET grand_total_paise = 1 WHERE id = ?1",
        [&bill.invoice.id],
    );
    assert!(tamper.is_err(), "an issued bill must not be editable");
    drop(conn);

    // And the row really is the issued document the caller saw.
    let fetched = get_sales_invoice(&s.db, bill.invoice.id).unwrap();
    assert_eq!(fetched.status, "issued");
    assert_eq!(fetched.grand_total, "118.00");
}

#[test]
fn pos_checkouts_and_tenders_cannot_be_hard_deleted() {
    let s = seed();
    let bill = checkout(
        &s.db,
        checkout_input(&s, "nodelete-1", "1", vec![tender("cash", "118.00")]),
    )
    .unwrap();
    let conn = s.db.0.lock().unwrap();
    let checkout_id: String = conn
        .query_row(
            "SELECT id FROM pos_checkouts WHERE invoice_id = ?1",
            [&bill.invoice.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        conn.execute(
            "DELETE FROM pos_tenders WHERE checkout_id = ?1",
            [&checkout_id]
        )
        .is_err()
    );
    assert!(
        conn.execute("DELETE FROM pos_checkouts WHERE id = ?1", [&checkout_id])
            .is_err()
    );
    let still_there: Option<String> = conn
        .query_row(
            "SELECT id FROM pos_checkouts WHERE id = ?1",
            [&checkout_id],
            |r| r.get(0),
        )
        .optional()
        .unwrap();
    assert_eq!(still_there, Some(checkout_id));
}
