// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Step 0: header snapshots for the official GST workbooks. The snapshots are
//! stored inside `tests/fixtures/gst-formats/` (tests never read `reference/`).

use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/gst-formats")
        .join(name);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    serde_json::from_str(&raw).expect("valid fixture JSON")
}

#[test]
fn gstr1_headers_and_lists_match_the_official_v2_2_snapshot() {
    let f = fixture("gstr1_v2_2.json");
    assert_eq!(f["version_from_file_name"], "V2.2");
    assert_eq!(f["last_modified_utc"], "2025-10-07T07:51:58Z");
    let sections = f["sections"].as_object().unwrap();
    assert_eq!(sections.len(), 12);
    assert_eq!(
        f["sections"]["b2b,sez,de"]["headers"],
        serde_json::json!([
            "GSTIN/UIN of Recipient",
            "Receiver Name",
            "Invoice Number",
            "Invoice date",
            "Invoice Value",
            "Place Of Supply",
            "Reverse Charge",
            "Applicable % of Tax Rate",
            "Invoice Type",
            "E-Commerce GSTIN",
            "Rate",
            "Taxable Value",
            "Cess Amount"
        ])
    );
    assert_eq!(
        f["sections"]["docs"]["headers"],
        serde_json::json!([
            "Nature of Document",
            "Sr. No. From",
            "Sr. No. To",
            "Total Number",
            "Cancelled"
        ])
    );
    assert_eq!(
        f["sections"]["hsn(b2b)"]["headers"],
        serde_json::json!([
            "HSN",
            "Description",
            "UQC",
            "Total Quantity",
            "Total Value",
            "Rate",
            "Taxable Value",
            "Integrated Tax Amount",
            "Central Tax Amount",
            "State/UT Tax Amount",
            "Cess Amount"
        ])
    );
    assert_eq!(
        f["sections"]["exemp"]["headers"],
        serde_json::json!([
            "Description",
            "Nil Rated Supplies",
            "Exempted(other than nil rated/non GST supply)",
            "Non-GST Supplies"
        ])
    );
    assert!(
        f["master_lists"]["Rate"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("18"))
    );
}

#[test]
fn gstr3b_tables_and_ims_purchase_register_snapshots_are_complete() {
    let g3b = fixture("gstr3b_v5_8.json");
    assert_eq!(g3b["version_from_file_name"], "V5.8");
    assert_eq!(g3b["last_modified_utc"], "2026-04-13T10:41:29Z");
    for table in ["3.1", "3.1.1", "4", "5", "5.1", "6"] {
        assert!(
            g3b["tables"][table]["rows"].as_array().unwrap().len() >= 2,
            "table {table} should have label rows"
        );
    }
    assert_eq!(g3b["allowed_values"]["states_and_uts"][0][0], "01");

    let ims = fixture("ims_v2_0.json");
    assert_eq!(ims["version_from_file_name"], "V2.0");
    assert_eq!(
        ims["status_codes"]["Accepted"], "A",
        "utility status mapping"
    );
    assert_eq!(ims["upload_json_structure"]["reqtyp_value"], "SAVE");
    assert!(
        ims["upload_json_structure"]["b2b_fields"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("action"))
    );

    let pr = fixture("purchase_register_v2_4.json");
    assert_eq!(pr["version_from_file_name"], "V2.4");
    assert_eq!(pr["header_row"], 5);
    assert_eq!(
        pr["headers"][0], "GSTIN of Supplier/ECO *",
        "purchase register column A"
    );
    assert_eq!(pr["headers"].as_array().unwrap().len(), 11);
    assert_eq!(pr["allowed_values"]["document_type"][0], "Invoice");
}

#[test]
fn fixtures_contain_no_third_party_or_taxpayer_sample_rows() {
    for name in [
        "gstr1_v2_2.json",
        "gstr3b_v5_8.json",
        "ims_v2_0.json",
        "purchase_register_v2_4.json",
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/gst-formats")
            .join(name);
        let raw = std::fs::read_to_string(path).unwrap();
        assert!(!raw.to_ascii_lowercase().contains("saralkar"));
        // The snapshots only carry headers/lists, never an invoice data row.
        assert!(!raw.contains("taxable_2b"));
    }
}
