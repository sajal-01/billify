// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Party ageing with a separate reconciliation to the AR/AP control accounts.

use super::reports::{Definition, ReportKind};

pub(super) fn definition(kind: &ReportKind) -> Option<Definition> {
    Some(Definition {
        columns: COLUMNS,
        sql: match kind {
            ReportKind::Receivables => RECEIVABLES,
            ReportKind::Payables => PAYABLES,
            _ => return None,
        },
    })
}

const COLUMNS: &[(&str, bool)] = &[
    ("As of", false),
    ("Party ID", false),
    ("Party", false),
    ("Not due", true),
    ("0–30 days", true),
    ("31–60 days", true),
    ("61–90 days", true),
    ("Over 90 days", true),
    ("Aged document balance", true),
    ("Unallocated advance (deduct)", true),
    ("Unaged source adjustments", true),
    ("Posted opening balance", true),
    ("Supported balance", true),
    ("GL control balance", true),
    ("GL less supported balance", true),
];

// Ageing carries all prior movements forward. FY only caps the cutoff; the
// period start is bound for the shared report interface but is not a filter.
// Allocation edits are effective on the payment date, as in the journal.
// Reversal stamps the final allocation set and original payment with the same
// updated_at. Restore only that set before reversal, not superseded edits.
macro_rules! ageing_sql {
    ($payment_type:literal, $target:literal, $account:literal, $normal_balance:literal, $docs:literal) => {
        concat!(
            r#"SELECT * FROM (
WITH bounds AS (
    SELECT ?3 AS requested_date, ?2 AS period_start,
           (SELECT end_date FROM financial_years WHERE id = ?1) AS fy_end
), cutoff AS (
    SELECT COALESCE(MIN(requested_date, fy_end), requested_date, fy_end, date('now')) AS as_of
    FROM bounds
), documents(id, party_id, is_base, linked_id, due_date, amount) AS ("#,
            $docs,
            r#"
), effective_payments AS (
    SELECT p.id, p.party_id, p.status, p.updated_at, p.amount_paise,
           p.amount_paise + p.tds_paise + p.discount_allowed_paise AS total_settlement
    FROM payments p CROSS JOIN cutoff c
    WHERE p.payment_type = "#,
            $payment_type,
            r#" AND p.is_reversal = 0 AND p.payment_date <= c.as_of
      AND (p.status = 'posted' OR (p.status = 'reversed' AND EXISTS (
          SELECT 1 FROM payments r
          WHERE r.reversed_payment_id = p.id AND r.is_reversal = 1 AND r.payment_date > c.as_of
      )))
), allocations AS (
    SELECT a.payment_id, p.party_id, "#,
            $target,
            r#" AS document_id, a.amount_paise AS cash,
           a.amount_paise + a.tds_paise + a.discount_allowed_paise AS settlement
    FROM effective_payments p JOIN payment_allocations a ON a.payment_id = p.id
    WHERE (p.status = 'posted' AND a.is_active = 1)
       OR (p.status = 'reversed' AND a.is_active = 0 AND a.updated_at = p.updated_at)
), cash_allocated AS (
    SELECT payment_id, SUM(cash) AS cash FROM allocations GROUP BY payment_id
), settled AS (
    SELECT document_id, party_id, SUM(settlement) AS amount
    FROM allocations WHERE document_id IS NOT NULL GROUP BY document_id, party_id
), linked_adjustments AS (
    SELECT linked_id, party_id, SUM(amount) AS amount FROM documents
    WHERE NOT is_base AND linked_id IS NOT NULL GROUP BY linked_id, party_id
), open_documents AS (
    SELECT d.party_id, unixepoch(c.as_of) / 86400 - unixepoch(d.due_date) / 86400 AS days,
           MAX(0, d.amount + COALESCE(n.amount, 0) - COALESCE(s.amount, 0)) AS outstanding
    FROM documents d CROSS JOIN cutoff c
    LEFT JOIN linked_adjustments n ON n.linked_id = d.id AND n.party_id = d.party_id
    LEFT JOIN settled s ON s.document_id = d.id AND s.party_id = d.party_id
    WHERE d.is_base
), aged AS (
    SELECT party_id,
           SUM(CASE WHEN days < 0 THEN outstanding ELSE 0 END) AS not_due,
           SUM(CASE WHEN days BETWEEN 0 AND 30 THEN outstanding ELSE 0 END) AS days_0_30,
           SUM(CASE WHEN days BETWEEN 31 AND 60 THEN outstanding ELSE 0 END) AS days_31_60,
           SUM(CASE WHEN days BETWEEN 61 AND 90 THEN outstanding ELSE 0 END) AS days_61_90,
           SUM(CASE WHEN days > 90 THEN outstanding ELSE 0 END) AS over_90,
           SUM(outstanding) AS aged_total
    FROM open_documents WHERE days IS NOT NULL AND outstanding > 0 GROUP BY party_id
), source_movements AS (
    SELECT party_id, amount AS movement, 0 AS advance FROM documents
    UNION ALL
    SELECT p.party_id, -p.total_settlement, p.amount_paise - COALESCE(a.cash, 0)
    FROM effective_payments p LEFT JOIN cash_allocated a ON a.payment_id = p.id
), source_totals AS (
    SELECT party_id, SUM(movement) AS source_net, SUM(advance) AS advance
    FROM source_movements GROUP BY party_id
), control_movements AS (
    SELECT l.party_id, j.source_doc_type, "#,
            $normal_balance,
            r#" AS movement
    FROM journal_lines l JOIN journal_entries j ON j.id = l.journal_entry_id CROSS JOIN cutoff c
    WHERE l.account_id = "#,
            $account,
            r#" AND j.entry_date <= c.as_of
), control_totals AS (
    SELECT party_id, SUM(movement) AS gl_net,
           SUM(CASE WHEN source_doc_type = 'party_opening' THEN movement ELSE 0 END) AS opening
    FROM control_movements GROUP BY party_id
), party_keys AS (
    SELECT party_id FROM source_totals UNION SELECT party_id FROM control_totals
), balances AS (
    SELECT c.as_of, COALESCE(k.party_id, '') AS party_id,
           COALESCE(p.name, CASE WHEN k.party_id IS NULL THEN 'No party assigned' ELSE 'Unknown party' END) AS party_name,
           COALESCE(a.not_due, 0) AS not_due, COALESCE(a.days_0_30, 0) AS days_0_30,
           COALESCE(a.days_31_60, 0) AS days_31_60, COALESCE(a.days_61_90, 0) AS days_61_90,
           COALESCE(a.over_90, 0) AS over_90, COALESCE(a.aged_total, 0) AS aged_total,
           COALESCE(s.advance, 0) AS advance, COALESCE(s.source_net, 0) AS source_net,
           COALESCE(g.opening, 0) AS opening, COALESCE(g.gl_net, 0) AS gl_net
    FROM party_keys k CROSS JOIN cutoff c
    LEFT JOIN parties p ON p.id = k.party_id
    LEFT JOIN aged a ON a.party_id = k.party_id
    LEFT JOIN source_totals s ON s.party_id = k.party_id
    LEFT JOIN control_totals g ON g.party_id IS k.party_id
)
SELECT as_of, party_id, party_name, not_due, days_0_30, days_31_60, days_61_90, over_90, aged_total,
       advance, source_net - (aged_total - advance) AS unaged_source, opening,
       source_net + opening AS supported_net, gl_net, gl_net - (source_net + opening) AS gl_difference
FROM balances
WHERE aged_total <> 0 OR advance <> 0 OR source_net <> 0 OR opening <> 0 OR gl_net <> 0
) ORDER BY party_name COLLATE NOCASE, party_id"#
        )
    };
}

// Source net comes from signed trade totals less payment headers, not the GL.
// Its unaged remainder can include unlinked notes/returns, excess credits or
// settlements, or allocations without a matching document as of the cutoff.
// The mutable party master has no opening history: use dated opening journals
// (including reversals) as explicit support. All other GL-only movements remain
// in the difference; reversed original journal lines still count on their date.
//
// Trade cancellations are posted on the original posting date, so the source
// side excludes cancelled documents even for a historical cutoff.
const RECEIVABLES: &str = ageing_sql!(
    "'receipt'",
    "a.invoice_id",
    "'acct-1110'",
    "l.debit_paise - l.credit_paise",
    r#"
    SELECT d.id, d.party_id, d.doc_type = 'sales_invoice', d.linked_invoice_id,
           COALESCE(d.due_date, d.doc_date),
           CASE WHEN d.doc_type = 'credit_note' THEN -d.grand_total_paise ELSE d.grand_total_paise END
    FROM sales_invoices d CROSS JOIN cutoff c
    WHERE d.status = 'issued' AND d.doc_type IN ('sales_invoice', 'credit_note', 'debit_note') AND d.doc_date <= c.as_of"#
);

const PAYABLES: &str = ageing_sql!(
    "'payment'",
    "a.purchase_bill_id",
    "'acct-2110'",
    "l.credit_paise - l.debit_paise",
    r#"
    SELECT d.id, d.vendor_id, d.doc_type = 'purchase_bill', d.linked_bill_id,
           COALESCE(d.due_date, d.bill_date),
           CASE WHEN d.doc_type = 'purchase_return' THEN -d.vendor_payable_paise ELSE d.vendor_payable_paise END
    FROM purchase_bills d CROSS JOIN cutoff c
    WHERE d.status = 'posted' AND d.doc_type IN ('purchase_bill', 'purchase_return') AND d.bill_date <= c.as_of"#
);
