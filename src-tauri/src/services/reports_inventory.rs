// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::reports::{Definition, ReportKind};

pub(super) fn definition(kind: &ReportKind) -> Option<Definition> {
    Some(match kind {
        ReportKind::Stock => STOCK,
        ReportKind::Production => PRODUCTION,
        _ => return None,
    })
}

// Integer-only equivalent of billing_core::stock::stock_valuation_paise.
// Split at the quantity scale before multiplying to avoid SQLite's REAL fallback.
const STOCK: Definition = Definition {
    columns: &[
        ("Item", false),
        ("Warehouse", false),
        ("Unit", false),
        ("Quantity", false),
        ("Ledger value", true),
        ("Estimated production cost", false),
        ("Production rounding remainder", true),
    ],
    sql: r#"WITH bounds AS (SELECT ?1 AS fy, ?2 AS period_from, ?3 AS cutoff),
    scaled AS (
        SELECT m.*, m.rowid AS sequence,
               MAX(0, running_stock_thousandths) / 1000 AS whole_qty,
               MAX(0, running_stock_thousandths) % 1000 AS fraction_qty
        FROM stock_movements m
    ), parts AS (
        SELECT scaled.*, fraction_qty * (running_wac_paise / 1000)
               + fraction_qty * (running_wac_paise % 1000) / 1000 AS fractional_value
        FROM scaled
    ), carrying AS (
        SELECT parts.*, CASE WHEN running_wac_paise = 0 THEN 0
                   WHEN whole_qty > (9223372036854775807 - fractional_value) / running_wac_paise
                   THEN 9223372036854775807
                   ELSE whole_qty * running_wac_paise + fractional_value END AS value
        FROM parts
    ), changes AS (
        SELECT carrying.*, value - LAG(value, 1, 0) OVER ledger AS delta,
               MAX(CASE WHEN running_stock_thousandths <= 0 AND movement_date <= cutoff THEN sequence END)
                   OVER (PARTITION BY item_id, warehouse_id) AS last_empty
        FROM carrying CROSS JOIN bounds
        WINDOW ledger AS (PARTITION BY item_id, warehouse_id ORDER BY sequence)
    ), balances AS (
        SELECT m.item_id, m.warehouse_id,
               SUM(CASE direction WHEN 'in' THEN quantity_thousandths ELSE -quantity_thousandths END) AS qty,
               SUM(delta) AS value,
               MAX(CASE WHEN m.source_doc_type = 'production_output' AND p.cost_estimated = 1
                         AND m.sequence > COALESCE(last_empty, 0) THEN 1 ELSE 0 END) AS estimated,
               SUM(CASE WHEN m.source_doc_type = 'production_output'
                         AND m.movement_date >= bounds.period_from
                         THEN COALESCE(p.rounding_remainder_paise, 0) ELSE 0 END) AS remainder
        FROM changes m CROSS JOIN bounds
        LEFT JOIN production_orders p ON p.id = m.source_doc_id
             AND m.source_doc_type = 'production_output'
             AND NOT EXISTS (SELECT 1 FROM stock_movements r WHERE r.source_doc_id = p.id
                 AND r.source_doc_type = 'production_reversal' AND r.movement_date <= bounds.cutoff)
        WHERE m.movement_date <= bounds.cutoff
        GROUP BY m.item_id, m.warehouse_id
    )
    SELECT i.name, w.name, i.unit_code,
           printf('%s%d.%03d', CASE WHEN qty < 0 THEN '-' ELSE '' END, abs(qty/1000), abs(qty%1000)),
           value, CASE WHEN qty > 0 AND estimated = 1 THEN 'Yes' ELSE 'No' END, remainder
    FROM balances b JOIN items i ON b.item_id = i.id JOIN warehouses w ON b.warehouse_id = w.id
    ORDER BY i.name, w.name, i.id, w.id"#,
};

const PRODUCTION: Definition = Definition {
    columns: &[
        ("Order", false),
        ("Status", false),
        ("Item", false),
        ("Start date", false),
        ("Completion date", false),
        ("Produced quantity", false),
        ("Total cost", true),
        ("Unit cost", true),
        ("Rounding remainder", true),
        ("Cost estimated", false),
        ("Wastage quantity", false),
        ("Wastage notes", false),
    ],
    sql: r#"SELECT COALESCE(p.doc_number, p.id), p.status, i.name, p.start_date,
           COALESCE(p.completion_date, ''),
           CASE WHEN p.produced_qty_thousandths IS NULL THEN '' ELSE
                printf('%d.%03d', p.produced_qty_thousandths/1000, p.produced_qty_thousandths%1000) END,
           p.total_cost_paise, p.unit_cost_paise, p.rounding_remainder_paise,
           CASE WHEN p.cost_estimated = 1 THEN 'Yes' ELSE 'No' END,
           CASE WHEN p.wastage_qty_thousandths IS NULL THEN '' ELSE
                printf('%d.%03d', p.wastage_qty_thousandths/1000, p.wastage_qty_thousandths%1000) END,
           COALESCE(p.wastage_notes, '')
    FROM production_orders p JOIN items i ON i.id = p.finished_item_id
    WHERE (?1 IS NULL OR p.financial_year_id = ?1)
      AND COALESCE(p.completion_date, p.start_date) BETWEEN ?2 AND ?3
    ORDER BY CASE p.status WHEN 'in_progress' THEN 0 WHEN 'draft' THEN 1 WHEN 'completed' THEN 2 ELSE 3 END,
             COALESCE(p.completion_date, p.start_date) DESC, p.id DESC"#,
};
