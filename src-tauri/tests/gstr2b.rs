// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B12a: GSTR-2B reconciliation and offline IMS.
//!
//! Every fixture in this file is **synthetic** — hand-written to exercise the
//! normalised received-invoice record and the matching buckets. No official
//! GSTR-2B or IMS portal file format is parsed (B12b is blocked on samples).

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        received_invoices::{
            CommitReceivedInvoiceInput, FollowupMessageInput, ListReceivedInvoicesInput,
            PeriodInput, PreviewReceivedInvoiceInput, ReceivedInvoiceColumnMapping,
            ReconciliationInput, SaveReceivedInvoiceMappingInput, SetGstr2bToleranceInput,
            SetImsDecisionInput, build_supplier_followup_message, commit_received_invoice_import,
            get_gstr2b_reconciliation, get_gstr2b_tolerance_settings, get_ims_export_status,
            get_itc_summary, list_received_invoices, list_supplier_followups,
            preview_received_invoice_import, save_received_invoice_mapping,
            set_gstr2b_tolerance_settings, set_ims_decision,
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
    biz_gstin: String,
    vendor_a: String,
    vendor_b: String,
    item_id: String,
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

    let vendor_a = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Synthetic Supplier A".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "VDPFU0939F")),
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
            phone: Some("9876543210".into()),
            email: Some("supplier-a@example.test".into()),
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

    let vendor_b = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Synthetic Supplier B".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "VDEFU0939G")),
            pan: None,
            billing_address_line1: None,
            billing_address_line2: None,
            billing_city: Some("Mumbai".into()),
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
            name: "Synthetic Widget".into(),
            sku: Some("SYN-1".into()),
            hsn_sac_id: Some(hsn),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "150.00".into(),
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
    .id;

    Seed {
        db,
        _dir: dir,
        fy_id,
        biz_gstin,
        vendor_a,
        vendor_b,
        item_id,
    }
}

fn post_bill(s: &Seed, vendor_id: &str, invoice_no: &str, date: &str, qty: &str) -> String {
    let draft = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: invoice_no.into(),
            vendor_invoice_date: date.into(),
            bill_date: date.into(),
            due_date: None,
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            vendor_id: vendor_id.into(),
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
                item_id: s.item_id.clone(),
                quantity: qty.into(),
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
    post_purchase_bill(&s.db, draft.id).unwrap().id
}

fn mapping() -> ReceivedInvoiceColumnMapping {
    ReceivedInvoiceColumnMapping {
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
    }
}

fn csv_for(s: &Seed, rows: &[String]) -> Vec<u8> {
    let vendor_a = valid_gstin("27", "VDPFU0939F");
    let vendor_b = valid_gstin("27", "VDEFU0939G");
    let _ = (s, vendor_a, vendor_b);
    let mut text = String::from(
        "Supplier GSTIN,Supplier Name,Invoice Number,Invoice Date,Document Type,Taxable Value,CGST,SGST,IGST,Cess,Invoice Total,ITC Eligible\n",
    );
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    text.into_bytes()
}

/// Synthetic fixture covering all four buckets.
fn fixture(s: &Seed) -> (Vec<u8>, String, String) {
    let va = valid_gstin("27", "VDPFU0939F");
    let vb = valid_gstin("27", "VDEFU0939G");
    // Book: matched invoice INV-1-26-27 (2 * 100 = 200 + 18 + 18 = 236)
    post_bill(s, &s.vendor_a, "INV-1-26-27", "2026-05-10", "2.000");
    // Book: mismatch invoice INV-2-26-27 (3 * 100 = 300 + 27 + 27 = 354)
    post_bill(s, &s.vendor_a, "INV-2-26-27", "2026-05-11", "3.000");
    // Book: only in books invoice INV-9-26-27
    post_bill(s, &s.vendor_b, "INV-9-26-27", "2026-05-12", "1.000");
    let rows = vec![
        // matched: different separators, same normalised number and amounts
        format!(
            "{va},Synthetic Supplier A,INV/001/26-27,10-05-2026,invoice,200.00,18.00,18.00,0,0,236.00,yes"
        ),
        // mismatch: sgst differs by 1.00
        format!(
            "{va},Synthetic Supplier A,INV/002/26-27,11/05/2026,invoice,300.00,27.00,28.00,0,0,355.00,yes"
        ),
        // only in 2B
        format!(
            "{vb},Synthetic Supplier B,INV-777,13-05-2026,invoice,100.00,9.00,9.00,0,0,118.00,yes"
        ),
    ];
    (csv_for(s, &rows), va, vb)
}

fn counts(s: &Seed) -> (i64, i64, i64, i64) {
    let conn = s.db.0.lock().unwrap();
    let count = |table: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    (
        count("journal_entries"),
        count("journal_lines"),
        count("stock_movements"),
        count("purchase_bills"),
    )
}

#[test]
fn all_four_buckets_and_nothing_posts_to_the_books() {
    let s = seed();
    let (bytes, va, vb) = fixture(&s);
    let before = counts(&s);
    let preview = preview_received_invoice_import(
        &s.db,
        PreviewReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(preview.file_kind, "csv");
    assert_eq!(preview.mapping.as_ref().unwrap().supplier_gstin_col, 0);
    assert_eq!(preview.total_rows, 3);
    assert_eq!(preview.valid_rows, 3);
    assert_eq!(preview.error_rows, 0);

    let committed = commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(committed.imported_count, 3);
    assert_eq!(committed.duplicate_count, 0);
    assert_eq!(committed.updated_count, 0);
    assert_eq!(counts(&s), before, "import must not post to books or stock");

    let rows = get_gstr2b_reconciliation(
        &s.db,
        ReconciliationInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            date_tolerance_days: Some(0),
            amount_tolerance_paise: Some(0),
        },
    )
    .unwrap();
    let bucket_of = |gstin: &str, number: &str| -> String {
        rows.iter()
            .find(|r| {
                r.supplier_gstin == gstin
                    && (r.invoice_number_normalised.as_deref() == Some(number)
                        || r.invoice_number_2b.as_deref() == Some(number))
            })
            .unwrap_or_else(|| panic!("missing row {gstin} {number}"))
            .bucket
            .clone()
    };
    assert_eq!(bucket_of(&va, "INV12627"), "matched");
    assert_eq!(bucket_of(&va, "INV22627"), "mismatch");
    assert_eq!(bucket_of(&vb, "INV777"), "only_in_2b");
    assert_eq!(bucket_of(&vb, "INV92627"), "only_in_books");

    let mismatch = rows.iter().find(|r| r.bucket == "mismatch").unwrap();
    assert!(
        mismatch.differences.iter().any(|d| d.field == "sgst"
            && d.in_2b == "28.00"
            && d.in_books == "27.00"
            && d.difference == "1.00"),
        "mismatch must show field-level difference: {:?}",
        mismatch.differences
    );

    // Tolerance: 1.00 rupee amount tolerance moves the mismatch into matched.
    let relaxed = get_gstr2b_reconciliation(
        &s.db,
        ReconciliationInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            date_tolerance_days: Some(0),
            amount_tolerance_paise: Some(100),
        },
    )
    .unwrap();
    assert_eq!(relaxed.iter().filter(|r| r.bucket == "matched").count(), 2);
    assert_eq!(relaxed.iter().filter(|r| r.bucket == "mismatch").count(), 0);
    assert_eq!(counts(&s), before, "matching must not post to books");
}

#[test]
fn reimport_is_idempotent_updates_changed_rows_and_preserves_ims_decisions() {
    let s = seed();
    let (bytes, va, vb) = fixture(&s);
    let first = commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(first.imported_count, 3);

    // Re-importing the identical file adds nothing.
    let again = commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(again.imported_count, 0);
    assert_eq!(again.duplicate_count, 3);
    assert_eq!(again.updated_count, 0);

    // Record an IMS decision on the only-in-2B row and one on the mismatch.
    let invoices = list_received_invoices(
        &s.db,
        ListReceivedInvoicesInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            bucket: None,
        },
    )
    .unwrap();
    let target = invoices
        .iter()
        .find(|i| i.invoice_number == "INV-777")
        .unwrap()
        .clone();
    // Reject and pending require a reason.
    assert!(
        set_ims_decision(
            &s.db,
            SetImsDecisionInput {
                gstin: s.biz_gstin.clone(),
                tax_period: "2026-05".into(),
                source_key: target.source_key.clone(),
                status: "reject".into(),
                reason: Some("   ".into()),
            },
        )
        .is_err()
    );
    let decided = set_ims_decision(
        &s.db,
        SetImsDecisionInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            source_key: target.source_key.clone(),
            status: "reject".into(),
            reason: Some("Goods not received".into()),
        },
    )
    .unwrap();
    assert_eq!(decided.ims_status.as_deref(), Some("reject"));
    assert_eq!(decided.ims_reason.as_deref(), Some("Goods not received"));
    assert!(decided.ims_decided_at.is_some());

    // Changed file: same source key with a corrected amount updates in place,
    // and the decision survives both the update and a re-import of the original.
    let changed_rows = vec![
        format!(
            "{va},Synthetic Supplier A,INV/001/26-27,10-05-2026,invoice,200.00,18.00,18.00,0,0,236.00,yes"
        ),
        format!(
            "{va},Synthetic Supplier A,INV/002/26-27,11/05/2026,invoice,300.00,27.00,27.00,0,0,354.00,yes"
        ),
        format!(
            "{vb},Synthetic Supplier B,INV-777,13-05-2026,invoice,100.00,9.00,9.00,0,0,118.00,yes"
        ),
    ];
    let changed = csv_for(&s, &changed_rows);
    let updated = commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes: changed,
            file_name: Some("synthetic-2b-v2.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(updated.imported_count, 0);
    assert_eq!(updated.updated_count, 1);
    assert_eq!(updated.duplicate_count, 2);

    let after_update = list_received_invoices(
        &s.db,
        ListReceivedInvoicesInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            bucket: None,
        },
    )
    .unwrap();
    let still = after_update
        .iter()
        .find(|i| i.source_key == target.source_key)
        .unwrap();
    assert_eq!(still.ims_status.as_deref(), Some("reject"));
    assert_eq!(still.ims_reason.as_deref(), Some("Goods not received"));
    assert_eq!(
        after_update
            .iter()
            .find(|i| i.invoice_number == "INV-777")
            .unwrap()
            .ims_status
            .as_deref(),
        Some("reject")
    );

    // Re-importing the original file is a duplicate no-op for the decision row too.
    let original_again = commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes,
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(original_again.imported_count, 0);
    let final_rows = list_received_invoices(
        &s.db,
        ListReceivedInvoicesInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            bucket: Some("only_in_2b".into()),
        },
    )
    .unwrap();
    assert_eq!(final_rows.len(), 1);
    assert_eq!(final_rows[0].ims_status.as_deref(), Some("reject"));
}

#[test]
fn saved_mapping_is_reused_and_xlsx_is_supported() {
    let s = seed();
    let bytes = csv_for(
        &s,
        &[format!(
            "{},Synthetic Supplier A,INV-500,14-05-2026,invoice,50.00,4.50,4.50,0,0,59.00,yes",
            valid_gstin("27", "VDPFU0939F")
        )],
    );
    // Preview with no mapping to obtain the header signature.
    let preview = preview_received_invoice_import(
        &s.db,
        PreviewReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: None,
        },
    )
    .unwrap();
    assert!(preview.mapping.is_some());
    let saved = save_received_invoice_mapping(
        &s.db,
        SaveReceivedInvoiceMappingInput {
            name: "Synthetic 2B export".into(),
            header_signature: preview.header_signature.clone(),
            mapping: mapping(),
        },
    )
    .unwrap();
    assert_eq!(saved.header_signature, preview.header_signature);
    // A new preview auto-applies the saved mapping by header signature.
    let second = preview_received_invoice_import(
        &s.db,
        PreviewReceivedInvoiceInput {
            bytes: bytes.clone(),
            file_name: Some("synthetic.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(second.mapping, Some(mapping()));
    assert!(second.saved_mappings.iter().any(|m| m.id == saved.id));

    // Minimal XLSX built with the same zip crate used by the app.
    let xlsx = build_minimal_xlsx(&[
        &[
            "Supplier GSTIN",
            "Supplier Name",
            "Invoice Number",
            "Invoice Date",
            "Document Type",
            "Taxable Value",
            "CGST",
            "SGST",
            "IGST",
            "Cess",
            "Invoice Total",
            "ITC Eligible",
        ],
        &[
            &valid_gstin("27", "VDPFU0939F"),
            "Synthetic Supplier A",
            "INV-501",
            "15-05-2026",
            "invoice",
            "80.00",
            "7.20",
            "7.20",
            "0",
            "0",
            "94.40",
            "yes",
        ],
    ]);
    let xlsx_preview = preview_received_invoice_import(
        &s.db,
        PreviewReceivedInvoiceInput {
            bytes: xlsx,
            file_name: Some("synthetic-2b.xlsx".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(xlsx_preview.file_kind, "xlsx");
    assert_eq!(xlsx_preview.valid_rows, 1);
    assert_eq!(xlsx_preview.rows[0].invoice_number_normalised, "INV501");
    assert_eq!(xlsx_preview.rows[0].total, "94.40");
}

fn build_minimal_xlsx(rows: &[&[&str]]) -> Vec<u8> {
    use std::io::Write;
    let mut shared: Vec<String> = Vec::new();
    let mut sheet_rows = String::new();
    for (r, row) in rows.iter().enumerate() {
        sheet_rows.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, val) in row.iter().enumerate() {
            let col = (b'A' + c as u8) as char;
            let idx = shared.len();
            shared.push((*val).to_owned());
            sheet_rows.push_str(&format!("<c r=\"{col}{}\" t=\"s\"><v>{idx}</v></c>", r + 1));
        }
        sheet_rows.push_str("</row>");
    }
    let shared_xml = format!(
        "<?xml version=\"1.0\"?><sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{}</sst>",
        shared
            .iter()
            .map(|s| format!("<si><t>{s}</t></si>"))
            .collect::<String>()
    );
    let sheet_xml = format!(
        "<?xml version=\"1.0\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{sheet_rows}</sheetData></worksheet>"
    );
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("xl/sharedStrings.xml", opts).unwrap();
        zip.write_all(shared_xml.as_bytes()).unwrap();
        zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        zip.write_all(sheet_xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn itc_summary_followups_share_message_and_export_status() {
    let s = seed();
    let (bytes, va, vb) = fixture(&s);
    commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes,
            file_name: Some("synthetic-2b.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    let period = PeriodInput {
        gstin: s.biz_gstin.clone(),
        tax_period: "2026-05".into(),
    };
    let summary = get_itc_summary(&s.db, period.clone()).unwrap();
    // 2B eligible tax: matched 36 + mismatch 55 + only_in_2b 18 = 109.
    assert_eq!(summary.available_2b_itc, "109.00");
    assert_eq!(summary.ineligible_2b_itc, "0.00");
    // Book eligible ITC: matched 36 + mismatch 54 + only_in_books 18 = 108.
    assert_eq!(summary.book_eligible_itc, "108.00");
    assert_eq!(summary.ims_undecided_count, 3);
    assert_eq!(
        summary
            .buckets
            .iter()
            .map(|b| (b.bucket.as_str(), b.row_count))
            .collect::<Vec<_>>(),
        vec![
            ("matched", 1),
            ("mismatch", 1),
            ("only_in_2b", 1),
            ("only_in_books", 1)
        ]
    );

    let followups = list_supplier_followups(&s.db, period.clone()).unwrap();
    let a = followups.iter().find(|f| f.supplier_gstin == va).unwrap();
    assert_eq!(a.mismatch_count, 1);
    assert_eq!(a.phone.as_deref(), Some("9876543210"));
    assert_eq!(a.email.as_deref(), Some("supplier-a@example.test"));
    let b = followups.iter().find(|f| f.supplier_gstin == vb).unwrap();
    assert_eq!(b.only_in_2b_count, 1);
    assert_eq!(b.only_in_books_count, 1);

    let msg = build_supplier_followup_message(
        &s.db,
        FollowupMessageInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            supplier_gstin: va.clone(),
            language: Some("en".into()),
        },
    )
    .unwrap();
    assert!(msg.message.contains("Synthetic Supplier A"));
    assert!(msg.message.contains("mismatch") || msg.message.contains("differ"));
    assert!(
        msg.whatsapp_url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://wa.me/919876543210?text="))
    );
    assert!(
        msg.mailto_url
            .as_deref()
            .is_some_and(|u| u.starts_with("mailto:supplier-a@example.test?"))
    );
    let hi = build_supplier_followup_message(
        &s.db,
        FollowupMessageInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            supplier_gstin: vb,
            language: Some("hi".into()),
        },
    )
    .unwrap();
    assert!(hi.message.contains("नमस्ते"));
    assert!(hi.whatsapp_url.is_none(), "supplier B has no phone");
    assert!(hi.mailto_url.is_none(), "supplier B has no email");

    // No verified upload format: the status says so and no export exists.
    let status = get_ims_export_status();
    assert!(!status.upload_format_available);
    assert_eq!(status.official_format_status, "unverified");
    assert!(status.message.contains("No verified IMS upload format"));
}

#[test]
fn tolerance_settings_persist_and_are_audited() {
    let s = seed();
    let initial = get_gstr2b_tolerance_settings(&s.db).unwrap();
    assert_eq!(initial.amount_tolerance_paise, 0);
    assert_eq!(initial.date_tolerance_days, 0);
    let updated = set_gstr2b_tolerance_settings(
        &s.db,
        SetGstr2bToleranceInput {
            amount_tolerance_paise: 500,
            date_tolerance_days: 3,
        },
    )
    .unwrap();
    assert_eq!(updated.amount_tolerance_paise, 500);
    assert_eq!(updated.date_tolerance_days, 3);
    assert_eq!(
        get_gstr2b_tolerance_settings(&s.db)
            .unwrap()
            .amount_tolerance_paise,
        500
    );
    assert!(
        set_gstr2b_tolerance_settings(
            &s.db,
            SetGstr2bToleranceInput {
                amount_tolerance_paise: 0,
                date_tolerance_days: 9999,
            },
        )
        .is_err()
    );
    let conn = s.db.0.lock().unwrap();
    let audits: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE entity = 'gstr2b_tolerance_settings'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audits, 1);
}

#[test]
fn untrusted_input_and_unverified_formats_are_refused() {
    let s = seed();
    // Empty file rejected.
    assert!(
        preview_received_invoice_import(
            &s.db,
            PreviewReceivedInvoiceInput {
                bytes: Vec::new(),
                file_name: Some("empty.csv".into()),
                gstin: s.biz_gstin.clone(),
                tax_period: Some("2026-05".into()),
                mapping: None,
            },
        )
        .is_err()
    );
    // Oversize file rejected.
    assert!(
        preview_received_invoice_import(
            &s.db,
            PreviewReceivedInvoiceInput {
                bytes: vec![b'a'; 5 * 1024 * 1024 + 1],
                file_name: Some("big.csv".into()),
                gstin: s.biz_gstin.clone(),
                tax_period: Some("2026-05".into()),
                mapping: None,
            },
        )
        .is_err()
    );
    // Invalid GSTIN in the selection rejected.
    assert!(
        preview_received_invoice_import(
            &s.db,
            PreviewReceivedInvoiceInput {
                bytes: csv_for(&s, &[]),
                file_name: Some("x.csv".into()),
                gstin: "not-a-gstin".into(),
                tax_period: Some("2026-05".into()),
                mapping: None,
            },
        )
        .is_err()
    );
    // Malformed row blocks commit and leaves nothing imported.
    let bad = csv_for(
        &s,
        &[format!(
            "{},Synthetic Supplier A,INV-1,not-a-date,invoice,abc,0,0,0,0,0,yes",
            valid_gstin("27", "VDPFU0939F")
        )],
    );
    assert!(
        commit_received_invoice_import(
            &s.db,
            CommitReceivedInvoiceInput {
                bytes: bad,
                file_name: Some("bad.csv".into()),
                gstin: s.biz_gstin.clone(),
                tax_period: Some("2026-05".into()),
                mapping: mapping(),
            },
        )
        .is_err()
    );
    let invoices = list_received_invoices(
        &s.db,
        ListReceivedInvoicesInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-05".into(),
            bucket: None,
        },
    )
    .unwrap();
    assert!(invoices.is_empty());
    // A row whose recipient GSTIN column does not match the selected GSTIN is an error.
    let wrong = format!(
        "Recipient GSTIN,Supplier GSTIN,Supplier Name,Invoice Number,Invoice Date,Document Type,Taxable Value,CGST,SGST,IGST,Cess,Invoice Total,ITC Eligible\n{},{},Synthetic Supplier A,INV-1,2026-05-10,invoice,100.00,9.00,9.00,0,0,118.00,yes\n",
        valid_gstin("29", "AABCU9603R"),
        valid_gstin("27", "VDPFU0939F")
    );
    let preview = preview_received_invoice_import(
        &s.db,
        PreviewReceivedInvoiceInput {
            bytes: wrong.into_bytes(),
            file_name: Some("wrong.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-05".into()),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(preview.error_rows, 1);
    assert!(
        preview.rows[0]
            .errors
            .iter()
            .any(|e| e.contains("does not match the selected GSTIN"))
    );
    // Row cap enforced.
    let mut huge = String::from(
        "Supplier GSTIN,Supplier Name,Invoice Number,Invoice Date,Document Type,Taxable Value,CGST,SGST,IGST,Cess,Invoice Total,ITC Eligible\n",
    );
    for i in 0..5001 {
        huge.push_str(&format!(
            "{},Supplier,INV-{i},2026-05-10,invoice,100.00,9.00,9.00,0,0,118.00,yes\n",
            valid_gstin("27", "VDPFU0939F")
        ));
    }
    assert!(
        preview_received_invoice_import(
            &s.db,
            PreviewReceivedInvoiceInput {
                bytes: huge.into_bytes(),
                file_name: Some("huge.csv".into()),
                gstin: s.biz_gstin.clone(),
                tax_period: Some("2026-05".into()),
                mapping: None,
            },
        )
        .is_err()
    );
    // Official JSON uploads are refused as unverified (B12b).
    let json = br#"{"gstin":"27AAPFU0939F1ZV","docdata":{}}"#;
    assert!(
        preview_received_invoice_import(
            &s.db,
            PreviewReceivedInvoiceInput {
                bytes: json.to_vec(),
                file_name: Some("gstr2b.json".into()),
                gstin: s.biz_gstin.clone(),
                tax_period: Some("2026-05".into()),
                mapping: None,
            },
        )
        .is_err()
    );
}

#[test]
fn date_tolerance_and_book_date_scope_are_respected() {
    let s = seed();
    // Book bill dated 2026-05-31; 2B invoice dated 2026-06-01 (next month).
    post_bill(&s, &s.vendor_a, "INV-31-26-27", "2026-05-31", "1.000");
    let va = valid_gstin("27", "VDPFU0939F");
    let bytes = csv_for(
        &s,
        &[format!(
            "{va},Synthetic Supplier A,INV-31-26-27,01-06-2026,invoice,100.00,9.00,9.00,0,0,118.00,yes"
        )],
    );
    commit_received_invoice_import(
        &s.db,
        CommitReceivedInvoiceInput {
            bytes,
            file_name: Some("edge.csv".into()),
            gstin: s.biz_gstin.clone(),
            tax_period: Some("2026-06".into()),
            mapping: mapping(),
        },
    )
    .unwrap();
    // June period only looks at June book bills, so the May bill is not a candidate.
    let rows = get_gstr2b_reconciliation(
        &s.db,
        ReconciliationInput {
            gstin: s.biz_gstin.clone(),
            tax_period: "2026-06".into(),
            date_tolerance_days: Some(5),
            amount_tolerance_paise: Some(0),
        },
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bucket, "only_in_2b");
}
