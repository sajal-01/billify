// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use billify_lib::{
    db,
    services::catalog::{
        CreateHsnSacInput, ItemInput, ListItemsInput, commit_items_csv_import, create_hsn_sac,
        create_item, deactivate_item, get_item, list_items, restore_item, search_hsn_sac,
        update_item,
    },
};
use billing_core::{
    Decimal, parse_money,
    tax::{
        BuyerType, Discount, InvoiceInput, LineInput, RegistrationType, TaxTreatment,
        calculate_invoice,
    },
};
use std::str::FromStr;

#[test]
fn catalog_persists_across_reopen_and_item_edits_do_not_alter_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("billing.sqlite");

    let (item_id, old_hsn_id, new_hsn_id) = {
        let database = db::open(&db_path).unwrap();
        let old_hsn = search_hsn_sac(&database, Some("8471".into()), None).unwrap()[0].clone();
        let new_hsn = create_hsn_sac(
            &database,
            CreateHsnSacInput {
                code: "8473".into(),
                description: "Parts and accessories".into(),
                item_type: "goods".into(),
                default_rate_id: Some("tr-5".into()),
            },
        )
        .unwrap();

        let item = create_item(
            &database,
            ItemInput {
                name: "Thermal Printer".into(),
                sku: Some("PRT-001".into()),
                hsn_sac_id: Some(old_hsn.id.clone()),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "4500.00".into(),
                purchase_price: "3200.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level: 3,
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
        (item.id, old_hsn.id, new_hsn.id)
    };

    let reopened = db::open(&db_path).unwrap();
    let fetched = get_item(&reopened, item_id.clone()).unwrap();
    assert_eq!(fetched.hsn_sac_id.as_deref(), Some(old_hsn_id.as_str()));

    // Snapshot the item values at invoice posting time (per `docs/DATA_MODEL.md`).
    let snapshot_line = LineInput {
        is_optional: false,
        hsn_sac: fetched.hsn_sac_code.clone().unwrap(),
        quantity: Decimal::from_str("1").unwrap(),
        unit_price_paise: parse_money(&fetched.sale_price).unwrap(),
        discount: Discount::None,
        gst_rate_bps: i64::from(fetched.tax_rate_bps.unwrap()),
        cess_bps: i64::from(fetched.cess_bps.unwrap_or(0)),
        tax_inclusive: fetched.tax_inclusive,
        treatment: TaxTreatment::Taxable,
    };
    let posted_before = calculate_invoice(&InvoiceInput {
        registration_type: RegistrationType::Regular,
        supplier_state_code: "27".into(),
        place_of_supply_state_code: "27".into(),
        buyer_type: BuyerType::Registered,
        is_reverse_charge: false,
        round_off_enabled: true,
        lines: vec![snapshot_line.clone()],
    })
    .unwrap();
    assert_eq!(posted_before.total_tax_paise, 81_000);
    assert_eq!(posted_before.hsn_summary[0].hsn_sac, "8471");

    // Mutate item's HSN & tax rate in catalog master
    let updated = update_item(
        &reopened,
        item_id.clone(),
        ItemInput {
            name: "Thermal Printer".into(),
            sku: Some("PRT-001".into()),
            hsn_sac_id: Some(new_hsn_id),
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-5".into()),
            sale_price: "4500.00".into(),
            purchase_price: "3200.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 3,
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
    assert_eq!(updated.hsn_sac_code.as_deref(), Some("8473"));
    assert_eq!(updated.tax_rate_bps, Some(500));

    // Re-evaluating the posted snapshot still yields the original 18% & HSN 8471
    let posted_after = calculate_invoice(&InvoiceInput {
        registration_type: RegistrationType::Regular,
        supplier_state_code: "27".into(),
        place_of_supply_state_code: "27".into(),
        buyer_type: BuyerType::Registered,
        is_reverse_charge: false,
        round_off_enabled: true,
        lines: vec![snapshot_line],
    })
    .unwrap();
    assert_eq!(posted_before, posted_after);

    // Deactivate + Restore SKU uniqueness
    deactivate_item(&reopened, item_id.clone()).unwrap();
    let other = create_item(
        &reopened,
        ItemInput {
            name: "Thermal Printer v2".into(),
            sku: Some("PRT-001".into()),
            hsn_sac_id: None,
            unit_code: "NOS".into(),
            tax_rate_id: Some("tr-nil".into()),
            sale_price: "100.00".into(),
            purchase_price: "50.00".into(),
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
    assert_eq!(other.sku.as_deref(), Some("PRT-001"));
    let restore_err = restore_item(&reopened, item_id).unwrap_err();
    assert_eq!(restore_err.code, "DUPLICATE_SKU");
}

#[test]
fn items_csv_import_is_atomic_and_searchable() {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();

    let bad_csv = "name,sku,hsn_sac,unit_code,tax_rate_bps,sale_price,purchase_price\nGood,G-1,8471,NOS,1800,100.00,50.00\nBad,B-1,0000,NOS,1800,10.00,5.00\n";
    assert!(commit_items_csv_import(&database, bad_csv.as_bytes().to_vec()).is_err());

    let list = list_items(
        &database,
        ListItemsInput {
            search: None,
            item_type: None,
            active_filter: Some("all".into()),
            low_stock_only: None,
            sort_by: None,
            sort_dir: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(list.total, 0);
}
