// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B07: price lists, schemes, compound discounts and credit controls.
//!
//! The precedence must be exact and date-filtered, a typed price must always
//! win, and an existing single-discount invoice must calculate identically.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        pricing::{
            AssignPartyPriceListInput, CreditCheckInput, PriceListInput, PriceListSlabInput,
            ResolvePricesInput, ResolvePricesLine, SchemeInput, SetPartyItemPriceInput,
            SetPriceListSlabsInput, assign_party_price_list, create_price_list, create_scheme,
            get_credit_check, resolve_prices, set_party_item_price, set_price_list_slabs,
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

struct Seed {
    db: Database,
    _dir: tempfile::TempDir,
    fy_id: String,
    party_id: String,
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

    let party = create_party(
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
            price_list_id: None,
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;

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
            category: Some("Hardware".into()),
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

    Seed {
        db,
        _dir: dir,
        fy_id,
        party_id: party.id,
        item_id,
    }
}

fn resolve(s: &Seed, qty: &str, date: &str) -> billify_lib::services::pricing::ResolvePriceResult {
    resolve_prices(
        &s.db,
        ResolvePricesInput {
            party_id: Some(s.party_id.clone()),
            doc_date: date.into(),
            lines: vec![ResolvePricesLine {
                item_id: s.item_id.clone(),
                quantity: qty.into(),
                unit_code: None,
            }],
        },
    )
    .unwrap()
    .lines
    .remove(0)
}

fn draft(
    s: &Seed,
    unit_price: Option<&str>,
    discount: PreviewDiscount,
    scheme_steps: Option<Vec<billify_lib::services::sales::DiscountStepInput>>,
) -> String {
    create_sales_draft(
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
            party_id: s.party_id.clone(),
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
                item_id: s.item_id.clone(),
                quantity: "1".into(),
                unit_code: None,
                unit_price: unit_price.map(str::to_owned),
                discount,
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
                scheme_discount_steps: scheme_steps,
            }],
        },
    )
    .unwrap()
    .id
}

fn base_list(s: &Seed, name: &str, default: bool) -> String {
    create_price_list(
        &s.db,
        PriceListInput {
            name: name.into(),
            description: None,
            effective_from: "2026-04-01".into(),
            effective_to: Some("2027-03-31".into()),
            is_default: default,
        },
    )
    .unwrap()
    .id
}

#[test]
fn resolution_follows_precedence_and_falls_back_to_the_item_price() {
    let s = seed();

    // 5. Item price.
    let item_only = resolve(&s, "1", "2026-05-01");
    assert_eq!(item_only.unit_price, "100.00");
    assert_eq!(item_only.price_source, "item_price");

    // 4. Default price list, quantity slabs.
    let list = base_list(&s, "Wholesale", true);
    set_price_list_slabs(
        &s.db,
        SetPriceListSlabsInput {
            price_list_id: list.clone(),
            slabs: vec![
                PriceListSlabInput {
                    item_id: s.item_id.clone(),
                    min_quantity: "1".into(),
                    price: "90.00".into(),
                },
                PriceListSlabInput {
                    item_id: s.item_id.clone(),
                    min_quantity: "10".into(),
                    price: "80.00".into(),
                },
            ],
        },
    )
    .unwrap();
    let default_one = resolve(&s, "1", "2026-05-01");
    assert_eq!(default_one.unit_price, "90.00");
    assert_eq!(default_one.price_source, "default_price_list");
    let default_ten = resolve(&s, "10", "2026-05-01");
    assert_eq!(default_ten.unit_price, "80.00");
    // Below a slab's minimum does not qualify for it.
    let default_nine = resolve(&s, "9", "2026-05-01");
    assert_eq!(default_nine.unit_price, "90.00");

    // 3. The party's own list outranks the default one.
    let party_list = base_list(&s, "Alpha special", false);
    set_price_list_slabs(
        &s.db,
        SetPriceListSlabsInput {
            price_list_id: party_list.clone(),
            slabs: vec![PriceListSlabInput {
                item_id: s.item_id.clone(),
                min_quantity: "1".into(),
                price: "75.00".into(),
            }],
        },
    )
    .unwrap();
    assign_party_price_list(
        &s.db,
        AssignPartyPriceListInput {
            party_id: s.party_id.clone(),
            price_list_id: Some(party_list),
        },
    )
    .unwrap();
    let assigned = resolve(&s, "1", "2026-05-01");
    assert_eq!(assigned.unit_price, "75.00");
    assert_eq!(assigned.price_source, "party_price_list");

    // 2. A party-item special price outranks both lists.
    set_party_item_price(
        &s.db,
        SetPartyItemPriceInput {
            party_id: s.party_id.clone(),
            item_id: s.item_id.clone(),
            price: "70.00".into(),
            effective_from: "2026-04-01".into(),
            effective_to: None,
        },
    )
    .unwrap();
    let special = resolve(&s, "1", "2026-05-01");
    assert_eq!(special.unit_price, "70.00");
    assert_eq!(special.price_source, "party_item_price");
}

#[test]
fn effective_dates_bound_every_price_rule() {
    let s = seed();
    // A list that only starts in June must not price an April document.
    create_price_list(
        &s.db,
        PriceListInput {
            name: "June only".into(),
            description: None,
            effective_from: "2026-06-01".into(),
            effective_to: None,
            is_default: true,
        },
    )
    .unwrap();
    let april = resolve(&s, "1", "2026-05-31");
    assert_eq!(april.price_source, "item_price");
    let june = resolve(&s, "1", "2026-06-01");
    // The list exists but has no slab for this item; the item price still wins.
    assert_eq!(june.price_source, "item_price");
}

#[test]
fn a_typed_price_beats_every_resolved_price() {
    let s = seed();
    create_price_list(
        &s.db,
        PriceListInput {
            name: "Default".into(),
            description: None,
            effective_from: "2026-04-01".into(),
            effective_to: None,
            is_default: true,
        },
    )
    .unwrap();
    // Even with a default list present, the typed 123.45 is what is charged.
    let id = draft(&s, Some("123.45"), PreviewDiscount::None, None);
    let doc = get_sales_invoice(&s.db, id).unwrap();
    assert_eq!(doc.lines[0].unit_price, "123.45");
    assert_eq!(doc.lines[0].price_source.as_deref(), Some("manual"));
}

#[test]
fn an_existing_single_discount_invoice_calculates_identically() {
    let s = seed();
    let id = draft(&s, Some("100.00"), PreviewDiscount::PercentBps(1000), None);
    let doc = get_sales_invoice(&s.db, id).unwrap();
    // 1 × 100.00 = 100.00 gross, 10% off = 90.00 taxable, 18% GST = 16.20.
    assert_eq!(doc.lines[0].gross, "100.00");
    assert_eq!(doc.lines[0].discount_amount, "10.00");
    assert_eq!(doc.lines[0].taxable_value, "90.00");
    assert_eq!(doc.lines[0].total_tax, "16.20");
    assert_eq!(doc.lines[0].discount_detail.len(), 1);
}

#[test]
fn compound_discount_from_the_editor_is_stored_and_replayed() {
    let s = seed();
    let id = draft(
        &s,
        Some("100.00"),
        PreviewDiscount::Compound(vec![
            billify_lib::services::gst_preview::PreviewDiscountStep::PercentBps(1000),
            billify_lib::services::gst_preview::PreviewDiscountStep::PercentBps(500),
        ]),
        None,
    );
    let doc = get_sales_invoice(&s.db, id.clone()).unwrap();
    // 10% of 100.00 = 10.00, then 5% of 90.00 = 4.50 → 14.50 discount.
    assert_eq!(doc.lines[0].discount_amount, "14.50");
    assert_eq!(doc.lines[0].discount_detail.len(), 2);

    // Issuing recomputes from the stored snapshot; the compound must survive.
    issue_sales_invoice(&s.db, id.clone()).unwrap();
    let issued = get_sales_invoice(&s.db, id).unwrap();
    assert_eq!(issued.lines[0].discount_amount, "14.50");
    assert_eq!(issued.lines[0].discount_detail.len(), 2);
}

#[test]
fn scheme_steps_are_combined_with_a_typed_discount() {
    let s = seed();
    let id = draft(
        &s,
        Some("100.00"),
        PreviewDiscount::PercentBps(500),
        Some(vec![billify_lib::services::sales::DiscountStepInput {
            kind: "percent_bps".into(),
            value: 1000,
        }]),
    );
    let doc = get_sales_invoice(&s.db, id).unwrap();
    // Scheme 10% then typed 5%: 10.00 + 4.50 = 14.50.
    assert_eq!(doc.lines[0].discount_amount, "14.50");
    assert_eq!(doc.lines[0].discount_detail.len(), 2);
    assert_eq!(doc.lines[0].discount_detail[0].label, "Scheme step 1");
}

#[test]
fn schemes_apply_only_inside_their_dates_and_resolve_the_free_quantity() {
    let s = seed();
    create_scheme(
        &s.db,
        SchemeInput {
            name: "Buy 10 get 1".into(),
            scheme_type: "buy_x_get_y".into(),
            item_id: Some(s.item_id.clone()),
            category: None,
            buy_qty: Some("10".into()),
            free_qty: Some("1".into()),
            discount_bps: 0,
            effective_from: "2026-04-01".into(),
            effective_to: Some("2026-04-30".into()),
            free_line_gst_treatment: "same_as_item".into(),
            gst_confirmed: None,
        },
    )
    .unwrap();

    let inside = resolve(&s, "25", "2026-04-15");
    assert_eq!(inside.free_quantity, "2");
    assert!(inside.scheme_gst_unconfirmed);

    let outside = resolve(&s, "25", "2026-05-15");
    assert_eq!(outside.free_quantity, "0");
    assert!(outside.scheme_id.is_none());

    let below = resolve(&s, "9", "2026-04-15");
    assert_eq!(below.free_quantity, "0");
}

#[test]
fn a_category_discount_scheme_becomes_an_ordered_discount_step() {
    let s = seed();
    create_scheme(
        &s.db,
        SchemeInput {
            name: "Hardware 12%".into(),
            scheme_type: "category_discount".into(),
            item_id: None,
            category: Some("Hardware".into()),
            buy_qty: None,
            free_qty: None,
            discount_bps: 1200,
            effective_from: "2026-04-01".into(),
            effective_to: None,
            free_line_gst_treatment: "same_as_item".into(),
            gst_confirmed: Some(true),
        },
    )
    .unwrap();
    let resolved = resolve(&s, "1", "2026-05-01");
    assert_eq!(resolved.discount_steps.len(), 1);
    assert_eq!(resolved.discount_steps[0].value, 1200);
    assert!(!resolved.scheme_gst_unconfirmed);
}

#[test]
fn credit_limit_warns_or_blocks_by_setting_and_blocks_at_issue() {
    let s = seed();
    // Give the party a limit of ₹1,000.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "UPDATE parties SET credit_limit_paise = 100000 WHERE id = ?1",
            [&s.party_id],
        )
        .unwrap();
    }

    // A ₹500 bill is inside the limit.
    let small = draft(&s, Some("500.00"), PreviewDiscount::None, None);
    let inside = get_credit_check(
        &s.db,
        CreditCheckInput {
            party_id: s.party_id.clone(),
            document_total: "0.00".into(),
        },
    )
    .unwrap();
    assert!(!inside.exceeded);
    issue_sales_invoice(&s.db, small).unwrap();

    // A second ₹800 bill takes the party to ₹1,300, over the limit.
    let big = draft(&s, Some("800.00"), PreviewDiscount::None, None);

    // Under the default `warn` action issuing is allowed.
    issue_sales_invoice(&s.db, big.clone()).unwrap();

    // Under `block` a further bill is refused.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "UPDATE business_profile SET credit_limit_action = 'block' WHERE is_active = 1",
            [],
        )
        .unwrap();
    }
    let blocked = draft(&s, Some("100.00"), PreviewDiscount::None, None);
    let err = issue_sales_invoice(&s.db, blocked).unwrap_err();
    assert_eq!(err.code, "CREDIT_LIMIT_EXCEEDED");
}

#[test]
fn price_list_slabs_reject_duplicate_item_quantities_and_bad_dates() {
    let s = seed();
    let list = base_list(&s, "Dupes", false);
    let err = set_price_list_slabs(
        &s.db,
        SetPriceListSlabsInput {
            price_list_id: list.clone(),
            slabs: vec![
                PriceListSlabInput {
                    item_id: s.item_id.clone(),
                    min_quantity: "1".into(),
                    price: "10.00".into(),
                },
                PriceListSlabInput {
                    item_id: s.item_id.clone(),
                    min_quantity: "1".into(),
                    price: "12.00".into(),
                },
            ],
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");

    let bad_dates = create_price_list(
        &s.db,
        PriceListInput {
            name: "Backwards".into(),
            description: None,
            effective_from: "2026-06-01".into(),
            effective_to: Some("2026-05-01".into()),
            is_default: false,
        },
    )
    .unwrap_err();
    assert_eq!(bad_dates.code, "VALIDATION_ERROR");
}

#[test]
fn free_goods_print_as_their_own_zero_priced_line() {
    let s = seed();
    create_scheme(
        &s.db,
        SchemeInput {
            name: "Buy 10 get 1".into(),
            scheme_type: "buy_x_get_y".into(),
            item_id: Some(s.item_id.clone()),
            category: None,
            buy_qty: Some("10".into()),
            free_qty: Some("1".into()),
            discount_bps: 0,
            effective_from: "2026-04-01".into(),
            effective_to: None,
            free_line_gst_treatment: "same_as_item".into(),
            gst_confirmed: None,
        },
    )
    .unwrap();

    // 25 units buy 2 free. No typed price, so the resolver runs and the free
    // line is generated. The paid line keeps the item price.
    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-15".into(),
            due_date: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            party_id: s.party_id.clone(),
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
                item_id: s.item_id.clone(),
                quantity: "25".into(),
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
        },
    )
    .unwrap();
    let doc = get_sales_invoice(&s.db, draft.id).unwrap();
    assert_eq!(doc.lines.len(), 2, "paid line plus one free line");
    let free = &doc.lines[1];
    assert_eq!(free.quantity, "2");
    assert_eq!(free.unit_price, "0.00");
    assert_eq!(free.line_total, "0.00");
    assert_eq!(free.price_source.as_deref(), Some("scheme_free"));
    assert_eq!(free.scheme_label.as_deref(), Some("Buy 10 get 1"));
    // The paid line is untouched by the free line.
    assert_eq!(doc.lines[0].quantity, "25");
    assert_eq!(doc.lines[0].unit_price, "100.00");
}
