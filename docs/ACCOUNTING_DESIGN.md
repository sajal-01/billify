# Local double-entry accounting

The local accounting service writes balanced, append-only journals in the same transaction as the source document, stock or payment change. The [SQLite schema](../src-tauri/src/db/0009.sql) defines the accounts, journals and triggers. The [Rust service](../src-tauri/src/services/accounting.rs) and [financial core](../src-tauri/crates/billing-core/src/accounting.rs) validate and build the journal.

## 1. Chart of accounts

The 30 system accounts have stable codes and `acct-<code>` identifiers. Users can add and deactivate custom accounts. System accounts keep their code, type and active status.

| Type        | Codes and roles                                                                                                                                                                                                                                                                  |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Assets      | `1000` cash, `1010` bank, `1110` accounts receivable, `1130` inventory, `1210`–`1240` input CGST/SGST or UTGST/IGST/cess, `1250` TDS receivable                                                                                                                                  |
| Liabilities | `2110` accounts payable, `2210`–`2240` output CGST/SGST or UTGST/IGST/cess, `2250` inward reverse-charge GST, `2260` TDS payable                                                                                                                                                 |
| Equity      | `3000` owner capital, `3100` opening balance equity                                                                                                                                                                                                                              |
| Income      | `4000` sales revenue, `4100` sales returns, `4200` discount received                                                                                                                                                                                                             |
| Expenses    | `5000` cost of goods sold, `5100` purchases and service expenses, `5110` inventory adjustments, `5200` operating expenses, `5300` discount allowed, `5400` round-off, `5500` production labor absorbed, `5510` production overhead absorbed, `5520` production rounding variance |

## 2. Posting rules

The write service checks the fiscal-year lock, active accounts, one positive amount on the debit or credit side of each line, and equal debit and credit totals in paise. Source document references and journal operation keys tie entries to posting and reversal events. Corrections retain the original journal and link a reversing entry.

### Sales

- An issued invoice or debit note debits receivables for its grand total, credits revenue and each applicable output GST account, and applies signed document rounding to `5400`. A stock issue debits COGS and credits inventory for the carrying-value decrease.
- A credit note credits receivables and debits sales returns and any reversed tax. If it restores stock, the journal debits inventory and credits COGS for the actual carrying-value increase.
- A cancellation reverses the original, dating the reversal to the original document. Any difference between the reversed inventory amount and actual compensating movement goes between inventory and COGS.
- Quotations, pro formas and local delivery challans issue without journals or stock movements. [Sales service](../src-tauri/src/services/sales.rs)

### Purchases

- A posted bill credits vendor payable. Eligible tax debits the relevant input GST account. Blocked Section 17(5) and other ineligible tax increases the line's cost. Stock-tracked lines use the actual carrying-value increase in inventory. Cost for services or untracked goods debits `5100`.
- The difference between the cost of stock goods and the applied carrying-value change, and applicable bill round-off, post to `5400`. On inward reverse charge, supplier payable excludes self-assessed GST and the tax credits `2250`.
- Purchase returns reverse the purchase legs using the actual stock movement cost change. Cancelling a bill or return offsets any difference from the original inventory amount to round-off. Purchase orders issue without financial or stock postings. [Purchase service](../src-tauri/src/services/purchases.rs)

### Payments and opening balances

- Receipts debit cash or bank and credit accounts receivable. Settlement also debits TDS receivable and discount allowed when present. Outgoing payments debit accounts payable, credit cash or bank, and credit TDS payable and discount received when present.
- Reallocating the same cash changes open-item settlement without changing the control account. Changes to TDS or settlement discount reverse and repost the payment journal. Payment reversal retains the original and links the compensating journal.
- Party openings post to the applicable AR or AP control account against opening balance equity. Party opening edits reverse and repost as needed. Opening stock debits inventory against the same equity account. [Payment service](../src-tauri/src/services/payments.rs) · [Party service](../src-tauri/src/services/parties.rs)

### Stock and production

- A stock adjustment posts the signed carrying-value change to inventory, offset by `5110`. The carrying value uses non-negative on-hand times weighted-average cost, with exact integer arithmetic.
- Production completion debits inventory for finished output and credits inventory for consumed components. Labor and overhead absorption credit `5500` and `5510`. The difference between those credits and the finished output value posts to `5520`. That variance can reflect rounding, weighted-average blending or estimated component cost.
- Cancelling completed production records the actual inventory reversal and uses `5520` for any difference from the original entry. [Inventory service](../src-tauri/src/services/inventory.rs) · [Production service](../src-tauri/src/services/manufacturing.rs)

## 3. Backfill & three reconciliations

Migration `0009` introduced the journal after the local document workflows. Upgrade backfill derives journals from saved documents and stock movement history and checks for an existing entry by source. Keep the old snapshot when verifying a migration. [Accounting tests](../src-tauri/tests/accounting.rs)

1. **Receivables.** AR net debit in `1110` should match the customer subledger. Compare the same cutoff and include customer opening balances, invoices and notes, applied and unallocated receipts, TDS and discounts. Check vendor open items against accounts payable `2110` for purchase and payment flows.
2. **Inventory.** Inventory net debit in `1130` should match summed carrying value from stock movements. The service posts the before/after carrying-value delta, preserving reconciliation after adjustments and reversals. Compare production rounding information separately from inventory value.
3. **GST.** For a matching reporting period, compare forward sales tax to `2210`–`2240` credit movements, inward reverse charge to `2250` credit movements, and eligible purchase ITC to `1210`–`1240` debit movements, net of the applicable notes or returns. Use the working report's classification and date limits when comparing books to portal records. [Reports and dashboard](REPORTS.md#gst-book-totals)
