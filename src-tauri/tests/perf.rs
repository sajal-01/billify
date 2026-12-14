// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! P12 performance smoke tests.
//!
//! From `src-tauri/`:
//! `cargo test --test perf -- --nocapture`
//!
//! These run in a debug build, so the ceilings are deliberately generous
//! (preview p95 < 500 ms, item search p95 < 250 ms). The printed p50/p95
//! numbers are the values compared against the P12 targets
//! (preview round-trip p95 < 50 ms, item search < 50 ms).

use billify_lib::{
    db,
    services::{
        catalog::{ListItemsInput, list_items},
        gst_preview::{
            InvoicePreviewInput, PreviewBuyerType, PreviewDiscount, PreviewLineInput,
            PreviewRegistrationType, PreviewTaxTreatment, calc_invoice_preview,
        },
    },
};
use rusqlite::params;
use std::time::{Duration, Instant};

const ITERATIONS: usize = 25;
const SEARCH_ITEMS: usize = 2_000;
const SEARCH_TERM: &str = "widget";
const WIDGET_STRIDE: usize = 50;

/// One realistic intra-state 18% taxable line, as decimal strings.
fn preview_input(line_count: usize) -> InvoicePreviewInput {
    let lines = (0..line_count)
        .map(|i| PreviewLineInput {
            hsn_sac: "8471".into(),
            quantity: format!("{}.000", (i % 9) + 1),
            unit_price: format!("{}.00", 100 + (i % 50)),
            discount: PreviewDiscount::None,
            gst_rate_bps: 1_800,
            cess_bps: 0,
            tax_inclusive: false,
            treatment: PreviewTaxTreatment::Taxable,
            is_optional: None,
        })
        .collect();

    InvoicePreviewInput {
        registration_type: PreviewRegistrationType::Regular,
        supplier_state_code: "27".into(),
        place_of_supply_state_code: "27".into(),
        buyer_type: PreviewBuyerType::Registered,
        is_reverse_charge: false,
        round_off_enabled: true,
        received_now: None,
        lines,
    }
}

fn percentile(sorted: &[Duration], pct: f64) -> Duration {
    let idx = ((sorted.len() as f64 * pct).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

/// Times `run` for a warm-up plus `ITERATIONS` samples and returns sorted samples.
fn sample(mut run: impl FnMut()) -> Vec<Duration> {
    run();
    let mut samples = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let started = Instant::now();
        run();
        samples.push(started.elapsed());
    }
    samples.sort_unstable();
    samples
}

fn report(label: &str, samples: &[Duration]) -> (Duration, Duration) {
    let p50 = percentile(samples, 0.50);
    let p95 = percentile(samples, 0.95);
    println!(
        "{label}: n={} p50={:.3} ms p95={:.3} ms min={:.3} ms max={:.3} ms",
        samples.len(),
        millis(p50),
        millis(p95),
        millis(samples[0]),
        millis(samples[samples.len() - 1]),
    );
    (p50, p95)
}

fn measure_preview(line_count: usize) -> (Duration, Duration) {
    // Input construction is included in each sample: it is cheap relative to
    // the calculation and mirrors the IPC payload the command receives.
    let samples = sample(|| {
        let result =
            calc_invoice_preview(preview_input(line_count)).expect("preview input must be valid");
        std::hint::black_box(result);
    });
    report(&format!("invoice preview ({line_count} lines)"), &samples)
}

fn preview_workload() {
    for line_count in [50usize, 200] {
        let (_, p95) = measure_preview(line_count);
        assert!(
            p95 < Duration::from_millis(500),
            "preview p95 {:.3} ms exceeded the 500 ms debug-build ceiling for {line_count} lines",
            millis(p95)
        );
    }
}

fn seeded_database() -> (tempfile::TempDir, db::Database) {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    {
        let mut conn = database.0.lock().unwrap();
        let device_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let hsn_id: String = conn
            .query_row(
                "SELECT id FROM hsn_sac_master WHERE code = '8471' AND is_active = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let now = chrono::Utc::now().to_rfc3339();

        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO business_profile (id, legal_name, registration_type, state_code, device_id, created_at, updated_at)
             VALUES ('perf-biz', 'Perf Business', 'regular', '27', ?1, ?2, ?2)",
            params![device_id, now],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO parties (id, name, party_type, billing_state_code, opening_balance_paise, device_id, created_at, updated_at)
             VALUES ('perf-party', 'Perf Customer', 'customer', '27', 0, ?1, ?2, ?2)",
            params![device_id, now],
        )
        .unwrap();

        let mut insert = tx
            .prepare(
                "INSERT INTO items (
                    id, name, sku, hsn_sac_id, unit_code, tax_rate_id,
                    sale_price_paise, purchase_price_paise, is_service, track_stock,
                    reorder_level, tax_inclusive, is_active, device_id, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 'NOS', 'tr-18', 10_000, 5_000, 0, 1, 0, 0, 1, ?5, ?6, ?6)",
            )
            .unwrap();
        for n in 0..SEARCH_ITEMS {
            let name = if n % WIDGET_STRIDE == 0 {
                format!("Widget {n:05}")
            } else {
                format!("Gadget {n:05}")
            };
            insert
                .execute(params![
                    format!("perf-item-{n:05}"),
                    name,
                    format!("SKU-{n:05}"),
                    hsn_id,
                    device_id,
                    now,
                ])
                .unwrap();
        }
        drop(insert);
        tx.commit().unwrap();
    }
    (temp, database)
}

fn search_input(term: &str) -> ListItemsInput {
    ListItemsInput {
        search: Some(term.into()),
        item_type: Some("goods".into()),
        active_filter: Some("active".into()),
        low_stock_only: None,
        sort_by: Some("name".into()),
        sort_dir: Some("asc".into()),
        limit: Some(50),
        offset: Some(0),
    }
}

fn item_search_workload() {
    let (_temp, database) = seeded_database();
    let expected = SEARCH_ITEMS.div_ceil(WIDGET_STRIDE);

    // Warm-up also validates the seed, so a regression cannot silently measure
    // an empty result set.
    let first = list_items(&database, search_input(SEARCH_TERM)).unwrap();
    assert_eq!(
        usize::try_from(first.total).unwrap(),
        expected,
        "seed should contain {expected} '{SEARCH_TERM}' items"
    );
    assert!(
        first
            .items
            .iter()
            .all(|item| item.name.to_lowercase().contains(SEARCH_TERM)),
        "search must only return matching items"
    );

    let samples = sample(|| {
        let result = list_items(&database, search_input(SEARCH_TERM)).unwrap();
        assert_eq!(usize::try_from(result.total).unwrap(), expected);
        std::hint::black_box(result);
    });
    let (_, p95) = report(
        &format!("item search ({SEARCH_ITEMS} items, '{SEARCH_TERM}')"),
        &samples,
    );
    assert!(
        p95 < Duration::from_millis(250),
        "item search p95 {:.3} ms exceeded the 250 ms debug-build ceiling",
        millis(p95)
    );
}

#[test]
fn invoice_preview_performance() {
    preview_workload();
}

#[test]
fn item_search_performance() {
    item_search_workload();
}
