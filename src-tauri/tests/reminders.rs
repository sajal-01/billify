// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B09: sharing URLs, payment reminders and due-bill notifications.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{OpeningStockInput, set_opening_stock},
        parties::{PartyInput, create_party},
        payments::{PaymentAllocationInput, RecordPaymentInput, record_payment},
        pos::{PosCheckoutInput, PosTenderInput, checkout},
        reminders::{
            DueBillNotificationsInput, MarkRemindedInput, PaymentRemindersInput,
            SetDueSoonSettingInput, SetReminderOptOutInput, get_due_bill_notifications,
            get_due_soon_setting, list_payment_reminders, mark_party_reminded,
            set_due_soon_setting, set_party_reminder_opt_out,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
        sharing::{
            build_mailto_url, build_whatsapp_url, normalize_whatsapp_phone, validate_external_url,
        },
    },
};
use billing_core::gstin::compute_gstin_checksum;

const AS_OF: &str = "2026-05-20";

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

#[allow(clippy::too_many_arguments)]
fn party(s: &Seed, name: &str, phone: Option<&str>, email: Option<&str>) -> String {
    create_party(
        &s.db,
        PartyInput {
            is_prospect: None,
            name: name.into(),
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
            phone: phone.map(str::to_owned),
            email: email.map(str::to_owned),
            credit_days: 0,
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
    .id
}

fn issue_bill(s: &Seed, party_id: &str, doc_date: &str, due_date: &str, key: &str) -> String {
    let input = SalesInvoiceInput {
        doc_type: "sales_invoice".into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: doc_date.into(),
        due_date: Some(due_date.into()),
        financial_year_id: s.fy_id.clone(),
        warehouse_id: None,
        party_id: party_id.into(),
        buyer_type: Some("unregistered".into()),
        supply_type: Some("b2c".into()),
        place_of_supply_state_code: None,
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
        is_reverse_charge: false,
        round_off_enabled: true,
        notes: None,
        idempotency_key: Some(key.into()),
        client_expected_grand_total: None,
        salesman_id: None,
        cost_centre_id: None,
        lines: vec![SalesInvoiceLineInput {
            item_id: s.item_id.clone(),
            quantity: "1".into(),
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
        }],
    };
    let draft = create_sales_draft(&s.db, input).unwrap();
    issue_sales_invoice(&s.db, draft.id.clone()).unwrap();
    draft.id
}

fn reminders(s: &Seed) -> Vec<billify_lib::services::reminders::PaymentReminderDto> {
    list_payment_reminders(
        &s.db,
        PaymentRemindersInput {
            as_of_date: AS_OF.into(),
            include_opted_out: Some(false),
        },
    )
    .unwrap()
}

#[test]
fn overdue_bills_are_bucketed_and_future_bills_are_excluded() {
    let s = seed();
    let p = party(
        &s,
        "Alpha Traders",
        Some("9876543210"),
        Some("alpha@example.com"),
    );
    // Due 2026-05-10 → 10 days overdue (0_30).
    issue_bill(&s, &p, "2026-04-10", "2026-05-10", "a");
    // Due 2026-04-05 → 45 days overdue (31_60). Doc date stays in FY 2026-27.
    issue_bill(&s, &p, "2026-04-01", "2026-04-05", "b");
    // Due 2026-06-01 → not yet due; excluded from the reminder list.
    issue_bill(&s, &p, "2026-05-01", "2026-06-01", "c");

    let list = reminders(&s);
    assert_eq!(list.len(), 2, "only overdue bills are reminders");
    let d10 = list.iter().find(|r| r.days_past_due == 10).unwrap();
    assert_eq!(d10.ageing_bucket, "0_30");
    assert_eq!(d10.party_phone.as_deref(), Some("9876543210"));
    assert_eq!(d10.party_email.as_deref(), Some("alpha@example.com"));
    let d45 = list.iter().find(|r| r.days_past_due == 45).unwrap();
    assert_eq!(d45.ageing_bucket, "31_60");
}

#[test]
fn a_settled_bill_drops_off_the_reminder_list() {
    let s = seed();
    let p = party(&s, "Beta Stores", Some("9876543210"), None);
    let invoice_id = issue_bill(&s, &p, "2026-04-10", "2026-05-10", "settle");
    assert_eq!(reminders(&s).len(), 1);

    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: p,
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-20".into(),
            mode: "cash".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "118.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id,
                cash_amount: "118.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap();

    assert!(reminders(&s).is_empty(), "a settled bill must drop off");
}

#[test]
fn opt_out_and_last_reminded_are_explicit_and_persisted() {
    let s = seed();
    let p = party(&s, "Gamma Supplies", Some("9876543210"), None);
    issue_bill(&s, &p, "2026-04-10", "2026-05-10", "remind");
    assert_eq!(reminders(&s).len(), 1);

    // Only the explicit mark command sets the date; reading the list did not.
    assert!(reminders(&s)[0].last_reminded_on.is_none());
    let settings = mark_party_reminded(
        &s.db,
        MarkRemindedInput {
            party_id: p.clone(),
            reminded_on: "2026-05-20".into(),
        },
    )
    .unwrap();
    assert_eq!(settings.last_reminded_on.as_deref(), Some("2026-05-20"));
    assert_eq!(
        reminders(&s)[0].last_reminded_on.as_deref(),
        Some("2026-05-20")
    );

    // Opting out hides the row; including opted-out brings it back flagged.
    set_party_reminder_opt_out(
        &s.db,
        SetReminderOptOutInput {
            party_id: p.clone(),
            opt_out: true,
        },
    )
    .unwrap();
    assert!(reminders(&s).is_empty());
    let all = list_payment_reminders(
        &s.db,
        PaymentRemindersInput {
            as_of_date: AS_OF.into(),
            include_opted_out: Some(true),
        },
    )
    .unwrap();
    assert_eq!(all.len(), 1);
    assert!(all[0].opt_out);

    // Invalid dates are refused.
    assert!(
        mark_party_reminded(
            &s.db,
            MarkRemindedInput {
                party_id: p,
                reminded_on: "20-05-2026".into(),
            },
        )
        .is_err()
    );
}

#[test]
fn walk_in_sales_are_excluded_from_reminders_and_due_notifications() {
    let s = seed();
    // A walk-in counter sale (unpaid: only a nominal tender) due today.
    checkout(
        &s.db,
        PosCheckoutInput {
            idempotency_key: "walkin".into(),
            doc_date: "2026-05-01".into(),
            financial_year_id: s.fy_id.clone(),
            party_id: None,
            warehouse_id: None,
            series_id: None,
            lines: vec![SalesInvoiceLineInput {
                item_id: s.item_id.clone(),
                quantity: "1".into(),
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
            }],
            tenders: vec![PosTenderInput {
                mode: "cash".into(),
                amount: "1.00".into(),
                reference: None,
            }],
            notes: None,
        },
    )
    .unwrap();

    assert!(reminders(&s).is_empty(), "walk-in is not a reminder party");
    let due = get_due_bill_notifications(
        &s.db,
        DueBillNotificationsInput {
            as_of_date: AS_OF.into(),
            within_days: None,
        },
    )
    .unwrap();
    assert!(due.is_empty(), "walk-in is not a due notification");
}

#[test]
fn due_notifications_use_the_configured_window_and_include_overdue() {
    let s = seed();
    let p = party(&s, "Delta Corp", None, None);
    // Due 2026-05-22: 2 days after AS_OF.
    issue_bill(&s, &p, "2026-05-01", "2026-05-22", "d2");
    // Due 2026-06-10: 21 days after AS_OF.
    issue_bill(&s, &p, "2026-05-01", "2026-06-10", "d21");
    // Overdue by 10 days.
    issue_bill(&s, &p, "2026-04-10", "2026-05-10", "od");

    // Default window: 7 days → the 2-day bill and the overdue bill.
    let due = get_due_bill_notifications(
        &s.db,
        DueBillNotificationsInput {
            as_of_date: AS_OF.into(),
            within_days: None,
        },
    )
    .unwrap();
    assert_eq!(due.len(), 2);
    assert!(due.iter().any(|d| d.days_until_due == 2 && !d.overdue));
    assert!(due.iter().any(|d| d.days_until_due == -10 && d.overdue));
    assert!(!due.iter().any(|d| d.days_until_due == 21));

    // Changing the business setting to 30 days brings the 21-day bill in.
    assert_eq!(get_due_soon_setting(&s.db).unwrap().due_soon_days, 7);
    set_due_soon_setting(&s.db, SetDueSoonSettingInput { due_soon_days: 30 }).unwrap();
    assert_eq!(get_due_soon_setting(&s.db).unwrap().due_soon_days, 30);
    let due30 = get_due_bill_notifications(
        &s.db,
        DueBillNotificationsInput {
            as_of_date: AS_OF.into(),
            within_days: None,
        },
    )
    .unwrap();
    assert_eq!(due30.len(), 3);

    // Out-of-range setting is refused.
    assert!(set_due_soon_setting(&s.db, SetDueSoonSettingInput { due_soon_days: 0 }).is_err());
    assert!(set_due_soon_setting(&s.db, SetDueSoonSettingInput { due_soon_days: 91 }).is_err());
}

#[test]
fn share_urls_are_built_in_rust_and_allowlisted() {
    assert_eq!(
        normalize_whatsapp_phone("+91 98765 43210").as_deref(),
        Some("919876543210")
    );
    let wa = build_whatsapp_url("9876543210", "Invoice INV-1 for ₹118").unwrap();
    assert!(wa.starts_with("https://wa.me/919876543210?text="));
    assert!(validate_external_url(&wa).is_ok());
    let mail = build_mailto_url("a@b.co", "Invoice", "Please pay").unwrap();
    assert!(mail.starts_with("mailto:a@b.co?"));
    assert!(validate_external_url(&mail).is_ok());

    // Dangerous schemes and lookalike hosts are rejected by the allowlist.
    for bad in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "http://wa.me/919876543210",
        "https://wa.me.evil.com/919876543210",
        "https://evil.com/wa.me/919876543210",
    ] {
        assert!(validate_external_url(bad).is_err(), "must reject {bad}");
    }
}
