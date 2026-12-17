// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B13: GSTR-1 pre-filing checks, prepared working sections with drill-down,
//! GSTR-3B summary (ITC from B12a where imported), books-versus-return
//! differences, and the blocked GSTR-1 export adapter.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        documents::ConvertDocumentInput,
        gst_preview::PreviewDiscount,
        gstr_preparation::{
            GstfilingInput, get_gstr1_export_status, get_gstr1_preflight,
            get_gstr1_prepared_sections, get_gstr3b_summary, request_gstr1_export,
        },
        parties::{PartyInput, create_party},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        received_invoices::{
            CommitReceivedInvoiceInput, ReceivedInvoiceColumnMapping,
            commit_received_invoice_import,
        },
        reports::{ReportInput, ReportKind, get_operational_report},
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;
use rusqlite::params;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

struct Seed {
    db: Database,
    _dir: tempfile::TempDir,
    business_id: String,
    fy_id: String,
    biz_gstin: String,
    party_id: String,
    b2c_id: String,
    item_id: String,
    vendor_id: String,
    vendor_gstin: String,
}

fn seed() -> Seed {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
    let pan = "AAPFU0939F";
    let biz_gstin = valid_gstin("27", pan);
    let setup = complete_setup(
        &db,
        CompleteSetupInput {
            legal_name: "Tectune Enterprises".into(),
            trade_name: None,
            registration_type: "regular".into(),
            gstin: Some(biz_gstin.clone()),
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
    let business_id: String =
        db.0.lock()
            .unwrap()
            .query_row(
                "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();

    let party_id = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Buyer Corp".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
            pan: None,
            billing_address_line1: None,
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
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            price_list_id: None,
        },
    )
    .unwrap()
    .party
    .id;
    let b2c_id = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Walk-in Buyer".into(),
            party_type: "customer".into(),
            gstin: None,
            pan: None,
            billing_address_line1: None,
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
            credit_days: 0,
            credit_limit: "0.00".into(),
            opening_balance: "0.00".into(),
            opening_balance_type: "dr".into(),
            price_list_id: None,
        },
    )
    .unwrap()
    .party
    .id;
    let vendor_gstin = valid_gstin("27", "VDPFU0939F");
    let vendor_id = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Supplier A".into(),
            party_type: "vendor".into(),
            gstin: Some(vendor_gstin.clone()),
            pan: None,
            billing_address_line1: None,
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
            opening_balance: "0.00".into(),
            opening_balance_type: "cr".into(),
            price_list_id: None,
        },
    )
    .unwrap()
    .party
    .id;
    let hsn = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();
    let item_id = create_item(
        &db,
        ItemInput {
            name: "Router X".into(),
            sku: Some("RTR-X".into()),
            hsn_sac_id: Some(hsn),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "70.00".into(),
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
    Seed {
        db,
        _dir: dir,
        business_id,
        fy_id,
        biz_gstin,
        party_id,
        b2c_id,
        item_id,
        vendor_id,
        vendor_gstin,
    }
}

fn sales_input(
    s: &Seed,
    doc_type: &str,
    party_id: &str,
    date: &str,
    qty: &str,
    price: &str,
) -> SalesInvoiceInput {
    SalesInvoiceInput {
        doc_type: doc_type.into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: date.into(),
        due_date: None,
        financial_year_id: s.fy_id.clone(),
        warehouse_id: None,
        party_id: party_id.into(),
        buyer_type: None,
        supply_type: None,
        place_of_supply_state_code: Some("27".into()),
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
        round_off_enabled: false,
        notes: None,
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: None,
        cost_centre_id: None,
        lines: vec![SalesInvoiceLineInput {
            item_id: s.item_id.clone(),
            quantity: qty.into(),
            unit_code: None,
            unit_price: Some(price.into()),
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
    }
}

fn issue(s: &Seed, input: SalesInvoiceInput) -> String {
    let draft = create_sales_draft(&s.db, input).unwrap();
    issue_sales_invoice(&s.db, draft.id).unwrap().id
}

fn input(s: &Seed, period: &str) -> GstfilingInput {
    GstfilingInput {
        business_id: s.business_id.clone(),
        financial_year_id: s.fy_id.clone(),
        period: period.into(),
    }
}

#[test]
fn totals_equal_sales_register_and_journals_and_non_posting_documents_are_excluded() {
    let s = seed();
    // Regular B2B invoice and B2C invoice in May 2026.
    issue(
        &s,
        sales_input(
            &s,
            "sales_invoice",
            &s.party_id,
            "2026-05-05",
            "2",
            "100.00",
        ),
    );
    let mut b2c = sales_input(&s, "sales_invoice", &s.b2c_id, "2026-05-06", "1", "150.00");
    b2c.buyer_type = Some("unregistered".into());
    b2c.supply_type = Some("b2c".into());
    issue(&s, b2c);
    // Non-posting commercial documents that must never appear in GST views.
    let quote = create_sales_draft(
        &s.db,
        sales_input(&s, "quotation", &s.party_id, "2026-05-07", "5", "100.00"),
    )
    .unwrap();
    issue(&s, {
        let mut q = sales_input(
            &s,
            "proforma_invoice",
            &s.party_id,
            "2026-05-07",
            "4",
            "100.00",
        );
        q.idempotency_key = None;
        q
    });
    issue(
        &s,
        sales_input(
            &s,
            "delivery_challan",
            &s.party_id,
            "2026-05-08",
            "3",
            "100.00",
        ),
    );
    // Purchase order (non-posting purchase doc).
    create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_order".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "PO-REF".into(),
            vendor_invoice_date: "2026-05-09".into(),
            bill_date: "2026-05-09".into(),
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
                item_id: s.item_id.clone(),
                quantity: "10".into(),
                unit_code: None,
                unit_price: Some("100.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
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
    // Convert the quotation into a proforma draft: still non-posting.
    billify_lib::services::documents::convert_document(
        &s.db,
        ConvertDocumentInput {
            source_doc_type: "quotation".into(),
            source_doc_id: quote.id.clone(),
            target_doc_type: "proforma_invoice".into(),
            target_doc_date: "2026-05-10".into(),
            target_financial_year_id: s.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();

    let sections = get_gstr1_prepared_sections(&s.db, input(&s, "2026-05")).unwrap();
    let find = |name: &str| sections.iter().find(|sec| sec.section == name).unwrap();
    let b2b = find("b2b");
    assert_eq!(b2b.document_count, 1);
    assert_eq!(b2b.taxable_value, "200.00");
    assert_eq!(b2b.cgst, "18.00");
    assert_eq!(b2b.sgst, "18.00");
    assert_eq!(b2b.documents[0].doc_type, "sales_invoice");
    let b2cs = find("b2cs");
    assert_eq!(b2cs.document_count, 1);
    assert_eq!(b2cs.taxable_value, "150.00");
    let all_docs: Vec<&str> = sections
        .iter()
        .flat_map(|sec| sec.documents.iter())
        .map(|d| d.doc_type.as_str())
        .collect();
    for forbidden in [
        "quotation",
        "proforma_invoice",
        "delivery_challan",
        "purchase_order",
    ] {
        assert!(
            !all_docs.contains(&forbidden),
            "{forbidden} must not appear in GSTR-1 sections"
        );
    }

    // GSTR-3B taxable outward equals the sales register taxable total and the
    // output tax journal movement for the period.
    let summary = get_gstr3b_summary(&s.db, input(&s, "2026-05")).unwrap();
    let bucket = summary
        .buckets
        .iter()
        .find(|b| b.section == "3.1" && b.bucket == "(a) Taxable outward")
        .unwrap();
    assert_eq!(bucket.taxable_value, "350.00");
    // B2B 200 @18% = 18.00 CGST; B2C 150 @18% = 13.50 CGST; total 31.50 each.
    assert_eq!(bucket.cgst, "31.50");
    assert_eq!(bucket.sgst, "31.50");
    let diff = summary
        .differences
        .iter()
        .find(|d| d.line == "Outward taxable + exempt value")
        .unwrap();
    assert_eq!(diff.difference, "0.00");
    for head in ["Output CGST", "Output SGST", "Output IGST", "Output Cess"] {
        let d = summary.differences.iter().find(|x| x.line == head).unwrap();
        assert_eq!(d.difference, "0.00", "{head} must equal the journal");
    }
    let register = get_operational_report(
        &s.db,
        ReportInput {
            kind: ReportKind::Sales,
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
            page: 0,
        },
    )
    .unwrap();
    let taxable_col = register
        .columns
        .iter()
        .position(|c| c.label == "Value before tax")
        .unwrap();
    let register_total: i64 = register
        .rows
        .iter()
        .map(|row| billing_core::parse_money(&row[taxable_col]).unwrap())
        .sum();
    assert_eq!(register_total, 35_000);
    assert_eq!(register.rows.len(), 2, "only the two issued invoices");

    // Pre-filing checks: no blocking errors on this clean fixture.
    let preflight = get_gstr1_preflight(&s.db, input(&s, "2026-05")).unwrap();
    assert_eq!(preflight.blocking_error_count, 0);

    // The GSTR-1 export is refused as unverified and writes nothing.
    let err = request_gstr1_export(&s.db, input(&s, "2026-05")).unwrap_err();
    assert_eq!(err.code, "GST_FORMAT_UNVERIFIED");
    let status = get_gstr1_export_status(&s.db, input(&s, "2026-05")).unwrap();
    assert!(!status.export_available);
    assert_eq!(status.official_format_status, "unverified");
    assert!(status.message.contains("No verified official GSTR-1"));
}

#[test]
fn preflight_detects_missing_hsns_rate_mismatch_gaps_cancellations_and_pending_irn() {
    let s = seed();
    // Clean invoice with a cancelled invoice to create a cancelled document
    // and a valid IRN-pending candidate.
    let keep = issue(
        &s,
        sales_input(
            &s,
            "sales_invoice",
            &s.party_id,
            "2026-05-05",
            "1",
            "100.00",
        ),
    );
    let cancelled = issue(
        &s,
        sales_input(
            &s,
            "sales_invoice",
            &s.party_id,
            "2026-05-06",
            "1",
            "100.00",
        ),
    );
    cancel_sales_invoice(&s.db, cancelled, "Duplicate billing".into()).unwrap();

    // Simulate legacy rows: an issued invoice with a blank HSN and an invalid
    // buyer GSTIN, and a billed rate that differs from the effective HSN rate.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "UPDATE items SET hsn_sac_id = (SELECT id FROM hsn_sac_master WHERE code = '8471') WHERE id = ?1",
            [&s.item_id],
        )
        .ok();
        // Change the item's effective rate to 12% and bill a new invoice at 18%
        // by altering the tax rate row after issue is simpler: update the
        // tax_rates row used by HSN history.
        conn.execute(
            "UPDATE tax_rates SET rate_bps = 1200 WHERE id = 'tr-18'",
            [],
        )
        .unwrap();
    }
    // New item at 12% rate to create a fresh invoice, then restore 18% and bill
    // via the old item price? Instead: issue another invoice at the 12% rate,
    // then move the HSN history to 18% so the billed rate mismatches.
    let hsn_id: String =
        s.db.0
            .lock()
            .unwrap()
            .query_row(
                "SELECT id FROM hsn_sac_master WHERE code = '8471'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    let item_id_new = create_item(
        &s.db,
        ItemInput {
            name: "Rate Shift".into(),
            sku: Some("RS-1".into()),
            hsn_sac_id: Some(hsn_id.clone()),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "100.00".into(),
            purchase_price: "70.00".into(),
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
    let mut shift = sales_input(
        &s,
        "sales_invoice",
        &s.party_id,
        "2026-05-12",
        "1",
        "100.00",
    );
    shift.lines[0].item_id = item_id_new;
    issue(&s, shift);
    // Move the effective HSN rate to 18% (tr-18 restored by setup? tr-18 exists
    // as a shared rate; 5% rate tr-5 is seeded by migrations? Use existing rate
    // with a different bps).
    let other_rate: String =
        s.db.0
            .lock()
            .unwrap()
            .query_row(
                "SELECT id FROM tax_rates WHERE rate_bps != 1200 LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "INSERT OR REPLACE INTO hsn_rate_history (id, hsn_sac_id, tax_rate_id, effective_from, device_id, created_at, updated_at)
             VALUES ('hist-shift', ?1, ?2, '2020-01-01', 'dev', '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z')",
            params![hsn_id, other_rate],
        )
        .unwrap();

    // Simulate a legacy invoice with a blank HSN by inserting a minimal issued
    // row directly (issued rows are immutable through the service).
    // Instead verify the HSN check on a generated document by clearing the HSN
    // snapshot on a draft before issue? Issue recomputes from the item. Use a
    // direct insert of a minimal sales_invoice + line with blank HSN.
    {
        let conn = s.db.0.lock().unwrap();
        let series_id: String = conn
            .query_row(
                "SELECT id FROM document_series WHERE doc_type = 'sales_invoice' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO sales_invoices (
                id, doc_type, series_id, doc_number, doc_date, financial_year_id, business_id,
                party_id, buyer_type, supplier_gstin, supplier_state_code,
                supplier_registration_type, party_name_snapshot, party_gstin_snapshot,
                place_of_supply_state_code, document_kind, tax_regime, is_reverse_charge,
                round_off_enabled, total_gross_paise, total_discount_paise, total_taxable_paise,
                total_cgst_paise, total_sgst_paise, total_igst_paise, total_cess_paise,
                total_tax_paise, round_off_paise, grand_total_paise, status, issued_at,
                device_id, created_at, updated_at
             ) VALUES (
                'legacy-bad', 'sales_invoice', ?1, NULL, '2026-05-20', ?2, ?3,
                ?4, 'registered', ?5, '27', 'regular', 'Legacy Buyer', 'BADGSTIN',
                '27', 'tax_invoice', 'intra_state_sgst', 0, 0, 1000, 0, 1000, 90, 90, 0, 0, 180,
                0, 1180, 'draft', NULL, 'dev', '2026-05-20T00:00:00Z',
                '2026-05-20T00:00:00Z'
             )",
            params![series_id, s.fy_id, s.business_id, s.party_id, s.biz_gstin],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sales_invoice_lines (
                id, invoice_id, line_no, item_id, item_name_snapshot, hsn_sac_snapshot,
                unit_code_snapshot, is_service_snapshot, quantity_str, unit_price_paise,
                discount_kind, discount_value, discount_paise, gross_paise, taxable_value_paise,
                gst_rate_bps, cess_bps, tax_inclusive, treatment, cgst_paise, sgst_paise,
                igst_paise, cess_paise, total_tax_paise, line_total_paise, is_optional,
                unit_conversion_ratio_thousandths, base_quantity_thousandths, device_id,
                created_at, updated_at
             ) VALUES (
                'legacy-bad-line', 'legacy-bad', 1, ?1, 'Router X', '',
                'NOS', 0, '1', 1000, 'none', 0, 0, 1000, 1000,
                1800, 0, 0, 'taxable', 90, 90, 0, 0, 180, 1180, 0,
                1000, 1000, 'dev', '2026-05-20T00:00:00Z', '2026-05-20T00:00:00Z'
             )",
            params![s.item_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE sales_invoices SET status = 'issued', doc_number = 'INV-0099',
                    issued_at = '2026-05-20T00:00:00Z' WHERE id = 'legacy-bad'",
            [],
        )
        .unwrap();
    }

    // Advance the series so two numbers (INV-0003, INV-0004) are missing.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "UPDATE document_series SET next_number = 5 WHERE doc_type = 'sales_invoice'",
            [],
        )
        .unwrap();
    }
    let preflight = get_gstr1_preflight(&s.db, input(&s, "2026-05")).unwrap();
    assert!(
        preflight.blocking_error_count >= 2,
        "GSTIN + HSN blocking errors"
    );
    let codes: Vec<&str> = preflight.checks.iter().map(|c| c.code.as_str()).collect();
    for expected in [
        "missing_or_invalid_gstin",
        "missing_or_invalid_hsn",
        "numbering_gap",
        "cancelled_document",
        "pending_irn",
        "rate_mismatch",
    ] {
        assert!(codes.contains(&expected), "missing check {expected}");
    }
    let bad_gstin = preflight
        .checks
        .iter()
        .find(|c| c.code == "missing_or_invalid_gstin")
        .unwrap();
    assert!(
        bad_gstin
            .documents
            .iter()
            .any(|d| d.document_id == "legacy-bad")
    );
    let bad_hsn = preflight
        .checks
        .iter()
        .find(|c| c.code == "missing_or_invalid_hsn")
        .unwrap();
    assert!(
        bad_hsn
            .documents
            .iter()
            .any(|d| d.document_id == "legacy-bad")
    );
    let cancelled_check = preflight
        .checks
        .iter()
        .find(|c| c.code == "cancelled_document")
        .unwrap();
    assert_eq!(cancelled_check.count, 1);
    // Clean invoice exists and is not flagged for GSTIN/HSN.
    assert!(
        !bad_gstin.documents.iter().any(|d| d.document_id == keep),
        "clean invoice must not be flagged"
    );
    // Numbering gap: the series next_number was advanced to 5 while INV-0003
    // and INV-0004 were never allocated.
    let gap = preflight
        .checks
        .iter()
        .find(|c| c.code == "numbering_gap")
        .unwrap();
    assert!(!gap.documents.is_empty());

    // Export refused while blocking errors exist.
    let err = request_gstr1_export(&s.db, input(&s, "2026-05")).unwrap_err();
    assert_eq!(err.code, "GSTR1_PREFLIGHT_BLOCKED");

    // Restore the tax rate to avoid affecting other tests in this DB.
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE tax_rates SET rate_bps = 1800 WHERE id = 'tr-18'",
            [],
        )
        .unwrap();
}

#[test]
fn gstr3b_itc_comes_from_b12a_when_received_invoices_are_imported() {
    let s = seed();
    // Posted purchase bill (book ITC 18.00 for 100.00 taxable).
    let draft = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "SUP-1".into(),
            vendor_invoice_date: "2026-05-10".into(),
            bill_date: "2026-05-10".into(),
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
                item_id: s.item_id.clone(),
                quantity: "1".into(),
                unit_code: None,
                unit_price: Some("100.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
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
    post_purchase_bill(&s.db, draft.id).unwrap();

    // No 2B import yet: books only.
    let before = get_gstr3b_summary(&s.db, input(&s, "2026-05")).unwrap();
    assert_eq!(before.itc_source, "books_only");
    assert_eq!(before.books_eligible_itc, "18.00");
    assert_eq!(before.itc_2b_available, "0.00");

    // Import the matching GSTR-2B row through B12a.
    let csv = format!(
        "Supplier GSTIN,Supplier Name,Invoice Number,Invoice Date,Document Type,Taxable Value,CGST,SGST,IGST,Cess,Invoice Total,ITC Eligible\n{},\
         Supplier A,SUP-1,10-05-2026,invoice,100.00,9.00,9.00,0,0,118.00,yes\n",
        s.vendor_gstin
    );
    let mapping = ReceivedInvoiceColumnMapping {
        gstin_col: None,
        tax_period_col: None,
        supplier_gstin_col: 0,
        supplier_name_col: Some(1),
        invoice_number_col: 2,
        invoice_date_col: 3,
        document_type_col: Some(4),
        taxable_col: 5,
        cgst_col: Some(6),
        sgst_col: Some(7),
        igst_col: Some(8),
        cess_col: Some(9),
        total_col: Some(10),
        itc_eligible_col: Some(11),
    };
    commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes: csv.into_bytes(),
            file_name: Some("synthetic.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping,
        },
    )
    .unwrap();

    let after = get_gstr3b_summary(&s.db, input(&s, "2026-05")).unwrap();
    assert_eq!(after.itc_source, "gstr_2b_b12a");
    assert_eq!(after.itc_2b_available, "18.00");
    assert_eq!(after.books_eligible_itc, "18.00");
    let difference = after
        .differences
        .iter()
        .find(|d| d.line.starts_with("Eligible ITC"))
        .unwrap();
    assert_eq!(difference.difference, "0.00");
    assert!(difference.note.contains("B12a"));
}
