# Reports and dashboard

GST Portal sources below were checked on **2026-12-01**. No filing or electronic submission is implemented.

These are source-document worksheets for reconciliation, not filed returns or upload templates. The SQL definitions are in [`reports_trade.rs`](../src-tauri/src/services/reports_trade.rs). Each report accepts an optional financial year and an inclusive date range. Sales use the invoice or note date; purchases use the posting date, not the vendor invoice date. A note or return is included by its own date and financial year even when the original document is outside the report window.

## Registers and summaries

- **Sales and purchase registers:** One row per issued sale or posted purchase document. Invoices, sales debit notes, and purchase bills are positive; sales credit notes and purchase returns are negative. Purchase document total, vendor payable, and book ITC are separate amounts, especially for reverse-charge purchases.
- **GST summary:** `Outward` and `Inward` show signed line amounts by recorded treatment, regime, reverse-charge flag, and GST/cess rates. `Value before tax` includes exempt, nil-rated, and non-GST lines in their own buckets. Rates are in basis points (`1800` = 18%). The book totals appear as separate `Direction` rows, with no turnover or rate breakdown; do not add them to the `Outward`/`Inward` detail.
- **Party sales:** Signed header totals by party ID and saved name/GSTIN. The document count is unsigned and includes notes. **Item sales:** Signed quantity and line totals by item ID and saved name/SKU/unit. Changes to the saved identity or unit split rows; roll up IDs only when the resulting grouping is meaningful. Item totals do not allocate document round-off and note quantities are document quantities, not proof of physical stock movements.
- **HSN/SAC:** Standalone summary of all outward lines (including notes), net by B2B/B2C bucket, saved HSN/SAC, unit, GST/cess rates, and saved supplier registration. For GSTR-1 Table 12 review, use only the `regular` rows for the registration being reconciled; SEZ goes into B2B and exports into B2C. The split is shown for all report dates; the [GST Portal GSTR-1 FAQ, Q32 and Table 12 FAQs][gstr1] specifies separate B2B/B2C reporting from May 2025. Review missing HSN/SAC, required digits, applicable UQC (including services), and Table 12 checks on the portal. The report does not map or validate codes against the portal master.

Money is summed in integer paise. HSN and item quantities are returned as exact decimal text to three places, using signed integer thousandths. An out-of-range quantity or integer sum fails rather than silently rounding or clamping. Reconcile rounded header totals by including the register's signed round-off; line reports use pre-round-off values.

### GST book totals

Each total shows CGST, SGST/UTGST, IGST, and cess separately. `Book forward output tax` excludes outward documents flagged as reverse charge; they remain visible in `Outward` detail. `Book eligible input ITC` includes all eligible purchase-line tax, with its RCM subset repeated separately as `Book eligible RCM ITC`. `Book net forward liability` subtracts **only non-RCM** book eligible tax from forward output tax, head by head, and preserves negative differences. `Book inward RCM liability` shows all booked inward RCM tax regardless of the ITC eligibility flag.

These are book comparisons, not a statutory set-off or cash payable calculation. Inward RCM cannot be paid with ITC; follow the portal's cash-ledger and applicable accumulated negative-liability rules, and verify RCM payment before claiming otherwise eligible credit. The GST summary does not apply credit-utilization order, cross-head offsets, or portal adjustments. See the [GST Portal GSTR-3B manual][gstr3b], Section 6.1.

### Cancellation and historical periods

Draft and cancelled documents are omitted from all trade reports. The app dates each trade cancellation journal reversal to the original posting date, so cancelled documents are net zero in that period for operational document totals. These views are current-state, not an as-of view or a filing snapshot: a later cancellation can change a rerun of an earlier period. A cancellation is **not** turned into a GST credit note. For already-reported invoices or notes, compare against the filed period, IRP/e-invoice cancellation status where relevant, and the applicable credit-note/amendment process. Cancelled document serials still need separate review for GSTR-1 Table 13; this worksheet does not produce that table.

## GSTR-1 working sections

| View | Working classification |
| --- | --- |
| B2B | Regular-supplier invoices to buyers recorded as registered or SEZ, by invoice and recorded rate, with the buyer type and reverse-charge flag. Taxable lines and SEZ zero-rated lines are included. |
| B2CL | Taxable interstate invoices to buyers recorded as unregistered whose **full, tax-inclusive invoice total** exceeds the applicable cutoff. The cutoff is **₹2,50,000 before August 2024** and **₹1,00,000 from August 2024**. An invoice exactly on the cutoff is not B2CL. |
| B2CS | Remaining taxable domestic unregistered supplies, net of B2CS debit/credit notes, by intra/inter-state, place of supply, and recorded rate. |
| CDNR | Registered/SEZ credit and debit notes, by note and rate, with the original invoice reference and the note's buyer type, PoS, and reverse-charge snapshot. |
| CDNUR | Separately lists B2CL and export notes (`EXPWP`/`EXPWOP`); B2CS notes are netted in B2CS instead. |

The [GST Portal GSTR-1 manual][gstr1-manual] (Tables 5 and 7) explicitly confirms both cutoffs and the August 2024 transition; the general invoice-details answer in the [GSTR-1 FAQ][gstr1] still gives the old ₹2,50,000 figure. The FAQ covers tax-inclusive invoice value, netting B2CS versus separately disclosing B2CL notes, and the delinking of notes on the portal. This worksheet uses the invoice date as the period proxy. For domestic consumer notes it looks up the original invoice's date, place of supply and total for B2CL/B2CS routing, even outside the selected period. The note's own snapshot supplies the reported PoS and amounts. Review late reports, amendments, changes to buyer type or PoS between a note and its invoice, and notes with missing or inconsistent linkage against the portal. A domestic unregistered note linked to a non-unregistered invoice is excluded from the consumer views and needs manual classification.

Invoice and note totals repeat on each rate row; **do not sum those repeated columns**. Credit-note values are negative for book reconciliation; use the portal's note type and amount conventions when entering data. Validate GSTIN status, recipient registration/category, correct PoS, effect of RCM, rate/treatment, applicable cutoff dates for notes, and SEZ/export treatment. The worksheets do not provide complete export-invoice, exempt/nil/non-GST, advance/adjustment, amendment, e-commerce, or document-series tables, or reconcile e-invoice/IFF/GSTR-1A data. GSTINs and classifications come from snapshots, not portal checks. If a date range spans a GSTIN or registration change, reconcile and prepare each registration separately; these aggregations do not partition by supplier GSTIN. No GST Offline Tool JSON is emitted because a compatible schema has not been verified.

## GSTR-3B working view and reconciliation

The [GST Portal GSTR-3B manual][gstr3b] describes Tables 3.1, 3.2, 4 and 5 and the auto-drafted amounts from GSTR-1/1A and GSTR-2B. The local worksheet provides:

- **3.1:** Regular-supplier taxable, zero-rated (export/SEZ), nil/exempt, and non-GST outward amounts, with separate review buckets for outward reverse charge on domestic taxable lines and domestic lines marked zero-rated. Taxable inward reverse-charge amounts are based on posted purchase lines, not the portal liability ledger.
- **3.2:** Domestic interstate unregistered taxable outward supplies by place of supply. This is a **subset of 3.1(a)**, not extra liability. Composition recipients and UIN holders are not separately identifiable in the sales snapshots.
- **4:** Book tax marked eligible (separate supplier tax and RCM), ineligible, or blocked under section 17(5). These are review buckets, not computed 4(A)–4(D) entries. A posted bill date or an `eligible` flag does not establish that ITC is claimable this period. Check GSTR-2B, RCM payment, section 16 conditions, reversals, reclaims, and the applicable reporting treatment before claiming anything.
- **5:** Book inward composition, nil/exempt and non-GST values, split using saved supplier state and PoS (or flagged unknown if supplier state is missing). Verify that those snapshots reflect the applicable supply location.

Reconcile the registers and GST summary to **period movements**, not closing balances, in the [accounting design](ACCOUNTING_DESIGN.md#3-backfill--three-reconciliations): outward component taxes to `2210`–`2240` (credit less debit), posted RCM purchase tax to `2250` (credit less debit), and eligible purchase-line components to `1210`–`1240` (debit less credit). Compare the same FY/window and isolate trade entries first; manual journals, payment/settlement, book classification and posting differences can change balances. Review any outward tax stored on RCM-marked documents separately rather than treating it as forward-charge liability. Do not net book input GST against output GST to compute the return payment.

Then reconcile the resulting figures to the system-generated GSTR-3B and its source returns for the actual filing period. The worksheet does not establish imports/ISD credits, portal-based adjustments or eligibility, section 9(5) reporting, interest/late fees, or liability offsets. Missing rows mean no matching booked data, not a verified nil liability or a nil return.

## Balances, production and profit

- **Ageing:** Due-date buckets carry previous-FY documents forward through the as-of date. An active FY caps the date at FY end. The supported balance includes advances, posted opening balances, and unaged source adjustments; compare it to the control-account column rather than comparing only the bucket totals.
- **Stock valuation:** Inventory balances carry movements forward. For each item and warehouse, sum each movement's change in carrying value (`max(0, running quantity) × running WAC`, truncated to integer paise). The before/after states follow append order, as does journal posting. A historical cutoff sums these booked changes by movement date; it is not a chronological re-cost of backdated transactions. Do not multiply each movement by its input unit cost; successive rounded WACs and reversals can make that sum differ from the inventory account. No production remainder is added to carrying value. The remainder column shows completed output in the selected period that has not been reversed as of cutoff. The estimate flag is conservative: an unreversed estimated output since inventory last reached zero can be part of a positive WAC balance. It is not lot costing or a trace of upstream estimate provenance.
- **Production:** Orders are grouped by current status. The date filter uses completion date when present, otherwise start date. Quantity, costs, wastage and signed rounding remainder are the order's stored values. The remainder is the difference between actual order total and the value computed from its rounded unit cost; it is not necessarily the entire production variance posted to the GL.
- **Profit reconciliation:** Register sales before tax less posted WAC cost of goods sold is a gross estimate and includes manufacturing costs through produced stock. The existing ledger P&L supplies net profit. Differences are flagged and can be expected (for example, other expenses, income, or production variance).
- **Dashboard:** Sales excludes GST and nets returns using posted sales accounts. The trend covers up to six months of the selected FY; the latest month ends at the dashboard cutoff. ITC and P&L are FY-to-date; AR/AP control balances carry previous periods forward. Production in progress uses current order status.

## CSV exports

Exports contain all rows in the selected window, not only the visible page. Both modes use UTF-8, comma delimiters and CRLF; Excel-compatible CSV adds a UTF-8 BOM. Spreadsheet formula prefixes in untrusted text are neutralized. Import identifier columns as text where leading zeros matter; use the CSV text for exact figures if a spreadsheet would round a large number. Files are written and audited by Rust in the app-data `exports` folder. There is no save dialog, arbitrary path, spreadsheet workbook, or filesystem plugin scope. The app displays the resulting path (which can be app-private on Android).

[gstr1]: https://tutorial.gst.gov.in/userguide/returns/GSTR_1.htm
[gstr1-manual]: https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm
[gstr3b]: https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm
