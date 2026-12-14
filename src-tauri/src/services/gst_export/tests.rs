// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

#![allow(clippy::field_reassign_with_default)]

use super::{
    AppError, Database, GstPortalExportInput, PreparedExport, prepare_on, save_on, write_json,
};
use crate::{
    db,
    integrations::einvoice::eway::RoadTransportInput,
    services::{
        catalog::{CreateHsnSacInput, ItemInput, create_hsn_sac, create_item},
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        sales::{
            SalesInvoiceDto, SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice,
            create_sales_draft, duplicate_sales_document_as_type, issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;
use chrono::{Days, NaiveDate};
use serde_json::{Value, json};

const HSN: &str = "84713010";
const SELLER_ADDRESS: &str = "Unit 8 Market Road";

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 6, 16).unwrap()
}

fn gstin(state: &str, pan: &str) -> String {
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

impl Fixture {
    fn new(buyer_state: &str, seller_address: &str, tax_rate_id: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = db::open(&dir.path().join("billing.sqlite")).unwrap();
        let seller_pan = "AAPFU0939F";
        let setup = complete_setup(
            &db,
            CompleteSetupInput {
                legal_name: "Seller Enterprises".into(),
                trade_name: None,
                registration_type: "regular".into(),
                gstin: Some(gstin("27", seller_pan)),
                pan: Some(seller_pan.into()),
                address_line1: Some(seller_address.into()),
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
        let (buyer_city, buyer_pin) = if buyer_state == "27" {
            ("Pune", "411004")
        } else {
            ("Bengaluru", "560001")
        };
        let party = create_party(
            &db,
            PartyInput {
                is_prospect: None,
                name: "Buyer Corporation".into(),
                party_type: "customer".into(),
                gstin: Some(gstin(buyer_state, "BBPFU0939F")),
                pan: None,
                billing_address_line1: Some("10 Market Road".into()),
                billing_address_line2: Some("Suite 12".into()),
                billing_city: Some(buyer_city.into()),
                billing_state_code: Some(buyer_state.into()),
                billing_pincode: Some(buyer_pin.into()),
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
            },
        )
        .unwrap()
        .party;
        let hsn = create_hsn_sac(
            &db,
            CreateHsnSacInput {
                code: HSN.into(),
                description: "Portable computer".into(),
                item_type: "goods".into(),
                default_rate_id: Some(tax_rate_id.into()),
            },
        )
        .unwrap();
        let item = create_item(
            &db,
            ItemInput {
                name: "Portable computer".into(),
                sku: None,
                hsn_sac_id: Some(hsn.id),
                unit_code: "NOS".into(),
                tax_rate_id: Some(tax_rate_id.into()),
                sale_price: "100.00".into(),
                purchase_price: "70.00".into(),
                is_service: false,
                track_stock: false,
                reorder_level: 0,
                tax_inclusive: false,
            },
        )
        .unwrap();
        Self {
            db,
            _dir: dir,
            fy_id: setup.financial_year_id.unwrap(),
            party_id: party.id,
            item_id: item.id,
        }
    }

    fn standard() -> Self {
        Self::new("27", SELLER_ADDRESS, "tr-18")
    }

    fn draft(&self, reverse_charge: bool) -> SalesInvoiceDto {
        create_sales_draft(
            &self.db,
            SalesInvoiceInput {
                doc_type: "sales_invoice".into(),
                linked_invoice_id: None,
                note_reason: None,
                series_id: None,
                doc_date: "2026-06-15".into(),
                due_date: None,
                financial_year_id: self.fy_id.clone(),
                party_id: self.party_id.clone(),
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
                is_reverse_charge: reverse_charge,
                round_off_enabled: true,
                notes: None,
                idempotency_key: None,
                client_expected_grand_total: None,
                lines: vec![SalesInvoiceLineInput {
                    is_optional: None,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: None,
                    item_id: self.item_id.clone(),
                    quantity: "2.500".into(),
                    unit_price: None,
                    discount: PreviewDiscount::PercentBps(1000),
                    tax_inclusive: None,
                    treatment: None,
                }],
            },
        )
        .unwrap()
    }

    fn issue(&self, reverse_charge: bool) -> SalesInvoiceDto {
        issue_sales_invoice(&self.db, self.draft(reverse_charge).id).unwrap()
    }
}

fn input(invoice: &SalesInvoiceDto) -> GstPortalExportInput {
    GstPortalExportInput {
        invoice_id: invoice.id.clone(),
        business_id: invoice.business_id.clone(),
        financial_year_id: invoice.financial_year_id.clone(),
        transport: None,
    }
}

fn payload(prepared: &PreparedExport) -> Value {
    serde_json::from_slice(&prepared.bytes).unwrap()
}

fn assert_numbers(object: &Value, expected: &[(&str, &str)]) {
    for &(key, amount) in expected {
        assert!(object[key].is_number(), "{key}: {object}");
        assert_eq!(
            object[key]
                .to_string()
                .parse::<billing_core::Decimal>()
                .unwrap(),
            amount.parse::<billing_core::Decimal>().unwrap(),
            "{key}: {object}"
        );
    }
}

fn validation_error<T>(result: Result<T, AppError>, message: &str) {
    let error = result.err().expect("expected GST export rejection");
    assert_eq!(error.code, "GST_EXPORT_VALIDATION");
    assert!(error.message.contains(message), "{}", error.message);
}

fn export_events(db: &Database, invoice: &SalesInvoiceDto) -> Vec<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT after_json FROM audit_log
             WHERE entity = 'sales_invoices' AND entity_id = ?1
               AND json_extract(after_json, '$.event') IN ('export_irp_bulk_json', 'export_eway_bulk_json')",
        )
        .unwrap();
    stmt.query_map([&invoice.id], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|value| serde_json::from_str(&value.unwrap()).unwrap())
        .collect()
}

#[test]
fn irp_intrastate_serializes_discount_and_reconciles_gst_and_rounding() {
    let fixture = Fixture::standard();
    let invoice = fixture.issue(false);
    let prepared = prepare_on(&fixture.db, input(&invoice), today()).unwrap();
    assert_eq!(prepared.file_name(), "nic-einvoice.json");
    let json = payload(&prepared);
    assert_eq!(json.as_array().unwrap().len(), 1);
    let document = &json[0];
    assert_eq!(document["Version"], "1.1");
    assert_eq!(
        document["TranDtls"],
        json!({"TaxSch": "GST", "SupTyp": "B2B", "RegRev": "N"})
    );
    assert_eq!(
        document["DocDtls"],
        json!({"Typ": "INV", "No": "INV-0001", "Dt": "15/06/2026"})
    );
    assert_eq!(document["SellerDtls"]["Gstin"], gstin("27", "AAPFU0939F"));
    assert_eq!(document["SellerDtls"]["Addr1"], SELLER_ADDRESS);
    assert_eq!(document["BuyerDtls"]["Pos"], "27");
    assert_eq!(document["BuyerDtls"]["Addr2"], "Suite 12");
    assert_eq!(document["ItemList"].as_array().unwrap().len(), 1);
    let line = &document["ItemList"][0];
    assert_eq!(line["HsnCd"], HSN);
    assert_eq!(line["Unit"], "NOS");
    assert_numbers(
        line,
        &[
            ("Qty", "2.5"),
            ("UnitPrice", "100.0"),
            ("TotAmt", "250.0"),
            ("Discount", "25.0"),
            ("AssAmt", "225.0"),
            ("GstRt", "18.0"),
            ("CgstAmt", "20.25"),
            ("SgstAmt", "20.25"),
            ("IgstAmt", "0.0"),
            ("CesAmt", "0.0"),
            ("TotItemVal", "265.5"),
        ],
    );
    assert_numbers(
        &document["ValDtls"],
        &[
            ("AssVal", "225.0"),
            ("CgstVal", "20.25"),
            ("SgstVal", "20.25"),
            ("IgstVal", "0.0"),
            ("CesVal", "0.0"),
            ("RndOffAmt", "0.5"),
            ("TotInvVal", "266.0"),
        ],
    );

    assert!(export_events(&fixture.db, &invoice).is_empty());
    let mut written = Vec::new();
    let expected = prepared.bytes.clone();
    save_on(&fixture.db, prepared, today(), |bytes| {
        write_json(&mut written, bytes)
    })
    .unwrap();
    assert_eq!(written, expected);
    assert_eq!(
        export_events(&fixture.db, &invoice),
        [json!({"event": "export_irp_bulk_json"})]
    );
}

#[test]
fn irp_interstate_serializes_igst_cess_and_reverse_charge() {
    let fixture = Fixture::new("29", SELLER_ADDRESS, "tr-40-c12");
    let invoice = fixture.issue(true);
    let prepared = prepare_on(&fixture.db, input(&invoice), today()).unwrap();
    let json = payload(&prepared);
    let document = &json[0];
    assert_eq!(document["TranDtls"]["RegRev"], "Y");
    assert_eq!(document["SellerDtls"]["Stcd"], "27");
    assert_eq!(document["BuyerDtls"]["Stcd"], "29");
    assert_eq!(document["BuyerDtls"]["Pos"], "29");
    assert_numbers(
        &document["ItemList"][0],
        &[
            ("AssAmt", "225.0"),
            ("GstRt", "40.0"),
            ("CgstAmt", "0.0"),
            ("SgstAmt", "0.0"),
            ("IgstAmt", "90.0"),
            ("CesRt", "12.0"),
            ("CesAmt", "27.0"),
            ("TotItemVal", "342.0"),
        ],
    );
    assert_numbers(
        &document["ValDtls"],
        &[
            ("AssVal", "225.0"),
            ("CgstVal", "0.0"),
            ("SgstVal", "0.0"),
            ("IgstVal", "90.0"),
            ("CesVal", "27.0"),
            ("RndOffAmt", "0.0"),
            ("TotInvVal", "342.0"),
        ],
    );
}

#[test]
fn eway_serializes_issued_goods_as_a_regular_road_consignment() {
    let fixture = Fixture::standard();
    let invoice = fixture.issue(false);
    let mut request = input(&invoice);
    request.transport = Some(RoadTransportInput {
        vehicle_number: " mh12ab1234 ".into(),
        distance_km: 42,
        confirm_standalone: true,
        transporter_name: Some("Sagar Transport".into()),
        transporter_id: Some("27AAPFU0939F1ZV".into()),
        transport_mode: Some("road".into()),
        vehicle_type: Some("over_dimensional".into()),
        transport_doc_no: Some("LR-2026-001".into()),
        transport_doc_date: Some("2026-06-15".into()),
    });
    let prepared = prepare_on(&fixture.db, request, today()).unwrap();
    assert_eq!(prepared.file_name(), "nic-ewaybill.json");
    let json = payload(&prepared);
    assert_eq!(json["version"], "1.1.1026");
    assert_eq!(json["billLists"].as_array().unwrap().len(), 1);
    let bill = &json["billLists"][0];
    assert_eq!(bill["docNo"], "INV-0001");
    assert_eq!(bill["docDate"], "15/06/2026");
    assert_eq!(bill["transType"], 1);
    assert_eq!(bill["transMode"], 1);
    assert_eq!(bill["transDistance"], 42);
    assert_eq!(bill["vehicleNo"], "MH12AB1234");
    assert_eq!(bill["vehicleType"], "O");
    assert_eq!(bill["transporterName"], "Sagar Transport");
    assert_eq!(bill["transporterId"], "27AAPFU0939F1ZV");
    assert_eq!(bill["transDocNo"], "LR-2026-001");
    assert_eq!(bill["transDocDate"], "15/06/2026");
    assert_eq!(bill["fromStateCode"], 27);
    assert_eq!(bill["toStateCode"], 27);
    assert_eq!(bill["toPincode"], 411004);
    assert_numbers(
        bill,
        &[
            ("totalValue", "225.0"),
            ("cgstValue", "20.25"),
            ("sgstValue", "20.25"),
            ("igstValue", "0.0"),
            ("OthValue", "0.5"),
            ("totInvValue", "266.0"),
        ],
    );
    assert_eq!(bill["itemList"].as_array().unwrap().len(), 1);
    let line = &bill["itemList"][0];
    assert_eq!(line["hsnCode"], HSN);
    assert_eq!(line["qtyUnit"], "NOS");
    assert_numbers(
        line,
        &[
            ("quantity", "2.5"),
            ("taxableAmount", "225.0"),
            ("cgstRate", "9.0"),
            ("sgstRate", "9.0"),
        ],
    );

    save_on(&fixture.db, prepared, today(), |bytes| {
        assert_eq!(serde_json::from_slice::<Value>(bytes).unwrap(), json);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        export_events(&fixture.db, &invoice),
        [json!({"event": "export_eway_bulk_json"})]
    );
}

#[test]
fn irp_rejects_issued_address_that_fails_portal_schema() {
    let fixture = Fixture::new("27", "X", "tr-18");
    let invoice = fixture.issue(false);
    validation_error(
        prepare_on(&fixture.db, input(&invoice), today()),
        "NIC IRP bulk schema",
    );
    assert!(export_events(&fixture.db, &invoice).is_empty());
}

#[test]
fn preparation_rejects_drafts_wrong_scope_and_retired_irp_format() {
    let fixture = Fixture::standard();
    let draft = fixture.draft(false);
    let scope_message = "not found in the selected business and financial year";
    validation_error(
        prepare_on(&fixture.db, input(&draft), today()),
        scope_message,
    );
    let invoice = issue_sales_invoice(&fixture.db, draft.id).unwrap();
    let outside_scope = uuid::Uuid::now_v7().to_string();
    let mut wrong_business = input(&invoice);
    wrong_business.business_id = outside_scope.clone();
    let mut wrong_year = input(&invoice);
    wrong_year.financial_year_id = outside_scope;
    for request in [wrong_business, wrong_year] {
        validation_error(prepare_on(&fixture.db, request, today()), scope_message);
    }
    let cutoff = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    validation_error(
        prepare_on(&fixture.db, input(&invoice), cutoff),
        "unavailable after 31 December 2026",
    );
    assert!(export_events(&fixture.db, &invoice).is_empty());
}

#[test]
fn saving_rejects_stale_and_cancelled_exports_without_calling_writer() {
    let fixture = Fixture::standard();
    let invoice = fixture.issue(false);
    let stale = prepare_on(&fixture.db, input(&invoice), today()).unwrap();
    let tomorrow = today().checked_add_days(Days::new(1)).unwrap();
    validation_error(
        save_on(&fixture.db, stale, tomorrow, |_| {
            panic!("stale export reached writer")
        }),
        "portal date changed",
    );
    let prepared = prepare_on(&fixture.db, input(&invoice), today()).unwrap();
    cancel_sales_invoice(&fixture.db, invoice.id.clone(), "Order cancelled".into()).unwrap();
    let scope_message = "not found in the selected business and financial year";
    validation_error(
        save_on(&fixture.db, prepared, today(), |_| {
            panic!("cancelled invoice reached writer")
        }),
        scope_message,
    );
    validation_error(
        prepare_on(&fixture.db, input(&invoice), today()),
        scope_message,
    );
    assert!(export_events(&fixture.db, &invoice).is_empty());
}

#[test]
fn failed_writer_rolls_back_the_export_audit() {
    let fixture = Fixture::standard();
    let invoice = fixture.issue(false);
    let prepared = prepare_on(&fixture.db, input(&invoice), today()).unwrap();
    let error = save_on(&fixture.db, prepared, today(), |_| {
        Err(AppError::internal("test_writer"))
    })
    .unwrap_err();
    assert_eq!(error.code, "INTERNAL_ERROR");
    assert!(export_events(&fixture.db, &invoice).is_empty());
}

#[test]
fn delivery_challan_eway_export_is_gated_by_purpose_and_disabled_without_nic_codes() {
    use crate::services::documents::{
        CommercialDetailsDto, SaveCommercialDetailsInput, save_commercial_details,
    };

    let fixture = Fixture::standard();
    // Build a challan by converting a normal draft; its taxable goods shape is
    // the only one that could ever be valid for an e-way bill.
    let source = fixture.draft(false);
    let challan = duplicate_sales_document_as_type(
        &fixture.db,
        source.id,
        Some("delivery_challan".into()),
        "2026-06-15".into(),
        fixture.fy_id.clone(),
    )
    .unwrap();

    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("job_work_out".into());
    save_commercial_details(
        &fixture.db,
        SaveCommercialDetailsInput {
            doc_type: "delivery_challan".into(),
            id: challan.id.clone(),
            details,
        },
    )
    .unwrap();
    let issued = issue_sales_invoice(&fixture.db, challan.id).unwrap();
    let error = prepare_on(&fixture.db, input(&issued), today())
        .err()
        .expect("challan export must be rejected");
    assert_eq!(error.code, "GST_EXPORT_UNSUPPORTED");
    assert!(error.message.contains("challan purpose"));

    // Supply-with-invoice-to-follow is the only eligible purpose, but the NIC
    // builder still cannot emit challan document/sub-supply codes.
    let mut details = CommercialDetailsDto::default();
    details.challan_purpose = Some("supply_invoice_to_follow".into());
    save_commercial_details(
        &fixture.db,
        SaveCommercialDetailsInput {
            doc_type: "delivery_challan".into(),
            id: issued.id.clone(),
            details,
        },
    )
    .unwrap();
    let error = prepare_on(&fixture.db, input(&issued), today())
        .err()
        .expect("challan export must be rejected");
    assert_eq!(error.code, "GST_EXPORT_UNSUPPORTED");
    assert!(error.message.contains("delivery challan"));
}
