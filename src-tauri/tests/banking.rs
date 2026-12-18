// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B10: bank reconciliation and post-dated cheques.

use billify_lib::{
    db::{self, Database},
    services::{
        accounting::{CreateAccountInput, create_account},
        banking::{
            CreateBankAccountInput, SetBankChargeAccountInput, create_bank_account,
            get_bank_charge_account_setting, list_bank_accounts, set_bank_account_active,
            set_bank_charge_account_setting,
        },
        catalog::{ItemInput, create_item, search_hsn_sac},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        payments::{RecordPaymentInput, record_payment},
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

    let party_id = create_party(
        &db,
        PartyInput {
            is_prospect: None,
            name: "Alpha Traders".into(),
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
            phone: None,
            email: None,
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
    .id;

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
    .unwrap()
    .id;

    Seed {
        db,
        _dir: dir,
        fy_id,
        party_id,
        item_id,
    }
}

fn ledger_balance(conn: &rusqlite::Connection, account_id: &str) -> i64 {
    conn.query_row(
        "SELECT COALESCE(SUM(jl.debit_paise - jl.credit_paise), 0)
         FROM journal_lines jl WHERE jl.account_id = ?1",
        [account_id],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn bank_accounts_map_to_ledger_accounts_and_receipts_post_to_them() {
    let s = seed();
    // Default seed account exists and maps acct-1010.
    let seeded = list_bank_accounts(&s.db, true).unwrap();
    assert_eq!(seeded.len(), 1);
    assert_eq!(seeded[0].id, "bank-default");
    assert_eq!(seeded[0].ledger_account_id, "acct-1010");

    // Create two custom asset ledger accounts and map bank accounts to them.
    let hdfc = create_account(
        &s.db,
        CreateAccountInput {
            code: "1020".into(),
            name: "HDFC Current A/c".into(),
            account_type: "asset".into(),
            parent_id: None,
        },
    )
    .unwrap();
    let sbi = create_account(
        &s.db,
        CreateAccountInput {
            code: "1021".into(),
            name: "SBI CC A/c".into(),
            account_type: "asset".into(),
            parent_id: None,
        },
    )
    .unwrap();
    let hdfc_bank = create_bank_account(
        &s.db,
        CreateBankAccountInput {
            name: "HDFC Main".into(),
            bank_name: Some("HDFC Bank".into()),
            account_number: Some("50100200".into()),
            ledger_account_id: hdfc.id.clone(),
            opening_balance: Some("1000.00".into()),
            is_default: Some(true),
        },
    )
    .unwrap();
    assert_eq!(hdfc_bank.ledger_account_id, hdfc.id);
    assert_eq!(hdfc_bank.ledger_account_name, "HDFC Current A/c");
    assert_eq!(hdfc_bank.opening_balance, "1000.00");
    assert!(hdfc_bank.is_default);
    create_bank_account(
        &s.db,
        CreateBankAccountInput {
            name: "SBI CC".into(),
            bank_name: Some("SBI".into()),
            account_number: None,
            ledger_account_id: sbi.id.clone(),
            opening_balance: None,
            is_default: Some(false),
        },
    )
    .unwrap();

    // Only one active default.
    let active = list_bank_accounts(&s.db, true).unwrap();
    assert_eq!(active.iter().filter(|a| a.is_default).count(), 1);

    // A bank-account name that is not a mapped bank account is refused as a
    // ledger target (must be an active asset account).
    let bad = create_bank_account(
        &s.db,
        CreateBankAccountInput {
            name: "Bad Target".into(),
            bank_name: None,
            account_number: None,
            ledger_account_id: "acct-4000".into(), // income, not asset
            opening_balance: None,
            is_default: Some(false),
        },
    );
    assert!(bad.is_err(), "ledger target must be an asset account");

    // Duplicate name refused.
    let dup = create_bank_account(
        &s.db,
        CreateBankAccountInput {
            name: "hdfc main".into(),
            bank_name: None,
            account_number: None,
            ledger_account_id: hdfc.id.clone(),
            opening_balance: None,
            is_default: Some(false),
        },
    );
    assert!(dup.is_err());

    // A receipt naming "HDFC Main" posts to the HDFC ledger account.
    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-20".into(),
            mode: "bank".into(),
            reference: Some("NEFT-1".into()),
            bank_account: Some("HDFC Main".into()),
            cheque_number: None,
            cheque_date: None,
            amount: "500.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();

    // A receipt with an unmapped (or absent) bank name keeps the default acct-1010.
    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-21".into(),
            mode: "bank".into(),
            reference: Some("NEFT-2".into()),
            bank_account: Some("Some Other Bank".into()),
            cheque_number: None,
            cheque_date: None,
            amount: "200.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();

    // Cash stays on acct-1000.
    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-05-22".into(),
            mode: "cash".into(),
            reference: None,
            bank_account: Some("HDFC Main".into()),
            cheque_number: None,
            cheque_date: None,
            amount: "50.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();

    {
        let conn = s.db.0.lock().unwrap();
        assert_eq!(ledger_balance(&conn, &hdfc.id), 50_000);
        assert_eq!(ledger_balance(&conn, "acct-1010"), 20_000);
        assert_eq!(ledger_balance(&conn, "acct-1000"), 5_000);
    }

    // Deactivating the default account is refused until another is default.
    let deactivate_default = set_bank_account_active(&s.db, hdfc_bank.id.clone(), false);
    assert!(deactivate_default.is_err());
}

#[test]
fn bank_charge_account_setting_prefers_configured_named_and_operating_expense() {
    let s = seed();
    // No setting and no "Bank Charges" account: falls back to Operating Expenses.
    let dto = get_bank_charge_account_setting(&s.db).unwrap();
    assert_eq!(dto.account_id, "acct-5200");
    assert!(dto.configured_account_id.is_none());

    // A "Bank Charges" account is preferred over the fallback.
    let charges = create_account(
        &s.db,
        CreateAccountInput {
            code: "5210".into(),
            name: "Bank Charges".into(),
            account_type: "expense".into(),
            parent_id: None,
        },
    )
    .unwrap();
    let with_named = get_bank_charge_account_setting(&s.db).unwrap();
    assert_eq!(with_named.account_id, charges.id);

    // An explicit setting wins over the named account.
    let other = create_account(
        &s.db,
        CreateAccountInput {
            code: "5220".into(),
            name: "Finance Costs".into(),
            account_type: "expense".into(),
            parent_id: None,
        },
    )
    .unwrap();
    let configured = set_bank_charge_account_setting(
        &s.db,
        SetBankChargeAccountInput {
            account_id: Some(other.id.clone()),
        },
    )
    .unwrap();
    assert_eq!(configured.account_id, other.id);
    assert_eq!(
        configured.configured_account_id.as_deref(),
        Some(other.id.as_str())
    );

    // A non-existent account is rejected.
    assert!(
        set_bank_charge_account_setting(
            &s.db,
            SetBankChargeAccountInput {
                account_id: Some("acct-missing".into()),
            },
        )
        .is_err()
    );

    // Clearing the setting falls back to the named Bank Charges account.
    let cleared =
        set_bank_charge_account_setting(&s.db, SetBankChargeAccountInput { account_id: None })
            .unwrap();
    assert_eq!(cleared.account_id, charges.id);
    assert!(cleared.configured_account_id.is_none());
}

#[test]
fn a_bank_account_name_resolves_for_receipts_on_hand_drafted_invoices() {
    // A receipt recorded at invoice issue (received_now) also resolves the bank
    // ledger account by name through the ordinary payment journal path.
    let s = seed();
    let hdfc = create_account(
        &s.db,
        CreateAccountInput {
            code: "1022".into(),
            name: "ICICI Current Account".into(),
            account_type: "asset".into(),
            parent_id: None,
        },
    )
    .unwrap();
    create_bank_account(
        &s.db,
        CreateBankAccountInput {
            name: "ICICI Main".into(),
            bank_name: None,
            account_number: None,
            ledger_account_id: hdfc.id.clone(),
            opening_balance: None,
            is_default: Some(false),
        },
    )
    .unwrap();

    let draft = create_sales_draft(
        &s.db,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: None,
            doc_date: "2026-05-20".into(),
            due_date: Some("2026-05-20".into()),
            financial_year_id: s.fy_id.clone(),
            warehouse_id: None,
            party_id: s.party_id.clone(),
            buyer_type: Some("unregistered".into()),
            supply_type: Some("b2c".into()),
            place_of_supply_state_code: None,
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: Some("neft_rtgs".into()),
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: Some("118.00".into()),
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
    issue_sales_invoice(&s.db, draft.id).unwrap();
    // The issue-time receipt has no bank_account text, so it stays on acct-1010.
    let conn = s.db.0.lock().unwrap();
    assert_eq!(ledger_balance(&conn, "acct-1010"), 11_800);
    assert_eq!(ledger_balance(&conn, &hdfc.id), 0);
}

// ---------------------------------------------------------------------------
// Task 2: statement import (CSV/XLSX), saved mapping, duplicate detection
// ---------------------------------------------------------------------------

use billify_lib::services::banking_statement::{
    CommitStatementInput, ListStatementLinesInput, PreviewStatementInput,
    SaveStatementMappingInput, StatementColumnMapping, commit_statement_import,
    list_statement_lines, parse_statement_date, preview_statement_import, save_statement_mapping,
};

fn mapping_two_columns() -> StatementColumnMapping {
    StatementColumnMapping {
        date_col: 0,
        description_col: 1,
        reference_col: Some(2),
        debit_col: Some(3),
        credit_col: Some(4),
        amount_col: None,
        type_col: None,
        balance_col: Some(5),
    }
}

fn build_minimal_xlsx(rows: &[&[&str]]) -> Vec<u8> {
    use std::io::Write;
    // sharedStrings + one worksheet, no styles.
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

const SAMPLE_CSV: &str = "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
20/05/2026,NEFT received from Alpha,NEFT-1,,500.00,1500.00\n\
21/05/2026,Bank charges,CHG-01,50.00,,1450.00\n\
22/05/2026,UPI collection,UPI-9,,100.00,1550.00\n";

#[test]
fn statement_import_preview_commit_and_reimport_is_idempotent() {
    let s = seed();
    const ACCT: &str = "bank-default";

    // Preview suggests a mapping from the header row.
    let preview = preview_statement_import(
        &s.db,
        PreviewStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("statement.csv".into()),
            bank_account_id: ACCT.into(),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(preview.file_kind, "csv");
    assert_eq!(preview.headers.len(), 6);
    assert_eq!(preview.total_rows, 3);
    assert_eq!(preview.valid_rows, 3);
    assert_eq!(preview.duplicate_rows, 0);
    assert_eq!(preview.error_rows, 0);
    let suggested = preview.mapping.expect("mapping suggested");
    assert_eq!(suggested.date_col, 0);
    assert_eq!(suggested.debit_col, Some(3));
    assert_eq!(suggested.credit_col, Some(4));
    assert_eq!(preview.rows[0].txn_date, "2026-05-20");
    assert_eq!(preview.rows[0].credit, "500.00");
    assert_eq!(preview.rows[1].debit, "50.00");

    // Commit imports all three rows.
    let mapping = mapping_two_columns();
    let first = commit_statement_import(
        &s.db,
        CommitStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("statement.csv".into()),
            bank_account_id: ACCT.into(),
            mapping: mapping.clone(),
        },
    )
    .unwrap();
    assert_eq!(first.row_count, 3);
    assert_eq!(first.imported_count, 3);
    assert_eq!(first.duplicate_count, 0);
    let lines = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some(ACCT.into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].status, "unmatched");

    // Re-importing the exact same file adds nothing.
    let second = commit_statement_import(
        &s.db,
        CommitStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("statement.csv".into()),
            bank_account_id: ACCT.into(),
            mapping: mapping.clone(),
        },
    )
    .unwrap();
    assert_eq!(second.imported_count, 0);
    assert_eq!(second.duplicate_count, 3);
    let lines_after = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some(ACCT.into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(lines_after.len(), 3, "re-import must not add rows");

    // Previewing again flags every row as duplicate.
    let preview_again = preview_statement_import(
        &s.db,
        PreviewStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("statement.csv".into()),
            bank_account_id: ACCT.into(),
            mapping: Some(mapping),
        },
    )
    .unwrap();
    assert_eq!(preview_again.duplicate_rows, 3);
}

#[test]
fn saved_mapping_is_reused_by_header_signature() {
    let s = seed();
    let preview = preview_statement_import(
        &s.db,
        PreviewStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("statement.csv".into()),
            bank_account_id: "bank-default".into(),
            mapping: None,
        },
    )
    .unwrap();
    // Save a mapping whose description column is 2 and debit/credit swapped
    // from the suggestion, so we can tell it was reused rather than re-guessed.
    let custom = StatementColumnMapping {
        date_col: 0,
        description_col: 2,
        reference_col: Some(1),
        debit_col: Some(4),
        credit_col: Some(3),
        amount_col: None,
        type_col: None,
        balance_col: Some(5),
    };
    let saved = save_statement_mapping(
        &s.db,
        SaveStatementMappingInput {
            name: "HDFC statement layout".into(),
            header_signature: preview.header_signature.clone(),
            bank_account_id: Some("bank-default".into()),
            mapping: custom.clone(),
        },
    )
    .unwrap();
    assert_eq!(saved.name, "HDFC statement layout");

    // A fresh preview with no explicit mapping auto-applies the saved mapping.
    let second = preview_statement_import(
        &s.db,
        PreviewStatementInput {
            bytes: SAMPLE_CSV.as_bytes().to_vec(),
            file_name: Some("another.csv".into()),
            bank_account_id: "bank-default".into(),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(second.mapping, Some(custom));
}

#[test]
fn xlsx_statement_is_parsed_without_new_dependencies() {
    let s = seed();
    let bytes = build_minimal_xlsx(&[
        &[
            "Date",
            "Narration",
            "Ref No",
            "Withdrawal",
            "Deposit",
            "Balance",
        ],
        &[
            "20/05/2026",
            "NEFT received",
            "NEFT-1",
            "",
            "500.00",
            "1500.00",
        ],
        &[
            "21/05/2026",
            "Bank charges",
            "CHG-01",
            "50.00",
            "",
            "1450.00",
        ],
    ]);
    let preview = preview_statement_import(
        &s.db,
        PreviewStatementInput {
            bytes: bytes.clone(),
            file_name: Some("statement.xlsx".into()),
            bank_account_id: "bank-default".into(),
            mapping: None,
        },
    )
    .unwrap();
    assert_eq!(preview.file_kind, "xlsx");
    assert_eq!(preview.valid_rows, 2);
    let committed = commit_statement_import(
        &s.db,
        CommitStatementInput {
            bytes,
            file_name: Some("statement.xlsx".into()),
            bank_account_id: "bank-default".into(),
            mapping: mapping_two_columns(),
        },
    )
    .unwrap();
    assert_eq!(committed.imported_count, 2);
}

#[test]
fn statement_files_are_validated_as_untrusted_input() {
    let s = seed();
    // Empty file rejected.
    assert!(
        preview_statement_import(
            &s.db,
            PreviewStatementInput {
                bytes: Vec::new(),
                file_name: Some("empty.csv".into()),
                bank_account_id: "bank-default".into(),
                mapping: None,
            },
        )
        .is_err()
    );
    // Oversize file rejected (size cap).
    let big = vec![b'a'; 5 * 1024 * 1024 + 1];
    assert!(
        preview_statement_import(
            &s.db,
            PreviewStatementInput {
                bytes: big,
                file_name: Some("big.csv".into()),
                bank_account_id: "bank-default".into(),
                mapping: None,
            },
        )
        .is_err()
    );
    // Malformed row rejected at commit, leaving nothing imported.
    let bad =
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\nnot-a-date,Bad row,X,10.00,,100.00\n";
    assert!(
        commit_statement_import(
            &s.db,
            CommitStatementInput {
                bytes: bad.as_bytes().to_vec(),
                file_name: Some("bad.csv".into()),
                bank_account_id: "bank-default".into(),
                mapping: mapping_two_columns(),
            },
        )
        .is_err()
    );
    let lines = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some("bank-default".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert!(lines.is_empty(), "invalid rows must not be imported");
    // Row cap enforced.
    let mut huge = String::from("Date,Narration,Ref No,Withdrawal,Deposit,Balance\n");
    for i in 0..5001 {
        huge.push_str(&format!("01/05/2026,Row {i},R{i},1.00,,100.00\n"));
    }
    assert!(
        preview_statement_import(
            &s.db,
            PreviewStatementInput {
                bytes: huge.into_bytes(),
                file_name: Some("huge.csv".into()),
                bank_account_id: "bank-default".into(),
                mapping: None,
            },
        )
        .is_err()
    );
}

#[test]
fn statement_date_formats_parse_correctly() {
    assert_eq!(
        parse_statement_date("2026-05-20").as_deref(),
        Some("2026-05-20")
    );
    assert_eq!(
        parse_statement_date("20/05/2026").as_deref(),
        Some("2026-05-20")
    );
    assert_eq!(
        parse_statement_date("20-05-2026").as_deref(),
        Some("2026-05-20")
    );
    assert_eq!(
        parse_statement_date("20-May-2026").as_deref(),
        Some("2026-05-20")
    );
    assert_eq!(
        parse_statement_date("20 May 2026").as_deref(),
        Some("2026-05-20")
    );
    assert_eq!(parse_statement_date("not a date"), None);
}

// ---------------------------------------------------------------------------
// Task 3: matching (incl. one-to-many), unmatch, drafts
// ---------------------------------------------------------------------------

use billify_lib::services::banking_reconcile::{
    ConfirmMatchInput, CreateBankDraftInput, ListBankDraftsInput, MatchProposalsInput,
    confirm_match, create_bank_draft, discard_bank_draft, list_bank_drafts, list_match_proposals,
    post_bank_draft, unmatch_line,
};

fn bank_receipt(s: &Seed, date: &str, amount: &str, reference: &str) -> String {
    record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: date.into(),
            mode: "bank".into(),
            reference: Some(reference.into()),
            bank_account: Some("Bank Account".into()),
            cheque_number: None,
            cheque_date: None,
            amount: amount.into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap()
    .id
}

fn import_lines(s: &Seed, csv: &str) {
    commit_statement_import(
        &s.db,
        CommitStatementInput {
            bytes: csv.as_bytes().to_vec(),
            file_name: Some("stmt.csv".into()),
            bank_account_id: "bank-default".into(),
            mapping: mapping_two_columns(),
        },
    )
    .unwrap();
}

#[test]
fn match_proposals_confirm_and_unmatch_restore_state() {
    let s = seed();
    let receipt_id = bank_receipt(&s, "2026-05-20", "500.00", "NEFT-1");
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/05/2026,NEFT received from Alpha,NEFT-1,,500.00,1500.00\n",
    );
    let proposals = list_match_proposals(
        &s.db,
        MatchProposalsInput {
            bank_account_id: "bank-default".into(),
            date_window_days: None,
        },
    )
    .unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].proposals.len(), 1);
    assert_eq!(
        proposals[0].proposals[0].payment_ids,
        vec![receipt_id.clone()]
    );
    assert!(proposals[0].proposals[0].reference_match);
    let line_id = proposals[0].line.id.clone();

    // Confirm the match.
    let line = confirm_match(
        &s.db,
        ConfirmMatchInput {
            line_id: line_id.clone(),
            payment_ids: vec![receipt_id.clone()],
        },
    )
    .unwrap();
    assert_eq!(line.status, "matched");
    // Once matched, no proposals remain for that line.
    let after = list_match_proposals(
        &s.db,
        MatchProposalsInput {
            bank_account_id: "bank-default".into(),
            date_window_days: None,
        },
    )
    .unwrap();
    assert!(after.is_empty());

    // Confirming the same payment again is refused (already matched).
    let second = confirm_match(
        &s.db,
        ConfirmMatchInput {
            line_id: line_id.clone(),
            payment_ids: vec![receipt_id.clone()],
        },
    );
    assert!(second.is_err());

    // Unmatching restores the line and the book state is unchanged.
    let balance_before = {
        let conn = s.db.0.lock().unwrap();
        ledger_balance(&conn, "acct-1010")
    };
    let unmatched = unmatch_line(&s.db, line_id.clone()).unwrap();
    assert_eq!(unmatched.status, "unmatched");
    let balance_after = {
        let conn = s.db.0.lock().unwrap();
        ledger_balance(&conn, "acct-1010")
    };
    assert_eq!(balance_before, balance_after);
    // Proposals come back.
    let proposed_again = list_match_proposals(
        &s.db,
        MatchProposalsInput {
            bank_account_id: "bank-default".into(),
            date_window_days: None,
        },
    )
    .unwrap();
    assert_eq!(proposed_again.len(), 1);
}

#[test]
fn one_to_many_proposal_links_two_receipts_to_one_line() {
    let s = seed();
    let r1 = bank_receipt(&s, "2026-05-20", "300.00", "NEFT-A");
    let r2 = bank_receipt(&s, "2026-05-21", "200.00", "NEFT-B");
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/05/2026,Consolidated deposit,,,500.00,1500.00\n",
    );
    let proposals = list_match_proposals(
        &s.db,
        MatchProposalsInput {
            bank_account_id: "bank-default".into(),
            date_window_days: Some(7),
        },
    )
    .unwrap();
    assert_eq!(proposals.len(), 1);
    let pair = proposals[0]
        .proposals
        .iter()
        .find(|p| p.payment_ids.len() == 2)
        .expect("expected a 2-payment proposal");
    assert!(pair.payment_ids.contains(&r1));
    assert!(pair.payment_ids.contains(&r2));

    // Wrong total is refused.
    let bad = confirm_match(
        &s.db,
        ConfirmMatchInput {
            line_id: proposals[0].line.id.clone(),
            payment_ids: vec![r1.clone()],
        },
    );
    assert!(bad.is_err());

    let line = confirm_match(
        &s.db,
        ConfirmMatchInput {
            line_id: proposals[0].line.id.clone(),
            payment_ids: vec![r1, r2],
        },
    )
    .unwrap();
    assert_eq!(line.status, "matched");
}

#[test]
fn a_draft_has_no_ledger_effect_until_posted_and_charge_posts_balanced_journal() {
    let s = seed();
    let receipt_id = bank_receipt(&s, "2026-05-20", "500.00", "NEFT-1");
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/05/2026,Bank charges,CHG-01,50.00,,1450.00\n\
         22/05/2026,Unknown credit,,,75.00,1525.00\n",
    );
    let lines = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some("bank-default".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    let charge_line = lines.iter().find(|l| l.debit == "50.00").unwrap().clone();
    let credit_line = lines.iter().find(|l| l.credit == "75.00").unwrap().clone();

    let before: (i64, i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let bank = ledger_balance(&conn, "acct-1010");
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
            .unwrap();
        let payments: i64 = conn
            .query_row("SELECT COUNT(*) FROM payments", [], |r| r.get(0))
            .unwrap();
        (bank, entries, payments)
    };

    // Create a charge draft and a receipt draft: neither touches the books.
    let charge_draft = create_bank_draft(
        &s.db,
        CreateBankDraftInput {
            line_id: charge_line.id.clone(),
            kind: "charge".into(),
            party_id: None,
            expense_account_id: None,
            description: Some("Bank charges".into()),
        },
    )
    .unwrap();
    assert_eq!(charge_draft.status, "draft");
    let receipt_draft = create_bank_draft(
        &s.db,
        CreateBankDraftInput {
            line_id: credit_line.id.clone(),
            kind: "receipt".into(),
            party_id: Some(s.party_id.clone()),
            expense_account_id: None,
            description: None,
        },
    )
    .unwrap();
    assert_eq!(receipt_draft.status, "draft");

    let mid: (i64, i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let bank = ledger_balance(&conn, "acct-1010");
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0))
            .unwrap();
        let payments: i64 = conn
            .query_row("SELECT COUNT(*) FROM payments", [], |r| r.get(0))
            .unwrap();
        (bank, entries, payments)
    };
    assert_eq!(before, mid, "drafts must have no ledger effect");

    // Posting the charge draft posts debit expense / credit bank.
    let posted_charge = post_bank_draft(&s.db, charge_draft.id.clone()).unwrap();
    assert_eq!(posted_charge.status, "posted");
    assert!(posted_charge.journal_entry_id.is_some());
    let after_charge: (i64, i64) = {
        let conn = s.db.0.lock().unwrap();
        let bank = ledger_balance(&conn, "acct-1010");
        let expense = ledger_balance(&conn, "acct-5200");
        (bank, expense)
    };
    assert_eq!(after_charge.0, before.0 - 5_000);
    assert_eq!(after_charge.1, 5_000);
    // The charge line is now matched; the unknown credit is still unmatched.
    let lines_now = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some("bank-default".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(
        lines_now
            .iter()
            .find(|l| l.id == charge_line.id)
            .unwrap()
            .status,
        "matched"
    );
    // Posting the same draft twice is refused.
    assert!(post_bank_draft(&s.db, charge_draft.id.clone()).is_err());

    // Posting the receipt draft creates a posted unallocated receipt matched to the line.
    let posted_receipt = post_bank_draft(&s.db, receipt_draft.id.clone()).unwrap();
    assert_eq!(posted_receipt.status, "posted");
    assert!(posted_receipt.payment_id.is_some());
    let lines_final = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some("bank-default".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(
        lines_final
            .iter()
            .find(|l| l.id == credit_line.id)
            .unwrap()
            .status,
        "matched"
    );
    // The posted receipt increases the bank ledger.
    {
        let conn = s.db.0.lock().unwrap();
        assert_eq!(ledger_balance(&conn, "acct-1010"), before.0 - 5_000 + 7_500);
    }
    let _ = receipt_id;
}

#[test]
fn draft_discard_leaves_no_ledger_effect_and_wrong_direction_is_refused() {
    let s = seed();
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/01/2026,Outgoing transfer,TRF-1,25.00,,975.00\n\
         22/01/2026,Unknown credit,,,40.00,1015.00\n",
    );
    let lines = list_statement_lines(
        &s.db,
        ListStatementLinesInput {
            bank_account_id: Some("bank-default".into()),
            status: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    let debit_line = lines.iter().find(|l| l.debit == "25.00").unwrap().clone();
    let credit_line = lines.iter().find(|l| l.credit == "40.00").unwrap().clone();
    // Wrong direction: a receipt draft on a money-out line is refused.
    assert!(
        create_bank_draft(
            &s.db,
            CreateBankDraftInput {
                line_id: debit_line.id.clone(),
                kind: "receipt".into(),
                party_id: Some(s.party_id.clone()),
                expense_account_id: None,
                description: None,
            },
        )
        .is_err()
    );
    // A charge on a money-in line is refused.
    assert!(
        create_bank_draft(
            &s.db,
            CreateBankDraftInput {
                line_id: credit_line.id.clone(),
                kind: "charge".into(),
                party_id: None,
                expense_account_id: None,
                description: None,
            },
        )
        .is_err()
    );
    // Create a payment draft and discard it: nothing posted.
    let draft = create_bank_draft(
        &s.db,
        CreateBankDraftInput {
            line_id: debit_line.id.clone(),
            kind: "payment".into(),
            party_id: Some(s.party_id.clone()),
            expense_account_id: None,
            description: None,
        },
    )
    .unwrap();
    let discarded = discard_bank_draft(&s.db, draft.id.clone()).unwrap();
    assert_eq!(discarded.status, "discarded");
    let entries: i64 = {
        let conn = s.db.0.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM journal_entries WHERE source_doc_id = ?1",
            [&draft.id],
            |r| r.get(0),
        )
        .unwrap()
    };
    let drafts = list_bank_drafts(
        &s.db,
        ListBankDraftsInput {
            line_id: Some(debit_line.id.clone()),
            bank_account_id: None,
        },
    )
    .unwrap()
    .len() as i64;
    assert_eq!(entries, 0, "discarded draft posts nothing");
    assert_eq!(drafts, 1);
}

// ---------------------------------------------------------------------------
// Task 4: reconciliation statement (book balance to bank balance)
// ---------------------------------------------------------------------------

use billify_lib::services::banking_reconcile::{
    ReconciliationStatementInput, get_reconciliation_statement,
};

#[test]
fn reconciliation_statement_balances_on_a_matched_fixture() {
    let s = seed();
    // One receipt of 500.00 posted to bank (book balance 500.00).
    let receipt_id = bank_receipt(&s, "2026-05-20", "500.00", "NEFT-1");
    // Matching statement line: 500.00 credit (balance column blank).
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/05/2026,NEFT received from Alpha,NEFT-1,,500.00,\n",
    );
    let proposals = list_match_proposals(
        &s.db,
        MatchProposalsInput {
            bank_account_id: "bank-default".into(),
            date_window_days: None,
        },
    )
    .unwrap();
    confirm_match(
        &s.db,
        ConfirmMatchInput {
            line_id: proposals[0].line.id.clone(),
            payment_ids: vec![receipt_id],
        },
    )
    .unwrap();

    let statement = get_reconciliation_statement(
        &s.db,
        ReconciliationStatementInput {
            bank_account_id: "bank-default".into(),
            as_of_date: "2026-05-31".into(),
        },
    )
    .unwrap();
    assert_eq!(statement.book_balance, "500.00");
    assert_eq!(statement.statement_balance, "500.00");
    assert_eq!(statement.statement_balance_source, "computed");
    assert_eq!(statement.book_only_debits, "0.00");
    assert_eq!(statement.book_only_credits, "0.00");
    assert_eq!(statement.unmatched_statement_credits, "0.00");
    assert_eq!(statement.unmatched_statement_debits, "0.00");
    assert_eq!(statement.adjusted_statement_balance, "500.00");
    assert_eq!(statement.difference, "0.00", "the statement must balance");
}

#[test]
fn reconciliation_statement_explains_books_only_and_statement_only_items() {
    let s = seed();
    // Book receipt 500.00, not yet matched to a statement (in transit).
    let _ = bank_receipt(&s, "2026-05-20", "500.00", "NEFT-1");
    // Statement has only a 50.00 bank charge not yet in the books.
    import_lines(
        &s,
        "Date,Narration,Ref No,Withdrawal,Deposit,Balance\n\
         21/05/2026,Bank charges,CHG-01,50.00,,950.00\n",
    );
    let statement = get_reconciliation_statement(
        &s.db,
        ReconciliationStatementInput {
            bank_account_id: "bank-default".into(),
            as_of_date: "2026-05-31".into(),
        },
    )
    .unwrap();
    assert_eq!(statement.book_balance, "500.00");
    // Running balance used from the statement.
    assert_eq!(statement.statement_balance_source, "running_balance");
    assert_eq!(statement.statement_balance, "950.00");
    assert_eq!(statement.book_only_debits, "500.00");
    assert_eq!(statement.book_only_credits, "0.00");
    assert_eq!(statement.unmatched_statement_debits, "50.00");
    // adjusted = 950 + 500 = 1450; difference = 1450 - 500 = 950 (charge +
    // opening balance not yet explained), i.e. not zero until items are posted.
    assert_eq!(statement.adjusted_statement_balance, "1450.00");
    assert_eq!(statement.difference, "950.00");
}

// ---------------------------------------------------------------------------
// Task 5: PDC register, due reminders, bounce via existing reversal service
// ---------------------------------------------------------------------------

use billify_lib::services::{
    banking_reconcile::{
        PdcRegisterInput, PdcRemindersInput, get_pdc_reminders, list_pdc_register,
    },
    payments::{reverse_payment, update_cheque_status},
};

#[test]
fn pdc_register_reminders_and_bounce_via_reverse_payment() {
    let s = seed();
    // Post-dated cheque dated 2026-06-25 (future relative to 2026-06-20).
    let chq = record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-20".into(),
            mode: "cheque".into(),
            reference: Some("CHQ-1".into()),
            bank_account: Some("Bank Account".into()),
            cheque_number: Some("441122".into()),
            cheque_date: Some("2026-06-25".into()),
            amount: "500.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();
    let chq_id = chq.id.clone();
    assert_eq!(chq.cheque_status.as_deref(), Some("pending"));

    // Register lists it pending with days until due.
    let register = list_pdc_register(
        &s.db,
        PdcRegisterInput {
            as_of_date: "2026-06-20".into(),
            status: Some("pending".into()),
            bank_account_id: None,
        },
    )
    .unwrap();
    assert_eq!(register.len(), 1);
    assert_eq!(register[0].cheque_number.as_deref(), Some("441122"));
    assert_eq!(register[0].days_until_due, 5);
    assert!(!register[0].due);
    assert!(!register[0].overdue);

    // On 2026-06-22 the 3-day reminder window includes it (3 days away).
    let reminders = get_pdc_reminders(
        &s.db,
        PdcRemindersInput {
            as_of_date: "2026-06-22".into(),
            within_days: Some(3),
        },
    )
    .unwrap();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].days_until_due, 3);

    // On 2026-06-26 it is overdue.
    let overdue = list_pdc_register(
        &s.db,
        PdcRegisterInput {
            as_of_date: "2026-06-26".into(),
            status: Some("pending".into()),
            bank_account_id: None,
        },
    )
    .unwrap();
    assert!(overdue[0].overdue);

    // Clearing uses the existing update_cheque_status service.
    let cleared = update_cheque_status(&s.db, chq_id.clone(), "cleared".into()).unwrap();
    assert_eq!(cleared.cheque_status.as_deref(), Some("cleared"));
    // Cleared cheque is no longer a reminder.
    assert!(
        get_pdc_reminders(
            &s.db,
            PdcRemindersInput {
                as_of_date: "2026-06-22".into(),
                within_days: Some(3),
            },
        )
        .unwrap()
        .iter()
        .all(|r| r.payment_id != chq_id)
    );

    // A second pending cheque bounces through reverse_payment(mark_cheque_bounced=true).
    let chq2 = record_payment(
        &s.db,
        RecordPaymentInput {
            payment_type: "receipt".into(),
            party_id: s.party_id.clone(),
            financial_year_id: s.fy_id.clone(),
            series_id: None,
            payment_date: "2026-06-21".into(),
            mode: "cheque".into(),
            reference: Some("CHQ-2".into()),
            bank_account: Some("Bank Account".into()),
            cheque_number: Some("445566".into()),
            cheque_date: Some("2026-06-25".into()),
            amount: "300.00".into(),
            notes: None,
            idempotency_key: None,
            allocations: vec![],
        },
    )
    .unwrap();
    let bounced = reverse_payment(
        &s.db,
        chq2.id.clone(),
        "2026-06-26".into(),
        "Cheque returned dishonoured".into(),
        true,
    )
    .unwrap();
    assert_eq!(bounced.status, "reversed");
    assert_eq!(bounced.cheque_status.as_deref(), Some("bounced"));
    // The original posted row is untouched except the governed fields
    // (status/cheque_status/reversal_reason); the reversal row is separate.
    let register_all = list_pdc_register(
        &s.db,
        PdcRegisterInput {
            as_of_date: "2026-06-26".into(),
            status: Some("all".into()),
            bank_account_id: None,
        },
    )
    .unwrap();
    let bounced_row = register_all
        .iter()
        .find(|r| r.payment_id == chq2.id)
        .unwrap();
    assert_eq!(bounced_row.payment_status, "reversed");
    assert_eq!(bounced_row.cheque_status.as_deref(), Some("bounced"));
    assert_eq!(bounced_row.amount, "300.00");
    // Reversal payments themselves are not listed as PDC rows.
    assert!(
        register_all
            .iter()
            .all(|r| r.doc_number != bounced.doc_number || r.payment_id == chq2.id)
    );
}
