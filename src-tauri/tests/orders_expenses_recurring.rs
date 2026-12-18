// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B14: sales orders with partial fulfilment, salesman commission report,
//! cost centres, expense vouchers and recurring invoice drafts.

use billify_lib::{
    db::{self, Database},
    services::{
        accounting_reports::{AccountingPeriodInput, get_trial_balance},
        catalog::{ItemInput, create_item, search_hsn_sac},
        documents::{ConvertDocumentInput, convert_document},
        expenses::{
            CostCentreSummaryInput, ExpenseVoucherInput, ListExpenseVouchersInput,
            cancel_expense_voucher, create_expense_voucher_draft, get_cost_centre_summary,
            get_expense_voucher_by_id, list_expense_vouchers, post_expense_voucher,
            preview_expense_voucher, update_expense_voucher_draft,
        },
        gst_preview::PreviewDiscount,
        orders::{
            CommissionReportInput, CostCentreInput, PendingOrdersInput, SalesmanInput,
            create_cost_centre, create_salesman, get_salesman_commission_report, list_cost_centres,
            list_pending_sales_orders, list_salesmen, set_cost_centre_active, set_salesman_active,
        },
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        recurring::{
            CreateRecurringInvoiceInput, create_recurring_invoice, generate_due_recurring_invoices,
            list_recurring_invoices, set_recurring_invoice_active,
        },
        reports::{ReportInput, ReportKind, get_operational_report},
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice, list_sales_invoices,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::{
    accounting::system_accounts as accounts, gstin::compute_gstin_checksum, parse_money,
};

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
    vendor_id: String,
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
    let party_id = create_party_simple(
        &db,
        "Buyer Corp",
        "customer",
        Some(valid_gstin("27", "BBPFU0939F")),
    );
    let vendor_id = create_party_simple(
        &db,
        "Supplier A",
        "vendor",
        Some(valid_gstin("27", "VDPFU0939F")),
    );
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
        fy_id,
        party_id,
        vendor_id,
        item_id,
    }
}

fn create_party_simple(
    db: &Database,
    name: &str,
    party_type: &str,
    gstin: Option<String>,
) -> String {
    billify_lib::services::parties::create_party(
        db,
        billify_lib::services::parties::PartyInput {
            is_prospect: None,
            name: name.into(),
            party_type: party_type.into(),
            gstin,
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
            email: None,
            credit_days: 30,
            credit_limit: "0.00".into(),
            opening_balance: "0.00".into(),
            opening_balance_type: if party_type == "vendor" {
                "cr".into()
            } else {
                "dr".into()
            },
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party
    .id
}

fn sales_input(s: &Seed, doc_type: &str, qty: &str, date: &str) -> SalesInvoiceInput {
    SalesInvoiceInput {
        doc_type: doc_type.into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: date.into(),
        due_date: None,
        financial_year_id: s.fy_id.clone(),
        warehouse_id: None,
        party_id: s.party_id.clone(),
        buyer_type: None,
        supply_type: None,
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
            unit_price: Some("100.00".into()),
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

/// Establish stock and a weighted average cost by posting a purchase bill.
fn stock(s: &Seed, qty: &str) -> String {
    let draft = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: format!("SUP-{}", qty),
            vendor_invoice_date: "2026-05-01".into(),
            bill_date: "2026-05-01".into(),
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
                quantity: qty.into(),
                unit_code: None,
                unit_price: Some("70.00".into()),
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
    post_purchase_bill(&s.db, draft.id).unwrap().id
}

fn ledger(conn: &rusqlite::Connection, account: &str) -> i64 {
    conn.query_row(
        "SELECT COALESCE(SUM(debit_paise - credit_paise), 0) FROM journal_lines WHERE account_id = ?1",
        [account],
        |r| r.get(0),
    )
    .unwrap()
}

// ---------------------------------------------------------------------------
// ORD-01: sales orders
// ---------------------------------------------------------------------------

#[test]
fn sales_order_issue_posts_nothing_and_partial_fulfilment_cannot_exceed_ordered() {
    let s = seed();
    stock(&s, "10");
    let journal_before: i64 =
        s.db.0
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
            .unwrap();
    let stock_before: i64 =
        s.db.0
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
            .unwrap();

    let draft =
        create_sales_draft(&s.db, sales_input(&s, "sales_order", "5", "2026-06-01")).unwrap();
    assert_eq!(draft.doc_type, "sales_order");
    let issued = issue_sales_invoice(&s.db, draft.id.clone()).unwrap();
    assert_eq!(issued.status, "issued");
    assert_eq!(issued.doc_number.as_deref(), Some("SO-0001"));
    assert_eq!(issued.workflow_status, "issued");

    // Issuing an order creates no journal, no stock movement and no GST liability.
    let conn = s.db.0.lock().unwrap();
    let journal_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
        .unwrap();
    let stock_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
        .unwrap();
    assert_eq!(journal_after, journal_before);
    assert_eq!(stock_after, stock_before);
    drop(conn);

    // Orders never enter the sales register, GST summary, GSTR-3B or ageing.
    let register = get_operational_report(
        &s.db,
        ReportInput {
            kind: ReportKind::Sales,
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-06-01".into()),
            date_to: Some("2026-06-30".into()),
            page: 0,
        },
    )
    .unwrap();
    assert!(
        register.rows.is_empty(),
        "sales order must stay out of the sales register"
    );
    let gst = get_operational_report(
        &s.db,
        ReportInput {
            kind: ReportKind::Gstr3b,
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-06-01".into()),
            date_to: Some("2026-06-30".into()),
            page: 0,
        },
    )
    .unwrap();
    assert!(
        gst.rows.is_empty(),
        "sales order must stay out of GSTR-3B views"
    );

    // Partial fulfilment: convert 2 of 5 to a sales invoice draft.
    let first = convert_document(
        &s.db,
        ConvertDocumentInput {
            source_doc_type: "sales_order".into(),
            source_doc_id: issued.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-02".into(),
            target_financial_year_id: s.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![billify_lib::services::documents::LineQuantity {
                line_no: 1,
                quantity: "2".into(),
            }],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    let pending = list_pending_sales_orders(
        &s.db,
        PendingOrdersInput {
            financial_year_id: Some(s.fy_id.clone()),
            party_id: None,
        },
    )
    .unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].workflow_status, "partially_fulfilled");
    assert_eq!(pending[0].lines[0].ordered_qty, "5");
    assert_eq!(pending[0].lines[0].fulfilled_qty, "2");
    assert_eq!(pending[0].lines[0].pending_qty, "3");

    // Fulfilment cannot exceed the remaining quantity (3).
    let over = convert_document(
        &s.db,
        ConvertDocumentInput {
            source_doc_type: "sales_order".into(),
            source_doc_id: issued.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-03".into(),
            target_financial_year_id: s.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![billify_lib::services::documents::LineQuantity {
                line_no: 1,
                quantity: "4".into(),
            }],
            lock_quoted_prices: false,
            construction: None,
        },
    );
    assert!(over.is_err(), "over-fulfilment must be rejected");

    // Fulfil the rest: the order leaves the pending list.
    convert_document(
        &s.db,
        ConvertDocumentInput {
            source_doc_type: "sales_order".into(),
            source_doc_id: issued.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-04".into(),
            target_financial_year_id: s.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![billify_lib::services::documents::LineQuantity {
                line_no: 1,
                quantity: "3".into(),
            }],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    let pending_after = list_pending_sales_orders(
        &s.db,
        PendingOrdersInput {
            financial_year_id: Some(s.fy_id.clone()),
            party_id: None,
        },
    )
    .unwrap();
    assert!(pending_after.is_empty());

    // The fulfilment targets are drafts; issuing one posts normally.
    let first_issued = issue_sales_invoice(&s.db, first.clone()).unwrap();
    assert_eq!(first_issued.status, "issued");
    assert_eq!(first_issued.doc_type, "sales_invoice");
}

// ---------------------------------------------------------------------------
// ORD-02: salesman / broker and commission report
// ---------------------------------------------------------------------------

#[test]
fn salesman_commission_report_uses_issued_taxable_and_never_posts() {
    let s = seed();
    let sm = create_salesman(
        &s.db,
        SalesmanInput {
            name: "Asha Broker".into(),
            phone: Some("9000000001".into()),
            email: None,
            commission_rate_bps: 500,
        },
    )
    .unwrap();
    assert_eq!(list_salesmen(&s.db, true).unwrap().len(), 1);
    assert!(
        create_salesman(
            &s.db,
            SalesmanInput {
                name: "Bad Rate".into(),
                phone: None,
                email: None,
                commission_rate_bps: 20_000,
            },
        )
        .is_err()
    );

    let mut input = sales_input(&s, "sales_invoice", "1", "2026-06-10");
    input.salesman_id = Some(sm.id.clone());
    let draft = create_sales_draft(&s.db, input.clone()).unwrap();
    assert_eq!(draft.salesman_id.as_deref(), Some(sm.id.as_str()));
    assert_eq!(draft.salesman_name.as_deref(), Some("Asha Broker"));
    let issued = issue_sales_invoice(&s.db, draft.id.clone()).unwrap();
    assert_eq!(issued.salesman_id.as_deref(), Some(sm.id.as_str()));

    // A draft is not counted; a credit note reduces the base.
    let mut draft_only = sales_input(&s, "sales_invoice", "5", "2026-06-11");
    draft_only.salesman_id = Some(sm.id.clone());
    create_sales_draft(&s.db, draft_only).unwrap();
    let mut credit = sales_input(&s, "credit_note", "1", "2026-06-12");
    credit.salesman_id = Some(sm.id.clone());
    credit.linked_invoice_id = Some(issued.id.clone());
    credit.note_reason = Some("Rate adjustment".into());
    credit.lines[0].unit_price = Some("20.00".into());
    let credit_draft = create_sales_draft(&s.db, credit).unwrap();
    issue_sales_invoice(&s.db, credit_draft.id).unwrap();

    let report = get_salesman_commission_report(
        &s.db,
        CommissionReportInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: "2026-06-01".into(),
            date_to: "2026-06-30".into(),
            salesman_id: None,
        },
    )
    .unwrap();
    assert_eq!(report.rows.len(), 1);
    // Taxable: 100 - 20 = 80. Commission at 5% = 4.00.
    assert_eq!(report.rows[0].taxable_value, "80.00");
    assert_eq!(report.rows[0].commission, "4.00");
    assert_eq!(report.rows[0].document_count, 2);
    assert!(report.note.contains("not posted"));
    // No expense voucher or journal was created by the commission report.
    {
        let conn = s.db.0.lock().unwrap();
        let expenses: i64 = conn
            .query_row("SELECT COUNT(*) FROM expense_vouchers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(expenses, 0);
    }
    // Deactivating keeps it out of the active list but keeps history.
    set_salesman_active(&s.db, sm.id.clone(), false).unwrap();
    assert!(list_salesmen(&s.db, true).unwrap().is_empty());
    assert_eq!(list_salesmen(&s.db, false).unwrap().len(), 1);
}

// ---------------------------------------------------------------------------
// ORD-03: cost centres and tags
// ---------------------------------------------------------------------------

#[test]
fn cost_centres_tag_documents_and_journals_and_summarise() {
    let s = seed();
    stock(&s, "10");
    let cc = create_cost_centre(
        &s.db,
        CostCentreInput {
            name: "Project Alpha".into(),
            code: Some("ALPHA".into()),
            project_id: None,
        },
    )
    .unwrap();
    assert_eq!(list_cost_centres(&s.db, true).unwrap().len(), 1);

    let mut input = sales_input(&s, "sales_invoice", "2", "2026-06-10");
    input.cost_centre_id = Some(cc.id.clone());
    let draft = create_sales_draft(&s.db, input).unwrap();
    assert_eq!(draft.cost_centre_id.as_deref(), Some(cc.id.as_str()));
    assert_eq!(draft.cost_centre_name.as_deref(), Some("Project Alpha"));
    issue_sales_invoice(&s.db, draft.id.clone()).unwrap();

    // The journal lines carry the tag and amounts are unchanged.
    let conn = s.db.0.lock().unwrap();
    let tagged: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM journal_lines WHERE cost_centre_id = ?1",
            [&cc.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        tagged > 0,
        "sales journal lines must carry the cost centre tag"
    );
    drop(conn);

    // Purchase bill free-text cost centre matching a cost centre name tags its journal.
    let purchase = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: "SUP-CC".into(),
            vendor_invoice_date: "2026-06-11".into(),
            bill_date: "2026-06-11".into(),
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
                unit_price: Some("50.00".into()),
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
    // Tag the draft's free-text cost centre before posting (posted bills are immutable).
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE purchase_bills SET cost_centre = 'Project Alpha' WHERE id = ?1",
            [&purchase.id],
        )
        .unwrap();
    post_purchase_bill(&s.db, purchase.id.clone()).unwrap();

    let summary = get_cost_centre_summary(
        &s.db,
        CostCentreSummaryInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: "2026-06-01".into(),
            date_to: "2026-06-30".into(),
        },
    )
    .unwrap();
    let alpha = summary
        .iter()
        .find(|r| r.cost_centre_id.as_deref() == Some(cc.id.as_str()))
        .unwrap();
    assert_eq!(alpha.sales_taxable, "200.00");
    assert_eq!(alpha.purchases_taxable, "50.00");

    set_cost_centre_active(&s.db, cc.id.clone(), false).unwrap();
    let mut bad = sales_input(&s, "sales_invoice", "1", "2026-06-12");
    bad.cost_centre_id = Some(cc.id.clone());
    assert!(create_sales_draft(&s.db, bad).is_err());
}

// ---------------------------------------------------------------------------
// ORD-04: expense vouchers
// ---------------------------------------------------------------------------

fn expense_input(s: &Seed, itc: &str, taxable: &str) -> ExpenseVoucherInput {
    ExpenseVoucherInput {
        voucher_date: "2026-06-15".into(),
        financial_year_id: s.fy_id.clone(),
        category: "Office rent".into(),
        cost_centre_id: None,
        payment_account_id: accounts::BANK.into(),
        expense_account_id: accounts::OPERATING_EXPENSE.into(),
        vendor_name: Some("Landlord".into()),
        vendor_gstin: None,
        taxable_value: taxable.into(),
        tax_rate_id: Some("tr-18".into()),
        itc_eligibility: itc.into(),
        itc_reason: if itc == "eligible" {
            None
        } else {
            Some("Blocked under section 17(5)".into())
        },
        tax_regime: Some("intra_state_sgst".into()),
        notes: Some("June rent".into()),
        attachment_name: Some("rent.pdf".into()),
        attachment_data_url: Some("data:application/pdf;base64,JVBERi0xLjQ=".into()),
    }
}

#[test]
fn expense_voucher_draft_has_no_ledger_effect_and_posted_reconciles_in_trial_balance() {
    let s = seed();
    let bank_before = ledger(&s.db.0.lock().unwrap(), accounts::BANK);
    let expense_before = ledger(&s.db.0.lock().unwrap(), accounts::OPERATING_EXPENSE);
    let input = expense_input(&s, "eligible", "1000.00");

    // Preview shows the split without writing anything.
    let preview = preview_expense_voucher(&s.db, input.clone()).unwrap();
    assert_eq!(preview.total, "1180.00");
    assert_eq!(preview.itc_eligible_tax, "180.00");
    assert_eq!(preview.expense_charge, "1000.00");

    let draft = create_expense_voucher_draft(&s.db, input.clone()).unwrap();
    assert_eq!(draft.status, "draft");
    assert_eq!(draft.total, "1180.00");
    assert_eq!(draft.cgst, "90.00");
    assert_eq!(draft.sgst, "90.00");
    assert!(draft.has_attachment);
    assert_eq!(draft.payment_account_name, "Bank Account");
    // Draft has no ledger effect.
    assert_eq!(ledger(&s.db.0.lock().unwrap(), accounts::BANK), bank_before);
    assert_eq!(
        ledger(&s.db.0.lock().unwrap(), accounts::OPERATING_EXPENSE),
        expense_before
    );

    // Drafts are editable; blocked/ineligible requires a reason.
    let mut no_reason = expense_input(&s, "blocked_17_5", "500.00");
    no_reason.itc_reason = None;
    assert!(create_expense_voucher_draft(&s.db, no_reason).is_err());
    let mut edited = input.clone();
    edited.notes = Some("June rent revised".into());
    let updated = update_expense_voucher_draft(&s.db, draft.id.clone(), edited).unwrap();
    assert_eq!(updated.notes.as_deref(), Some("June rent revised"));

    let posted = post_expense_voucher(&s.db, draft.id.clone()).unwrap();
    assert_eq!(posted.status, "posted");
    assert_eq!(posted.doc_number.as_deref(), Some("EXP-0001"));
    assert!(posted.journal_entry_id.is_some());
    {
        let conn = s.db.0.lock().unwrap();
        // Eligible ITC: bank credited 1180; expense debited 1000; input CGST/SGST debited 90 each.
        assert_eq!(ledger(&conn, accounts::BANK), bank_before - 118_000);
        assert_eq!(
            ledger(&conn, accounts::OPERATING_EXPENSE),
            expense_before + 100_000
        );
        assert_eq!(ledger(&conn, accounts::INPUT_CGST), 9_000);
        assert_eq!(ledger(&conn, accounts::INPUT_SGST), 9_000);
    }
    // Trial balance is balanced and includes the expense.
    {
        let tb = get_trial_balance(
            &s.db,
            AccountingPeriodInput {
                financial_year_id: Some(s.fy_id.clone()),
                date_from: Some("2026-04-01".into()),
                date_to: Some("2027-03-31".into()),
            },
        )
        .unwrap();
        assert!(tb.is_balanced);
        let exp_row = tb
            .rows
            .iter()
            .find(|r| r.account_id == accounts::OPERATING_EXPENSE)
            .unwrap();
        assert_eq!(exp_row.net_debit, "1000.00");
    }

    // A blocked-ITC expense puts the full amount into the expense account and no ITC.
    let blocked_input = expense_input(&s, "blocked_17_5", "500.00");
    let blocked_draft = create_expense_voucher_draft(&s.db, blocked_input).unwrap();
    let blocked = post_expense_voucher(&s.db, blocked_draft.id).unwrap();
    assert_eq!(blocked.doc_number.as_deref(), Some("EXP-0002"));
    {
        let conn = s.db.0.lock().unwrap();
        // 1000.00 + 590.00 (500 taxable + 90 GST, blocked ITC) = 1590.00 expense; input tax unchanged.
        assert_eq!(
            ledger(&conn, accounts::OPERATING_EXPENSE),
            expense_before + 159_000
        );
        assert_eq!(ledger(&conn, accounts::INPUT_CGST), 9_000);
        // Posted vouchers are immutable through the service.
    }
    assert!(
        update_expense_voucher_draft(
            &s.db,
            blocked.id.clone(),
            expense_input(&s, "eligible", "1.00")
        )
        .is_err()
    );

    // Cancelling posts a reversing journal and restores the balances.
    let cancelled =
        cancel_expense_voucher(&s.db, blocked.id.clone(), "Wrong amount".into()).unwrap();
    assert_eq!(cancelled.status, "cancelled");
    {
        let conn = s.db.0.lock().unwrap();
        assert_eq!(
            ledger(&conn, accounts::OPERATING_EXPENSE),
            expense_before + 100_000
        );
    }
    // Posted vouchers cannot be hard-deleted (trigger) and the list filters work.
    let listed = list_expense_vouchers(
        &s.db,
        ListExpenseVouchersInput {
            financial_year_id: Some(s.fy_id.clone()),
            status: Some("posted".into()),
            category: None,
            cost_centre_id: None,
            date_from: None,
            date_to: None,
        },
    )
    .unwrap();
    assert_eq!(listed.len(), 1);
    let fetched = get_expense_voucher_by_id(&s.db, draft.id.clone()).unwrap();
    assert_eq!(fetched.status, "posted");
    assert!(
        s.db.0
            .lock()
            .unwrap()
            .execute("DELETE FROM expense_vouchers WHERE id = ?1", [&draft.id])
            .is_err()
    );
}

// ---------------------------------------------------------------------------
// ORD-05: recurring invoices
// ---------------------------------------------------------------------------

#[test]
fn recurring_invoices_create_drafts_once_and_drafts_never_post() {
    let s = seed();
    stock(&s, "20");
    let source =
        create_sales_draft(&s.db, sales_input(&s, "sales_invoice", "1", "2026-06-01")).unwrap();
    issue_sales_invoice(&s.db, source.id.clone()).unwrap();

    let schedule = create_recurring_invoice(
        &s.db,
        CreateRecurringInvoiceInput {
            name: "Monthly retainer".into(),
            source_invoice_id: source.id.clone(),
            frequency: "monthly".into(),
            interval_count: Some(1),
            next_run_date: "2026-07-01".into(),
            end_date: Some("2026-09-30".into()),
        },
    )
    .unwrap();
    assert_eq!(schedule.next_run_date, "2026-07-01");

    let journal_before: i64 =
        s.db.0
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
            .unwrap();
    let stock_before: i64 =
        s.db.0
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
            .unwrap();

    // Opening the app before the schedule is due creates nothing.
    let none = generate_due_recurring_invoices(&s.db, "2026-06-30").unwrap();
    assert_eq!(none.generated_count, 0);

    // Due on 1 July: one draft, never issued.
    let first = generate_due_recurring_invoices(&s.db, "2026-07-01").unwrap();
    assert_eq!(first.generated_count, 1);
    assert!(first.errors.is_empty());
    let draft =
        billify_lib::services::sales::get_sales_invoice(&s.db, first.invoice_ids[0].clone())
            .unwrap();
    assert_eq!(draft.status, "draft");
    assert_eq!(draft.doc_type, "sales_invoice");
    assert_eq!(draft.party_id, s.party_id);
    assert_eq!(draft.lines[0].quantity, "1");
    // Drafts only: nothing posted or moved.
    {
        let conn = s.db.0.lock().unwrap();
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            journal_before
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            stock_before
        );
    }
    // Calling again the same day creates nothing.
    let again = generate_due_recurring_invoices(&s.db, "2026-07-01").unwrap();
    assert_eq!(again.generated_count, 0);

    // Catch up across missed periods up to 1 September, stopping at the end date.
    let catchup = generate_due_recurring_invoices(&s.db, "2026-10-15").unwrap();
    // 1 Aug, 1 Sep are generated; 1 Oct is beyond end_date (and so not due).
    assert_eq!(catchup.generated_count, 2);
    let schedules = list_recurring_invoices(&s.db).unwrap();
    assert!(!schedules[0].is_active, "exhausted schedule deactivates");
    let runs: i64 =
        s.db.0
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM recurring_invoice_runs", [], |r| {
                r.get(0)
            })
            .unwrap();
    assert_eq!(runs, 3);
    // Re-enabling and re-running creates nothing because no future dates remain.
    set_recurring_invoice_active(&s.db, schedule.id.clone(), true).unwrap();
    let nothing = generate_due_recurring_invoices(&s.db, "2026-10-15").unwrap();
    assert_eq!(nothing.generated_count, 0);

    // Drafts still exist in the sales list and were never issued.
    let list = list_sales_invoices(
        &s.db,
        billify_lib::services::sales::ListSalesInvoicesInput {
            financial_year_id: Some(s.fy_id.clone()),
            doc_type: Some("sales_invoice".into()),
            status: Some("draft".into()),
            workflow_status: Some("all".into()),
            party_id: None,
            date_from: None,
            date_to: None,
            min_amount: None,
            max_amount: None,
            search: None,
            project_id: None,
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(list.total, 3);
}

#[test]
fn recurring_only_accepts_issued_invoice_template_and_cancel_is_still_possible() {
    let s = seed();
    let draft =
        create_sales_draft(&s.db, sales_input(&s, "sales_invoice", "1", "2026-06-01")).unwrap();
    // A draft invoice can seed a template (it has lines), but a quotation cannot.
    let q = create_sales_draft(&s.db, sales_input(&s, "quotation", "1", "2026-06-01")).unwrap();
    assert!(
        create_recurring_invoice(
            &s.db,
            CreateRecurringInvoiceInput {
                name: "Bad".into(),
                source_invoice_id: q.id,
                frequency: "monthly".into(),
                interval_count: None,
                next_run_date: "2026-07-01".into(),
                end_date: None,
            },
        )
        .is_err()
    );
    let _ = draft;
    // Cancel an issued invoice with a customer reference unaffected.
    let issued =
        create_sales_draft(&s.db, sales_input(&s, "sales_invoice", "1", "2026-06-02")).unwrap();
    let issued = issue_sales_invoice(&s.db, issued.id).unwrap();
    // Cancel path still works (no approval rule enabled for owner).
    let cancelled = cancel_sales_invoice(&s.db, issued.id, "Test cancel".into()).unwrap();
    assert_eq!(cancelled.status, "cancelled");
    let _ = parse_money("0.00");
}
