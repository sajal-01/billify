// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B15: profitability reconciliation (register, COGS ledger and P&L), grouping,
//! top/slow sellers, cash vs credit, payment modes, MSME payables ageing,
//! CSV/XLSX exports and the 50,000-line performance budget.

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{OpeningStockInput, set_opening_stock},
        parties::{PartyInput, create_party},
        payments::{RecordPaymentInput, record_payment},
        profitability::{
            MsmeAgeingInput, ProfitabilityInput, SalesSummaryInput, SetMsmeSettingsInput,
            TopSlowInput, export_cash_credit_summary, export_msme_payables_report,
            export_payment_mode_summary, export_profitability_report, export_top_slow_sellers,
            get_cash_credit_sales_summary, get_msme_payables_ageing, get_msme_settings,
            get_payment_mode_summary, get_profitability_report, get_top_slow_sellers,
            set_msme_settings,
        },
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, issue_sales_invoice,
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
    customer_id: String,
    vendor_id: String,
    item_id: String,
    service_item_id: String,
    slow_item_id: String,
}

fn seed() -> Seed {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
    let pan = "AAPFU0939F";
    let biz_gstin = valid_gstin("27", pan);
    let setup = complete_setup(
        &db,
        CompleteSetupInput {
            legal_name: "Synthetic Traders".into(),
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
    let party = |name: &str, kind: &str, gstin: Option<String>| -> String {
        create_party(
            &db,
            PartyInput {
                is_prospect: None,
                name: name.into(),
                party_type: kind.into(),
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
                phone: None,
                email: None,
                credit_days: 30,
                credit_limit: "0.00".into(),
                price_list_id: None,
                opening_balance: "0.00".into(),
                opening_balance_type: if kind == "customer" {
                    "dr".into()
                } else {
                    "cr".into()
                },
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap()
        .party
        .id
    };
    let customer_id = party(
        "Synthetic Customer",
        "customer",
        Some(valid_gstin("27", "BBPFU0939F")),
    );
    let vendor_id = party(
        "Synthetic MSME Vendor",
        "vendor",
        Some(valid_gstin("27", "VDPFU0939F")),
    );
    let hsn = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
        .id
        .clone();
    let mk_item = |name: &str, service: bool| -> String {
        create_item(
            &db,
            ItemInput {
                name: name.into(),
                sku: None,
                hsn_sac_id: Some(hsn.clone()),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "150.00".into(),
                purchase_price: "100.00".into(),
                is_service: service,
                track_stock: !service,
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
        .id
    };
    let item_id = mk_item("Router X", false);
    let service_item_id = mk_item("Installation", true);
    let slow_item_id = mk_item("Slow Mover", false);
    let _ = business_id;
    Seed {
        db,
        _dir: dir,
        fy_id,
        biz_gstin,
        customer_id,
        vendor_id,
        item_id,
        service_item_id,
        slow_item_id,
    }
}

fn invoice_input(
    s: &Seed,
    doc_type: &str,
    item_id: &str,
    date: &str,
    qty: &str,
    price: &str,
    payment_mode: Option<&str>,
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
        party_id: s.customer_id.clone(),
        buyer_type: None,
        supply_type: None,
        place_of_supply_state_code: Some("27".into()),
        place_of_supply_reason: None,
        customer_po_no: None,
        customer_po_date: None,
        challan_ref: None,
        payment_mode: payment_mode.map(str::to_owned),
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
            item_id: item_id.into(),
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

fn posting_purchase(s: &Seed, number: &str, date: &str, qty: &str, price: &str) -> String {
    let draft = create_purchase_draft(
        &s.db,
        PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: number.into(),
            vendor_invoice_date: date.into(),
            bill_date: date.into(),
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
                unit_price: Some(price.into()),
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

#[test]
fn profitability_reconciles_with_register_cogs_and_pnl_across_groupings() {
    let s = seed();
    // Purchase 10 units @ 100.00 establishes WAC 100.00 (10,000 paise).
    posting_purchase(&s, "SUP-001", "2026-04-02", "10", "100.00");
    // Opening stock for a slow mover (no sales).
    set_opening_stock(
        &s.db,
        OpeningStockInput {
            item_id: s.slow_item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "5".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let sale_id = issue(
        &s,
        invoice_input(
            &s,
            "sales_invoice",
            &s.item_id,
            "2026-05-05",
            "2",
            "150.00",
            Some("cash"),
        ),
    );
    issue(
        &s,
        invoice_input(
            &s,
            "sales_invoice",
            &s.service_item_id,
            "2026-05-06",
            "1",
            "500.00",
            None,
        ),
    );
    let mut note = invoice_input(
        &s,
        "credit_note",
        &s.item_id,
        "2026-05-10",
        "1",
        "150.00",
        None,
    );
    note.linked_invoice_id = Some(sale_id.clone());
    note.note_reason = Some("Returned one unit".into());
    issue(&s, note);
    // Non-posting quotations must never appear.
    let _ = create_sales_draft(
        &s.db,
        invoice_input(
            &s,
            "quotation",
            &s.item_id,
            "2026-05-11",
            "9",
            "150.00",
            None,
        ),
    )
    .unwrap();

    let input = |group_by: &str| ProfitabilityInput {
        financial_year_id: Some(s.fy_id.clone()),
        date_from: Some("2026-05-01".into()),
        date_to: Some("2026-05-31".into()),
        group_by: group_by.into(),
        limit: None,
    };
    let bill = get_profitability_report(&s.db, input("bill")).unwrap();
    // Revenue: 300 (sale) + 500 (service) - 150 (credit note) = 650.00.
    assert_eq!(bill.total_revenue, "650.00");
    // Cost: 2 units @ 100 = 200.00; credit note return 1 unit @ 100 = -100.00.
    assert_eq!(bill.total_cost, "100.00");
    assert_eq!(bill.total_gross_profit, "550.00");
    assert_eq!(bill.returns_revenue, "-150.00");
    assert_eq!(bill.returns_cost, "-100.00");
    // Reconciles with the sales register and the COGS journal movement.
    assert_eq!(bill.revenue_register_total, "650.00");
    assert_eq!(bill.revenue_difference, "0.00");
    assert_eq!(bill.cogs_journal_total, "100.00");
    assert_eq!(bill.cogs_difference, "0.00");

    // P&L: net sales revenue equals the report revenue and COGS the report cost.
    {
        let conn = s.db.0.lock().unwrap();
        let (net_sales, cogs): (i64, i64) = conn
            .query_row(
                "SELECT
                    COALESCE(SUM(CASE WHEN jl.account_id IN ('acct-4000', 'acct-4100')
                                      THEN jl.credit_paise - jl.debit_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN jl.account_id = 'acct-5000'
                                      THEN jl.debit_paise - jl.credit_paise ELSE 0 END), 0)
                 FROM journal_lines jl JOIN journal_entries je ON je.id = jl.journal_entry_id
                 WHERE je.entry_date BETWEEN '2026-05-01' AND '2026-05-31'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(net_sales, 65_000);
        assert_eq!(cogs, 10_000);
    }

    // Bill grouping: 3 documents (sale, service sale, credit note).
    assert_eq!(bill.rows.len(), 3);
    let service_row = bill.rows.iter().find(|r| r.revenue == "500.00").unwrap();
    assert_eq!(service_row.cost, "0.00");
    assert_eq!(service_row.costed_line_count, 0);
    assert_eq!(service_row.cost_coverage_bps, 0);

    // Party grouping: one customer row with the same totals.
    let party = get_profitability_report(&s.db, input("party")).unwrap();
    assert_eq!(party.rows.len(), 1);
    assert_eq!(party.rows[0].revenue, "650.00");

    // Item grouping: Router X net revenue 150.00 (300 - 150) and cost 100.00.
    let item = get_profitability_report(&s.db, input("item")).unwrap();
    let router = item.rows.iter().find(|r| r.label == "Router X").unwrap();
    assert_eq!(router.revenue, "150.00");
    assert_eq!(router.cost, "100.00");
    assert_eq!(router.gross_profit, "50.00");

    // Godown grouping has at least the default godown with the total revenue.
    let godown = get_profitability_report(&s.db, input("godown")).unwrap();
    assert_eq!(godown.total_revenue, "650.00");
    assert!(!godown.rows.is_empty());
}

#[test]
fn top_slow_sellers_cash_credit_and_payment_modes_summarise_issued_data() {
    let s = seed();
    let _ = &s.biz_gstin;
    posting_purchase(&s, "SUP-001", "2026-04-02", "10", "100.00");
    set_opening_stock(
        &s.db,
        OpeningStockInput {
            item_id: s.slow_item_id.clone(),
            warehouse_id: None,
            as_of_date: "2026-04-01".into(),
            quantity: "5".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    issue(
        &s,
        invoice_input(
            &s,
            "sales_invoice",
            &s.item_id,
            "2026-05-05",
            "2",
            "150.00",
            Some("cash"),
        ),
    );
    issue(
        &s,
        invoice_input(
            &s,
            "sales_invoice",
            &s.item_id,
            "2026-05-06",
            "1",
            "150.00",
            Some("credit"),
        ),
    );
    issue(
        &s,
        invoice_input(
            &s,
            "sales_invoice",
            &s.item_id,
            "2026-05-07",
            "1",
            "150.00",
            None,
        ),
    );

    let sellers = get_top_slow_sellers(
        &s.db,
        TopSlowInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
            window_days: Some(90),
            limit: Some(10),
        },
    )
    .unwrap();
    assert_eq!(sellers.top_sellers.len(), 1);
    assert_eq!(sellers.top_sellers[0].item_name, "Router X");
    assert_eq!(sellers.top_sellers[0].revenue, "600.00");
    let slow_names: Vec<&str> = sellers
        .slow_sellers
        .iter()
        .map(|r| r.item_name.as_str())
        .collect();
    assert!(slow_names.contains(&"Slow Mover"));
    assert!(!slow_names.contains(&"Router X"));

    let summary_input = SalesSummaryInput {
        financial_year_id: Some(s.fy_id.clone()),
        date_from: Some("2026-05-01".into()),
        date_to: Some("2026-05-31".into()),
    };
    let cc = get_cash_credit_sales_summary(
        &s.db,
        SalesSummaryInput {
            financial_year_id: summary_input.financial_year_id.clone(),
            date_from: summary_input.date_from.clone(),
            date_to: summary_input.date_to.clone(),
        },
    )
    .unwrap();
    assert_eq!(cc.cash_count, 1);
    assert_eq!(cc.cash_total, "354.00");
    assert_eq!(cc.credit_count, 2);
    assert_eq!(cc.credit_total, "354.00");
    assert_eq!(cc.cash_share_bps + cc.credit_share_bps, 10_000);

    // Record one cash receipt through the payments service.
    let receipt = record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.customer_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-12".into(),
            mode: "cash".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "100.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();
    assert_eq!(receipt.status, "posted");
    let modes = get_payment_mode_summary(&s.db, summary_input).unwrap();
    let cash = modes.rows.iter().find(|r| r.mode == "cash").unwrap();
    assert_eq!(cash.receipt_count, 1);
    assert_eq!(cash.receipt_amount, "100.00");
    assert_eq!(modes.total_receipts, "100.00");

    // Exports: CSV and true XLSX, with audit rows.
    let dir = tempfile::tempdir().unwrap();
    let csv_path = export_profitability_report(
        &s.db,
        dir.path(),
        ProfitabilityInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
            group_by: "bill".into(),
            limit: None,
        },
        false,
    )
    .unwrap();
    let csv = std::fs::read_to_string(&csv_path).unwrap();
    assert!(csv.starts_with("Group by,Key,Label,Detail,Documents,Lines,Costed lines"));
    assert!(csv.contains("total"));
    let xlsx_path = export_top_slow_sellers(
        &s.db,
        dir.path(),
        TopSlowInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
            window_days: Some(90),
            limit: Some(10),
        },
        true,
    )
    .unwrap();
    assert!(xlsx_path.ends_with(".xlsx"));
    let bytes = std::fs::read(&xlsx_path).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert!(archive.by_name("xl/workbook.xml").is_ok());
    let _ = export_cash_credit_summary(
        &s.db,
        dir.path(),
        SalesSummaryInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
        },
        false,
    )
    .unwrap();
    let _ = export_payment_mode_summary(
        &s.db,
        dir.path(),
        SalesSummaryInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
        },
        true,
    )
    .unwrap();
    let exports: u32 =
        s.db.0
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'report_export'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert!(exports >= 4);
}

#[test]
fn msme_payables_ageing_uses_limit_and_confirm_with_ca_flag() {
    let s = seed();
    // Mark the vendor as a micro MSME with a Udyam number.
    let vendor = billify_lib::services::parties::get_party(&s.db, s.vendor_id.clone()).unwrap();
    let updated = billify_lib::services::parties::update_party(
        &s.db,
        s.vendor_id.clone(),
        PartyInput {
            is_prospect: None,
            name: vendor.name.clone(),
            party_type: "vendor".into(),
            gstin: vendor.gstin.clone(),
            pan: vendor.pan.clone(),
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
            price_list_id: None,
            opening_balance: "0.00".into(),
            opening_balance_type: "cr".into(),
            msme_type: Some("micro".into()),
            udyam_number: Some("UDYAM-MH-01-0000001".into()),
        },
    )
    .unwrap();
    assert_eq!(updated.party.msme_type.as_deref(), Some("micro"));

    posting_purchase(&s, "SUP-001", "2026-05-01", "1", "100.00");
    let ageing = get_msme_payables_ageing(
        &s.db,
        MsmeAgeingInput {
            as_of_date: "2026-06-20".into(),
            limit_days: None,
        },
    )
    .unwrap();
    assert!(ageing.confirm_with_ca);
    assert!(ageing.notice.contains("Confirm with CA"));
    assert_eq!(ageing.limit_days, 45);
    assert_eq!(ageing.rows.len(), 1);
    let row = &ageing.rows[0];
    assert_eq!(row.outstanding, "118.00");
    assert_eq!(row.days_outstanding, 50);
    assert_eq!(row.days_overdue, 5);
    assert_eq!(row.bucket, "overdue_1_15");
    assert_eq!(row.amount_exceeding_limit, "118.00");
    assert!(row.confirm_with_ca);

    // A higher limit makes the bill fall within the limit.
    let relaxed = get_msme_payables_ageing(
        &s.db,
        MsmeAgeingInput {
            as_of_date: "2026-06-20".into(),
            limit_days: Some(60),
        },
    )
    .unwrap();
    assert_eq!(relaxed.rows[0].days_overdue, -10);
    assert_eq!(relaxed.rows[0].bucket, "within_limit");
    assert_eq!(relaxed.rows[0].amount_exceeding_limit, "0.00");

    // Settings persistence and audit.
    let before = get_msme_settings(&s.db).unwrap();
    assert_eq!(before.limit_days, 45);
    let saved = set_msme_settings(&s.db, SetMsmeSettingsInput { limit_days: 30 }).unwrap();
    assert_eq!(saved.limit_days, 30);
    assert!(set_msme_settings(&s.db, SetMsmeSettingsInput { limit_days: 0 }).is_err());

    let dir = tempfile::tempdir().unwrap();
    let path = export_msme_payables_report(
        &s.db,
        dir.path(),
        MsmeAgeingInput {
            as_of_date: "2026-06-20".into(),
            limit_days: None,
        },
        false,
    )
    .unwrap();
    let csv = std::fs::read_to_string(&path).unwrap();
    assert!(csv.starts_with("Confirm with CA,Vendor,Vendor GSTIN"));
    assert!(csv.contains("Confirm with CA,Synthetic MSME Vendor"));
    let audit: u32 = s
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE entity = 'msme_report_settings' AND action = 'update'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audit, 1);
}

#[test]
fn profitability_handles_50000_lines_under_two_seconds() {
    let s = seed();
    // Create a draft invoice, bulk-insert 50,000 lines and 50,000 movements in
    // one transaction, then mark the invoice issued.
    let draft = create_sales_draft(
        &s.db,
        invoice_input(
            &s,
            "sales_invoice",
            &s.item_id,
            "2026-05-05",
            "1",
            "100.00",
            None,
        ),
    )
    .unwrap();
    {
        let conn = s.db.0.lock().unwrap();
        // Set opening stock in the default godown so movements have a prior
        // running balance.
        let wh: String = conn
            .query_row(
                "SELECT id FROM warehouses WHERE is_default = 1 LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").ok();
        conn.execute(
            "INSERT INTO stock_movements (
                id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
                source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
                running_stock_thousandths, running_wac_paise, device_id, created_at
             ) VALUES ('bulk-opening', ?1, ?2, '2026-04-01', 'in', 6000000000,
                       'opening_stock', NULL, NULL, 10000, 6000000000, 10000, 'dev', '2026-04-01T00:00:00Z')",
            rusqlite::params![s.item_id, wh],
        )
        .unwrap();
        conn.execute_batch("BEGIN").unwrap();
        {
            let mut line_stmt = conn
                .prepare(
                    "INSERT INTO sales_invoice_lines (
                        id, invoice_id, line_no, item_id, item_name_snapshot, hsn_sac_snapshot,
                        unit_code_snapshot, quantity_str, unit_price_paise, gross_paise,
                        taxable_value_paise, gst_rate_bps, cess_bps, treatment,
                        cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise,
                        line_total_paise, device_id, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, 'Router X', '8471', 'NOS', '1', 10000, 10000,
                               10000, 1800, 0, 'taxable', 900, 900, 0, 0, 1800, 11800,
                               'dev', '2026-05-05T00:00:00Z', '2026-05-05T00:00:00Z')",
                )
                .unwrap();
            let mut mov_stmt = conn
                .prepare(
                    "INSERT INTO stock_movements (
                        id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
                        source_doc_type, source_doc_id, source_line_id, unit_cost_paise,
                        running_stock_thousandths, running_wac_paise, device_id, created_at
                     ) VALUES (?1, ?2, ?3, '2026-05-05', 'out', 1000,
                               'sales_invoice', ?4, ?5, 10000, 5999999000, 10000,
                               'dev', '2026-05-05T00:00:00Z')",
                )
                .unwrap();
            for i in 0..50_000i64 {
                let line_id = format!("bulk-line-{i}");
                line_stmt
                    .execute(rusqlite::params![line_id, draft.id, i + 2, s.item_id])
                    .unwrap();
                mov_stmt
                    .execute(rusqlite::params![
                        format!("bulk-mov-{i}"),
                        s.item_id,
                        wh,
                        draft.id,
                        line_id
                    ])
                    .unwrap();
            }
        }
        conn.execute(
            "UPDATE sales_invoices SET status = 'issued', doc_number = 'INV-BULK',
                    issued_at = '2026-05-05T00:00:00Z', total_taxable_paise = 500000000
             WHERE id = ?1",
            [&draft.id],
        )
        .unwrap();
        conn.execute_batch("COMMIT").unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").ok();
    }
    let start = std::time::Instant::now();
    let report = get_profitability_report(
        &s.db,
        ProfitabilityInput {
            financial_year_id: Some(s.fy_id.clone()),
            date_from: Some("2026-05-01".into()),
            date_to: Some("2026-05-31".into()),
            group_by: "item".into(),
            limit: None,
        },
    )
    .unwrap();
    let elapsed = start.elapsed();
    assert_eq!(report.rows.len(), 1);
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "50,000-line profitability report took {elapsed:?} (budget 2s)"
    );
}
