// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db,
    services::parties::{
        ListPartiesInput, PartyInput, commit_parties_csv_import, create_party, deactivate_party,
        get_party, list_parties, restore_party,
    },
};
use billing_core::gstin::compute_gstin_checksum;

fn valid_gstin(state: &str, pan: &str) -> String {
    let prefix = format!("{state}{pan}1Z");
    let cs = compute_gstin_checksum(&prefix).unwrap();
    format!("{prefix}{cs}")
}

#[test]
fn parties_persist_across_reopen_and_enforce_restore_gstin_uniqueness() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("billing.sqlite");
    let gstin = valid_gstin("27", "AAPFU0939F");

    let first_id = {
        let database = db::open(&db_path).unwrap();
        let created = create_party(
            &database,
            PartyInput {
                is_prospect: None,
                name: "Bharat Steels".into(),
                party_type: "vendor".into(),
                gstin: Some(gstin.clone()),
                pan: None,
                billing_address_line1: Some("Plot 10".into()),
                billing_address_line2: None,
                billing_city: Some("Nashik".into()),
                billing_state_code: None,
                billing_pincode: Some("422001".into()),
                shipping_address_line1: None,
                shipping_address_line2: None,
                shipping_city: None,
                shipping_state_code: None,
                shipping_pincode: None,
                phone: None,
                email: None,
                credit_days: 45,
                credit_limit: "500000.00".into(),
                opening_balance: "15000.25".into(),
                opening_balance_type: "cr".into(),
                price_list_id: None,
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap();
        let id = created.party.id.clone();
        deactivate_party(&database, id.clone()).unwrap();

        // While deactivated, another active party can take the GSTIN
        create_party(
            &database,
            PartyInput {
                is_prospect: None,
                name: "Bharat Steels New".into(),
                party_type: "vendor".into(),
                gstin: Some(gstin.clone()),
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
                opening_balance: "0.00".into(),
                opening_balance_type: "dr".into(),
                price_list_id: None,
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap();
        id
    };

    // Reopen DB from disk
    let reopened = db::open(&db_path).unwrap();
    let inactive = get_party(&reopened, first_id.clone()).unwrap();
    assert!(!inactive.is_active);
    assert_eq!(inactive.opening_balance, "15000.25");

    // Restoring first_id fails because Bharat Steels New holds the active GSTIN
    let restore_err = restore_party(&reopened, first_id).unwrap_err();
    assert_eq!(restore_err.code, "DUPLICATE_GSTIN");

    let active_list = list_parties(
        &reopened,
        ListPartiesInput {
            search: Some("Bharat".into()),
            party_type: None,
            active_filter: Some("active".into()),
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(active_list.total, 1);
    assert_eq!(active_list.items[0].name, "Bharat Steels New");
}

#[test]
fn csv_commit_is_atomic_on_error() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    let gstin = valid_gstin("29", "BBPFU0939F");

    let csv = format!(
        "name,party_type,gstin,opening_balance,opening_balance_type\nFirst Valid,customer,{gstin},100.00,dr\nSecond Invalid,customer,BAD_GSTIN,10.00,dr\n"
    );
    assert!(commit_parties_csv_import(&database, csv.as_bytes().to_vec()).is_err());

    let list = list_parties(
        &database,
        ListPartiesInput {
            search: None,
            party_type: None,
            active_filter: Some("all".into()),
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(list.total, 0);
}
