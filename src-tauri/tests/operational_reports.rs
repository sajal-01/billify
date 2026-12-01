// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        accounting_reports::{AccountingPeriodInput, get_profit_and_loss},
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        inventory::{
            OpeningStockInput, StockAdjustmentInput, create_stock_adjustment, set_opening_stock,
        },
        manufacturing::{
            BomComponentInput, BomInput, CompleteProductionOrderInput, ProductionOrderDto,
            ProductionOrderInput, StartProductionOrderInput, complete_production_order, create_bom,
            create_production_order_draft, start_production_order,
        },
        parties::{PartyInput, create_party},
        payments::{PaymentAllocationInput, RecordPaymentInput, record_payment, reverse_payment},
        purchases::{
            PurchaseBillInput, PurchaseBillLineInput, create_purchase_draft, post_purchase_bill,
        },
        reports::{
            ReportInput, ReportKind, export_operational_report, get_dashboard_as_of,
            get_operational_report,
        },
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice, create_sales_draft,
            issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::{
    accounting::system_accounts as accounts,
    gstin::compute_gstin_checksum,
    parse_money,
    stock::{parse_quantity_thousandths, stock_valuation_paise},
};
use chrono::NaiveDate;
use rusqlite::params;

const FY_START: &str = "2026-04-01";
const AS_OF: &str = "2026-05-20";

fn gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    format!("{prefix}{}", compute_gstin_checksum(&prefix).unwrap())
}

struct Fixture {
    db: Database,
    _dir: tempfile::TempDir,
    fy: String,
    hsn: String,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
        let fy = complete_setup(
            &db,
            CompleteSetupInput {
                legal_name: "Omega Engineers Pvt Ltd".into(),
                trade_name: None,
                registration_type: "regular".into(),
                gstin: Some(gstin("27", "AAACO1234F")),
                pan: Some("AAACO1234F".into()),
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
                fy_start_date: FY_START.into(),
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
        .unwrap()
        .financial_year_id
        .unwrap();
        let hsn = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap()[0]
            .id
            .clone();
        Self {
            db,
            _dir: dir,
            fy,
            hsn,
        }
    }

    fn party(&self, name: &str, kind: &str, state: &str, pan: &str, opening: &str) -> String {
        create_party(
            &self.db,
            PartyInput {
                name: name.into(),
                party_type: kind.into(),
                gstin: (!pan.is_empty()).then(|| gstin(state, pan)),
                pan: None,
                billing_address_line1: Some("Industrial Estate".into()),
                billing_address_line2: None,
                billing_city: None,
                billing_state_code: Some(state.into()),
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
                opening_balance: opening.into(),
                opening_balance_type: if kind == "customer" { "dr" } else { "cr" }.into(),
            },
        )
        .unwrap()
        .party
        .id
    }

    fn item(&self, name: &str, reorder_level: u32) -> String {
        create_item(
            &self.db,
            ItemInput {
                name: name.into(),
                sku: None,
                hsn_sac_id: Some(self.hsn.clone()),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "100.00".into(),
                purchase_price: "100.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level,
                tax_inclusive: false,
            },
        )
        .unwrap()
        .id
    }

    fn report(&self, kind: ReportKind, from: &str, to: &str) -> Table {
        let report = get_operational_report(
            &self.db,
            ReportInput {
                kind,
                financial_year_id: Some(self.fy.clone()),
                date_from: Some(from.into()),
                date_to: Some(to.into()),
                page: 0,
            },
        )
        .unwrap();
        assert!(!report.has_more, "fixture should fit on one report page");
        assert!(
            report
                .rows
                .iter()
                .all(|row| row.len() == report.columns.len())
        );
        Table {
            columns: report
                .columns
                .into_iter()
                .map(|col| (col.label, col.money))
                .collect(),
            rows: report.rows,
        }
    }

    // Signed debit less credit, including reversal entries on their own dates.
    fn movement(&self, account: &str, party: Option<&str>, from: &str, to: &str) -> i64 {
        self.db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT COALESCE(SUM(l.debit_paise - l.credit_paise), 0)
             FROM journal_lines l JOIN journal_entries j ON j.id = l.journal_entry_id
             WHERE l.account_id = ?1 AND (?2 IS NULL OR l.party_id = ?2)
               AND j.entry_date BETWEEN ?3 AND ?4",
                params![account, party, from, to],
                |row| row.get(0),
            )
            .unwrap()
    }
}

struct Table {
    columns: Vec<(String, bool)>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn index(&self, label: &str, money: bool) -> usize {
        let index = self
            .columns
            .iter()
            .position(|col| col.0 == label)
            .unwrap_or_else(|| panic!("missing report column {label}"));
        assert_eq!(self.columns[index].1, money, "money flag for {label}");
        index
    }

    fn row(&self, label: &str, key: &str) -> &[String] {
        let col = self.index(label, false);
        let mut matches = self.rows.iter().filter(|row| row[col] == key);
        let row = matches
            .next()
            .unwrap_or_else(|| panic!("missing row with {label} = {key}"));
        assert!(
            matches.next().is_none(),
            "duplicate row with {label} = {key}"
        );
        row
    }

    fn amount(&self, row: &[String], label: &str) -> i64 {
        parse_money(&row[self.index(label, true)]).unwrap()
    }

    fn sum(&self, label: &str, filter: impl Fn(&[String]) -> bool) -> i64 {
        let col = self.index(label, true);
        self.rows
            .iter()
            .filter(|row| filter(row))
            .map(|row| parse_money(&row[col]).unwrap())
            .sum()
    }

    fn total(&self, label: &str) -> i64 {
        self.sum(label, |_| true)
    }
}

#[test]
fn trade_reports_and_dashboard_reconcile_to_booked_activity() {
    let f = Fixture::new();
    let customer = f.party("Customer A", "customer", "27", "BBACO1234F", "200.00");
    let vendor = f.party("Vendor B", "vendor", "27", "CCACO1234F", "150.00");
    let interstate = f.party("Vendor GJ", "vendor", "24", "DDACO1234F", "0.00");
    let item = f.item("Boards", 4);

    let purchase_input =
        |number: &str, date: &str, vendor_id: &str, quantity: &str| PurchaseBillInput {
            doc_type: "purchase_bill".into(),
            linked_bill_id: None,
            return_reason: None,
            series_id: None,
            vendor_invoice_no: number.into(),
            vendor_invoice_date: date.into(),
            bill_date: date.into(),
            due_date: Some("2026-04-15".into()),
            financial_year_id: f.fy.clone(),
            vendor_id: vendor_id.into(),
            supplier_registration_type: Some("regular".into()),
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![PurchaseBillLineInput {
                item_id: item.clone(),
                quantity: quantity.into(),
                unit_price: Some("100.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
                itc_eligibility: "eligible".into(),
                itc_reason: None,
            }],
        };
    let post = |input| {
        let draft = create_purchase_draft(&f.db, input).unwrap();
        post_purchase_bill(&f.db, draft.id).unwrap()
    };
    let bill = post(purchase_input("VB-1", "2026-04-05", &vendor, "5"));
    let mut blocked = purchase_input("VB-2", "2026-04-06", &vendor, "1");
    blocked.lines[0].itc_eligibility = "blocked_17_5".into();
    blocked.lines[0].itc_reason = Some("Blocked under section 17(5)".into());
    post(blocked);
    post(purchase_input("GJ-1", "2026-04-07", &interstate, "2"));
    let mut returned = purchase_input("VB-RET", "2026-05-05", &vendor, "1");
    returned.doc_type = "purchase_return".into();
    returned.linked_bill_id = Some(bill.id);
    returned.return_reason = Some("Damaged board".into());
    returned.due_date = None;
    returned.lines[0].unit_price = None;
    post(returned);

    let sale_input = |date: &str, due: &str, quantity: &str, unit_price: &str| SalesInvoiceInput {
        doc_type: "sales_invoice".into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: date.into(),
        due_date: Some(due.into()),
        financial_year_id: f.fy.clone(),
        party_id: customer.clone(),
        buyer_type: Some("registered".into()),
        place_of_supply_state_code: Some("27".into()),
        is_reverse_charge: false,
        round_off_enabled: false,
        notes: None,
        idempotency_key: None,
        client_expected_grand_total: None,
        lines: vec![SalesInvoiceLineInput {
            item_id: item.clone(),
            quantity: quantity.into(),
            unit_price: Some(unit_price.into()),
            discount: PreviewDiscount::None,
            tax_inclusive: Some(false),
            treatment: Some("taxable".into()),
        }],
    };
    let issue = |input| {
        let draft = create_sales_draft(&f.db, input).unwrap();
        issue_sales_invoice(&f.db, draft.id).unwrap()
    };
    let april = issue(sale_input("2026-04-10", "2026-04-20", "5", "100.00"));
    let mut credit = sale_input("2026-05-03", "2026-05-31", "1", "100.00");
    credit.doc_type = "credit_note".into();
    credit.linked_invoice_id = Some(april.id.clone());
    credit.note_reason = Some("Returned board".into());
    issue(credit);
    let may = issue(sale_input("2026-05-12", "2026-05-31", "2", "100.00"));
    let cancelled = issue(sale_input("2026-05-13", "2026-05-31", "1", "300.00"));
    cancel_sales_invoice(&f.db, cancelled.id, "Duplicate invoice".into()).unwrap();
    // Same month, after the reporting cutoff. This must not leak into the dashboard.
    issue(sale_input("2026-05-22", "2026-05-31", "1", "700.00"));

    let receipt = record_payment(
        &f.db,
        RecordPaymentInput {
            financial_year_id: f.fy.clone(),
            party_id: customer.clone(),
            series_id: None,
            payment_type: "receipt".into(),
            payment_date: "2026-05-15".into(),
            mode: "upi".into(),
            reference: None,
            bank_account: None,
            cheque_number: None,
            cheque_date: None,
            amount: "200.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![PaymentAllocationInput {
                invoice_id: april.id.clone(),
                cash_amount: "150.00".into(),
                tds_amount: None,
                discount_allowed: None,
            }],
        },
    )
    .unwrap();
    reverse_payment(
        &f.db,
        receipt.id,
        "2026-05-21".into(),
        "Payment returned".into(),
        false,
    )
    .unwrap();

    let sales = f.report(ReportKind::Sales, FY_START, AS_OF);
    let purchases = f.report(ReportKind::Purchases, FY_START, AS_OF);
    assert_eq!(sales.rows.len(), 3);
    assert_eq!(purchases.rows.len(), 4);
    assert_eq!(
        sales.amount(
            sales.row("Document type", "credit_note"),
            "Value before tax"
        ),
        -10_000
    );
    assert_eq!(
        purchases.amount(
            purchases.row("Document type", "purchase_return"),
            "Vendor payable"
        ),
        -11_800
    );

    let gst = f.report(ReportKind::Gst, FY_START, AS_OF);
    let direction = gst.index("Direction", false);
    let gstr3b = f.report(ReportKind::Gstr3b, FY_START, AS_OF);
    let eligible = gstr3b.row(
        "Bucket",
        "Book eligible supplier tax (verify against GSTR-2B)",
    );
    let blocked = gstr3b.row("Bucket", "Book blocked ITC (17(5))");
    let mut input_tax = 0;
    for (label, output, input, expected_out, expected_in) in [
        (
            "CGST",
            accounts::OUTPUT_CGST,
            accounts::INPUT_CGST,
            5_400,
            3_600,
        ),
        (
            "SGST/UTGST",
            accounts::OUTPUT_SGST,
            accounts::INPUT_SGST,
            5_400,
            3_600,
        ),
        (
            "IGST",
            accounts::OUTPUT_IGST,
            accounts::INPUT_IGST,
            0,
            3_600,
        ),
        ("Cess", accounts::OUTPUT_CESS, accounts::INPUT_CESS, 0, 0),
    ] {
        let out_gl = -f.movement(output, None, FY_START, AS_OF);
        let in_gl = f.movement(input, None, FY_START, AS_OF);
        assert_eq!(out_gl, expected_out, "fixture output {label}");
        assert_eq!(in_gl, expected_in, "fixture input {label}");
        assert_eq!(
            gst.sum(label, |row| row[direction] == "Outward"),
            out_gl,
            "outward {label}"
        );
        assert_eq!(sales.total(label), out_gl);
        assert_eq!(
            gst.amount(gst.row("Direction", "Book forward output tax"), label),
            out_gl
        );
        assert_eq!(
            gst.amount(gst.row("Direction", "Book eligible input ITC"), label),
            in_gl
        );
        assert_eq!(
            gst.amount(gst.row("Direction", "Book net forward liability"), label),
            out_gl - in_gl
        );
        assert_eq!(
            gstr3b.amount(eligible, label),
            in_gl,
            "eligible input {label}"
        );
        let inward = gst.sum(label, |row| row[direction] == "Inward");
        assert_eq!(
            inward,
            in_gl + gstr3b.amount(blocked, label),
            "gross inward {label}"
        );
        assert_eq!(purchases.total(label), inward);
        input_tax += in_gl;
    }
    assert_eq!(purchases.total("Book eligible ITC"), input_tax);
    assert_eq!(purchases.total("Book blocked ITC (17(5))"), 1_800);

    let net_sales = |from| {
        -f.movement(accounts::SALES_REVENUE, None, from, AS_OF)
            - f.movement(accounts::SALES_RETURNS, None, from, AS_OF)
    };
    let fy_sales = net_sales(FY_START);
    let may_sales = net_sales("2026-05-01");
    assert_eq!((fy_sales, may_sales), (60_000, 10_000));
    assert_eq!(sales.total("Value before tax"), fy_sales);
    assert_eq!(
        f.report(ReportKind::Sales, "2026-05-01", AS_OF)
            .total("Value before tax"),
        may_sales
    );
    assert_eq!(
        gst.sum("Value before tax", |row| row[direction] == "Outward"),
        fy_sales
    );

    // May's period start must not drop April documents, or the posted openings.
    let ar = f.report(ReportKind::Receivables, "2026-05-01", AS_OF);
    let ap = f.report(ReportKind::Payables, "2026-05-01", AS_OF);
    assert_eq!(ar.rows.len(), 1);
    assert_eq!(ap.rows.len(), 2);
    let customer_row = ar.row("Party ID", &customer);
    assert_eq!(ar.amount(customer_row, "0–30 days"), 32_200);
    assert_eq!(ar.amount(customer_row, "Not due"), 23_600);
    assert_eq!(
        ar.amount(customer_row, "Unallocated advance (deduct)"),
        5_000
    );
    assert_eq!(ar.amount(customer_row, "Posted opening balance"), 20_000);
    let vendor_row = ap.row("Party ID", &vendor);
    assert_eq!(ap.amount(vendor_row, "31–60 days"), 59_000);
    assert_eq!(ap.amount(vendor_row, "Posted opening balance"), 15_000);
    assert_eq!(
        ap.total("Aged document balance"),
        purchases.total("Vendor payable")
    );

    let ar_gl = check_ageing(&f, &ar, accounts::ACCOUNTS_RECEIVABLE, 1, AS_OF);
    let ap_gl = check_ageing(&f, &ap, accounts::ACCOUNTS_PAYABLE, -1, AS_OF);
    let after_reversal = "2026-05-21";
    let ar_after = f.report(ReportKind::Receivables, "2026-05-01", after_reversal);
    assert_eq!(ar_after.total("Unallocated advance (deduct)"), 0);
    assert_eq!(
        check_ageing(
            &f,
            &ar_after,
            accounts::ACCOUNTS_RECEIVABLE,
            1,
            after_reversal
        ),
        ar_gl + 20_000
    );

    let dashboard = get_dashboard_as_of(&f.db, &f.fy, AS_OF.parse::<NaiveDate>().unwrap()).unwrap();
    assert_eq!(parse_money(&dashboard.sales_fy).unwrap(), fy_sales);
    assert_eq!(parse_money(&dashboard.sales_month).unwrap(), may_sales);
    assert_eq!(parse_money(&dashboard.receivables).unwrap(), ar_gl);
    assert_eq!(parse_money(&dashboard.payables).unwrap(), ap_gl);
    assert_eq!(parse_money(&dashboard.eligible_itc).unwrap(), input_tax);
    assert_eq!(dashboard.low_stock, "1");
    let pnl = get_profit_and_loss(
        &f.db,
        AccountingPeriodInput {
            financial_year_id: Some(f.fy.clone()),
            date_from: Some(FY_START.into()),
            date_to: Some(AS_OF.into()),
        },
    )
    .unwrap();
    assert_eq!(dashboard.ledger_profit, pnl.net_profit);
    assert_eq!(
        dashboard
            .trend
            .iter()
            .map(|point| parse_money(&point.sales).unwrap())
            .sum::<i64>(),
        fy_sales
    );
    let recent_ids: Vec<_> = dashboard
        .recent_invoices
        .iter()
        .map(|invoice| invoice.id.as_str())
        .collect();
    assert_eq!(recent_ids, [may.id.as_str(), april.id.as_str()]);
}

fn check_ageing(f: &Fixture, table: &Table, account: &str, sign: i64, cutoff: &str) -> i64 {
    let party_id = table.index("Party ID", false);
    let as_of = table.index("As of", false);
    for row in &table.rows {
        assert_eq!(row[as_of], cutoff);
        let buckets: i64 = [
            "Not due",
            "0–30 days",
            "31–60 days",
            "61–90 days",
            "Over 90 days",
        ]
        .iter()
        .map(|label| table.amount(row, label))
        .sum();
        assert_eq!(table.amount(row, "Aged document balance"), buckets);
        let supported = buckets - table.amount(row, "Unallocated advance (deduct)")
            + table.amount(row, "Unaged source adjustments")
            + table.amount(row, "Posted opening balance");
        let gl = sign * f.movement(account, Some(&row[party_id]), FY_START, cutoff);
        assert_eq!(table.amount(row, "Supported balance"), supported);
        assert_eq!(table.amount(row, "GL control balance"), gl);
        assert_eq!(supported, gl, "party {}", row[party_id]);
        assert_eq!(table.amount(row, "GL less supported balance"), 0);
    }
    let gl = sign * f.movement(account, None, FY_START, cutoff);
    assert_eq!(table.total("GL control balance"), gl);
    gl
}

#[test]
fn stock_and_production_separate_ledger_value_estimates_and_rounding() {
    let f = Fixture::new();
    let raw = f.item("Steel", 0);
    let uncosted = f.item("Uncosted fittings", 0);
    let finished = f.item("Frame", 0);
    let estimated = f.item("Fitted panel", 0);
    set_opening_stock(
        &f.db,
        OpeningStockInput {
            item_id: raw.clone(),
            warehouse_id: None,
            as_of_date: FY_START.into(),
            quantity: "10".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    // Zero WAC, but the catalogue purchase price supplies the estimated cost.
    create_stock_adjustment(
        &f.db,
        StockAdjustmentInput {
            item_id: uncosted.clone(),
            warehouse_id: None,
            movement_date: FY_START.into(),
            direction: "in".into(),
            quantity: "10".into(),
            unit_cost: Some("0.00".into()),
            reason: "Uncosted stock for fallback pricing".into(),
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    for (output, component) in [(&finished, &raw), (&estimated, &uncosted)] {
        create_bom(
            &f.db,
            BomInput {
                finished_item_id: output.clone(),
                notes: None,
                components: vec![BomComponentInput {
                    component_item_id: component.clone(),
                    qty: "1".into(),
                    scrap_bp: 0,
                }],
            },
        )
        .unwrap();
    }
    let start = |item: &str, date: &str, qty: &str, labour: &str| {
        let draft = create_production_order_draft(
            &f.db,
            ProductionOrderInput {
                finished_item_id: item.into(),
                bom_id: None,
                series_id: None,
                financial_year_id: f.fy.clone(),
                planned_qty: qty.into(),
                start_date: date.into(),
                labour_cost: labour.into(),
                overhead_cost: "0.00".into(),
                notes: None,
                idempotency_key: None,
            },
        )
        .unwrap();
        start_production_order(
            &f.db,
            StartProductionOrderInput {
                id: draft.id,
                allow_negative_stock_warning: false,
            },
        )
        .unwrap()
    };
    let complete = |order: ProductionOrderDto, date: &str, wastage: Option<&str>| {
        complete_production_order(
            &f.db,
            CompleteProductionOrderInput {
                id: order.id,
                produced_qty: None,
                completion_date: date.into(),
                labour_cost: None,
                overhead_cost: None,
                wastage_qty: wastage.map(str::to_owned),
                wastage_notes: wastage.map(|_| "Edge trimmings".into()),
                allow_negative_stock_warning: false,
            },
        )
        .unwrap()
    };
    let exact = complete(
        start(&finished, "2026-04-08", "3", "0.01"),
        "2026-04-09",
        Some("0.2"),
    );
    let estimate = complete(
        start(&estimated, "2026-04-10", "2", "0.00"),
        "2026-04-11",
        None,
    );
    start(&finished, "2026-04-12", "1", "0.00");
    assert_eq!(exact.rounding_remainder, "0.01");
    assert!(!exact.cost_estimated);
    assert_eq!(estimate.total_cost, "200.00");
    assert!(estimate.cost_estimated);

    let production = f.report(ReportKind::Production, FY_START, AS_OF);
    for order in [&exact, &estimate] {
        let row = production.row("Order", order.doc_number.as_deref().unwrap());
        for (label, expected) in [
            ("Status", order.status.as_str()),
            ("Item", order.finished_item_name.as_str()),
            ("Start date", order.start_date.as_str()),
            ("Completion date", order.completion_date.as_deref().unwrap()),
            (
                "Wastage notes",
                order.wastage_notes.as_deref().unwrap_or(""),
            ),
        ] {
            assert_eq!(row[production.index(label, false)], expected, "{label}");
        }
        let quantity =
            |label: &str| parse_quantity_thousandths(&row[production.index(label, false)]).unwrap();
        assert_eq!(
            quantity("Produced quantity"),
            parse_quantity_thousandths(order.produced_qty.as_deref().unwrap()).unwrap()
        );
        if let Some(wastage) = &order.wastage_qty {
            assert_eq!(
                quantity("Wastage quantity"),
                parse_quantity_thousandths(wastage).unwrap()
            );
        }
        for (label, expected) in [
            ("Total cost", &order.total_cost),
            ("Unit cost", &order.unit_cost),
            ("Rounding remainder", &order.rounding_remainder),
        ] {
            assert_eq!(
                production.amount(row, label),
                parse_money(expected).unwrap(),
                "{label}"
            );
        }
    }
    let estimated_flag = production.index("Cost estimated", false);
    let estimated_text =
        &production.row("Order", estimate.doc_number.as_deref().unwrap())[estimated_flag];
    let actual_text =
        &production.row("Order", exact.doc_number.as_deref().unwrap())[estimated_flag];
    assert!(matches!(
        estimated_text.to_ascii_lowercase().as_str(),
        "1" | "true" | "yes"
    ));
    assert!(matches!(
        actual_text.to_ascii_lowercase().as_str(),
        "0" | "false" | "no"
    ));

    let stock = f.report(ReportKind::Stock, FY_START, AS_OF);
    let conn = f.db.0.lock().unwrap();
    let mut movement_query = conn
        .prepare(
            "SELECT w.name, m.direction, m.quantity_thousandths, m.unit_cost_paise
         FROM stock_movements m JOIN warehouses w ON w.id = m.warehouse_id
         WHERE m.item_id = ?1 AND m.movement_date <= ?2",
        )
        .unwrap();
    for (id, name, expected_qty, expected_value, order) in [
        (&raw, "Steel", 7_000, 70_000, None),
        (&uncosted, "Uncosted fittings", 8_000, 0, None),
        (&finished, "Frame", 3_000, 30_000, Some(&exact)),
        (&estimated, "Fitted panel", 2_000, 20_000, Some(&estimate)),
    ] {
        let row = stock.row("Item", name);
        let movements = movement_query
            .query_map(params![id, AS_OF], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .unwrap();
        let (mut qty, mut value) = (0, 0);
        for movement in movements {
            let (warehouse, direction, quantity, unit_cost) = movement.unwrap();
            assert_eq!(row[stock.index("Warehouse", false)], warehouse);
            let sign = if direction == "in" { 1 } else { -1 };
            qty += sign * quantity;
            value += sign * stock_valuation_paise(quantity, unit_cost);
        }
        assert_eq!(
            (qty, value),
            (expected_qty, expected_value),
            "fixture stock for {name}"
        );
        assert_eq!(row[stock.index("Unit", false)], "NOS");
        assert_eq!(
            parse_quantity_thousandths(&row[stock.index("Quantity", false)]).unwrap(),
            qty
        );
        assert_eq!(stock.amount(row, "Ledger value"), value);
        let has_estimated_cost = order.is_some_and(|order| order.cost_estimated);
        let remainder = order.map_or(0, |order| parse_money(&order.rounding_remainder).unwrap());
        assert_eq!(
            row[stock.index("Estimated production cost", false)],
            if has_estimated_cost { "Yes" } else { "No" }
        );
        assert_eq!(
            stock.amount(row, "Production rounding remainder"),
            remainder
        );
    }
    drop(movement_query);
    drop(conn);
    assert_eq!(
        stock.total("Ledger value"),
        f.movement(accounts::INVENTORY, None, FY_START, AS_OF)
    );
    let remainder = stock.total("Production rounding remainder");
    let estimated_cost = parse_money(&estimate.total_cost).unwrap();
    assert_eq!(remainder, 1);
    assert_eq!(estimated_cost, 20_000);
    // The variance account also absorbs the estimated output backed by zero-value components.
    assert_eq!(
        f.movement(
            accounts::PRODUCTION_ROUNDING_VARIANCE,
            None,
            FY_START,
            AS_OF
        ),
        remainder - estimated_cost
    );
    let dashboard = get_dashboard_as_of(&f.db, &f.fy, AS_OF.parse::<NaiveDate>().unwrap()).unwrap();
    assert_eq!(dashboard.production_in_progress, "1");

    let customer = f.party("Workshop customer", "customer", "27", "AAACW1234F", "0.00");
    let draft = create_sales_draft(
        &f.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-04-15".into(),
            due_date: None,
            financial_year_id: f.fy.clone(),
            party_id: customer,
            buyer_type: None,
            place_of_supply_state_code: Some("27".into()),
            is_reverse_charge: false,
            round_off_enabled: false,
            notes: None,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: vec![SalesInvoiceLineInput {
                item_id: estimated,
                quantity: "1".into(),
                unit_price: Some("125.00".into()),
                discount: PreviewDiscount::None,
                tax_inclusive: Some(false),
                treatment: Some("taxable".into()),
            }],
        },
    )
    .unwrap();
    issue_sales_invoice(&f.db, draft.id).unwrap();
    let profit = f.report(ReportKind::Profit, FY_START, AS_OF);
    assert_eq!(profit.total("Posted WAC cost of goods sold"), 10_000);
    assert_eq!(profit.total("Gross profit estimate"), 2_500);
    assert_ne!(profit.total("Estimate less ledger profit"), 0);
    let stock_after_sale = f.report(ReportKind::Stock, FY_START, AS_OF);
    assert_eq!(
        stock_after_sale.total("Ledger value"),
        f.movement(accounts::INVENTORY, None, FY_START, AS_OF)
    );
}

#[test]
fn gstr1_b2cl_uses_strict_tax_inclusive_cutoff_and_interstate_supply() {
    let f = Fixture::new();
    let item = f.item("Machine", 0);
    set_opening_stock(
        &f.db,
        OpeningStockInput {
            item_id: item.clone(),
            warehouse_id: None,
            as_of_date: FY_START.into(),
            quantity: "4".into(),
            unit_cost: Some("100.00".into()),
            notes: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    let interstate = f.party("Interstate consumer", "customer", "24", "", "0.00");
    let intrastate = f.party("Local consumer", "customer", "27", "", "0.00");
    for (party, state, price) in [
        (&interstate, "24", "100000.00"),
        (&interstate, "24", "100000.01"),
        (&intrastate, "27", "100000.01"),
    ] {
        let draft = create_sales_draft(
            &f.db,
            SalesInvoiceInput {
                doc_type: "sales_invoice".into(),
                linked_invoice_id: None,
                note_reason: None,
                series_id: None,
                doc_date: "2026-04-15".into(),
                due_date: None,
                financial_year_id: f.fy.clone(),
                party_id: party.clone(),
                buyer_type: Some("unregistered".into()),
                place_of_supply_state_code: Some(state.into()),
                is_reverse_charge: false,
                round_off_enabled: false,
                notes: None,
                idempotency_key: None,
                client_expected_grand_total: None,
                lines: vec![SalesInvoiceLineInput {
                    item_id: item.clone(),
                    quantity: "1".into(),
                    unit_price: Some(price.into()),
                    discount: PreviewDiscount::None,
                    tax_inclusive: Some(true),
                    treatment: Some("taxable".into()),
                }],
            },
        )
        .unwrap();
        assert_eq!(
            issue_sales_invoice(&f.db, draft.id).unwrap().grand_total,
            price
        );
    }
    let large = f.report(ReportKind::B2cl, FY_START, AS_OF);
    assert_eq!(large.rows.len(), 1);
    assert_eq!(large.total("Invoice total (repeated)"), 10_000_001);
    let small = f.report(ReportKind::B2cs, FY_START, AS_OF);
    assert_eq!(small.rows.len(), 2);
    small.row("Supply", "Intra-state");
    small.row("Supply", "Inter-state");
    assert_eq!(f.report(ReportKind::Hsn, FY_START, AS_OF).rows.len(), 1);
}

#[test]
fn export_operational_reports_writes_bom_csv_and_audit() {
    let f = Fixture::new();
    let input = ReportInput {
        kind: ReportKind::Profit,
        financial_year_id: Some(f.fy.clone()),
        date_from: Some(FY_START.into()),
        date_to: Some(AS_OF.into()),
        page: 42,
    };
    let dir = tempfile::tempdir().unwrap();
    let normal = export_operational_report(&f.db, dir.path(), input.clone(), false).unwrap();
    let excel = export_operational_report(&f.db, dir.path(), input, true).unwrap();
    for path in [&normal, &excel] {
        assert_eq!(
            std::path::Path::new(path).parent(),
            Some(dir.path().join("exports").as_path())
        );
    }
    let plain = std::fs::read(normal).unwrap();
    let unicode = std::fs::read(excel).unwrap();
    assert_eq!(
        unicode.strip_prefix(b"\xef\xbb\xbf"),
        Some(plain.as_slice())
    );
    let text = String::from_utf8(plain).unwrap();
    assert!(text.starts_with("\"Net sales before GST\","));
    assert!(text.ends_with("\"0.00\",\"Matched\"\r\n"));
    let conn = f.db.0.lock().unwrap();
    let audits: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE entity='report_export'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(audits, 2);
}
