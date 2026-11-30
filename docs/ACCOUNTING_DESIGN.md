# Accounting Design (Double-Entry Core — Step 12D)

**Date:** 2026-12-01  
**Spec references:** `implementation.md` §4 (_Accounting / Double-entry accounting_) & §5.G (_CA-ready reports_), `docs/SPEC_DRIFT.md`.

---

## 1. Seeded Indian SME Chart of Accounts (`accounts`)

Every system account uses `is_system = 1`, `is_active = 1`, fixed deterministic `id` (`acct-<code>`) and `code` so services and reports resolve accounts reliably without fragile name matching. Users may add or deactivate custom (`is_system = 0`) accounts; system accounts cannot be deactivated or deleted.

| Code   | Account Name                 | Type        | Normal Balance             | Purpose                                                                                    |
| ------ | ---------------------------- | ----------- | -------------------------- | ------------------------------------------------------------------------------------------ |
| `1000` | Cash in Hand                 | `asset`     | Debit                      | Cash receipts and payments (`mode = 'cash'`)                                               |
| `1010` | Bank Account                 | `asset`     | Debit                      | Bank, UPI, cheque, card, and other non-cash payments                                       |
| `1110` | Accounts Receivable          | `asset`     | Debit                      | Customer invoices, debit/credit notes, receipts, customer opening balances                 |
| `1130` | Inventory                    | `asset`     | Debit                      | Stock-tracked goods valued at WAC (`SUM(stock_valuation_paise)`)                           |
| `1210` | Input CGST                   | `asset`     | Debit                      | Recoverable (`eligible`) input CGST                                                        |
| `1220` | Input SGST / UTGST           | `asset`     | Debit                      | Recoverable (`eligible`) input SGST / UTGST                                                |
| `1230` | Input IGST                   | `asset`     | Debit                      | Recoverable (`eligible`) input IGST                                                        |
| `1240` | Input Cess                   | `asset`     | Debit                      | Recoverable (`eligible`) input Cess                                                        |
| `1250` | TDS Receivable               | `asset`     | Debit                      | TDS deducted by customers on sales receipts                                                |
| `2110` | Accounts Payable             | `liability` | Credit                     | Vendor bills, purchase returns, vendor payments, vendor opening balances                   |
| `2210` | Output CGST                  | `liability` | Credit                     | Forward-charge output CGST on sales & notes                                                |
| `2220` | Output SGST / UTGST          | `liability` | Credit                     | Forward-charge output SGST/UTGST on sales & notes                                          |
| `2230` | Output IGST                  | `liability` | Credit                     | Forward-charge output IGST on sales & notes                                                |
| `2240` | Output Cess                  | `liability` | Credit                     | Forward-charge output Cess on sales & notes                                                |
| `2250` | Output GST — RCM Payable     | `liability` | Credit                     | Buyer self-assessed GST liability under Reverse Charge Mechanism (`is_reverse_charge = 1`) |
| `2260` | TDS Payable                  | `liability` | Credit                     | TDS deducted on vendor payments                                                            |
| `3000` | Owner's Capital              | `equity`    | Credit                     | Business capital / equity parent                                                           |
| `3100` | Opening Balance Equity       | `equity`    | Credit                     | Counter-account for opening stock and party opening balances                               |
| `4000` | Sales Revenue                | `income`    | Credit                     | Taxable value on issued sales invoices and debit notes                                     |
| `4100` | Sales Returns                | `income`    | Credit (Contra-Income Dr)  | Taxable value reversed on issued credit notes                                              |
| `4200` | Discount Received            | `income`    | Credit                     | Settlement discounts received on vendor payments                                           |
| `5000` | Cost of Goods Sold (COGS)    | `expense`   | Debit                      | Stock valuation consumed/restored on sales invoices, debit notes, and credit notes         |
| `5100` | Purchases & Service Expenses | `expense`   | Debit                      | Service and untracked (`track_stock = 0`) purchase bill lines                              |
| `5110` | Inventory Adjustments        | `expense`   | Debit                      | Counter-account for manual stock adjustments (`adjustment`)                                |
| `5200` | Operating Expenses           | `expense`   | Debit                      | General operating expense group (parent for custom accounts)                               |
| `5300` | Discount Allowed             | `expense`   | Debit                      | Settlement discounts granted on customer receipts                                          |
| `5400` | Round Off                    | `expense`   | Debit                      | Invoice/bill `round_off_paise` and `<=1` paisa integer WAC truncation on purchases         |
| `5500` | Production Labour Absorbed   | `expense`   | Expense (Cr on absorption) | Absorbs direct labour cost rolled into finished-goods inventory                            |
| `5510` | Production Overhead Absorbed | `expense`   | Expense (Cr on absorption) | Absorbs factory overhead cost rolled into finished-goods inventory                         |
| `5520` | Production Rounding Variance | `expense`   | Debit                      | Absorbs `rounding_remainder_paise` and zero-WAC estimated component cost variance          |

_(Exact 30 seeded system accounts across all 5 types; subledger links via `journal_lines.party_id`.)_

---

## 2. Inspected Code Posting Points & Journal Rules

All document writes happen inside `TransactionBehavior::Immediate` in Rust. Every posting invokes `accounting::post_journal_tx(tx, ...)` inside the **same transaction**, validating FY lock (`financial_years.is_locked = 1`), strict `sum(debit_paise) == sum(credit_paise)`, and `> 0` on exactly one side per line.

### A. Sales (`src-tauri/src/services/sales.rs`)

1. **`issue_sales_invoice` (`doc_type = 'sales_invoice'` or `'debit_note'`)** — lines `1200..1395`:
   - `Dr 1110 Accounts Receivable` (`party_id = invoice.party_id`): `grand_total_paise`
   - `Cr 4000 Sales Revenue`: `total_taxable_paise`
   - `Cr 2210/2220/2230/2240 Output CGST/SGST/IGST/Cess`: respective `total_*_paise` (`> 0`)
   - `5400 Round Off`: `Cr` if `round_off_paise > 0`, `Dr` if `round_off_paise < 0`
   - Inventory/COGS for stock-tracked goods moved by `apply_sales_stock_hook`: compute exact movement valuation drop `cogs_paise = SUM(V_before - V_after)` across `stock_movements` linked to `invoice_id`; if `cogs_paise > 0`, emit `Dr 5000 COGS`, `Cr 1130 Inventory`.
2. **`issue_sales_invoice` (`doc_type = 'credit_note'`)** — lines `1200..1395`:
   - `Dr 4100 Sales Returns`: `total_taxable_paise`
   - `Dr 2210/2220/2230/2240 Output CGST/SGST/IGST/Cess`: respective `total_*_paise` (`> 0`)
   - `Cr 1110 Accounts Receivable` (`party_id = invoice.party_id`): `grand_total_paise`
   - `5400 Round Off`: `Dr` if `round_off_paise > 0`, `Cr` if `round_off_paise < 0`
   - Inventory/COGS restock from `apply_sales_stock_hook`: compute `restock_paise = SUM(V_after - V_before)`; if `restock_paise > 0`, emit `Dr 1130 Inventory`, `Cr 5000 COGS`.
3. **`cancel_sales_invoice`** — lines `1397..1463`:
   - Marks the active journal entry for `(doc_type, invoice_id)` as `status = 'reversed'` and inserts a balancing reversing entry (`source_doc_type = '<doc_type>_cancel'`) with negated lines, adjusted by any actual `V_after - V_before` restock valuation difference if stock cancel WAC differed? **Wait:** Check `sales_invoice_cancel` stock movement (`apply_sales_stock_hook` line 725): returning goods into stock uses `orig_cost`; if current WAC differed and caused `V_after - V_before != orig_cogs`, posting the exact stock movement valuation delta `inv_delta` on cancel and balancing any `1` paisa WAC variance to `5400 Round Off` guarantees **`Inventory GL == stock valuation` remains 0-paisa exact** after cancellation!

### B. Purchases (`src-tauri/src/services/purchases.rs`)

4. **`post_purchase_bill` (`doc_type = 'purchase_bill'`)** — lines `1341..1462`:
   - **Blocked 17(5) & Ineligible ITC rule (per prompt decision):** For lines where `itc_eligibility` is `'blocked_17_5'` or `'ineligible'`, total line tax is **added to the cost of the purchase line** (`effective_cost = taxable_value_paise + total_tax_paise`); no input tax asset is debited for those lines.
   - For lines where `itc_eligibility = 'eligible'`, `effective_cost = taxable_value_paise` and recoverable taxes debit `1210 Input CGST`, `1220 Input SGST`, `1230 Input IGST`, `1240 Input Cess`.
   - Split line cost between:
     - **Stock-tracked goods** (`is_service_snapshot = 0 AND track_stock = 1`): actual stock valuation increase `delta_v = V_after - V_before` debits `1130 Inventory`; any `<=1` paisa integer WAC division truncation `(effective_cost - delta_v)` routes to `5400 Round Off` so `Inventory GL == stock valuation` stays exact.
     - **Services / untracked items**: `effective_cost` debits `5100 Purchases & Service Expenses`.
   - **Credits**:
     - `Cr 2110 Accounts Payable` (`party_id = bill.vendor_id`): `vendor_payable_paise` (`= total_taxable_paise` when `is_reverse_charge = 1`, else `grand_total_paise`).
     - If `is_reverse_charge = 1`: `Cr 2250 Output GST — RCM Payable`: `total_tax_paise` (`cgst + sgst + igst + cess`).
     - If `!is_reverse_charge`: `5400 Round Off` (`Dr` if `round_off_paise > 0`, `Cr` if `round_off_paise < 0`).
5. **`post_purchase_bill` (`doc_type = 'purchase_return'`)** — lines `1341..1462`:
   - Exact inverse of `purchase_bill`: `Dr 2110 Accounts Payable` (`vendor_payable_paise`), `Dr 2250 Output GST — RCM Payable` (if RCM), `Cr 1130 Inventory` (exact `V_before - V_after` reduction), `Cr 5100 Purchases & Service Expenses` (service/untracked lines), `Cr 1210..1240 Input Taxes` (eligible ITC reversed), `5400 Round Off`.
6. **`cancel_purchase_bill`** — lines `1464..1553`:
   - Reverses the posted entry (`status = 'reversed'`) and posts compensating reversal (`source_doc_type = '<doc_type>_cancel'`), syncing `1130 Inventory` to exact `apply_purchase_stock_hook` `V_after - V_before` (with any tiny WAC reversal truncation difference absorbed in `5400 Round Off`).

### C. Payments & Receipts (`src-tauri/src/services/payments.rs`)

7. **`record_payment` (`payment_type = 'receipt'`)** — lines `735..917`:
   - `Dr Cash (1000)` or `Bank (1010)` (by `mode`): `amount_paise`
   - `Dr 1250 TDS Receivable`: `tds_paise` (`> 0`)
   - `Dr 5300 Discount Allowed`: `discount_allowed_paise` (`> 0`)
   - `Cr 1110 Accounts Receivable` (`party_id`): `amount_paise + tds_paise + discount_allowed_paise`
8. **`record_payment` (`payment_type = 'payment'`)** — lines `735..917`:
   - `Dr 2110 Accounts Payable` (`party_id`): `amount_paise + tds_paise + discount_allowed_paise`
   - `Cr Cash (1000)` or `Bank (1010)`: `amount_paise`
   - `Cr 2260 TDS Payable`: `tds_paise` (`> 0`)
   - `Cr 4200 Discount Received`: `discount_allowed_paise` (`> 0`)
9. **`edit_payment_allocations`** — lines `919..1004`:
   - Re-allocating cash across invoices leaves total receivable/payable unchanged. If `tds_paise` or `discount_allowed_paise` changed (`(new_tds, new_disc) != (old_tds, old_disc)`), reverses the prior active journal on that payment and posts an updated replacement journal preserving exact subledger sync.
10. **`reverse_payment`** — lines `1054..1197`:
    - Marks the active entry for `payment_id` as `reversed` and posts a reversing entry linked to `reversal_id` (`source_doc_type = '<payment_type>_reversal'`).

### D. Inventory (`src-tauri/src/services/inventory.rs`)

11. **`set_opening_stock`** — lines `1432..1527`:
    - Using stock movement valuation increase `delta_v = V_after - V_before`: `Dr 1130 Inventory`, `Cr 3100 Opening Balance Equity`.
12. **`create_stock_adjustment`** — lines `1342..1430`:
    - Let `signed_delta = V_after - V_before`:
      - `signed_delta > 0`: `Dr 1130 Inventory`, `Cr 5110 Inventory Adjustments`.
      - `signed_delta < 0`: `Dr 5110 Inventory Adjustments`, `Cr 1130 Inventory`.

### E. Manufacturing (`src-tauri/src/services/manufacturing.rs`)

13. **`complete_production_order_with_hook`** — lines `1662..1936`:
    - Let `fg_delta_v = V_after(fg) - V_before(fg)` (finished goods stock valuation delta from `production_output`).
    - Let `comp_delta_v = SUM(V_before(comp_i) - V_after(comp_i))` (actual inventory valuation removed across `production_consume` movements).
    - **Debits & Credits**:
      - `Dr 1130 Inventory` (`fg_delta_v`) — Finished-goods valuation added.
      - `Cr 1130 Inventory` (`comp_delta_v`) — Component valuation consumed. _(If `fg_delta_v` and `comp_delta_v` both exist, emit one net `Dr`/`Cr` line on `1130`, OR distinct labeled FG debit and Component credit lines; distinct FG Dr and Component Cr lines clearly reflect both legs while net delta on `1130` equals `fg_delta_v - comp_delta_v`!)_
      - `Cr 5500 Production Labour Absorbed` (`labour_cost_paise`, if `> 0`).
      - `Cr 5510 Production Overhead Absorbed` (`overhead_cost_paise`, if `> 0`).
      - `5520 Production Rounding Variance` = `(comp_delta_v + labour_cost_paise + overhead_cost_paise) - fg_delta_v`: `Dr` if positive, `Cr` if negative!
      - _Note:_ When there is no prior FG stock blend and components carry positive WAC without truncation, `comp_delta_v == sum(component_line_cost_paise)` and the `5520` plug equals `production_orders.rounding_remainder_paise` identically. When zero-WAC fallback (`cost_estimated = 1`) occurs, `comp_delta_v = 0` and `5520` absorbs the difference between stock valuation and estimated cost so `Inventory GL == stock valuation` holds at `0` discrepancy!
14. **`cancel_production_order` (`status == 'completed'`)** — lines `1945..2086`:
    - Reverses the completion entry (`status = 'reversed'`) and posts `source_doc_type = 'production_reversal'` syncing `1130 Inventory` to actual reversal movement `V_after - V_before` deltas (with any tiny WAC reversal truncation difference absorbed into `5520 Production Rounding Variance`).

### F. Party Opening Balances (`src-tauri/src/services/parties.rs`)

15. **`create_party`, `update_party`, `commit_parties_csv_import`**:
    - Whenever a party has `opening_balance_paise > 0` (or `update_party` alters `opening_balance_paise` / `opening_balance_type` / `party_type`), posts (or reverses prior + reposts) `source_doc_type = 'party_opening'`, `source_doc_id = party.id` against `3100 Opening Balance Equity`:
      - Customer (or `both` `'dr'`): `Dr 1110 AR` / `Cr 3100` (if `'dr'`), or `Dr 3100` / `Cr 1110` (if `'cr'`).
      - Vendor (or `both` `'cr'`): `Dr 3100` / `Cr 2110 AP` (if `'cr'`), or `Dr 2110 AP` / `Cr 3100` (if `'dr'`).

---

## 3. Backfill & Three Reconciliations

1. **Pre-migration backup & automatic/idempotent backfill**:
   - Migration `0009.sql` creates `accounts`, `journal_entries`, `journal_lines`, seeds the 30 system accounts, and enforces append-only triggers after `db::mod.rs` takes its online pre-migration SQLite backup.
   - `accounting::backfill_journals` scans existing non-cancelled/active `parties` openings, `opening_stock` / `adjustment` stock movements, issued `sales_invoices`, posted `purchase_bills`, posted/reversed `payments`, and completed/cancelled `production_orders` in chronological order, reconstructing exact `V_before`/`V_after` valuation deltas from the sequential `stock_movements` history (`running_stock_thousandths`, `running_wac_paise`) and skipping any doc that already has an entry `(source_doc_type, source_doc_id)` (`idempotency_key`) or a synthetic `0`-amount fixture.
2. **Reconciliation #1 — Receivables vs. Party Outstanding**:
   - `GL Accounts Receivable (1110, Dr - Cr)` == `Customer Opening Balances (net Dr) + SUM(issued invoices + debit notes - credit notes) - SUM(active posted customer receipts amount + tds + disc)` == `Open Invoices Net Outstanding - Unallocated Customer Advances + Customer Opening Balances`.
3. **Reconciliation #2 — Inventory vs. Stock Valuation (including Rounding Remainder)**:
   - `GL Inventory (1130, Dr - Cr)` == `SUM(stock_valuation_paise(current_stock_thou, current_wac_paise))` across active stock-tracked items, while reporting `SUM(production_orders.rounding_remainder_paise)` on active completed orders and `5520 Production Rounding Variance` GL balance.
4. **Reconciliation #3 — GST Output & Input Accounts vs. GST Summary**:
   - `Output CGST/SGST/IGST/Cess (2210..2240, Cr - Dr)` == net forward output tax across issued `sales_invoices` (`+sales_invoice + debit_note - credit_note`).
   - `Output GST — RCM Payable (2250, Cr - Dr)` == net posted RCM purchase tax (`purchase_bill - purchase_return WHERE is_reverse_charge = 1`).
   - `Input CGST/SGST/IGST/Cess (1210..1240, Dr - Cr)` == net posted eligible ITC lines across `purchase_bills` (`purchase_bill - purchase_return` where `itc_eligibility = 'eligible'`). Blocked 17(5) and ineligible ITC are excluded from `1210..1240` because they are capitalised/expensed into the purchase line cost.
