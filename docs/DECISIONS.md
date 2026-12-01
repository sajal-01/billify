# Step 3 foundation decisions

## Scope and placeholders

Backend/IPC foundations and the responsive application shell are implemented.
The greeting demo is removed. There is no billing workflow, accounting, GST,
import/export, or restore UI.
TODO before release: choose the real `productName` (currently `my-app`) and
`identifier` (currently `com.example.billing.todo`) in `tauri.conf.json`. These are
placeholders, not branding. Changing the identifier changes the app-data location;
settle it before storing real data and design a data relocation if needed.

## Dependencies checked 2026-11-30

Dependencies were added using `cargo add`, without downgrading Tauri 2.13.0.
Current additions: rusqlite 0.43.0 (`bundled`, `backup`), rusqlite_migration 2.9.0,
rust_decimal 1.43.0 (`serde-str`, in pure billing-core), uuid 1.29.3 (`v7`, `serde`),
chrono 0.4.45 (`serde`), thiserror 2.0.21, tracing 0.1.44,
tracing-subscriber 0.3.23, tracing-appender 0.2.5, tempfile 3.27.0 and
proptest 1.12.0. Newly added pre-1.0 dependencies are exactly pinned as well.
Existing serde/serde_json remain. Single-instance 2.5.5 is a
desktop-only dependency and plugin; Cargo uses OS target predicates because
Tauri's generated `cfg(desktop)` cannot select Cargo dependencies.

The compatible current Specta family is exactly pinned:
`tauri-specta =2.0.0-rc.29`, `specta =2.0.0-rc.28`, and
`specta-typescript =0.0.15`. Earlier family pins were replaced together during
resolution, not by downgrading existing dependencies. The current family builds
and exports successfully; no ts-rs fallback is necessary. Results use Specta's
Result mode. rc.29 emits `error: e as any` in its generic runtime; the Rust export
helper reproducibly normalizes that single assertion to `error: e as E`. The
custom-runtime hook was investigated but emits an additional unused `any`-typed
contract assertion incompatible with strict project settings. No compiler/lint
rules are relaxed. Generated contracts are emitted at desktop debug startup and by the
Rust export test; Android runtime never attempts host-side source generation.
Do not manually edit `src/types/generated/bindings.ts`.

No npm packages were added; the unused opener package was removed from Rust,
JavaScript and capabilities. Consequently no new npm peer resolution is needed.

## Dialog remains deferred

Investigation: `cargo tree --target all -i gtk-sys`,
`cargo info tauri-plugin-dialog`, `cargo info tauri-plugin-dialog@2`,
`cargo info tauri-plugin-dialog@2.8.4`, `cargo info rfd`,
`cargo info rfd@0.17`, and `cargo info rfd@0.18`.

The exact old default-GTK conflict remains:

- stable `tauri-plugin-dialog 2.8.4 -> rfd 0.17 -> gtk-sys 0.18`;
- `Tauri 2.13 -> gtk/gtk-sys 0.19`.

The two gtk-sys versions claim the same native `links = "gtk-3"`, so Cargo
cannot resolve both. Windows-only `cargo tree -i gtk-sys` showing nothing does
not establish cross-target compatibility; the all-target tree confirms 0.19.0.
The registry's latest plugin is `3.0.0-alpha.4`, an unstable incompatible major;
it is not a suitable Tauri 2 replacement. `rfd 0.18.0` alone being available does
not update stable dialog's `0.17` dependency. No dialog or direct rfd was added.
Revisit when a stable Tauri-2-compatible dialog release uses a compatible GTK
stack, and verify the all-target graph without downgrades before installation.
An alternate portal-only backend needs a separate supported-platform decision,
not an implicit workaround here.

## Database and recovery boundary

One Mutex-protected write connection; no connection pool yet. All production DB
work, including startup/migration/backup, runs in `spawn_blocking`. Startup waits
for readiness before showing usable commands. A future read pool must apply the
same per-connection PRAGMAs and preserve serialized writes/transactions.

Database: OS app-data `billing.sqlite`. Every open sets foreign_keys ON,
journal_mode WAL, busy_timeout 5000 ms, synchronous FULL. Only migration `0001`
exists: app_meta and singleton device_info; UUIDv7 is generated only if missing,
with UTC creation timestamp. `user_version` is migration authority; app_meta
contains the initial schema metadata. Future migrations must update that metadata.

Before applying the pending first migration to an existing database, rusqlite's
online backup writes a UUID-named sibling recovery point. Backup failure aborts
migration; previous backups are never overwritten. No copy of the live file is
used. Tests restore into a temporary location, check integrity/content, migrate
it, and verify device identity survives a current-schema backup. No command
replaces a live database; operational restore/retention UX remains future work.
Pending-version detection compares user_version with the migration list length,
so future entries retain the pre-migration backup gate automatically.

## Money policy

Pure billing-core accepts only ungrouped decimal strings: optional minus, no
plus, whitespace, exponent, empty fraction, leading zeroes or separators.
Any fractional precision is accepted and rounded to integer i64 paise half-up
(ties away from zero); overflow is rejected, negative zero normalizes to zero.
No floating-point arithmetic occurs. Quantity/rate Decimal serde uses strings.
The money primitive is not a tax/line/document rounding policy. IPC will carry
money as decimal strings, never JS numbers or JSON integer paise. No money
commands are exposed in this step. Amount words use Indian lakh/crore grouping;
very large supported values recursively group crore rather than adding new units.

## Step 8 PDF output, GST invoice rules, and export limitation (checked 2026-12-01)

- **PDF generation architecture (`pdfmake` in frontend + authoritative Rust DTOs)**:
  Evaluated frontend `pdfmake` (`0.3.15`) vs Rust PDF crates (`printpdf`/`typst`). Chose **frontend `pdfmake`** with `qrcode` (`1.5.4`) for layout and vector SVG UPI QR rendering, fed exclusively by Rust-authoritative `SalesInvoiceDto` and `BusinessSettingsDto` records.
  - Works uniformly on Windows (WebView2) and Android (WebView) without cross-compiling native C/HarfBuzz/FreeType toolchains or embedding Chromium.
  - Keeps financial arithmetic purely in Rust (`billing-core`): `SalesInvoiceDto` now carries Rust-computed `hsn_summary` (`billing_core::tax::summarize_hsn_rows`), `amount_in_words` (`billing_core::amount_in_words_inr`), and linked original invoice number/date. No float coercion or `Number()`/`parseFloat()` runs on money.
- **Offline Indic fonts (CSP-safe)**:
  Bundled static SIL OFL-1.1 fonts under `src/assets/fonts/` (`NotoSans-Regular.ttf`, `NotoSans-Bold.ttf`, `NotoSans-Italic.ttf`, `NotoSansDevanagari-Regular.ttf`, `NotoSansDevanagari-Bold.ttf`). Zero external CDNs; `default-src 'self'` CSP remains intact. Devanagari text runs are automatically routed to `NotoSansDevanagari` while Latin digits and `₹` render in `NotoSans`.
- **CGST statutory particulars verified (2026-12-01)**:
  Verified against CBIC Central Goods and Services Tax (CGST) Rules, 2017 (source: `cbic.gov.in` / `gstcouncil.gov.in` accessed 2026-12-01):
  - **Rule 46 (Tax Invoice)**: Supplier name, address, GSTIN, consecutive FY-unique serial number, issue date, recipient name/address/GSTIN (or delivery state/code for unregistered), HSN/SAC, item description, quantity & UQC, taxable value after discount, tax rate and CGST/SGST/UTGST/IGST/cess split, place of supply state name/code, delivery address, reverse charge flag, signature block.
  - **Rule 48 (Manner of issuing copies)**: Supports `ORIGINAL FOR RECIPIENT`, `DUPLICATE FOR TRANSPORTER` (or `DUPLICATE FOR SUPPLIER` for service-only invoices), and `TRIPLICATE FOR SUPPLIER`.
  - **Rule 53 (Credit / Debit Notes)**: Prominently titles `CREDIT NOTE` / `DEBIT NOTE` and displays linked original invoice serial number, date, and reason alongside tax values.
  - Templates provided: **A4 Standard GST**, **A5 Compact**, and **Thermal 80 mm Receipt**, plus `CANCELLED` / `DRAFT` watermarks, HSN tax summary, `amount_in_words`, bank details, UPI payment QR (`upi://pay?...`), terms, footer, and logo.
- **Dialog & file-save limitation**:
  Re-verified `cargo tree --target all -i gtk-sys` and `cargo info tauri-plugin-dialog@2` on 2026-12-01: `tauri-plugin-dialog 2.8.4` still depends on `rfd 0.17 -> gtk-sys 0.18`, conflicting with `tauri 2.13.0 -> gtk-sys 0.19`. Therefore no dialog plugin was added. Instead, Billify provides an in-app HTML print preview (`@media print` -> `window.print()`) and `export_sales_invoice_pdf`, a narrow Rust command that validates `%PDF-` magic headers, size bounds, and invoice IDs, derives a sanitized filename server-side, writes to `<app_data_dir>/exports/`, and audits the export.
- **Visual sample PDF**:
  A sample A4 output generated from `buildInvoicePdfDefinition` with bundled Noto Sans / Noto Sans Devanagari fonts and a UPI QR SVG is committed at `docs/samples/sample-tax-invoice-a4.pdf`.

## Step 9 Payments, cheque status, TDS/discount, and ledger policy (2026-12-01)

- **No stored mutable balance columns**: Party closing balances, invoice outstanding dues, unallocated advances, and historical `as_of_date` ageing buckets (`not_due`, `0-30`, `31-60`, `61-90`, `90+`) are computed on demand from source records using `billing_core::ledger` (`validate_payment_allocations`, `compute_ageing_totals`, `compute_party_ledger`). This eliminates stale cache drift and makes backdated ageing/ledger queries exact.
- **Optional cheque status (`pending | cleared | bounced`)**: Cheque receipts default to `cheque_status = 'pending'`. Transitioning `pending -> cleared` updates status without touching amount/date; dishonoured/bounced cheques must go through `reverse_payment(..., mark_cheque_bounced = true)`, which posts a reversing entry and sets `cheque_status = 'bounced'`, restoring invoice dues cleanly.
- **TDS & discount-allowed adjustments**: Stored as `tds_paise` and `discount_allowed_paise` on `payment_allocations` (and summed on `payments`). Cash allocation + TDS + discount-allowed jointly reduce invoice due (`<= invoice_due`), while only cash allocation consumes `payment.amount_paise` (`unallocated = payment.amount_paise - sum(cash)`). Both cash and adjustments credit the party ledger so Closing Balance reconciles identically with Open Invoices Due minus Unallocated Advance.
- **Allocation edits without hard delete**: Editing allocations on an active posted receipt (`edit_payment_allocations`) soft-deactivates prior `payment_allocations` rows (`is_active = 0`), inserts new active rows, and audits the delta; SQL `DELETE` is blocked by triggers.

## Step 10 Purchases, Section 17(5) ITC, Reverse Charge, and Stock Hook (2026-12-01)

- **Section 17(5) & GSTR-3B Table 4 ITC policy (verified 2026-12-01 against CBIC CGST Act Section 17(5) and CBIC Circular No. 170/02/2022-GST)**:
  - `purchase_bill_lines.itc_eligibility` classifies each line into `"eligible"` (GSTR-3B Table 4A), `"blocked_17_5"` (permanently blocked credits under Section 17(5) reported in Table 4B(1)), or `"ineligible"` (Table 4D).
  - Both `"blocked_17_5"` and `"ineligible"` require a non-empty `itc_reason` for audit defensibility, enforced in both `purchaseLineFormSchema` (Zod) and `services::purchases` (Rust).
  - Pure Rust `billing_core::itc::aggregate_purchase_itc` splits line taxes cleanly so `eligible_itc + ineligible_itc + blocked_itc_17_5 == total_tax`.
- **Reverse-charge purchases (`is_reverse_charge = true`)**:
  - Under CGST Section 9(3)/9(4), the registered buyer self-assesses GST on RCM inward supplies even when `supplier_registration_type` is `"unregistered"`.
  - Accordingly, `services::purchases` computes self-assessed CGST+SGST/UTGST or IGST for ITC tracking (`grand_total_paise`), while `vendor_payable_paise` equals `total_taxable_paise` (ex-GST, since tax is remitted directly to the government rather than paid to the supplier).
- **Vendor invoice duplicate protection & purchase returns**:
  - Supplier invoice/debit-note numbers (`vendor_invoice_no`) are validated case-insensitively and enforced unique per `(vendor_id, financial_year_id, doc_type)` for non-cancelled documents via `idx_purchase_bills_vendor_inv_unique`.
  - Purchase returns (`doc_type = 'purchase_return'`) link to an immutable `posted` `purchase_bill` (`linked_bill_id`), cap cumulative return `vendor_payable_paise` against the original bill's `vendor_payable_paise`, and debit the vendor ledger.
- **Deferred Prompt 11 stock integration hook**:
  - `services::purchases::notify_purchase_stock_hook` defines the `PurchaseStockEvent` contract (`BillPosted`, `BillCancelled`, `ReturnPosted`, `ReturnCancelled`) as an explicit no-op until Step 11 implements stock ledger postings.

## Step 11 Inventory, Weighted Average Cost, and Negative Stock Policy (2026-12-01)

- **Quantities & Weighted Average Cost (WAC) arithmetic (`billing_core::stock`)**:
  - Quantities use integer thousandths (`1.000` = `1_000` thousandths, max 3 decimal places); costs and valuations use integer paise (`i64`, `i128` intermediates). No floats or SQL `REAL` are used anywhere.
  - On inward receipt when `current_stock > 0`: `new_wac_paise = (current_stock_thou * current_wac_paise + inward_qty_thou * inward_unit_cost_paise) / (current_stock_thou + inward_qty_thou)` with integer truncation toward zero (max rounding variance: 1 paisa per inward receipt). When `current_stock <= 0` and resulting stock `> 0`, WAC resets cleanly to `inward_unit_cost_paise`.
  - On ordinary outward dispatch (`sales_invoice`, `debit_note`, outward `adjustment`): goods issue at `current_wac_paise` and leave WAC unchanged (resetting to `0` when stock drops to `<= 0`).
  - On purchase receipt reversals (`purchase_bill_cancel`, `purchase_return`): `reverse_weighted_average_cost` removes `reversed_qty_thou * reversed_unit_cost_paise` from inventory value so cancelling a purchase restores prior WAC.
  - Landed purchase cost uses `taxable_value_paise` when `itc_eligibility = 'eligible'` (creditable input GST), and `taxable_value_paise + total_tax_paise` when ITC is `'ineligible'` or `'blocked_17_5'`.
- **Negative stock policy (`block | warn | allow`, default `warn`)**:
  - Stored on `business_profile.negative_stock_policy` and editable from both Inventory and Settings. Defaults to `'warn'` so Indian SME workflows that bill prior to entering opening balances or purchase bills are not blocked by surprise, while `'block'` enforces strict transaction rollback (`INSUFFICIENT_STOCK`) whenever stock would drop below zero.
- **Warehouses & optional batch/serial/expiry scope**:
  - Migration `0007.sql` seeds a single default warehouse (`wh-main` / `MAIN`) while keeping `warehouse_id` FK foreign-keyed on every `stock_movements` row for multi-location readiness.
  - `items` carries `track_batch`, `track_serial`, and `has_expiry` flags, and `stock_movements` records optional `batch_no`, `serial_no`, and `expiry_date` on opening stock and adjustments; per-line batch allocation during sales/purchase entry remains deferred to a future batch-picking pass.

## Step 12 Scope Amendment — Light Manufacturing (BOM and Production Orders) (2026-12-01)

- **Scope amendment reason**: Explicit user scope decision elevating light manufacturing (`# 12: Manufacturing (BOM and production)`) into v1 for Indian SME manufacturers.
- **Amended `implementation.md`**:
  - Resolved Phase 0 Question #4: Manufacturing **YES** (single-level BOM + production orders); Job work **NO**; Consignment **NO**; Negative stock per `business_profile.negative_stock_policy`.
  - Removed manufacturing from baseline exclusions and "Later unless explicitly required", added `Section 5.E2 Manufacturing (v1, light)`, and kept job-work challans under Section 5.C explicitly marked as **documented future work** (requiring dedicated movement types and GST Section 143 / ITC-04 compliance workflows outside v1 scope).
- **Documented rounding remainder rule for finished-goods unit cost**:
  - Total finished-goods value is `total_cost_paise = sum(component_line_cost_paise) + labour_cost_paise + overhead_cost_paise`.
  - Per-unit finished-goods cost is `unit_cost_paise = round_half_up((total_cost_paise * 1000) / produced_qty_thou)` (integer paise).
  - Because inventory valuation is `(produced_qty_thou * unit_cost_paise) / 1000`, any per-unit integer rounding difference (`rounding_remainder_paise = total_cost_paise - stock_valuation_paise(produced_qty_thou, unit_cost_paise)`) is explicitly bounded and reconcilable (`|remainder| <= produced_qty / 2` paise, typically `<= 1` paisa for whole units).
- **Implemented architecture (migrations, domain, services, UI)**:
  - **Step 0 inventory batch adapter**: Added `inventory::post_stock_movements` inside `src-tauri/src/services/inventory.rs` so completion and cancellation run inside one atomic SQLite `Immediate` transaction while respecting `negative_stock_policy` (`block`/`warn`/`allow`), financial-year locks, and `stock_movements` append-only ledger invariants.
  - **Migration `0008.sql`**: Safely rebuilds `document_series` (`'production'` + `'PROD'` backfill) and `stock_movements` (`'production_consume'`, `'production_output'`, `'production_reversal'`), adds `boms`, `bom_components`, `production_orders`, `production_order_components` with immutability and self-reference prevention triggers, and enforces `PRAGMA foreign_key_check` in `db/mod.rs`.
  - **Pure domain math & UI**: `billing_core::manufacturing` computes integer-thousandths scrap consumption, cost rollup (`WAC -> purchase_price_paise` fallback with `cost_estimated`, blocking `ZERO_COMPONENT_COST`), and remainder reconciliation; the `Production` workspace (`/production`) provides BOM version editing, production feasibility calculator, production order lifecycle (`Start` / `Complete` / `Cancel`), shortage confirmation dialog under `'warn'` policy, and movement breakdown.

## Step 12C Spec Sync — `implementation.md` Realignment & Milestone Tagging (2026-12-01)

- **Scope & audit (`docs/SPEC_DRIFT.md`)**: Audited `implementation.md` against the codebase through migration `0008.sql`, `package.json`, `Cargo.toml` manifests, `tauri.conf.json`, and `docs/DATA_MODEL.md`. Documented internal contradictions (historical starter snapshot vs. live repo, _"not currently installed"_ dependency table, _"basic stock ledger"_ vs. full multi-batch allocation, job-work exclusion vs. §5.C challans, and _"day one"_ CoA vs. non-GL operational slices) and mapped the exact footprint of `items.track_batch`/`track_serial`/`has_expiry` and `stock_movements.batch_no`/`serial_no`/`expiry_date`.
- **Changes applied to `implementation.md` (history preserved)**:
  - Marked `§1` explicitly as a superseded historical starter snapshot without deleting text.
  - Updated `§3` from _"Proposed additions — not currently installed"_ to live repository dependency status and versions (`React Router`, `RHF+Zod`, `TanStack Query/Table`, `Tailwind CSS` + `shadcn`/`Radix`/`Base UI`/`cmdk`, `rusqlite`, `rust_decimal`, `uuid` v7, `chrono`, `thiserror`, `pdfmake`, `qrcode`, `Vitest` + `Testing Library`, Cargo/proptest suites), plus `crates/billing-core` layout.
  - Tagged every `PARTIAL` and `NOT BUILT` item across `§2`, `§4`, `§5`, `§6`, `§7`, `§8`, `§9`, and `§10` with explicit status (`[IMPLEMENTED]`, `[PARTIAL]`, `[NOT BUILT]`, `[DEFERRED]`) and milestone (`v1`, `v1 (planned in prompts 13-18)`, `v1.1`, or `later`):
    - **Manufacturing**: `v1` is light single-level BOM + production orders only (`[IMPLEMENTED — v1]`); job work, sub-assemblies, by-products, and consignment are `[DEFERRED — later]`.
    - **Batch/serial/expiry**: per-item flags and optional opening/adjustment movement metadata are `[IMPLEMENTED — v1]`; full batch management (batch master, batch prices, stock reservations, multi-batch invoice picking, expiry alerts, batch availability reports) is `[DEFERRED — later]`.
    - **Double-entry accounting**: kept in `v1` (`[NOT BUILT — v1 (planned in prompts 13-18)]`), to be added alongside GL postings across sales, purchases, payments, expenses, manufacturing absorption, trial balance, and P&L.
- **Open items for user / upcoming prompts (13–18 & v1.1)**:
  1. **Connected documents (`§5.C`/`§5.D`) vs. `v1.1`**: Tagged Quotations/Proforma/Sales Orders/Delivery Challans/Purchase Orders/GRNs and partial fulfilment as `v1 (planned in prompts 13-18)` per `§2`/`§10`; confirm if any connected documents should slide to `v1.1` to keep prompts 13–18 focused on accounting, expenses, `/reports`, user backup/restore UI, and manual sharing.
  2. **E-way bill (`§5.I`) vs. IRP e-invoicing & Android verification**: Tagged provider-dependent E-way bill, IRP e-invoicing (applicability gate), GSTR-2B reconciliation, and OS-native sharing / Android verification as `v1.1` (while `v1` closes with desktop Windows installer smoke checks and local `/reports` + accounting + backup UI). Confirm if E-way bill offline JSON drafting or Android parity belongs inside prompts 13–18 instead.
  3. **Accounting integration details**: When building CoA/journals (`v1`), confirm exact default accounts for manufacturing labour/overhead absorption and per-unit `rounding_remainder_paise`, and confirm whether `parties` opening balances migrate solely via balanced CoA opening journal import.

## Step 12D — Double-Entry Accounting & Read-Only Financial Statements (2026-12-01)

- **Scope & design (`docs/ACCOUNTING_DESIGN.md`)**: Elevated double-entry Chart of Accounts (`accounts`), append-only `journal_entries` & `journal_lines` (`0009.sql`), transactional posting hooks across all operational services, automatic/idempotent historical backfill, and read-only Accounting Reports (`/reports`) into `v1`.
- **Key policy & reconciliation decisions**:
  1. **Blocked 17(5) & Ineligible ITC treatment**: Non-creditable purchase tax is added directly into the purchase line cost (`Inventory` for stock-tracked goods, `Purchases & Service Expenses` for services/untracked items), matching landed-cost WAC valuation in `purchases.rs` / `inventory.rs`. Recoverable (`eligible`) ITC debits `1210..1240 Input CGST/SGST/IGST/Cess`.
  2. **RCM Purchase liability**: Reverse-charge purchases (`is_reverse_charge = 1`) credit `2250 Output GST - RCM Payable` rather than `2210..2240`, keeping forward sales output tax accounts aligned with outward GST summaries while exposing RCM liability distinctly for GSTR-3B.
  3. **Stock valuation & production rounding remainder sync**: Stock-affecting journals (`opening_stock`, `adjustment`, `sales`, `purchases`, `production`, and cancellations) post `Inventory (1130)` using the exact movement valuation delta `V_after - V_before` derived from persisted `stock_movements`. On production completion, `labour_cost_paise` and `overhead_cost_paise` credit `5500`/`5510` absorption accounts and the integer unit-cost remainder + fallback valuation difference routes to `5520 Production Rounding Variance` (and `<= 1` paisa purchase WAC truncation routes to `5400 Round Off`), keeping `Inventory GL == stock valuation` at `0.00` discrepancy.
  4. **Party opening balances & payment allocation edits**: `parties.opening_balance_paise` posts/syncs `party_opening` against `3100 Opening Balance Equity`. Editing payment allocations (`edit_payment_allocations`) reverses and reposts the payment's active journal only if `tds_paise` or `discount_allowed_paise` changed.
  5. **UI scope**: `/reports` hosts read-only `Trial Balance`, `Account Ledger`, `Day Book`, `Profit & Loss & Balance Sheet`, three-way `Reconciliation` audit cards, and `Chart of Accounts` (with custom account creation & deactivation). Manual free-form journal voucher entry remains excluded per `implementation.md` & Step 12D prompt.

  ## Step 14 scope amendment — data safety (2026-12-01)

  Step 14 explicitly brings optional password protection for manual backup files into v1, replacing its previous deferral. Operational backups, restore and complete portable exports are approved now to make upgrades and disaster recovery testable. Live database encryption, background work while the app is closed, and multi-device synchronization are not in scope.

## Step 15 scope amendment — e-invoicing and e-way bills (2026-12-01)

Step 15 moves verified offline JSON export into v1 so operators can upload issued-invoice data manually without provider credentials. Direct GSP/IRP calls are design-only. Registration, cancellation and live transport updates remain deferred; future credentials must stay in the OS credential store.
