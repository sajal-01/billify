// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! G01: offline GSTIN validation, party GSTIN status/staleness/cancelled
//! warning, optional provider lookup (disabled by default) with cache and
//! confirmation, and creating/updating parties from imported files.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use billify_lib::{
    db::{self, Database},
    services::{
        gstin_lookup::{
            ApplyGstinLookupInput, ApplyImportedPartyInput, GstinLookupProvider, LookupGstinInput,
            ProviderLookupResult, RecordPartyGstinStatusInput, apply_gstin_provider_result,
            apply_imported_party_candidate, get_gstin_provider_settings, get_party_gstin_warning,
            lookup_gstin_with_provider, lookup_gstin_with_provider_using_key,
            preview_irn_response_party_candidates, preview_received_invoice_party_candidates,
            record_party_gstin_status, set_gstin_provider_settings,
        },
        gstin_validation::validate_gstin_offline,
        parties::{PartyInput, create_party, get_party, update_party},
        received_invoices::{
            CommitReceivedInvoiceInput, ReceivedInvoiceColumnMapping,
            commit_received_invoice_import,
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
    biz_gstin: String,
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
    let _ = setup.financial_year_id;
    Seed {
        db,
        _dir: dir,
        biz_gstin,
    }
}

fn party_input(name: &str, kind: &str, gstin: Option<String>) -> PartyInput {
    PartyInput {
        is_prospect: None,
        name: name.into(),
        party_type: kind.into(),
        gstin,
        pan: None,
        billing_address_line1: None,
        billing_address_line2: None,
        billing_city: None,
        billing_state_code: None,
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
        opening_balance_type: "dr".into(),
        msme_type: None,
        udyam_number: None,
    }
}

#[test]
fn offline_validation_party_status_staleness_and_cancelled_warning() {
    let gstin = valid_gstin("27", "AABCC1234F");
    let valid = validate_gstin_offline(gstin.clone());
    assert!(valid.valid);
    assert!(valid.checksum_valid);
    assert_eq!(valid.state_code.as_deref(), Some("27"));
    assert_eq!(valid.state_name.as_deref(), Some("Maharashtra"));
    assert_eq!(valid.place_of_supply_state_code.as_deref(), Some("27"));
    assert_eq!(valid.pan.as_deref(), Some("AABCC1234F"));
    assert_eq!(valid.entity_type_code.as_deref(), Some("C"));
    assert_eq!(valid.entity_type.as_deref(), Some("Company"));
    assert_eq!(valid.stale_after_days, 90);

    // 14th character is a warning only; unknown state code is flagged.
    let prefix = "27AABCC1234F1A";
    let cs = compute_gstin_checksum(prefix).unwrap();
    let warned = validate_gstin_offline(format!("{prefix}{cs}"));
    assert!(warned.valid, "{:?}", warned.errors);
    assert!(
        warned
            .warnings
            .iter()
            .any(|w| w.code == "fourteenth_character")
    );
    let unknown_state = validate_gstin_offline(format!(
        "28BBPFU0939F1Z{}",
        compute_gstin_checksum("28BBPFU0939F1Z").unwrap()
    ));
    assert!(!unknown_state.valid);
    assert!(
        unknown_state
            .errors
            .iter()
            .any(|e| e.code == "unknown_state_code")
    );
    let bad_pan = validate_gstin_offline(format!(
        "27123450939F1Z{}",
        compute_gstin_checksum("27123450939F1Z").unwrap()
    ));
    assert!(bad_pan.errors.iter().any(|e| e.code == "invalid_pan"));

    let s = seed();
    let created = create_party(
        &s.db,
        party_input("Synthetic Buyer", "customer", Some(gstin.clone())),
    )
    .unwrap();
    let party_id = created.party.id.clone();
    // A new party has no verification status and is not stale.
    assert!(created.party.gstin_status.is_none());
    assert!(created.party.gstin_verified_on.is_none());
    assert!(!created.party.gstin_verification_stale);
    assert_eq!(
        get_party_gstin_warning(&s.db, party_id.clone()).unwrap(),
        None
    );

    // Manual portal verification records status, date and source.
    let updated = record_party_gstin_status(
        &s.db,
        RecordPartyGstinStatusInput {
            party_id: party_id.clone(),
            status: "cancelled".into(),
        },
    )
    .unwrap();
    assert_eq!(updated.gstin_status.as_deref(), Some("cancelled"));
    assert_eq!(
        updated.gstin_verification_source.as_deref(),
        Some("manual_portal")
    );
    assert!(updated.gstin_verified_on.is_some());
    assert!(!updated.gstin_verification_stale);
    let warning = get_party_gstin_warning(&s.db, party_id.clone()).unwrap();
    assert!(warning.unwrap_or_default().contains("cancelled"));

    // Verified more than 90 days ago is flagged stale.
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE parties SET gstin_verified_on = date('now', '-120 days') WHERE id = ?1",
            [&party_id],
        )
        .unwrap();
    let stale = get_party(&s.db, party_id.clone()).unwrap();
    assert!(stale.gstin_verification_stale);

    // Changing the GSTIN clears the old verification.
    let mut changed = party_input(
        "Synthetic Buyer",
        "customer",
        Some(valid_gstin("27", "CCPFU0939F")),
    );
    changed.billing_city = Some("Pune".into());
    let cleared = update_party(&s.db, party_id.clone(), changed).unwrap();
    assert!(cleared.party.gstin_status.is_none());
    assert!(cleared.party.gstin_verified_on.is_none());
    assert!(cleared.party.gstin_verification_source.is_none());
    assert_eq!(get_party_gstin_warning(&s.db, party_id).unwrap(), None);
}

struct FakeProvider;

impl GstinLookupProvider for FakeProvider {
    fn lookup(
        &self,
        gstin: &str,
        endpoint_url: &str,
        _auth_header: &str,
        _auth_scheme: &str,
        api_key: &str,
        source: &str,
        verified_on: &str,
    ) -> Result<ProviderLookupResult, billify_lib::services::AppError> {
        assert_eq!(endpoint_url, "https://provider.example/gstin");
        assert_eq!(api_key, "synthetic-key");
        let body = serde_json::json!({
            "gstin": gstin,
            "status": "Active",
            "legal_name": "Synthetic Buyer Private Limited",
            "trade_name": "Synthetic Buyer",
            "state_code": "27",
            "address": "1 Main Street, Pune"
        })
        .to_string();
        Ok(ProviderLookupResult {
            gstin: gstin.to_owned(),
            status: "active".into(),
            legal_name: Some("Synthetic Buyer Private Limited".into()),
            trade_name: Some("Synthetic Buyer".into()),
            state_code: Some("27".into()),
            address: Some("1 Main Street, Pune".into()),
            source: source.to_owned(),
            verified_on: verified_on.to_owned(),
            raw_json: Some(body),
        })
    }
}

#[test]
fn provider_is_disabled_by_default_and_lookup_caches_requires_confirmation() {
    let s = seed();
    let settings = get_gstin_provider_settings(&s.db).unwrap();
    assert!(!settings.enabled);
    assert!(!settings.has_api_key);
    assert_eq!(settings.provider_name, "");

    let gstin = valid_gstin("27", "BBPFU0939F");
    // No provider enabled: the command refuses without any network call.
    let err = lookup_gstin_with_provider(
        &s.db,
        LookupGstinInput {
            gstin: gstin.clone(),
            refresh: None,
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "GSTIN_LOOKUP_DISABLED");

    // Enable a user-configured provider (endpoint only for this test; the key
    // is passed explicitly so the real OS keychain is untouched).
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE gstin_provider_settings
             SET enabled = 1, provider_name = 'Synthetic Provider',
                 endpoint_url = 'https://provider.example/gstin', cache_days = 30
             WHERE singleton = 1",
            [],
        )
        .unwrap();

    let created = create_party(
        &s.db,
        party_input("Synthetic Buyer", "customer", Some(gstin.clone())),
    )
    .unwrap();
    let party_id = created.party.id.clone();
    assert!(created.party.billing_address_line1.is_none());

    let preview = lookup_gstin_with_provider_using_key(
        &s.db,
        LookupGstinInput {
            gstin: gstin.clone(),
            refresh: None,
        },
        &FakeProvider,
        Some("synthetic-key"),
    )
    .unwrap();
    assert!(!preview.from_cache);
    assert_eq!(preview.status, "active");
    assert_eq!(preview.trade_name.as_deref(), Some("Synthetic Buyer"));
    assert_eq!(preview.source, "provider:Synthetic Provider");
    // Preview must not touch the party.
    let untouched = get_party(&s.db, party_id.clone()).unwrap();
    assert!(untouched.gstin_status.is_none());
    assert!(untouched.billing_address_line1.is_none());

    // Second lookup within the cache window returns the cached result.
    let cached = lookup_gstin_with_provider_using_key(
        &s.db,
        LookupGstinInput {
            gstin: gstin.clone(),
            refresh: None,
        },
        &FakeProvider,
        Some("synthetic-key"),
    )
    .unwrap();
    assert!(cached.from_cache);

    // Confirm and apply: fills only empty fields and records source/date.
    let applied = apply_gstin_provider_result(
        &s.db,
        ApplyGstinLookupInput {
            party_id: party_id.clone(),
            gstin: gstin.clone(),
        },
    )
    .unwrap();
    assert_eq!(applied.gstin_status.as_deref(), Some("active"));
    assert_eq!(
        applied.gstin_verification_source.as_deref(),
        Some("provider:Synthetic Provider")
    );
    assert!(applied.gstin_verified_on.is_some());
    assert_eq!(
        applied.billing_address_line1.as_deref(),
        Some("1 Main Street, Pune")
    );

    // A user-edited address is never overwritten by a later apply.
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE parties SET billing_address_line1 = 'User edited address' WHERE id = ?1",
            [&party_id],
        )
        .unwrap();
    let again = apply_gstin_provider_result(
        &s.db,
        ApplyGstinLookupInput {
            party_id: party_id.clone(),
            gstin: gstin.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        again.billing_address_line1.as_deref(),
        Some("User edited address")
    );

    // Saving settings validates https and provider details.
    let invalid = set_gstin_provider_settings(
        &s.db,
        billify_lib::services::gstin_lookup::SetGstinProviderSettingsInput {
            enabled: true,
            provider_name: "Synthetic Provider".into(),
            endpoint_url: Some("http://insecure.example/gstin".into()),
            api_key: None,
            clear_api_key: None,
            auth_header: None,
            auth_scheme: None,
            cache_days: None,
        },
    )
    .unwrap_err();
    assert_eq!(invalid.code, "VALIDATION_ERROR");
}

fn irn_response_json(buyer_gstin: &str, seller_gstin: &str) -> String {
    let invoice = serde_json::json!({
        "BuyerDtls": {
            "Gstin": buyer_gstin,
            "LglNm": "Synthetic Buyer LLP",
            "Addr1": "10 Market Road",
            "Addr2": "Unit 2",
            "Loc": "Pune",
            "Pin": 411001,
            "Stcd": "27",
            "Ph": "9876543210",
            "Em": "buyer@example.com"
        },
        "SellerDtls": {
            "Gstin": seller_gstin,
            "LglNm": "Synthetic Seller",
            "Addr1": "20 Industrial Lane",
            "Loc": "Nashik",
            "Pin": 422001,
            "Stcd": "27"
        }
    });
    let claims = serde_json::json!({ "data": invoice.to_string() });
    let header = URL_SAFE_NO_PAD.encode(b"{\"alg\":\"RS256\",\"kid\":\"synthetic\"}");
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let token = format!("{header}.{payload}.synthetic-signature");
    serde_json::json!({
        "Irn": "a".repeat(64),
        "AckNo": "1122334455",
        "AckDt": "2026-05-05T10:00:00Z",
        "SignedInvoice": token,
        "SignedQRCode": token,
        "Status": "ACT"
    })
    .to_string()
}

#[test]
fn imported_files_offer_create_or_update_party_using_only_contained_fields() {
    let s = seed();
    let supplier_gstin = valid_gstin("29", "VDPFU0939F");

    // Purchase-register / GSTR-2B / IMS received invoice rows: GSTIN + name only.
    let csv = format!(
        "Supplier GSTIN,Supplier Name,Invoice Number,Invoice Date,Document Type,Taxable Value,CGST,SGST,IGST,Cess,Invoice Total,ITC Eligible\n{},\
         Synthetic Supplier,SUP-9,10-05-2026,invoice,100.00,9.00,9.00,0,0,118.00,yes\n",
        supplier_gstin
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
    let candidates =
        preview_received_invoice_party_candidates(&s.db, &s.biz_gstin, "2026-05").unwrap();
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!(candidate.action, "create");
    assert_eq!(candidate.role, "vendor");
    assert_eq!(candidate.source, "gstr2b_import");
    assert_eq!(candidate.gstin, supplier_gstin);
    assert_eq!(candidate.name.as_deref(), Some("Synthetic Supplier"));
    assert_eq!(candidate.state_code.as_deref(), Some("29"));
    assert!(candidate.gstin_valid);
    // File contains no address/pincode/phone/email.
    assert!(candidate.address_line1.is_none());
    assert!(candidate.city.is_none());

    let created = apply_imported_party_candidate(
        &s.db,
        ApplyImportedPartyInput {
            source: candidate.source.clone(),
            role: candidate.role.clone(),
            gstin: candidate.gstin.clone(),
            name: candidate.name.clone(),
            address_line1: None,
            address_line2: None,
            city: None,
            state_code: candidate.state_code.clone(),
            pincode: None,
            phone: None,
            email: None,
            confirm_update: false,
        },
    )
    .unwrap();
    assert_eq!(created.party.name, "Synthetic Supplier");
    assert_eq!(created.party.party_type, "vendor");
    assert_eq!(
        created.party.gstin.as_deref(),
        Some(supplier_gstin.as_str())
    );
    assert_eq!(created.party.billing_state_code.as_deref(), Some("29"));
    assert_eq!(
        created.party.gstin_verification_source.as_deref(),
        Some("gstr2b_import")
    );
    assert!(created.party.gstin_verified_on.is_some());

    // The IRN response offers buyer (customer) and seller (vendor) candidates
    // with the fields the signed invoice contains.
    let buyer_gstin = valid_gstin("27", "BBPFU0939F");
    let seller_gstin = valid_gstin("27", "AAPFU0939F");
    let response = irn_response_json(&buyer_gstin, &seller_gstin);
    let irn = preview_irn_response_party_candidates(&s.db, &response).unwrap();
    assert_eq!(irn.len(), 2);
    let buyer = irn.iter().find(|c| c.role == "customer").unwrap();
    assert_eq!(buyer.gstin, buyer_gstin);
    assert_eq!(buyer.name.as_deref(), Some("Synthetic Buyer LLP"));
    assert_eq!(buyer.address_line1.as_deref(), Some("10 Market Road"));
    assert_eq!(buyer.address_line2.as_deref(), Some("Unit 2"));
    assert_eq!(buyer.city.as_deref(), Some("Pune"));
    assert_eq!(buyer.pincode.as_deref(), Some("411001"));
    assert_eq!(buyer.phone.as_deref(), Some("9876543210"));
    assert_eq!(buyer.email.as_deref(), Some("buyer@example.com"));
    assert_eq!(buyer.action, "create");
    let seller = irn.iter().find(|c| c.role == "vendor").unwrap();
    assert_eq!(seller.gstin, seller_gstin);
    assert_eq!(seller.name.as_deref(), Some("Synthetic Seller"));

    // Creating from the IRN buyer candidate fills the fields the file contains.
    let buyer_created = apply_imported_party_candidate(
        &s.db,
        ApplyImportedPartyInput {
            source: buyer.source.clone(),
            role: buyer.role.clone(),
            gstin: buyer.gstin.clone(),
            name: buyer.name.clone(),
            address_line1: buyer.address_line1.clone(),
            address_line2: buyer.address_line2.clone(),
            city: buyer.city.clone(),
            state_code: buyer.state_code.clone(),
            pincode: buyer.pincode.clone(),
            phone: buyer.phone.clone(),
            email: buyer.email.clone(),
            confirm_update: false,
        },
    )
    .unwrap();
    assert_eq!(buyer_created.party.party_type, "customer");
    assert_eq!(buyer_created.party.pan.as_deref(), Some("BBPFU0939F"));
    assert_eq!(
        buyer_created.party.billing_address_line1.as_deref(),
        Some("10 Market Road")
    );

    // A second preview now offers update; it requires explicit confirmation,
    // and never overwrites a non-empty user-edited field.
    s.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE parties SET billing_address_line1 = 'Edited by user', billing_city = NULL, email = NULL WHERE id = ?1",
            [&buyer_created.party.id],
        )
        .unwrap();
    let refresh = preview_irn_response_party_candidates(&s.db, &response).unwrap();
    let buyer_update = refresh.iter().find(|c| c.role == "customer").unwrap();
    assert_eq!(buyer_update.action, "update");
    let err = apply_imported_party_candidate(
        &s.db,
        ApplyImportedPartyInput {
            source: buyer_update.source.clone(),
            role: buyer_update.role.clone(),
            gstin: buyer_update.gstin.clone(),
            name: buyer_update.name.clone(),
            address_line1: Some("Different imported address".into()),
            address_line2: None,
            city: Some("Mumbai".into()),
            state_code: None,
            pincode: None,
            phone: None,
            email: Some("new@example.com".into()),
            confirm_update: false,
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "CONFIRMATION_REQUIRED");
    let updated = apply_imported_party_candidate(
        &s.db,
        ApplyImportedPartyInput {
            source: buyer_update.source.clone(),
            role: buyer_update.role.clone(),
            gstin: buyer_update.gstin.clone(),
            name: buyer_update.name.clone(),
            address_line1: Some("Different imported address".into()),
            address_line2: None,
            city: Some("Mumbai".into()),
            state_code: None,
            pincode: None,
            phone: None,
            email: Some("new@example.com".into()),
            confirm_update: true,
        },
    )
    .unwrap();
    assert_eq!(
        updated.party.billing_address_line1.as_deref(),
        Some("Edited by user"),
        "existing non-empty fields must not be overwritten"
    );
    assert_eq!(updated.party.billing_city.as_deref(), Some("Mumbai"));
    assert_eq!(updated.party.email.as_deref(), Some("new@example.com"));
}
