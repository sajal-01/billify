// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Source-document reports; GST sections are reconciliation worksheets, not returns.

use super::reports::{Definition, ReportKind};

pub(super) fn definition(kind: &ReportKind) -> Option<Definition> {
    Some(match kind {
        ReportKind::Sales => SALES,
        ReportKind::Purchases => PURCHASES,
        ReportKind::Gst => GST,
        ReportKind::Hsn => HSN,
        ReportKind::B2b => B2B,
        ReportKind::B2cl => B2CL,
        ReportKind::B2cs => B2CS,
        ReportKind::Cdnr => CDNR,
        ReportKind::Cdnur => CDNUR,
        ReportKind::Gstr3b => GSTR3B,
        ReportKind::PartySales => PARTY_SALES,
        ReportKind::ItemSales => ITEM_SALES,
        _ => return None,
    })
}

// All windows follow the posting/document date. Cancellation journals are dated
// on that same day, so a cancelled document contributes zero to the window.
macro_rules! sales_docs {
    () => {
        r#"sales_docs AS (
    SELECT d.*, CASE WHEN doc_type = 'credit_note' THEN -1 ELSE 1 END AS sign
    FROM sales_invoices d
    WHERE status = 'issued' AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
      AND (?1 IS NULL OR financial_year_id = ?1)
      AND doc_date BETWEEN ?2 AND ?3
)"#
    };
}

macro_rules! purchase_docs {
    () => {
        r#"purchase_docs AS (
    SELECT d.*, CASE WHEN doc_type = 'purchase_return' THEN -1 ELSE 1 END AS sign
    FROM purchase_bills d
    WHERE status = 'posted' AND doc_type IN ('purchase_bill', 'purchase_return')
      AND (?1 IS NULL OR financial_year_id = ?1)
      AND bill_date BETWEEN ?2 AND ?3
)"#
    };
}

macro_rules! sales_lines {
    () => {
        r#"sales_lines AS (
    SELECT d.*, l.item_id, l.item_name_snapshot, l.item_sku_snapshot,
           l.hsn_sac_snapshot, l.unit_code_snapshot, l.quantity_str,
           l.treatment, l.gst_rate_bps, l.cess_bps,
           sign * l.taxable_value_paise AS value_paise,
           sign * l.cgst_paise AS cgst, sign * l.sgst_paise AS sgst,
           sign * l.igst_paise AS igst, sign * l.cess_paise AS cess,
           sign * l.line_total_paise AS line_total
    FROM sales_docs d JOIN sales_invoice_lines l ON l.invoice_id = d.id
)"#
    };
}

macro_rules! purchase_lines {
    () => {
        r#"purchase_lines AS (
    SELECT d.*, l.treatment, l.gst_rate_bps, l.cess_bps, l.itc_eligibility,
           sign * l.taxable_value_paise AS value_paise,
           sign * l.cgst_paise AS cgst, sign * l.sgst_paise AS sgst,
           sign * l.igst_paise AS igst, sign * l.cess_paise AS cess
    FROM purchase_docs d JOIN purchase_bill_lines l ON l.bill_id = d.id
)"#
    };
}

// Used for both invoices and the original invoice of a consumer note. The
// cutoff is in paise, applies to the whole invoice, is strictly greater than,
// and is read from the effective-dated `gst_thresholds` configuration. When no
// threshold row covers the date, nothing is classified as B2CL (safe fallback).
macro_rules! consumer_class {
    () => {
        r#"consumer_class AS (
    SELECT s.*,
           CASE WHEN s.buyer_type = 'unregistered' THEN
               CASE WHEN o.id IS NOT NULL AND o.buyer_type <> 'unregistered' THEN 'review'
                    WHEN COALESCE(o.supplier_state_code, s.supplier_state_code)
                       <> COALESCE(o.place_of_supply_state_code, s.place_of_supply_state_code)
                     AND COALESCE(o.grand_total_paise, s.grand_total_paise) >
                         COALESCE((SELECT t.amount_paise FROM gst_thresholds t
                                   WHERE t.threshold_key = 'b2cl_invoice_value'
                                     AND t.effective_from <= COALESCE(o.doc_date, s.doc_date)
                                   ORDER BY t.effective_from DESC LIMIT 1), 9223372036854775807)
                    THEN 'B2CL' ELSE 'B2CS' END
               WHEN s.buyer_type = 'export_with_payment' THEN 'EXPWP'
               WHEN s.buyer_type = 'export_without_payment' THEN 'EXPWOP'
           END AS gstr_class,
           COALESCE(o.doc_number, '') AS original_number,
           COALESCE(o.doc_date, '') AS original_date
    FROM sales_lines s LEFT JOIN sales_invoices o ON o.id = s.linked_invoice_id
)"#
    };
}

// The app stores normalized, positive decimal quantities with at most three
// decimal places. Validate the integer range before CAST (which would clamp).
macro_rules! quantity_lines {
    () => {
        r#"quantity_digits AS (
    SELECT sales_lines.*,
           CASE WHEN instr(quantity_str, '.') = 0 THEN quantity_str || '000'
                ELSE replace(quantity_str, '.', '') ||
                     substr('000', 1, 3 - (length(quantity_str) - instr(quantity_str, '.')))
           END AS milli_digits
    FROM sales_lines
), quantity_lines AS (
    SELECT quantity_digits.*,
           CASE WHEN length(milli_digits) < 19
                     OR (length(milli_digits) = 19 AND milli_digits <= '9223372036854775807')
                THEN sign * CAST(milli_digits AS INTEGER)
                ELSE abs(-9223372036854775808) END AS qty_milli
    FROM quantity_digits
)"#
    };
}

// Divide before abs() so even the minimum signed integer is safe to display.
macro_rules! quantity_text {
    () => {
        "printf('%s%d.%03d', CASE WHEN SUM(qty_milli) < 0 THEN '-' ELSE '' END, \
         abs(SUM(qty_milli) / 1000), abs(SUM(qty_milli) % 1000))"
    };
}

const SALES: Definition = Definition {
    columns: &[
        ("Date", false),
        ("Document type", false),
        ("Document number", false),
        ("Party", false),
        ("GSTIN", false),
        ("Place of supply", false),
        ("Tax regime", false),
        ("Reverse charge", false),
        ("Gross", true),
        ("Discount", true),
        ("Value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Round-off", true),
        ("Document total", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        r#"
SELECT doc_date, doc_type, COALESCE(doc_number, ''), party_name_snapshot,
       COALESCE(party_gstin_snapshot, ''), place_of_supply_state_code, tax_regime,
       is_reverse_charge, sign * total_gross_paise, sign * total_discount_paise,
       sign * total_taxable_paise, sign * total_cgst_paise, sign * total_sgst_paise,
       sign * total_igst_paise, sign * total_cess_paise, sign * round_off_paise,
       sign * grand_total_paise
FROM sales_docs
ORDER BY doc_date, doc_number, id"#
    ),
};

const PURCHASES: Definition = Definition {
    columns: &[
        ("Posting date", false),
        ("Document type", false),
        ("Document number", false),
        ("Vendor invoice number", false),
        ("Vendor invoice date", false),
        ("Vendor", false),
        ("GSTIN", false),
        ("Place of supply", false),
        ("Tax regime", false),
        ("Reverse charge", false),
        ("Gross", true),
        ("Discount", true),
        ("Value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Round-off", true),
        ("Document total", true),
        ("Vendor payable", true),
        ("Book eligible ITC", true),
        ("Book ineligible ITC", true),
        ("Book blocked ITC (17(5))", true),
    ],
    sql: concat!(
        "WITH ",
        purchase_docs!(),
        r#"
SELECT bill_date, doc_type, COALESCE(doc_number, ''), vendor_invoice_no,
       vendor_invoice_date, vendor_name_snapshot, COALESCE(vendor_gstin_snapshot, ''),
       place_of_supply_state_code, tax_regime, is_reverse_charge, sign * total_gross_paise,
       sign * total_discount_paise, sign * total_taxable_paise, sign * total_cgst_paise,
       sign * total_sgst_paise, sign * total_igst_paise, sign * total_cess_paise,
       sign * round_off_paise, sign * grand_total_paise, sign * vendor_payable_paise,
       sign * eligible_itc_paise, sign * ineligible_itc_paise, sign * blocked_itc_17_5_paise
FROM purchase_docs
ORDER BY bill_date, doc_number, id"#
    ),
};

const GST: Definition = Definition {
    columns: &[
        ("Direction", false),
        ("Tax treatment", false),
        ("Tax regime", false),
        ("Reverse charge", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        purchase_docs!(),
        ", ",
        purchase_lines!(),
        r#",
trade AS (
    SELECT 'Outward' AS direction, treatment, tax_regime, is_reverse_charge, gst_rate_bps,
           cess_bps, value_paise, cgst, sgst, igst, cess,
           CASE WHEN is_reverse_charge = 0 THEN 'forward_output' END AS book_role
    FROM sales_lines
    UNION ALL
    SELECT 'Inward', treatment, tax_regime, is_reverse_charge, gst_rate_bps,
           cess_bps, value_paise, cgst, sgst, igst, cess,
           CASE WHEN is_reverse_charge = 1 AND itc_eligibility = 'eligible' THEN 'eligible_rcm'
                WHEN is_reverse_charge = 1 THEN 'other_rcm'
                WHEN itc_eligibility = 'eligible' THEN 'eligible_supplier' END
    FROM purchase_lines
), book_map(sort_order, label, book_role, factor) AS (
    VALUES (1, 'Book forward output tax', 'forward_output', 1),
           (2, 'Book eligible input ITC', 'eligible_supplier', 1),
           (2, 'Book eligible input ITC', 'eligible_rcm', 1),
           (3, 'Book net forward liability', 'forward_output', 1),
           (3, 'Book net forward liability', 'eligible_supplier', -1),
           (4, 'Book inward RCM liability', 'eligible_rcm', 1),
           (4, 'Book inward RCM liability', 'other_rcm', 1),
           (5, 'Book eligible RCM ITC', 'eligible_rcm', 1)
), report_rows AS (
    SELECT 0 AS sort_order, direction, treatment, tax_regime, is_reverse_charge,
           gst_rate_bps, cess_bps, SUM(value_paise) AS value_paise,
           SUM(cgst) AS cgst, SUM(sgst) AS sgst, SUM(igst) AS igst, SUM(cess) AS cess
    FROM trade
    GROUP BY direction, treatment, tax_regime, is_reverse_charge, gst_rate_bps, cess_bps
    UNION ALL
    SELECT m.sort_order, m.label, '', '', '', '', '', 0,
           COALESCE(SUM(m.factor * t.cgst), 0), COALESCE(SUM(m.factor * t.sgst), 0),
           COALESCE(SUM(m.factor * t.igst), 0), COALESCE(SUM(m.factor * t.cess), 0)
    FROM book_map m LEFT JOIN trade t ON t.book_role = m.book_role
    WHERE EXISTS (SELECT 1 FROM trade)
    GROUP BY m.sort_order, m.label
)
SELECT direction, treatment, tax_regime, is_reverse_charge, gst_rate_bps, cess_bps,
       value_paise, cgst, sgst, igst, cess
FROM report_rows
ORDER BY sort_order, direction, treatment, tax_regime, is_reverse_charge, gst_rate_bps, cess_bps"#
    ),
};

const HSN: Definition = Definition {
    columns: &[
        ("Recipient bucket", false),
        ("HSN/SAC", false),
        ("Unit", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Quantity", false),
        ("Value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Line total", true),
        ("Supplier registration", false),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        quantity_lines!(),
        r#"
SELECT CASE WHEN buyer_type IN ('registered', 'sez_with_payment', 'sez_without_payment')
            THEN 'B2B' ELSE 'B2C' END AS recipient_bucket,
       hsn_sac_snapshot, unit_code_snapshot, gst_rate_bps, cess_bps,
       "#,
        quantity_text!(),
        r#", SUM(value_paise), SUM(cgst), SUM(sgst), SUM(igst),
       SUM(cess), SUM(line_total), supplier_registration_type
FROM quantity_lines
GROUP BY recipient_bucket, hsn_sac_snapshot, unit_code_snapshot, gst_rate_bps, cess_bps,
         supplier_registration_type
ORDER BY recipient_bucket, hsn_sac_snapshot, unit_code_snapshot, gst_rate_bps, cess_bps,
         supplier_registration_type"#
    ),
};

const B2B: Definition = Definition {
    columns: &[
        ("Date", false),
        ("Invoice number", false),
        ("Recipient", false),
        ("GSTIN", false),
        ("Buyer type", false),
        ("Place of supply", false),
        ("Reverse charge", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Taxable value", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Invoice total (repeated)", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        r#"
SELECT doc_date, COALESCE(doc_number, ''), party_name_snapshot,
       COALESCE(party_gstin_snapshot, ''), buyer_type, place_of_supply_state_code,
       is_reverse_charge, gst_rate_bps, cess_bps, SUM(value_paise),
       SUM(cgst), SUM(sgst), SUM(igst), SUM(cess), grand_total_paise
FROM sales_lines
WHERE supplier_registration_type = 'regular' AND doc_type = 'sales_invoice'
  AND buyer_type IN ('registered', 'sez_with_payment', 'sez_without_payment')
  AND (treatment = 'taxable' OR (treatment = 'zero_rated' AND buyer_type <> 'registered'))
GROUP BY id, gst_rate_bps, cess_bps
ORDER BY doc_date, doc_number, id, gst_rate_bps, cess_bps"#
    ),
};

const B2CL: Definition = Definition {
    columns: &[
        ("Date", false),
        ("Invoice number", false),
        ("Place of supply", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Taxable value", true),
        ("IGST", true),
        ("Cess", true),
        ("Invoice total (repeated)", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        consumer_class!(),
        r#"
SELECT doc_date, COALESCE(doc_number, ''), place_of_supply_state_code,
       gst_rate_bps, cess_bps, SUM(value_paise), SUM(igst), SUM(cess), grand_total_paise
FROM consumer_class
WHERE supplier_registration_type = 'regular' AND doc_type = 'sales_invoice'
  AND gstr_class = 'B2CL' AND treatment = 'taxable'
GROUP BY id, gst_rate_bps, cess_bps
ORDER BY doc_date, doc_number, id, gst_rate_bps, cess_bps"#
    ),
};

const B2CS: Definition = Definition {
    columns: &[
        ("Supply", false),
        ("Place of supply", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Net taxable value", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        consumer_class!(),
        r#"
SELECT CASE WHEN supplier_state_code = place_of_supply_state_code
            THEN 'Intra-state' ELSE 'Inter-state' END AS supply,
       place_of_supply_state_code, gst_rate_bps, cess_bps, SUM(value_paise),
       SUM(cgst), SUM(sgst), SUM(igst), SUM(cess)
FROM consumer_class
WHERE supplier_registration_type = 'regular' AND gstr_class = 'B2CS' AND treatment = 'taxable'
GROUP BY supply, place_of_supply_state_code, gst_rate_bps, cess_bps
ORDER BY supply, place_of_supply_state_code, gst_rate_bps, cess_bps"#
    ),
};

const CDNR: Definition = Definition {
    columns: &[
        ("Date", false),
        ("Note number", false),
        ("Note type", false),
        ("Recipient", false),
        ("GSTIN", false),
        ("Buyer type", false),
        ("Place of supply", false),
        ("Reverse charge", false),
        ("Original invoice", false),
        ("Original date", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Net taxable value", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Net note total (repeated)", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        consumer_class!(),
        r#"
SELECT doc_date, COALESCE(doc_number, ''), doc_type, party_name_snapshot,
       COALESCE(party_gstin_snapshot, ''), buyer_type, place_of_supply_state_code,
       is_reverse_charge, original_number, original_date, gst_rate_bps, cess_bps,
       SUM(value_paise), SUM(cgst), SUM(sgst), SUM(igst), SUM(cess), sign * grand_total_paise
FROM consumer_class
WHERE supplier_registration_type = 'regular' AND doc_type IN ('credit_note', 'debit_note')
  AND buyer_type IN ('registered', 'sez_with_payment', 'sez_without_payment')
  AND (treatment = 'taxable' OR (treatment = 'zero_rated' AND buyer_type <> 'registered'))
GROUP BY id, gst_rate_bps, cess_bps
ORDER BY doc_date, doc_number, id, gst_rate_bps, cess_bps"#
    ),
};

const CDNUR: Definition = Definition {
    columns: &[
        ("Date", false),
        ("Note number", false),
        ("Note type", false),
        ("Supply type", false),
        ("Place of supply", false),
        ("Original invoice", false),
        ("Original date", false),
        ("GST rate (bps)", false),
        ("Cess rate (bps)", false),
        ("Net taxable value", true),
        ("IGST", true),
        ("Cess", true),
        ("Net note total (repeated)", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        consumer_class!(),
        r#"
SELECT doc_date, COALESCE(doc_number, ''), doc_type, gstr_class, place_of_supply_state_code,
       original_number, original_date, gst_rate_bps, cess_bps, SUM(value_paise),
       SUM(igst), SUM(cess), sign * grand_total_paise
FROM consumer_class
WHERE supplier_registration_type = 'regular' AND doc_type IN ('credit_note', 'debit_note')
  AND gstr_class IN ('B2CL', 'EXPWP', 'EXPWOP')
  AND (treatment = 'taxable' OR (treatment = 'zero_rated' AND gstr_class <> 'B2CL'))
GROUP BY id, gst_rate_bps, cess_bps
ORDER BY doc_date, doc_number, id, gst_rate_bps, cess_bps"#
    ),
};

const GSTR3B: Definition = Definition {
    columns: &[
        ("Worksheet section", false),
        ("Bucket", false),
        ("Place of supply", false),
        ("Value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        purchase_docs!(),
        ", ",
        purchase_lines!(),
        r#",
worksheet AS (
    SELECT '3.1' AS section,
           CASE WHEN treatment = 'non_gst' THEN '(e) Non-GST outward'
                WHEN treatment IN ('exempt', 'nil_rated') THEN '(c) Nil-rated or exempt outward'
                WHEN buyer_type IN ('export_with_payment', 'export_without_payment',
                                    'sez_with_payment', 'sez_without_payment') THEN '(b) Zero-rated outward'
                WHEN treatment = 'zero_rated' THEN 'Review: zero-rated domestic line'
                WHEN is_reverse_charge = 1 THEN 'Review: outward reverse charge'
                ELSE '(a) Taxable outward' END AS bucket,
           '' AS pos, value_paise, cgst, sgst, igst, cess
    FROM sales_lines WHERE supplier_registration_type = 'regular'
    UNION ALL
    SELECT '3.1', '(d) Inward reverse charge (books)', '', value_paise, cgst, sgst, igst, cess
    FROM purchase_lines WHERE is_reverse_charge = 1 AND treatment = 'taxable'
    UNION ALL
    SELECT '3.2', 'Inter-state unregistered (subset of 3.1(a))', place_of_supply_state_code,
           value_paise, cgst, sgst, igst, cess
    FROM sales_lines
    WHERE supplier_registration_type = 'regular' AND buyer_type = 'unregistered'
      AND supplier_state_code <> place_of_supply_state_code
      AND treatment = 'taxable' AND is_reverse_charge = 0
    UNION ALL
    SELECT '4', CASE WHEN itc_eligibility = 'blocked_17_5' THEN 'Book blocked ITC (17(5))'
                     WHEN itc_eligibility = 'ineligible' THEN 'Book ineligible ITC'
                     WHEN is_reverse_charge = 1 THEN 'Book eligible RCM tax (verify payment)'
                     ELSE 'Book eligible supplier tax (verify against GSTR-2B)' END,
           '', value_paise, cgst, sgst, igst, cess
    FROM purchase_lines
    WHERE buyer_gstin_snapshot IS NOT NULL AND (cgst <> 0 OR sgst <> 0 OR igst <> 0 OR cess <> 0)
    UNION ALL
    SELECT '5', CASE
                    WHEN treatment = 'non_gst' THEN 'Non-GST inward'
                    ELSE 'Composition, exempt or nil-rated inward'
                END || ' / ' || CASE
                    WHEN vendor_state_code_snapshot IS NULL THEN 'unknown supply location'
                    WHEN vendor_state_code_snapshot = place_of_supply_state_code THEN 'intra-state'
                    ELSE 'inter-state' END,
           '', value_paise, cgst, sgst, igst, cess
    FROM purchase_lines
    WHERE treatment IN ('exempt', 'nil_rated', 'non_gst')
       OR (supplier_registration_type = 'composition' AND is_reverse_charge = 0)
)
SELECT section, bucket, pos, SUM(value_paise), SUM(cgst), SUM(sgst), SUM(igst), SUM(cess)
FROM worksheet
GROUP BY section, bucket, pos
ORDER BY section, bucket, pos"#
    ),
};

const PARTY_SALES: Definition = Definition {
    columns: &[
        ("Party ID", false),
        ("Party", false),
        ("GSTIN", false),
        ("Document count", false),
        ("Net value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Round-off", true),
        ("Net document total", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        r#"
SELECT party_id, party_name_snapshot, COALESCE(party_gstin_snapshot, '') AS gstin,
       COUNT(*), SUM(sign * total_taxable_paise), SUM(sign * total_cgst_paise),
       SUM(sign * total_sgst_paise), SUM(sign * total_igst_paise), SUM(sign * total_cess_paise),
       SUM(sign * round_off_paise), SUM(sign * grand_total_paise)
FROM sales_docs
GROUP BY party_id, party_name_snapshot, gstin
ORDER BY party_name_snapshot, party_id, gstin"#
    ),
};

const ITEM_SALES: Definition = Definition {
    columns: &[
        ("Item ID", false),
        ("Item", false),
        ("SKU", false),
        ("Unit", false),
        ("Net quantity", false),
        ("Net value before tax", true),
        ("CGST", true),
        ("SGST/UTGST", true),
        ("IGST", true),
        ("Cess", true),
        ("Net line total", true),
    ],
    sql: concat!(
        "WITH ",
        sales_docs!(),
        ", ",
        sales_lines!(),
        ", ",
        quantity_lines!(),
        r#"
SELECT item_id, item_name_snapshot, COALESCE(item_sku_snapshot, '') AS sku, unit_code_snapshot,
       "#,
        quantity_text!(),
        r#", SUM(value_paise), SUM(cgst), SUM(sgst), SUM(igst),
       SUM(cess), SUM(line_total)
FROM quantity_lines
GROUP BY item_id, item_name_snapshot, sku, unit_code_snapshot
ORDER BY item_name_snapshot, item_id, sku, unit_code_snapshot"#
    ),
};
