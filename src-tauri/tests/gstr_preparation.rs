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
            GstfilingInput, export_gstr1_section_csvs, export_gstr3b_csv, get_gstr1_export_status,
            get_gstr1_preflight, get_gstr1_prepared_sections, get_gstr3b_summary,
            get_gstr3b_tables, request_gstr1_export,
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
            msme_type: None,
            udyam_number: None,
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
            msme_type: None,
            udyam_number: None,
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
            msme_type: None,
            udyam_number: None,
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

fn fixture_json(name: &str) -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/gst-formats")
        .join(name);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&raw).expect("valid fixture JSON")
}

fn normalise_label(label: &str) -> String {
    label
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn gstr3b_tables_use_v5_8_labels_and_values_and_itc_from_b12() {
    let s = seed();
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

    let tables = get_gstr3b_tables(&s.db, input(&s, "2026-05")).unwrap();
    let codes: Vec<&str> = tables.tables.iter().map(|t| t.table.as_str()).collect();
    assert_eq!(codes, vec!["3.1", "3.1.1", "3.2", "4", "5", "5.1", "6"]);
    assert_eq!(tables.itc_source, "books_only");
    assert_eq!(tables.direct_json_status, "unverified");

    // Every non-heading row label and column label comes from the official
    // GSTR-3B V5.8 snapshot.
    let fixture = fixture_json("gstr3b_v5_8.json");
    for table in &tables.tables {
        if table.table == "3.2" {
            continue;
        }
        let fixture_rows: Vec<String> = fixture["tables"][&table.table]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| normalise_label(r["label"].as_str().unwrap()))
            .collect();
        for row in &table.rows {
            assert!(
                fixture_rows.contains(&normalise_label(&row.label)),
                "table {} label {:?} is not a V5.8 sheet label",
                table.table,
                row.label
            );
        }
    }
    let fixture_states: Vec<String> = fixture["allowed_values"]["states_and_uts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v[1].as_str().unwrap().to_owned())
        .collect();
    let table32 = tables.tables.iter().find(|t| t.table == "3.2").unwrap();
    for row in &table32.rows {
        if row.label == "Total" {
            continue;
        }
        assert!(
            fixture_states.contains(&row.label),
            "3.2 state label {:?} is not in the V5.8 state list",
            row.label
        );
    }

    let table31 = tables.tables.iter().find(|t| t.table == "3.1").unwrap();
    let row_a = table31.rows.iter().find(|r| r.row_key == "3.1.a").unwrap();
    assert_eq!(
        row_a.values,
        vec!["350.00", "0.00", "31.50", "31.50", "0.00"]
    );
    let total = table31
        .rows
        .iter()
        .find(|r| r.row_key == "3.1.total")
        .unwrap();
    assert_eq!(total.values, row_a.values);
    let table311 = tables.tables.iter().find(|t| t.table == "3.1.1").unwrap();
    assert!(
        table311
            .rows
            .iter()
            .all(|r| r.values.iter().all(|v| v == "0.00"))
    );
    let table6 = tables.tables.iter().find(|t| t.table == "6").unwrap();
    let nrc_cgst = table6
        .rows
        .iter()
        .find(|r| r.row_key == "6.nrc.cgst")
        .unwrap();
    // Tax payable 31.50; no ITC yet; paid in cash 31.50.
    assert_eq!(nrc_cgst.values[0], "31.50");
    assert_eq!(nrc_cgst.values[1], "0.00");
    assert_eq!(nrc_cgst.values[2], "0.00");
    assert_eq!(nrc_cgst.values[6], "31.50");

    // A posted purchase bill gives book eligible ITC 18.00 (9.00 CGST + 9.00 SGST).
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
    let books_tables = get_gstr3b_tables(&s.db, input(&s, "2026-05")).unwrap();
    let table4 = books_tables.tables.iter().find(|t| t.table == "4").unwrap();
    let a5 = table4.rows.iter().find(|r| r.row_key == "4.A.5").unwrap();
    assert_eq!(a5.values, vec!["0.00", "9.00", "9.00", "0.00"]);
    let net = table4.rows.iter().find(|r| r.row_key == "4.C").unwrap();
    assert_eq!(net.values, vec!["0.00", "9.00", "9.00", "0.00"]);
    let table6 = books_tables.tables.iter().find(|t| t.table == "6").unwrap();
    let nrc_cgst = table6
        .rows
        .iter()
        .find(|r| r.row_key == "6.nrc.cgst")
        .unwrap();
    // Payable 31.50; CGST credit 9.00 used; cash 22.50.
    assert_eq!(nrc_cgst.values[0], "31.50");
    assert_eq!(nrc_cgst.values[2], "9.00");
    assert_eq!(nrc_cgst.values[6], "22.50");

    // Import a GSTR-2B received invoice with 18.00 eligible ITC: table 4 uses B12.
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
    let b12_tables = get_gstr3b_tables(&s.db, input(&s, "2026-05")).unwrap();
    assert_eq!(b12_tables.itc_source, "gstr_2b_b12a");
    let table4 = b12_tables.tables.iter().find(|t| t.table == "4").unwrap();
    let a5 = table4.rows.iter().find(|r| r.row_key == "4.A.5").unwrap();
    assert_eq!(a5.values, vec!["0.00", "9.00", "9.00", "0.00"]);

    // GSTR-3B CSV export writes table/row/column/value rows and audits.
    let dir = tempfile::tempdir().unwrap();
    let path = export_gstr3b_csv(&s.db, dir.path(), input(&s, "2026-05")).unwrap();
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.starts_with("Table,Row,Column,Value\r\n"));
    assert!(content.contains("3.1,\"(a) Outward Taxable  supplies  (other than zero rated, nil rated and exempted)\",Total Taxable value,350.00"));
    let audit_count: u32 = s
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE entity = 'report_export' AND after_json LIKE '%gstr3b_csv%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audit_count, 1);
}

#[test]
fn gstr1_section_csv_export_matches_official_headers_and_uses_config_threshold() {
    let s = seed();
    // Registered B2B invoice (intra-state, 18%).
    let b2b = sales_input(
        &s,
        "sales_invoice",
        &s.party_id,
        "2026-05-05",
        "2",
        "100.00",
    );
    let b2b_id = issue(&s, b2b);
    // Registered credit note against the invoice.
    let mut note = sales_input(&s, "credit_note", &s.party_id, "2026-05-10", "1", "100.00");
    note.linked_invoice_id = Some(b2b_id.clone());
    note.note_reason = Some("Return".into());
    issue(&s, note);
    // Inter-state consumer invoice above the 1,00,000 threshold (1,50,000 + 27,000 IGST).
    let mut b2cl = sales_input(
        &s,
        "sales_invoice",
        &s.b2c_id,
        "2026-05-06",
        "1",
        "150000.00",
    );
    b2cl.buyer_type = Some("unregistered".into());
    b2cl.supply_type = Some("b2c".into());
    b2cl.place_of_supply_state_code = Some("24".into());
    b2cl.place_of_supply_reason = Some("Inter-state delivery".into());
    issue(&s, b2cl);
    // Local consumer supply (B2CS).
    let mut b2cs = sales_input(&s, "sales_invoice", &s.b2c_id, "2026-05-07", "1", "150.00");
    b2cs.buyer_type = Some("unregistered".into());
    b2cs.supply_type = Some("b2c".into());
    issue(&s, b2cs);

    let dir = tempfile::tempdir().unwrap();
    let result = export_gstr1_section_csvs(&s.db, dir.path(), input(&s, "2026-05")).unwrap();
    assert_eq!(result.files.len(), 12);
    let fixture = fixture_json("gstr1_v2_2.json");
    for file in &result.files {
        let raw = std::fs::read_to_string(&file.path).unwrap();
        let mut lines = raw.lines();
        let header_line = lines.next().unwrap();
        assert!(raw.contains("\r\n"), "CSV must use CRLF line endings");
        let header_cells: Vec<&str> = header_line
            .split(',')
            .map(|c| c.trim_matches('"'))
            .collect();
        let expected: Vec<&str> = fixture["sections"][&file.section]["csv_headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(header_cells, expected, "headers for {}", file.section);
        assert_eq!(
            lines.count(),
            file.row_count as usize,
            "row count for {}",
            file.section
        );
    }
    let read_section = |section: &str| -> String {
        let f = result.files.iter().find(|f| f.section == section).unwrap();
        std::fs::read_to_string(&f.path).unwrap()
    };
    let b2b_csv = read_section("b2b,sez,de");
    assert!(b2b_csv.contains(",Buyer Corp,INV-0001,5-May-26,236.00,27-Maharashtra,N,,"));
    assert!(b2b_csv.contains(",Regular B2B,,18,200.00,0.00"));
    let cdnr_csv = read_section("cdnr");
    assert!(
        cdnr_csv
            .contains("CN-0001,10-May-26,C,27-Maharashtra,N,Regular B2B,118.00,,18,100.00,0.00")
    );
    let b2cl_csv = read_section("b2cl");
    assert!(b2cl_csv.contains("INV-0002,6-May-26,177000.00,24-Gujarat,,18,150000.00,0.00,"));
    let b2cs_csv = read_section("b2cs");
    assert!(b2cs_csv.contains("OE,27-Maharashtra,18,,150.00,0.00,"));
    let docs_csv = read_section("docs");
    assert!(docs_csv.contains("Invoices for outward supply,INV-0001,INV-0003,3,0"));
    assert!(docs_csv.contains("Credit Note,CN-0001,CN-0001,1,0"));
    // at/atadj are header-only because Billify has no advance-receipt ledger.
    assert_eq!(read_section("at").lines().count(), 1);
    assert_eq!(read_section("atadj").lines().count(), 1);
    // hsn(b2b): HSN 8471 at 18% with both invoice and credit note netted.
    let hsn_csv = read_section("hsn(b2b)");
    assert!(hsn_csv.contains("8471,,NOS-NUMBERS,1.00,118.00,100.00,0.00,9.00,9.00,0.00,18"));

    // Effective-dated threshold comes from configuration: raising the threshold
    // from 2026-04-01 to 2,00,000 reclassifies the 1,77,000 invoice as B2CS.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO gst_thresholds (threshold_key, effective_from, amount_paise, note, device_id, created_at, updated_at)
             VALUES ('b2cl_invoice_value', '2026-04-01', 20000000, 'test', 'dev', '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [],
        )
        .unwrap();
    }
    let dir2 = tempfile::tempdir().unwrap();
    let result2 = export_gstr1_section_csvs(&s.db, dir2.path(), input(&s, "2026-05")).unwrap();
    let b2cl2 = std::fs::read_to_string(
        &result2
            .files
            .iter()
            .find(|f| f.section == "b2cl")
            .unwrap()
            .path,
    )
    .unwrap();
    assert_eq!(
        b2cl2.lines().count(),
        1,
        "no B2CL rows above the new threshold"
    );
    let b2cs2 = std::fs::read_to_string(
        &result2
            .files
            .iter()
            .find(|f| f.section == "b2cs")
            .unwrap()
            .path,
    )
    .unwrap();
    assert!(b2cs2.contains("OE,24-Gujarat,18,,150000.00,0.00,"));

    // Missing configuration classifies nothing as B2CL.
    {
        let conn = s.db.0.lock().unwrap();
        conn.execute(
            "DELETE FROM gst_thresholds WHERE threshold_key = 'b2cl_invoice_value'",
            [],
        )
        .unwrap();
    }
    let dir3 = tempfile::tempdir().unwrap();
    let result3 = export_gstr1_section_csvs(&s.db, dir3.path(), input(&s, "2026-05")).unwrap();
    let b2cl3 = std::fs::read_to_string(
        &result3
            .files
            .iter()
            .find(|f| f.section == "b2cl")
            .unwrap()
            .path,
    )
    .unwrap();
    assert_eq!(b2cl3.lines().count(), 1);
}

#[test]
fn gstr1_section_csv_export_is_refused_while_blocking_errors_exist() {
    let s = seed();
    // Simulate a legacy issued row with an invalid buyer GSTIN to trigger a
    // blocking pre-filing error.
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
                'legacy-bad-csv', 'sales_invoice', ?1, 'INV-0099', '2026-05-20', ?2, ?3,
                ?4, 'registered', ?5, '27', 'regular', 'Legacy Buyer', 'BADGSTIN',
                '27', 'tax_invoice', 'intra_state_sgst', 0, 0, 1000, 0, 1000, 90, 90, 0, 0, 180,
                0, 1180, 'draft', NULL, 'dev', '2026-05-20T00:00:00Z',
                '2026-05-20T00:00:00Z'
             )",
            params![series_id, s.fy_id, s.business_id, s.party_id, s.biz_gstin],
        )
        .unwrap();
        conn.execute(
            "UPDATE sales_invoices SET status = 'issued', issued_at = '2026-05-20T00:00:00Z'
             WHERE id = 'legacy-bad-csv'",
            [],
        )
        .unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let err = export_gstr1_section_csvs(&s.db, dir.path(), input(&s, "2026-05")).unwrap_err();
    assert_eq!(err.code, "GSTR1_PREFLIGHT_BLOCKED");
    assert!(!dir.path().join("exports").exists());
}
