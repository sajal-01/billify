# Billing Software — Implementation Roadmap

## 1. Starter assessment *(Historical baseline — superseded by repo build through migration `0008.sql`)*

> **Status (`2026-12-01` spec sync):** This section preserves the initial starter-template audit for historical traceability. All rows below regarding missing database, routing, CSP, test scripts, and demo `greet` placeholder are now **`[CONTRADICTED]`** by the active codebase (`src/app/router/routes.tsx`, `src-tauri/tauri.conf.json`, `package.json`, migrations `0001.sql`–`0008.sql`). See `docs/SPEC_DRIFT.md`.

This roadmap is based on inspection of the starter's application code, manifests, TypeScript/Vite configuration, Tauri configuration, and capability file. Versions below are declared dependency ranges, not a claim about exact installed versions.

| Layer | Present in the project | Implication |
| --- | --- | --- |
| UI | React `^19.1.0`, React DOM, TypeScript `~6.0.3` | Keep the existing typed React frontend. |
| Build | Vite `^8.0.16`, React plugin `^6.0.2` | Keep Vite; verify Node/toolchain compatibility before adding packages. |
| Native runtime | Tauri 2, Rust edition 2024 | Use Rust commands for local persistence, business rules, and OS integration. |
| Native libraries | Serde, serde_json, Tauri opener | Serialization and opening links exist; database, PDF, and integrations do not. |
| Styling | Plain CSS in `src/App.css` | No design system or component library is installed. |
| Application | `src/App.tsx` calls a demo `greet` command in `src-tauri/src/lib.rs` | This is a template, not an existing billing implementation. |
| Configuration | Placeholder app identity, 800×600 window, `csp: null` | Branding, responsive layout, and security hardening are required. |
| Platforms | Desktop and Android commands documented in `README.md` | Android is an option, not verified feature parity or readiness. |
| Quality tooling | Frontend build script; no test/lint scripts declared | Add automated tests and CI from the beginning. |

No database, accounting engine, inventory system, navigation, report generator, or sharing workflow is implemented in the inspected source. This planning pass does not establish that desktop or Android builds currently pass.

## 2. Recommended product scope

### Initial assumptions — confirm before implementation

- Windows desktop first; local-first operation with one active operator per business database.
- One business/GST registration per database initially. Include business and financial-year scope in records so future expansion does not require rewriting identifiers.
- INR and Indian GST first; financial year normally April–March, with configurable accounting periods.
- Trading and service billing, purchases, expenses, stock management, and light single-level manufacturing (BOM and production orders; no job work or consignment).
- Internet is unnecessary for ordinary document creation, stock, ledgers, reports, and PDF generation.
- Internet is required for government/provider submission, live verification, and external message delivery.
- Local financial statements support bookkeeping and CA review; they are not a substitute for statutory review or certification.

### Decisions to resolve in Phase 0

1. Windows only at launch, or Android too? If Android is mandatory, validate storage, PDF rendering, printing, and attachment sharing on both platforms immediately.
2. Regular GST, composition, unregistered, or multiple supported business categories? Are exports, SEZ supplies, reverse charge, cess, and e-invoicing required at launch?
3. Number of companies, GST registrations, warehouses, operators, and expected invoices/items per year.
4. Is manufacturing, job work, consignment, or negative stock required? **Resolved (2026-12-01):** Manufacturing: **YES** (single-level BOM and production orders). Job work: **NO** (future work). Consignment: **NO**. Negative stock: per `business_profile.negative_stock_policy` (`block` | `warn` | `allow`, default `warn`).
5. Required invoice paper sizes, languages, thermal printers, branding, and existing sample invoices.
6. Required imports from Excel or existing software, opening balances, and historical data depth.
7. **Resolved (2026-12-01, step 15):** e-invoicing and e-way bill are offline JSON export only; direct GSP/IRP calls are design-only. Provider choice, credentials, onboarding and budget are deferred until direct integration is approved.
8. Whether sharing means user-confirmed sharing or automatic sending with delivery tracking.
9. Inventory valuation method and accounting policies, agreed with the CA.
10. Backup protection and recovery? **Resolved (2026-12-01, step 14):** verified manual and rolling SQLite backups, optional password encryption on manual backups, complete data exports, and validated atomic restore. Live database encryption remains deferred.

### Delivery boundaries

- **Operational MVP:**
  - `[IMPLEMENTED — v1]` setup, parties/items, GST/non-GST sales, vendor bills & purchase returns, append-only stock ledger (basic stock + negative-stock policy), light single-level manufacturing (BOM and production orders), receipts/payments, party ledgers & outstanding ageing balances, local offline PDFs (`pdfmake` + UPI QR).
  - `[NOT BUILT — v1 (planned in prompts 13-18)]` expenses, double-entry accounting (CoA, journals, opening balance import), manual WhatsApp/email sharing actions. User-triggered backup/restore and portable export are `[IMPLEMENTED — v1]` (step 14).
- **Complete requested v1:**
  - `[IMPLEMENTED — v1]` credit/debit notes.
  - `[NOT BUILT — v1 (planned in prompts 13-18)]` linked sales/purchase documents (quotations, proforma, sales orders, delivery challans, purchase orders, GRNs) and partial fulfilment, complete CA/GST reports (day book, trial balance, P&L, GSTR-1/3B summaries, standalone HSN summary, exports), and validated sharing workflows.
  - `[IMPLEMENTED — step 15]` Offline e-invoice and e-way bill JSON export for manual NIC portal upload, limited to the formats and issued invoices described in [EINVOICE](docs/EINVOICE.md). Standalone Android parity verification remains deferred.
- **Later (`[DEFERRED — later]` unless explicitly required):** multi-device synchronization, concurrent multi-user access, full batch management (batch master, batch-specific prices, stock reservations, multi-batch invoice allocation, expiry alerts, batch availability reports), multi-location warehouse transfers, item-specific unit conversion tables, sub-assembly/by-product/multi-level manufacturing, job work, consignment, payroll, bank feeds, full statutory return filing, and automated WhatsApp/email delivery.
- An offline export is not registration or movement authorization. If legally required for a business, completing the official portal workflow remains a release prerequisite.

## 3. Architecture and technology choices

### Keep the existing core stack

Use React for interaction and Rust as the authoritative domain layer. Do not implement financial rules independently in both languages. React should request calculation previews from the same Rust engine used during final posting.

```text
React screens and forms
        |
Typed Tauri command boundary
        |
Rust application services
        |
GST / documents / accounting / inventory domain logic
        |
SQLite repositories and migrations

Separate adapters: PDF, filesystem, backup, sharing, GST providers
```

### Library & platform status (synced `2026-12-01` — originally *"Proposed additions — not currently installed"*)

| Concern | Recommendation / Installed Library | Status | Notes & Evidence |
| --- | --- | --- | --- |
| Navigation | React Router (`"react-router": "^8.5.3"`) | `[IMPLEMENTED — v1]` | Clear feature routes and document detail navigation (`src/app/router/routes.tsx`). |
| Forms | React Hook Form + Zod (`"react-hook-form": "^7.92.0"`, `"zod": "^4.6.7"`, `"@hookform/resolvers": "^7.0.10"`) | `[IMPLEMENTED — v1]` | Large invoice forms, typed validation, useful field errors. Rust revalidates every command. |
| Data fetching & UI state | TanStack Query (`"@tanstack/react-query": "^5.108.4"`) + Zustand (`"zustand": "^5.1.0"`) | `[IMPLEMENTED — v1]` | Cache invalidation and loading/error handling over Tauri commands; Zustand holds ephemeral UI state only. |
| Tables | TanStack Table (`"@tanstack/react-table": "^9.3.1"`, `"@tanstack/react-virtual": "^3.14.31"`) | `[IMPLEMENTED — v1]` | Sorting, filtering, pagination, and keyboard-friendly record views. |
| UI | Tailwind CSS 4 (`"^4.3.5"`), `shadcn` (`"^4.23.1"`), `@base-ui/react` (`"^1.9.0"`), `radix-ui` (`"^1.8.1"`), `cmdk` (`"^1.1.1"`), `lucide-react` (`"^1.84.0"`) | `[IMPLEMENTED — v1]` | Accessible primitives with CSS custom-property tokens (`src/styles/`). |
| Database | SQLite via Rust `rusqlite` (`"=0.43.0"`, bundled + backup) + `rusqlite_migration` (`"2.9.0"`) | `[IMPLEMENTED — v1]` | Local relational storage (`0001.sql`–`0008.sql`), explicit `Immediate` transactions, migrations, pre-migration backup. No frontend SQL access. |
| Numbers | `billing-core` integer paise (`i64`/`i128`) + Rust `rust_decimal` (`"1.43.0"`) | `[IMPLEMENTED — v1]` | Exact financial arithmetic; decimal values serialize as strings across IPC; `tauri-specta` (`"=2.0.0-rc.29"`) generates `bindings.ts`. |
| IDs/dates/errors | `uuid` (`"1.29.3"`, `v7`), `chrono` (`"=0.4.45"`), `thiserror` (`"2.0.21"`) | `[IMPLEMENTED — v1]` | Stable UUIDv7 internal identities independent of invoice numbers and structured `AppError` types. |
| PDF | Local `pdfmake` (`"^0.3.15"`) + bundled Noto Sans / Devanagari fonts | `[IMPLEMENTED — v1]` | Multipage A4/A5/thermal tables and embedded offline fonts rendered from authoritative document snapshots (`src/features/sales/pdf/`). |
| QR | Local `qrcode` (`"^1.5.4"`) library | `[IMPLEMENTED — v1]` | Encodes validated UPI payment URIs offline without remote QR services. |
| Native access | Narrow Rust commands (`pdf_export.rs`); Tauri dialog/opener plugins if needed | `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` | App-controlled `<app_data_dir>/exports/` PDF export `[IMPLEMENTED]`; Rust-only `tauri-plugin-dialog` backup/restore pickers `[IMPLEMENTED — v1]`; no opener needed (`capabilities/default.json` has `permissions: []`). |
| Tests | Rust unit/integration/proptest tests, Vitest (`"^5.1.2"`) + Testing Library (`"^16.3.3"`), native smoke tests | `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` | Rust (`billing-core` + `src-tauri/tests/*.rs`) and Vitest suites `[IMPLEMENTED]`; native installed-app Windows smoke tests `[NOT BUILT — v1 (planned in prompts 13-18)]`. |

Check current package compatibility and maintenance before installing. Avoid adding a web server, cloud backend, ORM, or broad global state library until there is a concrete requirement.

### Suggested organization

```text
src/
  app/                 routing, providers, layout
  components/          shared accessible UI
  features/
    setup/ parties/ catalog/ sales/ purchases/
    inventory/ production/ payments/ reports/ (placeholder) settings/
  lib/                 typed invoke wrappers, formatting, PDF rendering
  types/               generated tauri-specta command contracts
src-tauri/
  crates/billing-core/ GST, money, ITC, ledger, stock, manufacturing pure logic
  src/
    commands/          thin IPC handlers
    services/          transactional workflows
    db/                connection management, online backup, migrations (0001..0008)
    integrations/      [NOT BUILT — v1.1] GST provider, sharing adapters
    lib.rs
src-tauri/tests/       integration tests and fixtures
```

Keep IPC handlers thin, reject invalid input in Rust, use parameterized SQL, and avoid exposing arbitrary paths or arbitrary SQL commands to the frontend. Perform blocking database/file work away from the UI thread.

## 4. Foundations that must precede feature screens

### Database and historical integrity

Use SQLite foreign keys, versioned migrations, indexes, an explicit busy timeout, and a controlled write path. WAL mode is useful, but backup must use a consistent SQLite backup mechanism rather than copying a live database file without its associated state.

| Area | Main records | Status & Milestone |
| --- | --- | --- |
| Business | Business profile, GST registration, addresses, financial years, settings, bank/UPI details, document series | `[IMPLEMENTED — v1]` |
| Masters | Parties, party addresses, items/services, HSN/SAC, effective-dated tax rates, units, item-specific conversions, warehouses | `[PARTIAL — v1 / DEFERRED — later]` (Core masters + single `wh-main` `[IMPLEMENTED — v1]`; multi-warehouse & item-specific unit conversions `[DEFERRED — later]`) |
| Documents | Headers, lines, tax components, line-level links, immutable posted snapshots, attachments | `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` (Sales/Purchase headers, lines, tax/ITC, snapshots `[IMPLEMENTED — v1]`; quote/SO/challan/PO links & attachments `[NOT BUILT — v1 (planned in prompts 13-18)]`) |
| Inventory | Batches, batch prices, reservations, stock movements, valuation layers, opening stock | `[PARTIAL — v1 / DEFERRED — later]` (`stock_movements`, WAC valuation, opening stock, tracking flags `[IMPLEMENTED — v1]`; batch master, batch prices, reservations, valuation layers `[DEFERRED — later]`) |
| Accounting | Accounts, journal headers/lines, receipts/payments, allocations, opening balances | `[IMPLEMENTED — v1]` (`accounts`, `journal_entries`, `journal_lines`, CoA opening balances, receipts/payments, and allocations in `0005.sql` & `0009.sql`; general balanced CSV opening-balance import `[NOT BUILT — v1 (planned in prompts 13-18)]`) |
| Compliance | GST classification, ITC assessments/adjustments, return-period snapshots, provider requests/statuses | `[PARTIAL — v1 / v1.1]` (GST classification & Section 17(5) ITC `[IMPLEMENTED — v1]`; return snapshots `[NOT BUILT — v1 (planned in prompts 13-18)]`, provider jobs/statuses `[NOT BUILT — v1.1]`) |
| Operations | Audit events, schema version, backups, integration outbox | `[PARTIAL — v1 / v1.1]` (Audit log, schema version, pre-migration online backup `[IMPLEMENTED — v1]`; user backup/restore UI `[IMPLEMENTED — v1]`, integration outbox `[NOT BUILT — v1.1]`) |

- Store totals in integer paise where appropriate; use fixed-scale decimal strings or scaled integers for quantities, rates, and intermediate calculations. Never use binary floating point for money or SQL `REAL` for authoritative values.
- Define rounding precision and order: line discount, taxable value, tax components, document charges, total, and explicit round-off account. Test with CA-approved examples.
- Snapshot party GSTIN/address, item description, HSN/SAC, unit conversion, price, tax rate, and branding/template version at posting. Editing a master must not rewrite old invoices.
- Allocate unique document numbers atomically by business, financial year, document type, and series. Preserve cancelled numbers and enforce applicable numbering constraints.
- Keep document lifecycle, fulfilment, settlement, and government submission statuses separate. For example, a posted invoice can be partially paid and awaiting provider submission.
- Drafts are editable; posted documents are immutable. Corrections use governed cancellation/reversal or credit/debit notes, with reason and audit history. Do not delete posted records.
- Posting must atomically write the document, journal (`[IMPLEMENTED — v1]` via `accounting::post_journal_tx`), stock movements, allocations where applicable, and audit event. Idempotency keys prevent repeated clicks from duplicating transactions.
- `[NOT BUILT — v1.1]` Government API calls cannot share a SQLite transaction. Persist a submission job first, then use a recoverable state machine with retry and status reconciliation.

### Double-entry accounting (`[IMPLEMENTED — v1]` via `0009.sql` and `accounting.rs`)

Party totals alone are insufficient for credible P&L and GST reporting. Seeded 30-account Indian SME Chart of Accounts (`accounts`): receivables, payables, cash/bank, sales, stock, cost of goods sold, expenses, input/output GST (including RCM), TDS, round-off, production absorption/variance, equity, and opening balance equity, plus custom accounts.

Typical regular taxable sale: debit receivables, credit revenue and output GST; separately debit cost of goods sold and credit inventory when goods leave stock. Receipt: debit cash/bank and credit receivables. Purchase: debit inventory/expense and eligible input GST, credit payables (blocked 17(5) and ineligible ITC add directly to the purchase line cost).

Every posted journal balances (`sum(debit_paise) == sum(credit_paise)`), verified inside the SQLite transaction. Reconcile party subledgers to control accounts and inventory valuation to the inventory account (`[IMPLEMENTED — v1]`). Balanced multi-account equity/asset opening balance CSV import remains `[NOT BUILT — v1 (planned in prompts 13-18)]`.

### GST policy engine

- `[IMPLEMENTED — v1]` Model supplier location, place of supply, recipient registration, goods/services classification, transaction category, and registration type explicitly.
- `[IMPLEMENTED — v1]` Ordinary intra-state supplies generally use CGST + SGST, or UTGST where applicable; inter-state supplies generally use IGST. Do not derive this solely from shipping address or the customer's GSTIN prefix.
- `[IMPLEMENTED — v1]` Keep taxable, exempt, nil-rated, zero-rated, and non-GST supplies distinct. Support appropriate tax invoice, bill of supply, and non-GST invoice behavior; do not simply hide GST columns.
- `[IMPLEMENTED — v1]` Require HSN/SAC on taxable catalog records as the requested product policy, and validate invoice disclosures/code precision against applicable rules. Do not claim a single universal legal digit requirement.
- `[IMPLEMENTED — v1]` Support tax-inclusive/exclusive rates, discounts, charges, mixed tax rates, and effective-dated rates. Specify allocation of document-level discounts/charges.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Track reverse charge, cess, export/SEZ treatment (`[IMPLEMENTED — v1]`), service advances (`[NOT BUILT — v1 (planned in prompts 13-18)]`), and relevant adjustments explicitly if included. Block unsupported cases rather than silently calculating ordinary GST.
- `[PARTIAL — v1 / v1.1]` ITC is not just a checkbox. Track eligible/ineligible/pending assessment, reason, tax component (`[IMPLEMENTED — v1]` for Section 17(5)/eligible/ineligible), claim period, reversal/reclaim, and reconciliation status (`[NOT BUILT — v1 (planned in prompts 13-18) / v1.1]`). Item eligibility alone does not establish legal entitlement.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Confirm all rules, applicability thresholds, schemas, and report mappings against current CBIC/GST/e-way bill documentation and CA review before release. This plan does not assert current legal thresholds or certify compliance.

## 5. Feature implementation plan

### A. Business setup, parties, and catalog

- Setup wizard (`[IMPLEMENTED — v1]` except opening balances `[NOT BUILT — v1 (planned in prompts 13-18)]`): registration category, GSTIN where applicable, legal/trade name, state, addresses, financial year, bank/UPI details, invoice series, logo, terms, and opening balances.
- Parties (`[IMPLEMENTED — v1]` except opening balances `[NOT BUILT — v1 (planned in prompts 13-18)]`): can be customers, vendors, or both; store multiple addresses, GSTIN, contact details, credit terms, and opening receivable/payable balances.
- `[IMPLEMENTED — v1]` Validate GSTIN format/checksum locally. `[NOT BUILT — later]` Live registration verification is a separate provider-dependent capability.
- Items/services (`[IMPLEMENTED — v1]` for core catalog & `track_batch`/`track_serial`/`has_expiry` flags in Inventory; `[DEFERRED — later]` multi-unit billing conversions): HSN/SAC, tax classification, base unit, allowed billing units, conversion factors (`[DEFERRED — later]`), purchase/sale price, stock-tracked flag, and batch flag.
- `[DEFERRED — later]` Unit conversion is item-specific. Do not assume a universal kg-to-pieces conversion. Decide whether variable-weight/dual-unit stock is needed.
- `[IMPLEMENTED — v1]` CSV import should preview, validate, report row errors, and commit atomically or in explicitly reported batches.

### B. GST and non-GST invoicing

- Searchable, keyboard-friendly line editor (`[IMPLEMENTED — v1]`; line `batch` selector `[DEFERRED — later]`) with quantity, unit, batch, price, discount, tax, and stock availability.
- `[IMPLEMENTED — v1]` Billing/shipping address, place of supply, due date, references, notes, freight/charges, and payment terms.
- `[IMPLEMENTED — v1]` Server-authoritative preview, draft autosave, validation summary, final posting, print/download, and payment capture.
- `[IMPLEMENTED — v1]` Branded invoice with required disclosures, HSN/SAC, component-wise tax totals, bank details, signature area, and embedded UPI QR.
- `[IMPLEMENTED — v1]` UPI QR uses a validated payee VPA, payee name, INR amount, and reference. A QR scan or opening a payment app is **not** proof of payment; record a receipt only after confirmation/reconciliation.
- `[NOT BUILT — v1.1]` Payment QR, e-invoice signed QR, and any mandated B2C dynamic QR requirements are separate concepts.

### C. Connected sales documents

Typical flow, allowing direct invoicing and branch paths:

```text
Quotation -> Sales Order -> Delivery Challan -> Sales Invoice   [NOT BUILT — v1 (planned in prompts 13-18)]
     \             \
      -> Proforma Invoice -> Sales Invoice                    [NOT BUILT — v1 (planned in prompts 13-18)]
Sales Invoice -> Credit Note / Debit Note                     [IMPLEMENTED — v1]
Eligible movement document -> e-way bill workflow             [NOT BUILT — v1.1]
```

- `[NOT BUILT — v1 (planned in prompts 13-18)]` Conversion creates a linked target draft, not an automatic legally posted document.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Keep source/target line links and converted quantities; support partial conversion, multiple challans per order, and consolidated invoices where allowed.
- `[NOT BUILT — v1 (planned in prompts 13-18) / DEFERRED — later for reservations]` Quotation/proforma do not post revenue, tax, or stock. Sales orders may reserve stock (`[DEFERRED — later]`), but reservations are not stock movements.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` A goods-dispatch challan may reduce physical stock before invoicing. An invoice linked to that dispatch must not decrement stock again. Define stock/COGS timing with the CA.
- `[DEFERRED — later]` Non-sale challans, such as job work or transfers, need their own movement purpose and accounting treatment; do not treat every challan as a sale. *(Job-work flags and challans remain documented future work (`later`) beyond v1 light manufacturing.)*
- `[IMPLEMENTED — v1]` Credit/debit notes distinguish commercial adjustments from GST adjustments. Credit notes restock only when goods are actually returned and accepted. Never assume every credit note is a physical return.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Recheck fulfilment quantities inside posting transactions to prevent over-conversion and duplicate fulfilment.

### D. Purchases and expenses

- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Purchase order -> goods receipt -> vendor bill (`[NOT BUILT — v1 (planned in prompts 13-18)]`), with direct vendor bills supported for simpler workflows (`[IMPLEMENTED — v1]`).
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Goods receipt and subsequent billing must not duplicate stock. Add receipt/bill matching and accrued-receipt accounting if receiving before billing is enabled.
- `[IMPLEMENTED — v1]` Capture vendor invoice number/date, GSTIN, line-level tax and ITC assessment, due dates, and payment allocations; warn about duplicate vendor invoices.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Factory/admin expense categories, receipt attachments, cash/bank purchases, and taxable/non-taxable expenses.
- `[IMPLEMENTED — v1]` Purchase returns and supplier adjustments reverse appropriate inventory, payable, and input-tax effects. Supplier-issued GST notes and buyer commercial notes must not be conflated.
- `[PARTIAL — v1 / v1.1]` Report booked input tax separately from claimable/claimed ITC (`[IMPLEMENTED — v1]` via Section 17(5) classification); add GSTR-2B reconciliation (`[NOT BUILT — v1.1]`) before claiming automated compliance readiness.

### E. Inventory, units, and batches

- `[PARTIAL — v1]` Maintain an append-only stock movement ledger by item, location (`wh-main` default warehouse `[IMPLEMENTED]`; multi-location `[DEFERRED — later]`), optional batch/serial/expiry metadata (`[IMPLEMENTED]` on opening stock & adjustments; `[DEFERRED — later]` on sales/purchases/manufacturing), date, source document, and base-unit quantity.
- `[PARTIAL — v1 / DEFERRED — later]` Support opening stock, receipts, dispatches, accepted returns, adjustments (`[IMPLEMENTED — v1]`), and transfers if multiple locations are enabled (`[DEFERRED — later]`).
- `[DEFERRED — later]` Batch fields (`items.track_batch`/`track_serial`/`has_expiry` flags & opening/adjustment `batch_no`/`serial_no`/`expiry_date` metadata exist in `0007.sql`, while full batch management is deferred to `later`): batch number, receipt/manufacture/expiry dates where relevant, cost, sale price, and available quantity. One invoice line can allocate several batches internally.
- `[DEFERRED — later]` Batch-specific price defaults can be overridden only through an explicit, audited policy. Discounts and tax apply to the actual billed price.
- `[IMPLEMENTED — v1]` Choose FIFO or weighted-average valuation with the CA (Billify implements WAC in `billing-core::stock`); do not conflate stock picking method, sale pricing, and valuation method.
- `[PARTIAL — v1 / DEFERRED — later]` Define negative-stock policy (`[IMPLEMENTED — v1]`), backdated transactions (`[IMPLEMENTED — v1]`), expired-batch warnings (`[DEFERRED — later]`), reservation handling (`[DEFERRED — later]`), and valuation recalculation/period locks (`[PARTIAL — v1]` via FY lock; period-level revaluation `[later]`).
- `[PARTIAL — v1 / DEFERRED — later]` Ship stock-on-hand, stock movement, low-stock, and valuation reports (`[IMPLEMENTED — v1]`), plus batch availability reports (`[DEFERRED — later]`).

### E2. Manufacturing (v1, light) — `[IMPLEMENTED — v1]`

- **Single-level BOM only** (`[IMPLEMENTED — v1]`): finished item → raw components (`qty > 0`, `scrap_bp` 0..10000 basis points, component != finished item). One active BOM version per finished item; editing a BOM referenced by any production order creates a new version. Sub-assemblies, by-products, job work, and consignment: `[DEFERRED — later]`.
- **Scrap & consumption math** (`[IMPLEMENTED — v1]`): `consumed_qty = bom_qty * produced_qty * (1 + scrap_bp / 10000)` computed with integer arithmetic at the 3-decimal integer-thousandths quantity scale and rounded half-up, applied to actual `produced_qty` at completion. Full consumed cost (including scrap) rolls into finished-goods value.
- **Costing & roll-up** (`[IMPLEMENTED — v1]`): component cost uses current WAC (`get_current_wac`); if WAC is `0`, falls back to item `purchase_price_paise` and sets `production_orders.cost_estimated = true` (surfaced in UI); if both are `0`, completion fails with a field error naming the component. Optional `labour_cost_paise` and `overhead_cost_paise` on the order add to finished-goods total cost on completion *(currently without GL/CoA entries; GL absorption will wire into `[NOT BUILT — v1 (planned in prompts 13-18)]` accounting)*. Finished-goods `unit_cost_paise = (total_component_cost + labour + overhead) / produced_qty`, integer paise, rounded half-up, with documented rounding remainder (`total_cost_paise - stock_valuation_paise(produced_qty, unit_cost_paise)`) for exact value reconciliation.
- **Wastage** (`[IMPLEMENTED — v1]`): optional note fields only (`wastage_qty`, `wastage_notes`); no stock movement.
- **Lifecycle & atomicity** (`[IMPLEMENTED — v1]`): `draft` → `in_progress` → `completed`, or `cancelled` from `draft` / `in_progress` / `completed`. Starting runs a shortage check without stock movement. All stock movements (`production_consume`, `production_output`) occur atomically at completion in a single transaction via `post_stock_movements`. Shortage enforcement follows `business_profile.negative_stock_policy` (`block`: reject start/complete; `warn`: require explicit UI confirmation flag verified in Rust; `allow`: proceed). Cancelling a `completed` order posts compensating `production_reversal` movements obeying `negative_stock_policy`, preserves `doc_number`, and leaves the row immutable. Completed and cancelled orders are immutable (service checks + SQLite triggers), and locked FY writes are refused.
- **Feasibility & job work**: read-only `check_production_feasibility(finished_item_id, qty)` calculator always displays exact shortfalls regardless of policy (`[IMPLEMENTED — v1]`). Job-work flags and challans remain documented future work (`[DEFERRED — later]`).

### F. Party ledgers and payments

- `[IMPLEMENTED — v1]` Receipts/payments support full settlement, partial settlement, advance, refund, and later allocation across invoices.
- `[IMPLEMENTED — v1]` Track cash, bank, UPI, and other modes plus external references. Prevent allocating more than the available payment or invoice balance.
- `[IMPLEMENTED — v1]` Keep unallocated customer/vendor advances separate; support adjustment and refund without pretending they are sales/purchases.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Handle legally applicable tax treatment on advances and corresponding adjustment documents; goods and services can differ.
- `[IMPLEMENTED — v1]` Ledgers show opening balance *(live transaction subledger `[IMPLEMENTED]`; imported FY opening balance `[NOT BUILT — v1 (planned in prompts 13-18)]`)*, debits, credits, running balance, and links to source records.
- `[IMPLEMENTED — v1]` Ageing uses due dates and an explicit as-of date with configurable buckets. Historical outstanding must exclude payments/allocations made after the cutoff.

### G. CA-ready reports (`[PARTIAL — v1 / v1 (planned in prompts 13-18)]`: Accounting & Party reports `[IMPLEMENTED — v1]`; Sales/Purchase/GSTR registers `[NOT BUILT — v1 (planned in prompts 13-18)]`)

- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Trial balance, account ledger, day book, balance sheet, party ledgers, outstanding/ageing, and GL reconciliations (`[IMPLEMENTED — v1]`); standalone sales/purchase registers and cash/bank summary books (`[NOT BUILT — v1 (planned in prompts 13-18)]`).
- `[IMPLEMENTED — v1]` P&L based on posted accounting entries, proper inventory/COGS, returns, expenses, and period selection—not sales minus purchases or cash receipts minus payments.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` GSTR-1 working summaries with applicable outward-supply classifications, notes, and amendments; GSTR-3B working summaries including output tax, reverse charge, and ITC adjustments.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` HSN/SAC summaries with quantities, units, taxable values, and component-wise tax where applicable *(per-invoice HSN summary `[IMPLEMENTED — v1]` on PDFs; period-wide HSN report `[NOT BUILT — v1 (planned in prompts 13-18)]`)*.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Drill down from each report total to source records; reconcile sales tax to GST control accounts and ITC to purchase/adjustment records.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Export CSV/XLSX/PDF locally *(party & item CSV exports and invoice/ledger PDF exports `[IMPLEMENTED — v1]`; report CSV/XLSX/PDF exports `[NOT BUILT — v1 (planned in prompts 13-18)]`)*. Portal-compatible JSON needs separate schema-version validation; a spreadsheet summary is not a filed return (`[NOT BUILT — v1.1]`).
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Save reviewed period snapshots, track later corrections/amendments, and lock reviewed periods with an audited reopening process.

### H. Local PDF, printing, and sharing

- `[IMPLEMENTED — v1]` Generate A4 PDFs fully offline from persisted document snapshots; add thermal layouts only if required (`a4`, `a5`, `thermal80` implemented).
- `[IMPLEMENTED — v1]` Test pagination, repeated headers, long descriptions, many lines, fonts/languages, logos, QR readability, and printer margins.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Save generated bytes via a narrow native command (`export_sales_invoice_pdf`, `export_party_ledger_pdf` `[IMPLEMENTED — v1]`) and open with the OS viewer / verify the real Windows printing workflow (`[NOT BUILT — v1 (planned in prompts 13-18)]`). Browser print behavior is not guaranteed across Tauri webviews.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Initial WhatsApp flow: open a recipient/chat with prepared text and let the user attach the exported PDF. A WhatsApp URL cannot silently attach an arbitrary local file.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Initial email flow: open a draft with subject/body and offer the saved PDF. `mailto:` does not reliably support attachments.
- `[NOT BUILT — v1.1]` For one-action attachment sharing, validate native share APIs and installed-client behavior per OS; always keep export/manual attachment as a fallback.
- `[DEFERRED — later]` Automated WhatsApp requires an approved Business Platform integration, consent/templates where applicable, media upload, credentials, and possible fees. Automated email requires a provider or secure SMTP configuration.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Sending files externally shares customer data; require explicit confirmation, protect credentials in OS-backed storage, and avoid logging message/document contents unnecessarily.

### I. Offline e-invoice and e-way bill export (step 15)

Export verified portal JSON from issued invoices; document legal limits and schema versions from official sources. Keep IRN, acknowledgement and signed QR storage separate from immutable invoice data. Direct GSP/IRP calls are design-only: define the Rust adapter boundary with inert stubs, and require OS-backed credential storage for any future implementation.

#### Deferred live workflows

- `[NOT BUILT — v1.1]` Build an adapter boundary for an authorized provider/direct API route where eligible. Validate onboarding and sandbox availability early.
- `[NOT BUILT — v1.1]` Capture movement reason, origin/destination, dispatch/delivery details, transporter, distance, vehicle/mode, and relevant source-document information.
- `[NOT BUILT — v1.1]` Support validation, submission, number/status persistence, printable details, status refresh, cancellation, and transport updates where allowed.
- `[NOT BUILT — v1.1]` Persist request identifiers and recover from timeouts by querying status before retrying; a timeout must not lead to duplicate issuance.
- `[NOT BUILT — v1.1]` Keep document status separate from submission state; indicate clearly when movement/issue cannot proceed without statutory authorization.
- `[NOT BUILT — v1.1]` Offline drafting is possible; government generation is not. An exported draft or mock response is never a valid e-way bill.
- `[NOT BUILT — v1.1 / applicability gate]` If e-invoicing applies, add IRP submission, IRN/signed QR storage, cancellation/error handling, and coordinated invoice issuance. E-way bills do not replace e-invoices.
- `[NOT BUILT — v1.1]` Never embed shared provider secrets in distributed app binaries. Prefer per-business credentials in secure storage, or a minimal authenticated backend for vendor-wide secrets and callbacks. This introduces hosting, privacy, and maintenance costs.

## 6. Phased delivery and acceptance gates

Indicative effort for one experienced full-time developer with prompt CA/product feedback. These are planning ranges, not commitments; provider approvals, migration complexity, Android, and advanced tax cases can extend them. Total baseline: roughly 24–36 developer-weeks before contingency; re-estimate after Phase 0.

| Phase | Estimate | Deliverables | Status (synced `2026-12-01`) & Milestone | Exit gate |
| --- | --- | --- | --- | --- |
| 0. Requirements and risk spikes | 1–2 weeks | Sample documents, tax/accounting scope, Windows PDF/print/QR prototype, provider feasibility, platform decision | `[PARTIAL — v1]` (Tax/manufacturing scope & offline PDF/QR done; Windows native print/OS-viewer & provider spikes `[NOT BUILT — v1 (planned in prompts 13-18) / v1.1]`) | CA-approved example calculations; working local PDF; integration route understood. |
| 1. Platform foundations | 2–3 weeks | App shell/navigation, SQLite migrations, typed commands, decimal engine skeleton, audit, backup/restore, test harness | `[PARTIAL — v1]` (Shell, migrations `0001..0008`, IPC, decimal engine, audit, internal migration backup and user-initiated backup/restore UI done) | Data survives restart; migrations and restored backups pass; IPC validation works. |
| 2. Masters and accounting core | 3–4 weeks | Business setup, parties, items/units/batches, chart of accounts, openings, GST engine, transactional posting | `[PARTIAL — v1 (planned in prompts 13-18)]` (Setup, parties, items/units, batch flags, GST/ITC engine done; chart of accounts, balanced openings, journals `[NOT BUILT — v1 (planned in prompts 13-18)]`; full batches `[DEFERRED — later]`) | Golden GST fixtures pass; journals balance; invalid inputs and duplicate posting are rejected. |
| 3. Operational MVP | 4–6 weeks | Direct sales/purchases, expenses, basic batch stock, payments/advances, ledgers, PDF/UPI, manual sharing | `[PARTIAL — v1]` (Sales/purchases, stock ledger + manufacturing, payments/ageing/ledgers, PDF/UPI done; expenses & manual sharing actions `[NOT BUILT — v1 (planned in prompts 13-18)]`) | Complete offline buy-stock-sell-part-pay-return cycle reconciles across stock, ledger, and tax. |
| 4. Connected workflows | 3–4 weeks | Quotations, proforma, sales/purchase orders, challans/receipts, partial fulfilment, credit/debit notes | `[PARTIAL — v1 (planned in prompts 13-18)]` (Credit/debit notes done; quotations, proforma, SO/PO, challans/GRNs, partial fulfilment `[NOT BUILT — v1 (planned in prompts 13-18)]`) | Partial conversions work without duplicate stock/tax/revenue; all links are traceable. |
| 5. Reports and reconciliation | 3–5 weeks | Day book, trial balance, P&L, GST/HSN working reports, outstanding, exports, ITC review | `[NOT BUILT — v1 (planned in prompts 13-18)]` (Except outstanding/ageing & invoice HSN PDF `[IMPLEMENTED — v1]`; `/reports` UI, day book, trial balance, P&L, GSTR-1/3B, period locks `[NOT BUILT — v1 (planned in prompts 13-18)]`) | CA reconciles a representative sample month; as-of reports and export fixtures pass. |
| 6. Online integrations | 3–5 weeks | E-way bill adapter, status recovery, cancellation/update flows, applicability-driven IRP, enhanced sharing | `[NOT BUILT — v1.1 / later]` | Sandbox tests pass, production onboarding is complete, and failed/retried requests are recoverable. |
| 7. Release hardening and pilot | 5–7 weeks | Migration/import refinement, security, performance, packaging/signing, restore drills, pilot fixes | `[PARTIAL — v1 (planned in prompts 13-18) / v1.1]` (Migration/import & CSP done; packaging/signing, restore drills, performance & Android parity checks `[NOT BUILT — v1 (planned in prompts 13-18) / v1.1]`) | Pilot reconciliation passes; upgrade and restore tested; known limitations documented. |

Dependency order: foundations -> accounting/GST + masters -> operational documents -> connected workflows -> reconciled reports. Provider onboarding and PDF/sharing feasibility start in Phase 0 even though full integrations arrive later. Move mandatory IRP/e-way requirements ahead of any real-business pilot that needs them.

## 7. Verification strategy

### Automated financial and domain tests

- `[IMPLEMENTED — v1]` Intra-state CGST/SGST, UTGST where applicable, inter-state IGST, inclusive/exclusive prices, mixed rates, discounts, fractional quantities, charges, and rounding edges.
- `[IMPLEMENTED — v1]` GST/non-GST/exempt/zero-rated distinction; unsupported scenarios fail clearly.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Property checks: invoice totals reconcile, allocations cannot exceed available balances, ledger/stock/manufacturing remainder invariants hold (`[IMPLEMENTED — v1]`); journal debits equal credits (`[NOT BUILT — v1 (planned in prompts 13-18)]`), and reserved/fulfilled quantities cannot exceed policy limits (`[NOT BUILT — v1 (planned in prompts 13-18) / DEFERRED — later]`).
- `[IMPLEMENTED — v1]` Draft -> posted -> reversed lifecycle; financial-year numbering; concurrent posting attempts; transaction rollback and idempotent retry.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18) / DEFERRED — later]` Return with/without restock (`[IMPLEMENTED — v1]`); purchase receipt then bill, challan then invoice, partial conversion (`[NOT BUILT — v1 (planned in prompts 13-18)]`); item unit conversions and multiple batch allocations (`[DEFERRED — later]`).
- `[IMPLEMENTED — v1]` Backdated postings, period locks, opening stock, valuation, and historical ageing/payment allocation changes.
- `[IMPLEMENTED — v1]` Migration fixtures from older schema versions, corrupted/invalid imports, consistent online pre-migration backups and successful restore.
- `[NOT BUILT — v1.1]` Provider rejection, timeout-after-success, expired credentials, offline retry, and status reconciliation.

### UI and installed-app checks

- `[IMPLEMENTED — v1]` React tests for validation, invoice editing, keyboard navigation, disabled duplicate submissions, loading and recoverable errors.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Browser-level UI tests may mock IPC, but cannot prove native storage, printing, or sharing works. Add real installed Windows smoke tests.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` PDF fixtures (`[IMPLEMENTED — v1]` for invoice A4/A5/thermal & Devanagari/UPI QR): one/many pages, long party names, Unicode, QR scan (`manual QR scan check [NOT BUILT — v1 (planned in prompts 13-18)]`), exact totals, and no clipped tax tables.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Pilot data should include a CA-reviewed month with purchases, sales, adjustments, payments, opening/closing stock, and GST summaries.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Agree a representative performance dataset in Phase 0; use indexed/paginated queries and measure invoice search, posting, and report generation on target hardware.

### Build and release checks

- `[IMPLEMENTED — v1]` Frontend: `npm run build`, `npm run typecheck`, `npm run lint`, `npm run test`.
- `[IMPLEMENTED — v1]` Rust: `cargo fmt --check`, `cargo clippy`, and `cargo test` from `src-tauri`.
- `[NOT BUILT — v1 (planned in prompts 13-18)]` Native build: `npm run tauri build` on a configured Windows machine.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` CI should run financial tests and migration tests on every change; release checks should include installer, upgrade, backup/restore, and offline operation.

## 8. Security, reliability, and operating requirements

- `[IMPLEMENTED — v1]` Replace the null CSP with a tested restrictive policy (`tauri.conf.json` configures `csp` & `devCsp`; `capabilities/default.json` has `permissions: []`). Review Tauri capabilities; give only the filesystem/dialog/opener access needed by actual workflows.
- `[IMPLEMENTED — v1]` Store databases and attachments in the OS application-data location, not the project/install directory. Do not place a live SQLite database in a shared network or cloud-sync folder.
- `[DEFERRED — later]` Plain SQLite is not encrypted. Decide whether OS disk protection is sufficient or database encryption is required. A local login screen does not protect copied database files.
- `[IMPLEMENTED — v1]` Back up all persisted business tables and the current logo, with version metadata and checksums. Settings provides manual backups, optional age passphrase encryption, rolling retention, restore, and portable CSV/JSON export. See [`docs/DATA_SAFETY.md`](docs/DATA_SAFETY.md) for exclusions and operating instructions.
  - **Step 14:** Use the SQLite online backup API; verify integrity, foreign keys, and snapshot checksum/lineage. Verify accounting before restoring, retain a pre-restore safety copy, and replace the database atomically. Provide a full CSV/JSON data bundle and local retention and backup freshness controls. Use a native picker if the stable graph resolves, otherwise use app-controlled folders with a documented manual file handoff. No database encryption at rest or cross-device sync.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Back up before migrations (`[IMPLEMENTED — v1]` in `db/mod.rs`); test restoration into a temporary location before replacing production data (available via the same restore UI in a separate test profile; installed-app drill remains unverified). A backup that cannot be restored is not a completed feature.
- `[IMPLEMENTED — v1]` Keep local audit history with actor, timestamp, reason, and affected record (`audit_log`). Do not describe an ordinary SQLite audit table as tamper-proof against a device administrator.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Mask GSTIN/contact details where appropriate in logs; never log credentials. Document retention, deletion, and user-controlled export policies (`[NOT BUILT — v1 (planned in prompts 13-18)]`).
- `[DEFERRED — later]` Use code signing and signed updates where an updater is introduced. Schema migrations must be compatible with the upgrade/recovery strategy.
- `[DEFERRED — later]` A future multi-user version needs an authoritative server/API, authentication, permissions, and concurrency design. Do not share the SQLite file between machines or introduce naive file synchronization.

## 9. Recommended first implementation milestone *(Mostly `[IMPLEMENTED — v1]`)*

Build one end-to-end offline vertical slice before parallel feature expansion:

1. `[IMPLEMENTED — v1]` Replace the greeting screen with layout, navigation, business setup, and an empty sales list.
2. `[PARTIAL — v1]` Add a migrated SQLite database, typed Rust commands, decimal calculations (`[IMPLEMENTED — v1]`), and user backup/restore UI (`[IMPLEMENTED — v1]`).
3. `[PARTIAL — v1 / DEFERRED — later]` Create one party and one stock item with a unit, HSN, tax rate (`[IMPLEMENTED — v1]`), and batch *(batch flags/metadata exist; full batch management `[DEFERRED — later]`)*.
4. `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Record opening stock *(operational opening stock `[IMPLEMENTED — v1]`; balanced CoA opening journal entries `[NOT BUILT — v1 (planned in prompts 13-18)]`)*.
5. `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Draft and post a GST invoice, atomically creating stock movements (`[IMPLEMENTED — v1]`) and balanced journals (`[NOT BUILT — v1 (planned in prompts 13-18)]`).
6. `[IMPLEMENTED — v1]` Record a partial payment; verify remaining outstanding and party ledger.
7. `[PARTIAL — v1]` Generate a branded local PDF with UPI QR (`[IMPLEMENTED — v1]`) and verify physical Windows printing (`[NOT BUILT — v1 (planned in prompts 13-18)]`).
8. `[IMPLEMENTED — v1]` Automated restore through a database reopen verifies invoice/stock/accounting consistency. An installed-app restore drill remains a release check.
9. `[IMPLEMENTED — v1]` Add automated regression fixtures for that full cycle.

This slice validates the highest-risk assumptions—financial correctness, durable local storage, stock/accounting consistency, and native document output—before building the full document suite.

## 10. Definition of complete requested v1 *(Checklist synced `2026-12-01`)*

- `[PARTIAL — v1 (planned in prompts 13-18)]` All requested v1 feature groups (plus light single-level manufacturing) work through documented, tested workflows *(setup, parties, catalog, sales + notes, vendor bills + returns, inventory, light manufacturing, payments/ledgers done; CoA/journals, expenses, connected docs, `/reports` suite `[NOT BUILT — v1 (planned in prompts 13-18)]`; offline NIC e-way/IRP JSON `[IMPLEMENTED — step 15]`, direct submission design only)*.
- `[PARTIAL — v1 (planned in prompts 13-18)]` Financial/GST calculations and reports are reviewed against current rules and representative CA-approved fixtures.
- `[PARTIAL — v1 (planned in prompts 13-18)]` Linked documents preserve traceability without duplicate stock, tax, or accounting postings *(sales->credit/debit note & bill/invoice->stock/payment links done; quote/SO/challan/PO/GRN links `[NOT BUILT — v1 (planned in prompts 13-18)]`)*.
- `[PARTIAL — v1 (planned in prompts 13-18)]` Users can operate locally, recover from crashes, upgrade safely, and restore a verified backup *(automated restore verified; installed-app restore drill remains a release check)*.
- `[NOT BUILT — v1.1]` Provider-dependent functions distinguish drafts, submitted requests, confirmed government results, and failures.
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Local PDF/export works offline (`[IMPLEMENTED — v1]`); sharing accurately communicates whether a file was exported, handed to another app, or actually delivered (`[NOT BUILT — v1 (planned in prompts 13-18)]`).
- `[PARTIAL — v1 / v1 (planned in prompts 13-18)]` Platform support, unsupported tax scenarios, report limitations, external costs, and required credentials are documented.
