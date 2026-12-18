// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Regression tests for the P07–P10 commercial document backend.

#![allow(clippy::field_reassign_with_default)]

use billify_lib::{
    db::{self, Database},
    services::{
        AppError,
        catalog::{ItemInput, create_item, search_hsn_sac},
        construction::{ProjectInput, WorkOrderInput, create_project, create_work_order},
        documents::{
            CommercialDetailsDto, ConstructionConversionInput, ConvertDocumentInput, LineQuantity,
            SaveCommercialDetailsInput, TransitionDocumentInput, convert_document,
            get_commercial_details, get_document_workflow, link_advance_receipt,
            list_open_purchase_orders, list_pending_returns, mark_challan_delivered,
            revise_quotation, save_commercial_details, transition_document,
        },
        gst_preview::PreviewDiscount,
        inventory::{OpeningStockInput, get_current_wac, set_opening_stock},
        parties::{PartyInput, create_party, create_prospect},
        payments::{
            AgeingQueryInput, PartyLedgerInput, RecordPaymentInput, get_outstanding_ageing,
            get_party_ledger, record_payment,
        },
        purchases::{
            ListPurchaseBillsInput, PurchaseBillInput, PurchaseBillLineInput,
            create_purchase_draft, get_purchase_bill, last_po_rates, list_purchase_bills,
            post_purchase_bill, update_purchase_draft,
        },
        sales::{
            ListSalesInvoicesInput, SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice,
            create_sales_draft, duplicate_sales_document_as_type, get_sales_invoice,
            issue_sales_invoice, list_sales_invoices, update_sales_draft,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;
use chrono::{Duration, Local};
use rusqlite::params;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    format!("{prefix}{}", compute_gstin_checksum(&prefix).unwrap())
}

struct Fixture {
    db: Database,
    _dir: tempfile::TempDir,
    fy_id: String,
    party_id: String,
    item_id: String,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("commercial.sqlite")).unwrap();
    let biz_pan = "AAPFU0939F";
    let setup = complete_setup(
        &db,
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
    let party = create_party(
        &db,
        PartyInput {
            name: "Buyer Corp".into(),
            party_type: "customer".into(),
            gstin: Some(valid_gstin("27", "BBPFU0939F")),
            pan: None,
            billing_address_line1: Some("10 FC Road".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("411004".into()),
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
            is_prospect: None,
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party;
    let hsn_id = search_hsn_sac(&db, Some("8471".into()), None).unwrap()[0]
        .id
        .clone();
    let item = create_item(
        &db,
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
            reorder_level: 2,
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
    set_opening_stock(
        &db,
        OpeningStockInput {
            item_id: item.id.clone(),
            warehouse_id: None,
            as_of_date: "2026-06-01".into(),
            quantity: "100".into(),
            unit_cost: Some("70.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    Fixture {
        db,
        _dir: dir,
        fy_id: setup.financial_year_id.unwrap(),
        party_id: party.id,
        item_id: item.id,
    }
}

fn line(item_id: &str, optional: bool) -> SalesInvoiceLineInput {
    SalesInvoiceLineInput {
        item_id: item_id.into(),
        quantity: "1".into(),
        unit_price: Some("100.00".into()),
        discount: PreviewDiscount::None,
        tax_inclusive: Some(false),
        treatment: Some("taxable".into()),
        is_optional: Some(optional),
        packages: Some(3),
        gross_weight: Some("12.500".into()),
        net_weight: Some("12.000".into()),
        batch_no: Some("B-01".into()),
        serial_no: Some("S-01".into()),
        expiry_date: Some("2027-03-31".into()),
        condition_note: Some("Keep upright".into()),
        unit_code: None,
        scheme_discount_steps: None,
    }
}

fn sales_input(fx: &Fixture, doc_type: &str) -> SalesInvoiceInput {
    SalesInvoiceInput {
        doc_type: doc_type.into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: "2026-06-15".into(),
        due_date: Some("2026-07-15".into()),
        financial_year_id: fx.fy_id.clone(),
        warehouse_id: None,
        party_id: fx.party_id.clone(),
        buyer_type: None,
        supply_type: None,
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
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: None,
        cost_centre_id: None,
        lines: vec![line(&fx.item_id, false)],
    }
}

fn save_details(
    db: &Database,
    doc_type: &str,
    id: &str,
    details: CommercialDetailsDto,
) -> Result<CommercialDetailsDto, AppError> {
    save_commercial_details(
        db,
        SaveCommercialDetailsInput {
            doc_type: doc_type.into(),
            id: id.into(),
            details,
        },
    )
}

fn main_warehouse(db: &Database) -> String {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT id FROM warehouses WHERE is_default = 1 LIMIT 1",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn warehouse_qty(db: &Database, item_id: &str, warehouse_id: &str) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                  ELSE -quantity_thousandths END), 0)
         FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2",
        params![item_id, warehouse_id],
        |r| r.get(0),
    )
    .unwrap()
}

fn total_qty(db: &Database, item_id: &str) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN direction='in' THEN quantity_thousandths
                                  ELSE -quantity_thousandths END), 0)
         FROM stock_movements WHERE item_id = ?1",
        [item_id],
        |r| r.get(0),
    )
    .unwrap()
}

fn stock_movement_count(db: &Database, doc_id: &str) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM stock_movements WHERE source_doc_id = ?1",
        [doc_id],
        |r| r.get(0),
    )
    .unwrap()
}

fn journal_count(db: &Database, doc_id: &str) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM journal_entries WHERE source_doc_id = ?1",
        [doc_id],
        |r| r.get(0),
    )
    .unwrap()
}

fn yesterday() -> String {
    (Local::now().date_naive() - Duration::days(1))
        .format("%Y-%m-%d")
        .to_string()
}

fn today() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

#[test]
fn issued_commercial_documents_are_editable_until_a_terminal_workflow_state() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(issued.status, "issued");
    let original_number = issued.doc_number.clone().unwrap();

    // Still draft commercially: the full line rewrite is allowed, and the
    // accounting status/number stay untouched.
    let mut input = sales_input(&fx, "proforma_invoice");
    input.notes = Some("Edited while draft".into());
    input.lines[0].quantity = "2".into();
    let updated = update_sales_draft(&fx.db, issued.id.clone(), input).unwrap();
    assert_eq!(updated.status, "issued");
    assert_eq!(
        updated.doc_number.as_deref(),
        Some(original_number.as_str())
    );
    assert_eq!(updated.notes.as_deref(), Some("Edited while draft"));
    assert_eq!(updated.lines[0].quantity, "2");
    assert_eq!(updated.lines.len(), 1);

    // Sent is still an open commercial state.
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: issued.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();
    let mut input = sales_input(&fx, "proforma_invoice");
    input.notes = Some("Edited while sent".into());
    let updated = update_sales_draft(&fx.db, issued.id.clone(), input).unwrap();
    assert_eq!(updated.notes.as_deref(), Some("Edited while sent"));

    // Paid locks the document.
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: issued.id.clone(),
            to_status: "paid".into(),
            note: None,
        },
    )
    .unwrap();
    assert_eq!(
        update_sales_draft(
            &fx.db,
            issued.id.clone(),
            sales_input(&fx, "proforma_invoice")
        )
        .unwrap_err()
        .code,
        "IMMUTABLE_DOCUMENT"
    );

    // Converted likewise locks the source document.
    let converted_source =
        create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let converted_source = issue_sales_invoice(&fx.db, converted_source.id).unwrap();
    convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "proforma_invoice".into(),
            source_doc_id: converted_source.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-20".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    assert_eq!(
        update_sales_draft(
            &fx.db,
            converted_source.id,
            sales_input(&fx, "proforma_invoice")
        )
        .unwrap_err()
        .code,
        "IMMUTABLE_DOCUMENT"
    );

    // A cancelled commercial document is locked even if its workflow was open.
    let cancelled_source =
        create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let cancelled_source = issue_sales_invoice(&fx.db, cancelled_source.id).unwrap();
    cancel_sales_invoice(&fx.db, cancelled_source.id.clone(), "Buyer withdrew".into()).unwrap();
    assert_eq!(
        update_sales_draft(
            &fx.db,
            cancelled_source.id,
            sales_input(&fx, "proforma_invoice")
        )
        .unwrap_err()
        .code,
        "IMMUTABLE_DOCUMENT"
    );
}

#[test]
fn only_open_quotations_can_be_revised() {
    let fx = fixture();
    let proforma = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let proforma = issue_sales_invoice(&fx.db, proforma.id).unwrap();
    assert_eq!(
        revise_quotation(&fx.db, proforma.id).unwrap_err().code,
        "VALIDATION_ERROR"
    );

    let quotation = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    let quotation = issue_sales_invoice(&fx.db, quotation.id).unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "quotation".into(),
            id: quotation.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "quotation".into(),
            id: quotation.id.clone(),
            to_status: "rejected".into(),
            note: None,
        },
    )
    .unwrap();
    assert_eq!(
        revise_quotation(&fx.db, quotation.id).unwrap_err().code,
        "INVALID_STATE"
    );
}

#[test]
fn prospect_party_needs_name_and_phone_and_becomes_visible_when_invoiced() {
    let fx = fixture();
    let prospect =
        create_prospect(&fx.db, "Prospect One".into(), Some("9876543210".into())).unwrap();
    assert!(prospect.party.is_prospect);
    assert!(prospect.party.gstin.is_none());
    assert_eq!(prospect.party.phone.as_deref(), Some("9876543210"));

    let ageing = get_outstanding_ageing(
        &fx.db,
        AgeingQueryInput {
            as_of_date: "2026-06-30".into(),
            party_id: None,
            financial_year_id: None,
        },
    )
    .unwrap();
    assert!(
        ageing
            .parties
            .iter()
            .all(|p| p.party_id != prospect.party.id)
    );
    assert_eq!(
        get_party_ledger(
            &fx.db,
            PartyLedgerInput {
                party_id: prospect.party.id.clone(),
                from_date: None,
                to_date: None,
                project_id: None,
            }
        )
        .unwrap_err()
        .code,
        "NOT_FOUND",
        "a prospect has no ledger until invoiced"
    );

    let mut input = sales_input(&fx, "sales_invoice");
    input.party_id = prospect.party.id.clone();
    input.buyer_type = Some("unregistered".into());
    input.supply_type = Some("b2c".into());
    let draft = create_sales_draft(&fx.db, input).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(issued.status, "issued");

    let stored: i64 = {
        let conn = fx.db.0.lock().unwrap();
        conn.query_row(
            "SELECT is_prospect FROM parties WHERE id = ?1",
            [&prospect.party.id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(stored, 0, "invoicing a prospect clears the prospect flag");

    let ageing = get_outstanding_ageing(
        &fx.db,
        AgeingQueryInput {
            as_of_date: "2026-06-30".into(),
            party_id: None,
            financial_year_id: None,
        },
    )
    .unwrap();
    assert!(
        ageing
            .parties
            .iter()
            .any(|p| p.party_id == prospect.party.id),
        "an invoiced prospect appears in receivables ageing"
    );
}

#[test]
fn quotation_revision_clones_lines_and_commercial_terms_and_supersedes_previous() {
    let fx = fixture();
    let mut input = sales_input(&fx, "quotation");
    input.lines = vec![line(&fx.item_id, false), line(&fx.item_id, true)];
    let draft = create_sales_draft(&fx.db, input).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.valid_until = Some("2026-07-31".into());
    details.subject = Some("Supply of routers".into());
    save_details(&fx.db, "quotation", &draft.id, details).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();
    let original_number = issued.doc_number.clone().unwrap();

    let revision = revise_quotation(&fx.db, issued.id.clone()).unwrap();
    assert_eq!(revision.doc_type, "quotation");
    assert_eq!(revision.status, "draft");
    assert_eq!(revision.workflow_status, "draft");
    assert_eq!(
        revision.doc_number.as_deref(),
        Some(original_number.as_str())
    );
    let commercial = revision.commercial.as_ref().unwrap();
    assert_eq!(commercial.revision, 1);
    assert_eq!(commercial.subject.as_deref(), Some("Supply of routers"));
    assert_eq!(commercial.valid_until.as_deref(), Some("2026-07-31"));
    assert_eq!(revision.lines.len(), 2);
    assert!(revision.lines[1].is_optional);
    assert_eq!(revision.lines[1].batch_no.as_deref(), Some("B-01"));

    let previous = get_sales_invoice(&fx.db, issued.id).unwrap();
    assert_eq!(previous.workflow_status, "superseded");
    assert_eq!(
        update_sales_draft(&fx.db, previous.id.clone(), sales_input(&fx, "quotation"))
            .unwrap_err()
            .code,
        "IMMUTABLE_DOCUMENT"
    );

    // Issuing the revision keeps the shared quotation number.
    let issued_revision = issue_sales_invoice(&fx.db, revision.id).unwrap();
    assert_eq!(
        issued_revision.doc_number.as_deref(),
        Some(original_number.as_str())
    );
}

#[test]
fn optional_quotation_lines_are_stored_but_excluded_from_totals() {
    let fx = fixture();
    let mut input = sales_input(&fx, "quotation");
    input.lines = vec![line(&fx.item_id, false), line(&fx.item_id, true)];
    let draft = create_sales_draft(&fx.db, input).unwrap();
    // One taxable line of Rs 100 + 18% = Rs 118.00.
    assert_eq!(draft.total_taxable, "100.00");
    assert_eq!(draft.grand_total, "118.00");
    assert_eq!(draft.lines.len(), 2);
    assert!(draft.lines[1].is_optional);
    assert_eq!(draft.lines[1].line_total, "118.00");
    // The HSN summary counts only the non-optional line.
    assert_eq!(draft.hsn_summary.len(), 1);
    assert_eq!(draft.hsn_summary[0].taxable_value, "100.00");
}

#[test]
fn proforma_expires_on_read_and_rejects_illegal_transitions() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.valid_until = Some(yesterday());
    save_details(&fx.db, "proforma_invoice", &draft.id, details).unwrap();

    let workflow =
        get_document_workflow(&fx.db, "proforma_invoice".into(), draft.id.clone()).unwrap();
    assert!(workflow.expired);

    let illegal = transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: draft.id.clone(),
            to_status: "paid".into(),
            note: None,
        },
    );
    assert_eq!(illegal.unwrap_err().code, "INVALID_STATE");

    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: draft.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();
    let paid = transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: draft.id,
            to_status: "paid".into(),
            note: None,
        },
    )
    .unwrap();
    assert_eq!(paid.workflow_status, "paid");
}

#[test]
fn proforma_advance_receipt_transfers_to_the_converted_invoice() {
    let fx = fixture();
    let proforma = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let issued_proforma = issue_sales_invoice(&fx.db, proforma.id).unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: issued_proforma.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();

    let receipt = record_payment(
        &fx.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: fx.party_id.clone(),
            financial_year_id: fx.fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-16".into(),
            mode: "cash".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "100.00".into(),
            notes: Some("Advance".into()),
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();
    link_advance_receipt(&fx.db, issued_proforma.id.clone(), receipt.id.clone()).unwrap();
    assert_eq!(
        get_document_workflow(
            &fx.db,
            "proforma_invoice".into(),
            issued_proforma.id.clone()
        )
        .unwrap()
        .workflow_status,
        "paid"
    );

    let invoice_id = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "proforma_invoice".into(),
            source_doc_id: issued_proforma.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-20".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();

    let reference: Option<String> = {
        let conn = fx.db.0.lock().unwrap();
        conn.query_row(
            "SELECT reference_text FROM sales_invoices WHERE id = ?1",
            [&invoice_id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        reference.as_deref(),
        issued_proforma.doc_number.as_deref(),
        "the invoice carries the proforma number as its reference"
    );

    let issued_invoice = issue_sales_invoice(&fx.db, invoice_id.clone()).unwrap();
    assert_eq!(issued_invoice.settled_amount, "100.00");
    assert_eq!(
        issued_invoice.balance_due,
        billify_lib::billing_core::money_string(
            billify_lib::billing_core::parse_money(&issued_invoice.grand_total).unwrap() - 10_000
        )
    );
    let allocated_invoice: Option<String> = {
        let conn = fx.db.0.lock().unwrap();
        conn.query_row(
            "SELECT invoice_id FROM payment_allocations WHERE payment_id = ?1 AND is_active = 1",
            [&receipt.id],
            |r| r.get(0),
        )
        .ok()
    };
    assert_eq!(allocated_invoice.as_deref(), Some(invoice_id.as_str()));
}

#[test]
fn commercial_details_editability_follows_the_workflow_state() {
    let fx = fixture();
    let proforma = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let issued = issue_sales_invoice(&fx.db, proforma.id).unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: issued.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();

    let mut details = CommercialDetailsDto::default();
    details.subject = Some("Sent revision".into());
    assert!(
        save_details(&fx.db, "proforma_invoice", &issued.id, details).is_ok(),
        "a sent proforma can still be edited"
    );

    // The trigger must still permit a commercial edit at the SQL layer.
    {
        let conn = fx.db.0.lock().unwrap();
        conn.execute(
            "UPDATE sales_invoices SET subject = 'SQL edit' WHERE id = ?1",
            [&issued.id],
        )
        .unwrap();
    }

    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "proforma_invoice".into(),
            id: issued.id.clone(),
            to_status: "paid".into(),
            note: None,
        },
    )
    .unwrap();
    let mut details = CommercialDetailsDto::default();
    details.subject = Some("Too late".into());
    assert_eq!(
        save_details(&fx.db, "proforma_invoice", &issued.id, details)
            .unwrap_err()
            .code,
        "IMMUTABLE_DOCUMENT"
    );
    let frozen = {
        let conn = fx.db.0.lock().unwrap();
        conn.execute(
            "UPDATE sales_invoices SET total_taxable_paise = 1 WHERE id = ?1",
            [&issued.id],
        )
    };
    assert!(frozen.is_err(), "a paid proforma is frozen");

    // Issued sales invoices remain immutable in every case.
    let invoice = create_sales_draft(&fx.db, sales_input(&fx, "sales_invoice")).unwrap();
    let issued_invoice = issue_sales_invoice(&fx.db, invoice.id).unwrap();
    let frozen_invoice = {
        let conn = fx.db.0.lock().unwrap();
        conn.execute(
            "UPDATE sales_invoices SET grand_total_paise = 1 WHERE id = ?1",
            [&issued_invoice.id],
        )
    };
    assert!(frozen_invoice.is_err());
}

#[test]
fn challan_delivery_acknowledgement_and_pending_returns() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("job_work_out".into());
    details.expected_return_date = Some(yesterday());
    save_details(&fx.db, "delivery_challan", &draft.id, details).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();

    let delivered = mark_challan_delivered(
        &fx.db,
        issued.id.clone(),
        "Ramesh".into(),
        format!("{}T10:30:00", today()),
    )
    .unwrap();
    assert_eq!(delivered.workflow_status, "delivered");
    let commercial =
        get_commercial_details(&fx.db, "delivery_challan".into(), issued.id.clone()).unwrap();
    assert_eq!(commercial.receiver_name.as_deref(), Some("Ramesh"));
    assert!(commercial.receiver_ack_at.is_some());

    let pending = list_pending_returns(&fx.db, today()).unwrap();
    let row = pending.iter().find(|p| p.id == issued.id).unwrap();
    assert!(row.days_overdue >= 1);
    assert_eq!(row.party_name, "Buyer Corp");

    let wrong = mark_challan_delivered(
        &fx.db,
        create_sales_draft(&fx.db, sales_input(&fx, "quotation"))
            .unwrap()
            .id,
        "Ramesh".into(),
        format!("{}T10:30:00", today()),
    );
    assert!(wrong.is_err());
}

#[test]
fn challan_stock_follows_purpose_and_reverses_on_cancel() {
    // Returnable job-work challan: leaves on-hand but moves into the transit
    // location and keeps total valuation quantity.
    let fx = fixture();
    let main = main_warehouse(&fx.db);
    let opening_wac = {
        let conn = fx.db.0.lock().unwrap();
        get_current_wac(&conn, &fx.item_id).unwrap()
    };
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("job_work_out".into());
    details.expected_return_date = Some("2026-12-31".into());
    save_details(&fx.db, "delivery_challan", &draft.id, details).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 99_000);
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, "wh-at-party"), 1_000);
    assert_eq!(total_qty(&fx.db, &fx.item_id), 100_000);
    let wac_after = {
        let conn = fx.db.0.lock().unwrap();
        get_current_wac(&conn, &fx.item_id).unwrap()
    };
    assert_eq!(wac_after, opening_wac, "valuation is retained at party");

    // Cancelling reverses the challan's movements.
    billify_lib::services::sales::cancel_sales_invoice(
        &fx.db,
        issued.id,
        "Goods not dispatched".into(),
    )
    .unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 100_000);
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, "wh-at-party"), 0);

    // Sales return moves stock in.
    let fx = fixture();
    let main = main_warehouse(&fx.db);
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("sales_return".into());
    save_details(&fx.db, "delivery_challan", &draft.id, details).unwrap();
    issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 101_000);
}

#[test]
fn challan_to_invoice_moves_stock_exactly_once_per_purpose() {
    // Supply-invoice-to-follow already moved stock at dispatch.
    let fx = fixture();
    let main = main_warehouse(&fx.db);
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("supply_invoice_to_follow".into());
    save_details(&fx.db, "delivery_challan", &draft.id, details).unwrap();
    let challan = issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 99_000);

    let invoice_id = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "delivery_challan".into(),
            source_doc_id: challan.id.clone(),
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-15".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    issue_sales_invoice(&fx.db, invoice_id.clone()).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 99_000);
    assert_eq!(
        stock_movement_count(&fx.db, &invoice_id),
        0,
        "converted invoice must not move stock again"
    );

    // A second billable purpose moves stock at dispatch too, and the converted
    // invoice still must not move it again.
    let fx = fixture();
    let main = main_warehouse(&fx.db);
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("on_approval".into());
    details.expected_return_date = Some("2026-12-31".into());
    save_details(&fx.db, "delivery_challan", &draft.id, details).unwrap();
    let challan = issue_sales_invoice(&fx.db, draft.id).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 99_000);
    let invoice_id = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "delivery_challan".into(),
            source_doc_id: challan.id,
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-15".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    issue_sales_invoice(&fx.db, invoice_id.clone()).unwrap();
    assert_eq!(warehouse_qty(&fx.db, &fx.item_id, &main), 99_000);
    assert_eq!(stock_movement_count(&fx.db, &invoice_id), 0);
}

fn vendor_fixture(fx: &Fixture) -> String {
    create_party(
        &fx.db,
        PartyInput {
            name: "Vendor Supplies".into(),
            party_type: "vendor".into(),
            gstin: Some(valid_gstin("27", "VVPFU0939F")),
            pan: None,
            billing_address_line1: Some("Industrial Area".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: Some("27".into()),
            billing_pincode: Some("411026".into()),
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
            is_prospect: None,
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
    .unwrap()
    .party
    .id
}

fn po_input(fx: &Fixture, vendor_id: &str, qty: &str, invoice_no: &str) -> PurchaseBillInput {
    PurchaseBillInput {
        doc_type: "purchase_order".into(),
        linked_bill_id: None,
        return_reason: None,
        series_id: None,
        vendor_invoice_no: invoice_no.into(),
        vendor_invoice_date: "2026-07-01".into(),
        bill_date: "2026-07-01".into(),
        due_date: None,
        financial_year_id: fx.fy_id.clone(),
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
            item_id: fx.item_id.clone(),
            quantity: qty.into(),
            unit_price: Some("200.00".into()),
            discount: PreviewDiscount::None,
            tax_inclusive: Some(false),
            treatment: Some("taxable".into()),
            itc_eligibility: "eligible".into(),
            itc_reason: None,
            vendor_part_code: Some("VP-1".into()),
            required_by_date: Some("2026-07-10".into()),
            unit_code: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
        }],
    }
}

fn bill_input(fx: &Fixture, vendor_id: &str, qty: &str, invoice_no: &str) -> PurchaseBillInput {
    let mut input = po_input(fx, vendor_id, qty, invoice_no);
    input.doc_type = "purchase_bill".into();
    input
}

fn dated_po(
    fx: &Fixture,
    vendor_id: &str,
    qty: &str,
    reference: &str,
    price: &str,
    date: &str,
) -> PurchaseBillInput {
    let mut input = po_input(fx, vendor_id, qty, reference);
    input.bill_date = date.into();
    input.vendor_invoice_date = date.into();
    input.lines[0].unit_price = Some(price.into());
    input
}

fn dated_bill(
    fx: &Fixture,
    vendor_id: &str,
    qty: &str,
    invoice_no: &str,
    price: &str,
    date: &str,
) -> PurchaseBillInput {
    let mut input = dated_po(fx, vendor_id, qty, invoice_no, price, date);
    input.doc_type = "purchase_bill".into();
    input
}

fn link_bill_to_po(fx: &Fixture, po_id: &str, bill_id: &str, qty: &str) {
    let (po_line, bill_line, device) = {
        let conn = fx.db.0.lock().unwrap();
        let po_line: String = conn
            .query_row(
                "SELECT id FROM purchase_bill_lines WHERE bill_id = ?1 ORDER BY line_no LIMIT 1",
                [po_id],
                |r| r.get(0),
            )
            .unwrap();
        let bill_line: String = conn
            .query_row(
                "SELECT id FROM purchase_bill_lines WHERE bill_id = ?1 ORDER BY line_no LIMIT 1",
                [bill_id],
                |r| r.get(0),
            )
            .unwrap();
        let device: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        (po_line, bill_line, device)
    };
    let link_id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let conn = fx.db.0.lock().unwrap();
    conn.execute(
        "INSERT INTO document_links (
            id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
            moved_stock, device_id, created_at
         ) VALUES (?1, 'purchase_order', ?2, 'purchase_bill', ?3, 0, ?4, ?5)",
        params![link_id, po_id, bill_id, device, now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO document_line_links (
            id, link_id, source_line_id, target_line_id, converted_qty, device_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            uuid::Uuid::now_v7().to_string(),
            link_id,
            po_line,
            bill_line,
            qty,
            device,
            now
        ],
    )
    .unwrap();
    conn.execute(
        "UPDATE purchase_bills SET source_document_id = ?1, source_document_type = 'purchase_order' WHERE id = ?2",
        params![po_id, bill_id],
    )
    .unwrap();
}

#[test]
fn purchase_order_partial_bills_derived_quantities_and_over_receipt_warning() {
    let fx = fixture();
    let vendor = vendor_fixture(&fx);
    let po = create_purchase_draft(&fx.db, po_input(&fx, &vendor, "5", "PO-REF-1")).unwrap();
    assert_eq!(po.lines[0].vendor_part_code.as_deref(), Some("VP-1"));
    assert_eq!(po.lines[0].required_by_date.as_deref(), Some("2026-07-10"));
    let mut details = CommercialDetailsDto::default();
    details.expected_delivery_date = Some(yesterday());
    save_details(&fx.db, "purchase_order", &po.id, details).unwrap();
    let posted_po = post_purchase_bill(&fx.db, po.id.clone()).unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "purchase_order".into(),
            id: po.id.clone(),
            to_status: "approved".into(),
            note: None,
        },
    )
    .unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "purchase_order".into(),
            id: po.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();

    // Before any receipt the PO is open and overdue.
    let open =
        list_open_purchase_orders(&fx.db, posted_po.business_id.clone(), fx.fy_id.clone()).unwrap();
    let open_po = open.iter().find(|p| p.id == po.id).unwrap();
    assert!(open_po.overdue);
    assert!(open_po.has_pending_qty);
    assert_eq!(open_po.total_pending_qty, "5");

    let bill1 = create_purchase_draft(&fx.db, bill_input(&fx, &vendor, "2", "BILL-1")).unwrap();
    link_bill_to_po(&fx, &po.id, &bill1.id, "2");
    let bill1 = post_purchase_bill(&fx.db, bill1.id).unwrap();
    let tracking = get_commercial_details(&fx.db, "purchase_order".into(), po.id.clone()).unwrap();
    assert_eq!(tracking.workflow_status, "partially_received");
    assert_eq!(tracking.po_lines[0].received_qty, "2");
    assert_eq!(tracking.po_lines[0].pending_qty, "3");
    assert!(!tracking.po_lines[0].over_received);

    let bill2 = create_purchase_draft(&fx.db, bill_input(&fx, &vendor, "3", "BILL-2")).unwrap();
    link_bill_to_po(&fx, &po.id, &bill2.id, "3");
    post_purchase_bill(&fx.db, bill2.id).unwrap();
    let tracking = get_commercial_details(&fx.db, "purchase_order".into(), po.id.clone()).unwrap();
    assert_eq!(tracking.workflow_status, "closed");
    assert_eq!(tracking.po_lines[0].received_qty, "5");
    assert_eq!(tracking.po_lines[0].pending_qty, "0");
    assert!(!tracking.po_lines[0].over_received);

    // A posted bill counts only once: re-reading does not double the receipt.
    let tracking_again =
        get_commercial_details(&fx.db, "purchase_order".into(), po.id.clone()).unwrap();
    assert_eq!(tracking_again.po_lines[0].received_qty, "5");

    // Over-receipt above the ordered quantity raises the non-blocking warning.
    let po2 = create_purchase_draft(&fx.db, po_input(&fx, &vendor, "3", "PO-REF-2")).unwrap();
    let posted_po2 = post_purchase_bill(&fx.db, po2.id.clone()).unwrap();
    assert!(posted_po2.status == "posted");
    let over1 = create_purchase_draft(&fx.db, bill_input(&fx, &vendor, "2", "BILL-3")).unwrap();
    link_bill_to_po(&fx, &po2.id, &over1.id, "2");
    post_purchase_bill(&fx.db, over1.id).unwrap();
    let over2 = create_purchase_draft(&fx.db, bill_input(&fx, &vendor, "2", "BILL-4")).unwrap();
    link_bill_to_po(&fx, &po2.id, &over2.id, "2");
    post_purchase_bill(&fx.db, over2.id).unwrap();
    let over_tracking =
        get_commercial_details(&fx.db, "purchase_order".into(), po2.id.clone()).unwrap();
    assert_eq!(over_tracking.po_lines[0].received_qty, "4");
    assert_eq!(over_tracking.po_lines[0].pending_qty, "0");
    assert!(over_tracking.po_lines[0].over_received);

    // Tolerance is read from app_meta; one extra unit removes the warning.
    {
        let conn = fx.db.0.lock().unwrap();
        conn.execute(
            "UPDATE app_meta SET value = '1' WHERE key = 'po.over_receipt_tolerance_qty'",
            [],
        )
        .unwrap();
    }
    let tolerated =
        get_commercial_details(&fx.db, "purchase_order".into(), po2.id.clone()).unwrap();
    assert!(!tolerated.po_lines[0].over_received);

    // Closed POs leave the open list; the list exposes summary fields too.
    let open =
        list_open_purchase_orders(&fx.db, posted_po.business_id.clone(), fx.fy_id.clone()).unwrap();
    assert!(open.iter().all(|p| p.id != po.id && p.id != po2.id));
    let summary = list_purchase_bills(
        &fx.db,
        ListPurchaseBillsInput {
            financial_year_id: Some(fx.fy_id.clone()),
            doc_type: Some("purchase_order".into()),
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
    let po_summary = summary
        .items
        .iter()
        .find(|item| item.id == po.id)
        .expect("purchase order summary is listed");
    assert_eq!(po_summary.workflow_status, "closed");
    assert_eq!(
        po_summary.expected_delivery_date.as_deref(),
        Some(yesterday().as_str())
    );
    assert!(!po_summary.overdue, "closing the PO clears overdue");
    let _ = bill1;
}

#[test]
fn purchase_line_extras_round_trip_through_create_and_update() {
    let fx = fixture();
    let vendor = vendor_fixture(&fx);
    let draft = create_purchase_draft(&fx.db, po_input(&fx, &vendor, "5", "PO-REF-3")).unwrap();
    let loaded = get_purchase_bill(&fx.db, draft.id.clone()).unwrap();
    assert_eq!(loaded.lines[0].vendor_part_code.as_deref(), Some("VP-1"));
    assert_eq!(
        loaded.lines[0].required_by_date.as_deref(),
        Some("2026-07-10")
    );

    let mut updated = po_input(&fx, &vendor, "6", "PO-REF-3");
    updated.lines[0].vendor_part_code = Some("VP-9".into());
    updated.lines[0].required_by_date = Some("2026-07-20".into());
    update_purchase_draft(&fx.db, draft.id.clone(), updated).unwrap();
    let loaded = get_purchase_bill(&fx.db, draft.id).unwrap();
    assert_eq!(loaded.lines[0].vendor_part_code.as_deref(), Some("VP-9"));
    assert_eq!(
        loaded.lines[0].required_by_date.as_deref(),
        Some("2026-07-20")
    );
}

#[test]
fn sales_line_extras_round_trip_through_create_and_update() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    let line = &draft.lines[0];
    assert_eq!(line.packages, Some(3));
    assert_eq!(line.gross_weight.as_deref(), Some("12.500"));
    assert_eq!(line.net_weight.as_deref(), Some("12.000"));
    assert_eq!(line.batch_no.as_deref(), Some("B-01"));
    assert_eq!(line.serial_no.as_deref(), Some("S-01"));
    assert_eq!(line.expiry_date.as_deref(), Some("2027-03-31"));
    assert_eq!(line.condition_note.as_deref(), Some("Keep upright"));

    let mut input = sales_input(&fx, "quotation");
    input.lines[0].packages = Some(9);
    input.lines[0].gross_weight = Some("20.000".into());
    input.lines[0].batch_no = Some("B-02".into());
    input.lines[0].expiry_date = Some("2028-01-01".into());
    let updated = update_sales_draft(&fx.db, draft.id, input).unwrap();
    let line = &updated.lines[0];
    assert_eq!(line.packages, Some(9));
    assert_eq!(line.gross_weight.as_deref(), Some("20.000"));
    assert_eq!(line.batch_no.as_deref(), Some("B-02"));
    assert_eq!(line.expiry_date.as_deref(), Some("2028-01-01"));
}

#[test]
fn non_accounting_documents_stay_out_of_ledgers_stock_and_registers() {
    let fx = fixture();
    // One of each commercial type, issued/posted with no accounting effect.
    let mut proforma = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    proforma = issue_sales_invoice(&fx.db, proforma.id).unwrap();
    let mut quotation = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    quotation = issue_sales_invoice(&fx.db, quotation.id).unwrap();
    let mut challan = create_sales_draft(&fx.db, sales_input(&fx, "delivery_challan")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("other".into());
    save_details(&fx.db, "delivery_challan", &challan.id, details).unwrap();
    challan = issue_sales_invoice(&fx.db, challan.id).unwrap();

    let vendor = vendor_fixture(&fx);
    let po = create_purchase_draft(&fx.db, po_input(&fx, &vendor, "5", "PO-REF-GUARD")).unwrap();
    let po = post_purchase_bill(&fx.db, po.id).unwrap();

    for id in [&proforma.id, &quotation.id, &challan.id, &po.id] {
        assert_eq!(journal_count(&fx.db, id), 0, "{id} must not post a journal");
        assert_eq!(
            stock_movement_count(&fx.db, id),
            0,
            "{id} must not move stock"
        );
    }

    let sales_register = list_sales_invoices(
        &fx.db,
        ListSalesInvoicesInput {
            financial_year_id: Some(fx.fy_id.clone()),
            doc_type: Some("sales_invoice".into()),
            status: None,
            workflow_status: None,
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
    assert!(sales_register.items.is_empty());

    let purchase_register = list_purchase_bills(
        &fx.db,
        ListPurchaseBillsInput {
            financial_year_id: Some(fx.fy_id.clone()),
            doc_type: Some("purchase_bill".into()),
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
    assert!(
        purchase_register
            .items
            .iter()
            .all(|b| b.doc_type != "purchase_order")
    );

    // Ageing only includes issued sales invoices, so none of these documents
    // create a receivable.
    let ageing = get_outstanding_ageing(
        &fx.db,
        AgeingQueryInput {
            as_of_date: "2026-12-31".into(),
            party_id: None,
            financial_year_id: None,
        },
    )
    .unwrap();
    assert!(ageing.open_invoices.is_empty());
}

#[test]
fn sales_list_exposes_workflow_status_validity_and_filter() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    let mut details = CommercialDetailsDto::default();
    details.valid_until = Some("2026-06-01".into());
    save_details(&fx.db, "quotation", &draft.id, details).unwrap();
    let issued = issue_sales_invoice(&fx.db, draft.id).unwrap();
    transition_document(
        &fx.db,
        TransitionDocumentInput {
            doc_type: "quotation".into(),
            id: issued.id.clone(),
            to_status: "sent".into(),
            note: None,
        },
    )
    .unwrap();

    let list = list_sales_invoices(
        &fx.db,
        ListSalesInvoicesInput {
            financial_year_id: Some(fx.fy_id.clone()),
            doc_type: Some("quotation".into()),
            status: None,
            workflow_status: Some("sent".into()),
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
    assert_eq!(list.total, 1);
    let summary = &list.items[0];
    assert_eq!(summary.workflow_status, "sent");
    assert_eq!(summary.valid_until.as_deref(), Some("2026-06-01"));
    assert!(summary.expired);

    let filtered = list_sales_invoices(
        &fx.db,
        ListSalesInvoicesInput {
            financial_year_id: Some(fx.fy_id.clone()),
            doc_type: None,
            status: None,
            workflow_status: Some("accepted".into()),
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
    assert_eq!(filtered.total, 0);
}

#[test]
fn duplicate_sales_document_as_type_preserves_line_extras() {
    let fx = fixture();
    let draft = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    let copy = duplicate_sales_document_as_type(
        &fx.db,
        draft.id,
        Some("quotation".into()),
        "2026-06-16".into(),
        fx.fy_id.clone(),
    )
    .unwrap();
    let line = &copy.lines[0];
    assert_eq!(line.packages, Some(3));
    assert_eq!(line.batch_no.as_deref(), Some("B-01"));
    assert_eq!(line.serial_no.as_deref(), Some("S-01"));
    assert_eq!(line.expiry_date.as_deref(), Some("2027-03-31"));
}

#[test]
fn last_po_rates_reports_latest_rate_and_average_lead_time_from_two_orders() {
    let fx = fixture();
    let vendor = vendor_fixture(&fx);

    // Two completed PO -> bill cycles: 4 days each.
    let po1 = create_purchase_draft(
        &fx.db,
        dated_po(&fx, &vendor, "5", "PO-REF-RATE-1", "200.00", "2026-07-01"),
    )
    .unwrap();
    let po1 = post_purchase_bill(&fx.db, po1.id).unwrap();
    let bill1 = create_purchase_draft(
        &fx.db,
        dated_bill(&fx, &vendor, "5", "RATE-BILL-1", "200.00", "2026-07-05"),
    )
    .unwrap();
    link_bill_to_po(&fx, &po1.id, &bill1.id, "5");
    post_purchase_bill(&fx.db, bill1.id).unwrap();

    let po2 = create_purchase_draft(
        &fx.db,
        dated_po(&fx, &vendor, "5", "PO-REF-RATE-2", "250.00", "2026-07-10"),
    )
    .unwrap();
    let po2 = post_purchase_bill(&fx.db, po2.id).unwrap();
    let bill2 = create_purchase_draft(
        &fx.db,
        dated_bill(&fx, &vendor, "5", "RATE-BILL-2", "250.00", "2026-07-14"),
    )
    .unwrap();
    link_bill_to_po(&fx, &po2.id, &bill2.id, "5");
    post_purchase_bill(&fx.db, bill2.id).unwrap();

    // A second item with an open PO but no completed receipt.
    let hsn_id = search_hsn_sac(&fx.db, Some("8471".into()), None).unwrap()[0]
        .id
        .clone();
    let open_item = create_item(
        &fx.db,
        ItemInput {
            name: "Switch Y".into(),
            sku: Some("SW-Y".into()),
            hsn_sac_id: Some(hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "300.00".into(),
            purchase_price: "200.00".into(),
            is_service: false,
            track_stock: false,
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
    .unwrap();
    let mut open_po_input = dated_po(&fx, &vendor, "2", "PO-REF-RATE-3", "300.00", "2026-07-20");
    open_po_input.lines[0].item_id = open_item.id.clone();
    let open_po = create_purchase_draft(&fx.db, open_po_input).unwrap();
    post_purchase_bill(&fx.db, open_po.id).unwrap();

    let rates = last_po_rates(
        &fx.db,
        vendor.clone(),
        vec![fx.item_id.clone(), open_item.id.clone()],
    )
    .unwrap();
    assert_eq!(rates.len(), 2);

    let first = rates.iter().find(|r| r.item_id == fx.item_id).unwrap();
    assert_eq!(first.unit_price, "250.00");
    assert_eq!(first.po_date, "2026-07-10");
    assert_eq!(first.average_lead_time_days, Some(4));

    let open = rates.iter().find(|r| r.item_id == open_item.id).unwrap();
    assert_eq!(open.unit_price, "300.00");
    assert_eq!(open.po_date, "2026-07-20");
    assert_eq!(
        open.average_lead_time_days, None,
        "no completed receipt means no lead-time sample"
    );

    // No writes: only the two posted bills exist as accounting documents.
    let bill_count: i64 = {
        let conn = fx.db.0.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM purchase_bills WHERE doc_type = 'purchase_bill' AND status = 'posted'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(bill_count, 2);
}

#[test]
fn invalid_line_extra_dates_are_rejected() {
    let fx = fixture();
    let mut input = sales_input(&fx, "quotation");
    input.lines[0].expiry_date = Some("31-03-2027".into());
    assert_eq!(
        create_sales_draft(&fx.db, input).unwrap_err().code,
        "VALIDATION_ERROR"
    );

    let vendor = vendor_fixture(&fx);
    let mut po = po_input(&fx, &vendor, "1", "PO-REF-BAD-DATE");
    po.lines[0].required_by_date = Some("10-07-2026".into());
    assert_eq!(
        create_purchase_draft(&fx.db, po).unwrap_err().code,
        "VALIDATION_ERROR"
    );
}

#[test]
fn proforma_reference_is_stored_when_converted_to_invoice() {
    let fx = fixture();
    let proforma = create_sales_draft(&fx.db, sales_input(&fx, "proforma_invoice")).unwrap();
    let issued = issue_sales_invoice(&fx.db, proforma.id).unwrap();
    let invoice_id = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "proforma_invoice".into(),
            source_doc_id: issued.id,
            target_doc_type: "sales_invoice".into(),
            target_doc_date: "2026-06-20".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: None,
        },
    )
    .unwrap();
    let reference: Option<String> = {
        let conn = fx.db.0.lock().unwrap();
        conn.query_row(
            "SELECT reference_text FROM sales_invoices WHERE id = ?1",
            [&invoice_id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(reference.as_deref(), issued.doc_number.as_deref());
}

#[test]
fn quotation_to_construction_invoice_carries_boq_and_tracks_remaining() {
    let fx = fixture();
    let project = create_project(
        &fx.db,
        ProjectInput {
            name: "Site A".into(),
            party_id: fx.party_id.clone(),
            site_address: Some("Plot 7, Hinjawadi".into()),
            default_sac: Some("9954".into()),
            is_active: None,
        },
    )
    .unwrap();
    let work_order = create_work_order(
        &fx.db,
        WorkOrderInput {
            project_id: project.id.clone(),
            wo_no: "WO-1".into(),
            wo_date: "2026-06-01".into(),
            contract_value: Some("10000.00".into()),
            approved_variations: None,
            notes: None,
        },
    )
    .unwrap();
    // The fixture quotation has one line with quantity 1.
    let quotation = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();

    let convert = |quantity: &str| {
        convert_document(
            &fx.db,
            ConvertDocumentInput {
                source_doc_type: "quotation".into(),
                source_doc_id: quotation.id.clone(),
                target_doc_type: "construction_invoice".into(),
                target_doc_date: "2026-06-20".into(),
                target_financial_year_id: fx.fy_id.clone(),
                line_numbers: vec![],
                line_quantities: vec![LineQuantity {
                    line_no: 1,
                    quantity: quantity.into(),
                }],
                lock_quoted_prices: false,
                construction: Some(ConstructionConversionInput {
                    project_id: project.id.clone(),
                    work_order_id: work_order.id.clone(),
                    bill_type: None,
                    role_preset: Some("contractor".into()),
                    bill_period_from: Some("2026-06-01".into()),
                    bill_period_to: Some("2026-06-30".into()),
                }),
            },
        )
        .unwrap()
    };

    let first = convert("0.5");
    {
        let conn = fx.db.0.lock().unwrap();
        let (doc_type, layout): (String, Option<String>) = conn
            .query_row(
                "SELECT doc_type, layout_id FROM sales_invoices WHERE id = ?1",
                [&first],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(doc_type, "sales_invoice");
        assert_eq!(layout.as_deref(), Some("LAY-CWI"));

        let (details, bill_type): (i64, String) = conn
            .query_row(
                "SELECT COUNT(*), MAX(bill_type)
                 FROM construction_invoice_details WHERE invoice_id = ?1",
                [&first],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(details, 1, "construction details are saved on conversion");
        assert_eq!(bill_type, "running", "bill type defaults to running");

        let link_target: String = conn
            .query_row(
                "SELECT target_doc_type FROM document_links WHERE target_doc_id = ?1",
                [&first],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(link_target, "sales_invoice");

        let converted: String = conn
            .query_row(
                "SELECT converted_qty FROM document_line_links
                 WHERE link_id = (SELECT id FROM document_links WHERE target_doc_id = ?1)",
                [&first],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(converted, "0.5");

        let status: String = conn
            .query_row(
                "SELECT workflow_status FROM sales_invoices WHERE id = ?1",
                [&quotation.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "partially_converted");
    }

    // Converting the remainder creates a second construction invoice and
    // closes the quotation, never exceeding the quoted quantity.
    let second = convert("0.5");
    assert_ne!(first, second);
    let conn = fx.db.0.lock().unwrap();
    let status: String = conn
        .query_row(
            "SELECT workflow_status FROM sales_invoices WHERE id = ?1",
            [&quotation.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "converted");
    let second_qty: String = conn
        .query_row(
            "SELECT quantity_str FROM sales_invoice_lines WHERE invoice_id = ?1",
            [&second],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(second_qty, "0.5");
}

#[test]
fn partial_conversions_across_three_steps_never_exceed_remaining() {
    let fx = fixture();
    let quotation = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();

    let convert = |quantity: &str| {
        convert_document(
            &fx.db,
            ConvertDocumentInput {
                source_doc_type: "quotation".into(),
                source_doc_id: quotation.id.clone(),
                target_doc_type: "sales_invoice".into(),
                target_doc_date: "2026-06-20".into(),
                target_financial_year_id: fx.fy_id.clone(),
                line_numbers: vec![],
                line_quantities: vec![LineQuantity {
                    line_no: 1,
                    quantity: quantity.into(),
                }],
                lock_quoted_prices: false,
                construction: None,
            },
        )
    };

    // The fixture line has quantity 1; three steps consume it exactly.
    convert("0.5").unwrap();
    convert("0.3").unwrap();
    convert("0.2").unwrap();
    let over = convert("0.1").unwrap_err();
    assert!(
        over.message.contains("fully converted") || over.message.contains("Nothing remains"),
        "unexpected error: {}",
        over.message
    );

    let conn = fx.db.0.lock().unwrap();
    let converted: String = conn
        .query_row(
            "SELECT converted_qty FROM document_line_links
             WHERE link_id = (
                 SELECT id FROM document_links
                 WHERE source_doc_id = ?1 ORDER BY created_at DESC LIMIT 1
             )",
            [&quotation.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(converted, "0.2");
    let status: String = conn
        .query_row(
            "SELECT workflow_status FROM sales_invoices WHERE id = ?1",
            [&quotation.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "converted");
}

#[test]
fn failed_construction_conversion_rolls_back_target_and_links() {
    let fx = fixture();
    let project_a = create_project(
        &fx.db,
        ProjectInput {
            name: "Site A".into(),
            party_id: fx.party_id.clone(),
            site_address: None,
            default_sac: None,
            is_active: None,
        },
    )
    .unwrap();
    let project_b = create_project(
        &fx.db,
        ProjectInput {
            name: "Site B".into(),
            party_id: fx.party_id.clone(),
            site_address: None,
            default_sac: None,
            is_active: None,
        },
    )
    .unwrap();
    let work_order_a = create_work_order(
        &fx.db,
        WorkOrderInput {
            project_id: project_a.id.clone(),
            wo_no: "WO-A".into(),
            wo_date: "2026-06-01".into(),
            contract_value: Some("5000.00".into()),
            approved_variations: None,
            notes: None,
        },
    )
    .unwrap();
    let quotation = create_sales_draft(&fx.db, sales_input(&fx, "quotation")).unwrap();
    let counts = |fx: &Fixture| {
        let conn = fx.db.0.lock().unwrap();
        let invoices: i64 = conn
            .query_row("SELECT COUNT(*) FROM sales_invoices", [], |r| r.get(0))
            .unwrap();
        let links: i64 = conn
            .query_row("SELECT COUNT(*) FROM document_links", [], |r| r.get(0))
            .unwrap();
        let line_links: i64 = conn
            .query_row("SELECT COUNT(*) FROM document_line_links", [], |r| r.get(0))
            .unwrap();
        let construction: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM construction_invoice_details",
                [],
                |r| r.get(0),
            )
            .unwrap();
        (invoices, links, line_links, construction)
    };
    let before = counts(&fx);

    // Work order A belongs to project A, not project B: the construction save
    // fails after the target sales draft was created, so the transaction must
    // roll the draft and both link rows back.
    let result = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "quotation".into(),
            source_doc_id: quotation.id.clone(),
            target_doc_type: "construction_invoice".into(),
            target_doc_date: "2026-06-20".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![],
            lock_quoted_prices: false,
            construction: Some(ConstructionConversionInput {
                project_id: project_b.id.clone(),
                work_order_id: work_order_a.id.clone(),
                bill_type: None,
                role_preset: None,
                bill_period_from: None,
                bill_period_to: None,
            }),
        },
    );
    assert!(result.is_err(), "mismatched project/work order must fail");
    assert_eq!(counts(&fx), before, "failure must leave no partial state");

    let conn = fx.db.0.lock().unwrap();
    let status: String = conn
        .query_row(
            "SELECT workflow_status FROM sales_invoices WHERE id = ?1",
            [&quotation.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "draft", "source status is unchanged on rollback");
}

#[test]
fn construction_conversion_maps_selected_source_lines_to_target_line_numbers() {
    let fx = fixture();
    let project = create_project(
        &fx.db,
        ProjectInput {
            name: "Site C".into(),
            party_id: fx.party_id.clone(),
            site_address: None,
            default_sac: None,
            is_active: None,
        },
    )
    .unwrap();
    let work_order = create_work_order(
        &fx.db,
        WorkOrderInput {
            project_id: project.id.clone(),
            wo_no: "WO-C".into(),
            wo_date: "2026-06-01".into(),
            contract_value: Some("8000.00".into()),
            approved_variations: None,
            notes: None,
        },
    )
    .unwrap();
    let mut input = sales_input(&fx, "quotation");
    let mut second = line(&fx.item_id, false);
    second.quantity = "2".into();
    input.lines = vec![line(&fx.item_id, false), second];
    let quotation = create_sales_draft(&fx.db, input).unwrap();

    // Convert only the second source line. The target has one line (line 1),
    // so its construction detail must use target line number 1 and carry the
    // source line's contract quantity.
    let invoice_id = convert_document(
        &fx.db,
        ConvertDocumentInput {
            source_doc_type: "quotation".into(),
            source_doc_id: quotation.id.clone(),
            target_doc_type: "construction_invoice".into(),
            target_doc_date: "2026-06-20".into(),
            target_financial_year_id: fx.fy_id.clone(),
            line_numbers: vec![],
            line_quantities: vec![LineQuantity {
                line_no: 2,
                quantity: "0.5".into(),
            }],
            lock_quoted_prices: false,
            construction: Some(ConstructionConversionInput {
                project_id: project.id,
                work_order_id: work_order.id,
                bill_type: None,
                role_preset: None,
                bill_period_from: None,
                bill_period_to: None,
            }),
        },
    )
    .unwrap();

    let conn = fx.db.0.lock().unwrap();
    let (line_no, contract, this_bill): (i64, String, String) = conn
        .query_row(
            "SELECT sil.line_no, cld.contract_qty_str, cld.this_bill_qty_str
             FROM construction_line_details cld
             JOIN sales_invoice_lines sil ON sil.id = cld.line_id
             WHERE cld.invoice_id = ?1",
            [&invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(line_no, 1);
    assert_eq!(contract, "2");
    assert_eq!(this_bill, "0.5");
}
