// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db::{self, Database},
    services::{
        catalog::{ItemInput, create_item, search_hsn_sac},
        parties::{PartyInput, create_party},
        setup::{CompleteSetupInput, complete_setup},
    },
};
use billing_core::gstin::compute_gstin_checksum;

pub const FY_START: &str = "2026-04-01";
pub const AS_OF: &str = "2026-05-20";

fn gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    format!("{prefix}{}", compute_gstin_checksum(&prefix).unwrap())
}

pub struct Fixture {
    pub db: Database,
    pub dir: tempfile::TempDir,
    pub fy: String,
    hsn: String,
}

impl Fixture {
    pub fn new() -> Self {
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
        Self { db, dir, fy, hsn }
    }

    pub fn party(&self, name: &str, kind: &str, state: &str, pan: &str, opening: &str) -> String {
        create_party(
            &self.db,
            PartyInput {
                is_prospect: None,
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
                price_list_id: None,
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap()
        .party
        .id
    }

    pub fn item(&self, name: &str, reorder_level: u32) -> String {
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
    }
}
