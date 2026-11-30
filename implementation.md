# Billing Software — Implementation Roadmap

## 1. Starter assessment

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
7. Preferred e-way bill/e-invoice provider, available credentials, onboarding requirements, and budget.
8. Whether sharing means user-confirmed sharing or automatic sending with delivery tracking.
9. Inventory valuation method and accounting policies, agreed with the CA.

### Delivery boundaries

- **Operational MVP:** setup, parties/items, GST/non-GST sales, purchases/expenses, basic stock ledger, light single-level manufacturing (BOM and production orders), receipts/payments, outstanding balances, local PDFs, manual sharing, backup/restore.
- **Complete requested v1:** linked sales documents, partial fulfilment, credit/debit notes, complete reports, e-way bill integration, and validated sharing workflows.
- **Later unless explicitly required:** multi-device synchronization, concurrent multi-user access, sub-assembly/multi-level manufacturing, job work, consignment, payroll, bank feeds, full statutory return filing, and automated WhatsApp/email delivery.
- E-invoicing is a separate applicability gate: if legally required for the intended business, it becomes a release prerequisite rather than an optional later feature.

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

### Proposed additions — not currently installed

| Concern | Recommendation | Reason |
| --- | --- | --- |
| Navigation | React Router | Clear feature routes and document detail navigation. |
| Forms | React Hook Form + Zod | Large invoice forms, typed validation, useful field errors. Rust must revalidate every command. |
| Data fetching | TanStack Query over Tauri commands | Cache invalidation and loading/error handling; not a replacement for database transactions. |
| Tables | TanStack Table when advanced lists are needed | Sorting, filtering, pagination, and keyboard-friendly record views. |
| UI | Accessible primitives with CSS variables and existing CSS | Avoid a large styling migration; choose one component approach during the shell phase. |
| Database | SQLite via Rust `rusqlite`, bundled SQLite | Local relational storage, explicit transactions, straightforward migrations. No frontend SQL access. |
| Numbers | Rust `rust_decimal` with explicit rounding | Exact financial arithmetic; serialize decimal values as strings across IPC. |
| IDs/dates/errors | UUID, a Rust date library, structured error types | Stable internal identities independent of invoice numbers and readable errors. |
| PDF | Local `pdfmake` renderer, subject to a Phase 0 spike | Structured multipage tables and embedded fonts without shipping Chromium. Render only authoritative document snapshots. |
| QR | Local QR library | Encode validated UPI payment URIs without remote QR services. |
| Native access | Narrow Rust commands; Tauri dialog plugin if needed | User-approved export locations, printing/opening files, and backups. |
| Tests | Rust unit/integration tests, Vitest + Testing Library, native smoke tests | Financial correctness, UI workflows, and installed-app behavior. |

Check current package compatibility and maintenance before installing. Avoid adding a web server, cloud backend, ORM, or broad global state library until there is a concrete requirement.

### Suggested organization

```text
src/
  app/                 routing, providers, layout
  components/          shared accessible UI
  features/
    setup/ parties/ catalog/ sales/ purchases/
    inventory/ payments/ reports/ settings/
  lib/                 typed invoke wrappers, formatting, PDF rendering
  types/               command contracts
src-tauri/src/
  commands/            thin IPC handlers
  domain/              GST, money, documents, accounting, inventory
  services/            transactional workflows
  db/                  connection management, repositories, migrations
  integrations/        GST provider, sharing, PDF/file adapters
  lib.rs
src-tauri/tests/        integration tests and fixtures
```

Keep IPC handlers thin, reject invalid input in Rust, use parameterized SQL, and avoid exposing arbitrary paths or arbitrary SQL commands to the frontend. Perform blocking database/file work away from the UI thread.

## 4. Foundations that must precede feature screens

### Database and historical integrity

Use SQLite foreign keys, versioned migrations, indexes, an explicit busy timeout, and a controlled write path. WAL mode is useful, but backup must use a consistent SQLite backup mechanism rather than copying a live database file without its associated state.

| Area | Main records |
| --- | --- |
| Business | Business profile, GST registration, addresses, financial years, settings, bank/UPI details, document series |
| Masters | Parties, party addresses, items/services, HSN/SAC, effective-dated tax rates, units, item-specific conversions, warehouses |
| Documents | Headers, lines, tax components, line-level links, immutable posted snapshots, attachments |
| Inventory | Batches, batch prices, reservations, stock movements, valuation layers, opening stock |
| Accounting | Accounts, journal headers/lines, receipts/payments, allocations, opening balances |
| Compliance | GST classification, ITC assessments/adjustments, return-period snapshots, provider requests/statuses |
| Operations | Audit events, schema version, backups, integration outbox |

- Store totals in integer paise where appropriate; use fixed-scale decimal strings or scaled integers for quantities, rates, and intermediate calculations. Never use binary floating point for money or SQL `REAL` for authoritative values.
- Define rounding precision and order: line discount, taxable value, tax components, document charges, total, and explicit round-off account. Test with CA-approved examples.
- Snapshot party GSTIN/address, item description, HSN/SAC, unit conversion, price, tax rate, and branding/template version at posting. Editing a master must not rewrite old invoices.
- Allocate unique document numbers atomically by business, financial year, document type, and series. Preserve cancelled numbers and enforce applicable numbering constraints.
- Keep document lifecycle, fulfilment, settlement, and government submission statuses separate. For example, a posted invoice can be partially paid and awaiting provider submission.
- Drafts are editable; posted documents are immutable. Corrections use governed cancellation/reversal or credit/debit notes, with reason and audit history. Do not delete posted records.
- Posting must atomically write the document, journal, stock movements, allocations where applicable, and audit event. Idempotency keys prevent repeated clicks from duplicating transactions.
- Government API calls cannot share a SQLite transaction. Persist a submission job first, then use a recoverable state machine with retry and status reconciliation.

### Double-entry accounting from day one

Party totals alone are insufficient for credible P&L and GST reporting. Create a small chart of accounts: receivables, payables, cash/bank, sales, stock, cost of goods sold, expenses, input/output GST, advances, equity, and rounding.

Typical regular taxable sale: debit receivables, credit revenue and output GST; separately debit cost of goods sold and credit inventory when goods leave stock. Receipt: debit cash/bank and credit receivables. Purchase: debit inventory/expense and eligible input GST, credit payables. Ineligible tax treatment depends on the asset/expense and accounting policy.

Every posted journal must balance. Reconcile party subledgers to control accounts and inventory valuation to the inventory account. Opening balances require a balanced import, not isolated editable party totals.

### GST policy engine

- Model supplier location, place of supply, recipient registration, goods/services classification, transaction category, and registration type explicitly.
- Ordinary intra-state supplies generally use CGST + SGST, or UTGST where applicable; inter-state supplies generally use IGST. Do not derive this solely from shipping address or the customer's GSTIN prefix.
- Keep taxable, exempt, nil-rated, zero-rated, and non-GST supplies distinct. Support appropriate tax invoice, bill of supply, and non-GST invoice behavior; do not simply hide GST columns.
- Require HSN/SAC on taxable catalog records as the requested product policy, and validate invoice disclosures/code precision against applicable rules. Do not claim a single universal legal digit requirement.
- Support tax-inclusive/exclusive rates, discounts, charges, mixed tax rates, and effective-dated rates. Specify allocation of document-level discounts/charges.
- Track reverse charge, cess, export/SEZ treatment, service advances, and relevant adjustments explicitly if included. Block unsupported cases rather than silently calculating ordinary GST.
- ITC is not just a checkbox. Track eligible/ineligible/pending assessment, reason, tax component, claim period, reversal/reclaim, and reconciliation status. Item eligibility alone does not establish legal entitlement.
- Confirm all rules, applicability thresholds, schemas, and report mappings against current CBIC/GST/e-way bill documentation and CA review before release. This plan does not assert current legal thresholds or certify compliance.

## 5. Feature implementation plan

### A. Business setup, parties, and catalog

- Setup wizard: registration category, GSTIN where applicable, legal/trade name, state, addresses, financial year, bank/UPI details, invoice series, logo, terms, and opening balances.
- Parties can be customers, vendors, or both; store multiple addresses, GSTIN, contact details, credit terms, and opening receivable/payable balances.
- Validate GSTIN format/checksum locally. Live registration verification is a separate provider-dependent capability.
- Items/services: HSN/SAC, tax classification, base unit, allowed billing units, conversion factors, purchase/sale price, stock-tracked flag, and batch flag.
- Unit conversion is item-specific. Do not assume a universal kg-to-pieces conversion. Decide whether variable-weight/dual-unit stock is needed.
- CSV import should preview, validate, report row errors, and commit atomically or in explicitly reported batches.

### B. GST and non-GST invoicing

- Searchable, keyboard-friendly line editor with quantity, unit, batch, price, discount, tax, and stock availability.
- Billing/shipping address, place of supply, due date, references, notes, freight/charges, and payment terms.
- Server-authoritative preview, draft autosave, validation summary, final posting, print/download, and payment capture.
- Branded invoice with required disclosures, HSN/SAC, component-wise tax totals, bank details, signature area, and embedded UPI QR.
- UPI QR uses a validated payee VPA, payee name, INR amount, and reference. A QR scan or opening a payment app is **not** proof of payment; record a receipt only after confirmation/reconciliation.
- Payment QR, e-invoice signed QR, and any mandated B2C dynamic QR requirements are separate concepts.

### C. Connected sales documents

Typical flow, allowing direct invoicing and branch paths:

```text
Quotation -> Sales Order -> Delivery Challan -> Sales Invoice
     \             \
      -> Proforma Invoice -> Sales Invoice
Sales Invoice -> Credit Note / Debit Note
Eligible movement document -> e-way bill workflow
```

- Conversion creates a linked target draft, not an automatic legally posted document.
- Keep source/target line links and converted quantities; support partial conversion, multiple challans per order, and consolidated invoices where allowed.
- Quotation/proforma do not post revenue, tax, or stock. Sales orders may reserve stock, but reservations are not stock movements.
- A goods-dispatch challan may reduce physical stock before invoicing. An invoice linked to that dispatch must not decrement stock again. Define stock/COGS timing with the CA.
- Non-sale challans, such as job work or transfers, need their own movement purpose and accounting treatment; do not treat every challan as a sale. *(Job-work flags and challans remain documented future work beyond v1 light manufacturing.)*
- Credit/debit notes distinguish commercial adjustments from GST adjustments. Credit notes restock only when goods are actually returned and accepted. Never assume every credit note is a physical return.
- Recheck fulfilment quantities inside posting transactions to prevent over-conversion and duplicate fulfilment.

### D. Purchases and expenses

- Purchase order -> goods receipt -> vendor bill, with direct vendor bills supported for simpler workflows.
- Goods receipt and subsequent billing must not duplicate stock. Add receipt/bill matching and accrued-receipt accounting if receiving before billing is enabled.
- Capture vendor invoice number/date, GSTIN, line-level tax and ITC assessment, due dates, and payment allocations; warn about duplicate vendor invoices.
- Factory/admin expense categories, receipt attachments, cash/bank purchases, and taxable/non-taxable expenses.
- Purchase returns and supplier adjustments reverse appropriate inventory, payable, and input-tax effects. Supplier-issued GST notes and buyer commercial notes must not be conflated.
- Report booked input tax separately from claimable/claimed ITC; add GSTR-2B reconciliation before claiming automated compliance readiness.

### E. Inventory, units, and batches

- Maintain an append-only stock movement ledger by item, location, batch, date, source document, and base-unit quantity.
- Support opening stock, receipts, dispatches, accepted returns, adjustments, and transfers if multiple locations are enabled.
- Batch fields: batch number, receipt/manufacture/expiry dates where relevant, cost, sale price, and available quantity. One invoice line can allocate several batches internally.
- Batch-specific price defaults can be overridden only through an explicit, audited policy. Discounts and tax apply to the actual billed price.
- Choose FIFO or weighted-average valuation with the CA; do not conflate stock picking method, sale pricing, and valuation method.
- Define negative-stock policy, expired-batch warnings, reservation handling, backdated transactions, and valuation recalculation/period locks.
- Ship stock-on-hand, stock movement, low-stock, batch availability, and valuation reports.

### E2. Manufacturing (v1, light)

- **Single-level BOM only**: finished item → raw components (`qty > 0`, `scrap_bp` 0..10000 basis points, component != finished item). One active BOM version per finished item; editing a BOM referenced by any production order creates a new version. No sub-assemblies, no by-products, no job work, no consignment.
- **Scrap & consumption math**: `consumed_qty = bom_qty * produced_qty * (1 + scrap_bp / 10000)` computed with integer arithmetic at the 3-decimal integer-thousandths quantity scale and rounded half-up, applied to actual `produced_qty` at completion. Full consumed cost (including scrap) rolls into finished-goods value.
- **Costing & roll-up**: component cost uses current WAC (`get_current_wac`); if WAC is `0`, falls back to item `purchase_price_paise` and sets `production_orders.cost_estimated = true` (surfaced in UI); if both are `0`, completion fails with a field error naming the component. Optional `labour_cost_paise` and `overhead_cost_paise` on the order add to finished-goods total cost on completion (no GL/CoA). Finished-goods `unit_cost_paise = (total_component_cost + labour + overhead) / produced_qty`, integer paise, rounded half-up, with documented rounding remainder (`total_cost_paise - stock_valuation_paise(produced_qty, unit_cost_paise)`) for exact value reconciliation.
- **Wastage**: optional note fields only (`wastage_qty`, `wastage_notes`); no stock movement.
- **Lifecycle & atomicity**: `draft` → `in_progress` → `completed`, or `cancelled` from `draft` / `in_progress` / `completed`. Starting runs a shortage check without stock movement. All stock movements (`production_consume`, `production_output`) occur atomically at completion in a single transaction via `post_stock_movements`. Shortage enforcement follows `business_profile.negative_stock_policy` (`block`: reject start/complete; `warn`: require explicit UI confirmation flag verified in Rust; `allow`: proceed). Cancelling a `completed` order posts compensating `production_reversal` movements obeying `negative_stock_policy`, preserves `doc_number`, and leaves the row immutable. Completed and cancelled orders are immutable (service checks + SQLite triggers), and locked FY writes are refused.
- **Feasibility & job work**: read-only `check_production_feasibility(finished_item_id, qty)` calculator always displays exact shortfalls regardless of policy. Job-work flags and challans remain documented future work.

### F. Party ledgers and payments

- Receipts/payments support full settlement, partial settlement, advance, refund, and later allocation across invoices.
- Track cash, bank, UPI, and other modes plus external references. Prevent allocating more than the available payment or invoice balance.
- Keep unallocated customer/vendor advances separate; support adjustment and refund without pretending they are sales/purchases.
- Handle legally applicable tax treatment on advances and corresponding adjustment documents; goods and services can differ.
- Ledgers show opening balance, debits, credits, running balance, and links to source records.
- Ageing uses due dates and an explicit as-of date with configurable buckets. Historical outstanding must exclude payments/allocations made after the cutoff.

### G. CA-ready reports

- Sales/purchase registers, receipts/payments, day book, cash/bank books, party ledgers, outstanding/ageing, and trial balance.
- P&L based on posted accounting entries, proper inventory/COGS, returns, expenses, and period selection—not sales minus purchases or cash receipts minus payments.
- GSTR-1 working summaries with applicable outward-supply classifications, notes, and amendments; GSTR-3B working summaries including output tax, reverse charge, and ITC adjustments.
- HSN/SAC summaries with quantities, units, taxable values, and component-wise tax where applicable.
- Drill down from each report total to source records; reconcile sales tax to GST control accounts and ITC to purchase/adjustment records.
- Export CSV/XLSX/PDF locally. Portal-compatible JSON needs separate schema-version validation; a spreadsheet summary is not a filed return.
- Save reviewed period snapshots, track later corrections/amendments, and lock reviewed periods with an audited reopening process.

### H. Local PDF, printing, and sharing

- Generate A4 PDFs fully offline from persisted document snapshots; add thermal layouts only if required.
- Test pagination, repeated headers, long descriptions, many lines, fonts/languages, logos, QR readability, and printer margins.
- Save generated bytes via a narrow native command and open with the OS viewer; verify the real Windows printing workflow during the prototype. Browser print behavior is not guaranteed across Tauri webviews.
- Initial WhatsApp flow: open a recipient/chat with prepared text and let the user attach the exported PDF. A WhatsApp URL cannot silently attach an arbitrary local file.
- Initial email flow: open a draft with subject/body and offer the saved PDF. `mailto:` does not reliably support attachments.
- For one-action attachment sharing, validate native share APIs and installed-client behavior per OS; always keep export/manual attachment as a fallback.
- Automated WhatsApp requires an approved Business Platform integration, consent/templates where applicable, media upload, credentials, and possible fees. Automated email requires a provider or secure SMTP configuration.
- Sending files externally shares customer data; require explicit confirmation, protect credentials in OS-backed storage, and avoid logging message/document contents unnecessarily.

### I. E-way bills and applicability-driven e-invoicing

- Build an adapter boundary for an authorized provider/direct API route where eligible. Validate onboarding and sandbox availability early.
- Capture movement reason, origin/destination, dispatch/delivery details, transporter, distance, vehicle/mode, and relevant source-document information.
- Support validation, submission, number/status persistence, printable details, status refresh, cancellation, and transport updates where allowed.
- Persist request identifiers and recover from timeouts by querying status before retrying; a timeout must not lead to duplicate issuance.
- Keep document status separate from submission state; indicate clearly when movement/issue cannot proceed without statutory authorization.
- Offline drafting is possible; government generation is not. An exported draft or mock response is never a valid e-way bill.
- If e-invoicing applies, add IRP submission, IRN/signed QR storage, cancellation/error handling, and coordinated invoice issuance. E-way bills do not replace e-invoices.
- Never embed shared provider secrets in distributed app binaries. Prefer per-business credentials in secure storage, or a minimal authenticated backend for vendor-wide secrets and callbacks. This introduces hosting, privacy, and maintenance costs.

## 6. Phased delivery and acceptance gates

Indicative effort for one experienced full-time developer with prompt CA/product feedback. These are planning ranges, not commitments; provider approvals, migration complexity, Android, and advanced tax cases can extend them. Total baseline: roughly 24–36 developer-weeks before contingency; re-estimate after Phase 0.

| Phase | Estimate | Deliverables | Exit gate |
| --- | --- | --- | --- |
| 0. Requirements and risk spikes | 1–2 weeks | Sample documents, tax/accounting scope, Windows PDF/print/QR prototype, provider feasibility, platform decision | CA-approved example calculations; working local PDF; integration route understood. |
| 1. Platform foundations | 2–3 weeks | App shell/navigation, SQLite migrations, typed commands, decimal engine skeleton, audit, backup/restore, test harness | Data survives restart; migrations and restored backups pass; IPC validation works. |
| 2. Masters and accounting core | 3–4 weeks | Business setup, parties, items/units/batches, chart of accounts, openings, GST engine, transactional posting | Golden GST fixtures pass; journals balance; invalid inputs and duplicate posting are rejected. |
| 3. Operational MVP | 4–6 weeks | Direct sales/purchases, expenses, basic batch stock, payments/advances, ledgers, PDF/UPI, manual sharing | Complete offline buy-stock-sell-part-pay-return cycle reconciles across stock, ledger, and tax. |
| 4. Connected workflows | 3–4 weeks | Quotations, proforma, sales/purchase orders, challans/receipts, partial fulfilment, credit/debit notes | Partial conversions work without duplicate stock/tax/revenue; all links are traceable. |
| 5. Reports and reconciliation | 3–5 weeks | Day book, trial balance, P&L, GST/HSN working reports, outstanding, exports, ITC review | CA reconciles a representative sample month; as-of reports and export fixtures pass. |
| 6. Online integrations | 3–5 weeks | E-way bill adapter, status recovery, cancellation/update flows, applicability-driven IRP, enhanced sharing | Sandbox tests pass, production onboarding is complete, and failed/retried requests are recoverable. |
| 7. Release hardening and pilot | 5–7 weeks | Migration/import refinement, security, performance, packaging/signing, restore drills, pilot fixes | Pilot reconciliation passes; upgrade and restore tested; known limitations documented. |

Dependency order: foundations -> accounting/GST + masters -> operational documents -> connected workflows -> reconciled reports. Provider onboarding and PDF/sharing feasibility start in Phase 0 even though full integrations arrive later. Move mandatory IRP/e-way requirements ahead of any real-business pilot that needs them.

## 7. Verification strategy

### Automated financial and domain tests

- Intra-state CGST/SGST, UTGST where applicable, inter-state IGST, inclusive/exclusive prices, mixed rates, discounts, fractional quantities, charges, and rounding edges.
- GST/non-GST/exempt/zero-rated distinction; unsupported scenarios fail clearly.
- Property checks: journal debits equal credits; invoice totals reconcile; allocations cannot exceed available balances; reserved/fulfilled quantities cannot exceed policy limits.
- Draft -> posted -> reversed lifecycle; financial-year numbering; concurrent posting attempts; transaction rollback and idempotent retry.
- Purchase receipt then bill; challan then invoice; partial conversion; return with/without restock; item unit conversions and multiple batch allocations.
- Backdated postings, period locks, opening stock, valuation, and historical ageing/payment allocation changes.
- Migration fixtures from older schema versions, corrupted/invalid imports, consistent backups and successful restore.
- Provider rejection, timeout-after-success, expired credentials, offline retry, and status reconciliation.

### UI and installed-app checks

- React tests for validation, invoice editing, keyboard navigation, disabled duplicate submissions, loading and recoverable errors.
- Browser-level UI tests may mock IPC, but cannot prove native storage, printing, or sharing works. Add real installed Windows smoke tests.
- PDF fixtures: one/many pages, long party names, Unicode, QR scan, exact totals, and no clipped tax tables.
- Pilot data should include a CA-reviewed month with purchases, sales, adjustments, payments, opening/closing stock, and GST summaries.
- Agree a representative performance dataset in Phase 0; use indexed/paginated queries and measure invoice search, posting, and report generation on target hardware.

### Build and release checks to establish

- Frontend: `npm run build`; add test/lint scripts when the tooling is implemented.
- Rust: `cargo fmt --check`, `cargo clippy`, and `cargo test` from `src-tauri`.
- Native build: `npm run tauri build` on a configured Windows machine.
- CI should run financial tests and migration tests on every change; release checks should include installer, upgrade, backup/restore, and offline operation.

## 8. Security, reliability, and operating requirements

- Replace the null CSP with a tested restrictive policy. Review Tauri capabilities; give only the filesystem/dialog/opener access needed by actual workflows.
- Store databases and attachments in the OS application-data location, not the project/install directory. Do not place a live SQLite database in a shared network or cloud-sync folder.
- Plain SQLite is not encrypted. Decide whether OS disk protection is sufficient or database encryption is required. A local login screen does not protect copied database files.
- Back up database, attachments, templates, and relevant configuration together with version metadata and checksums. Keep secrets out of ordinary exports; offer encrypted backups and explicit retention/recovery instructions.
- Back up before migrations; test restoration into a temporary location before replacing production data. A backup that cannot be restored is not a completed feature.
- Keep local audit history with actor, timestamp, reason, and affected record. Do not describe an ordinary SQLite audit table as tamper-proof against a device administrator.
- Mask GSTIN/contact details where appropriate in logs; never log credentials. Document retention, deletion, and user-controlled export policies.
- Use code signing and signed updates where an updater is introduced. Schema migrations must be compatible with the upgrade/recovery strategy.
- A future multi-user version needs an authoritative server/API, authentication, permissions, and concurrency design. Do not share the SQLite file between machines or introduce naive file synchronization.

## 9. Recommended first implementation milestone

Build one end-to-end offline vertical slice before parallel feature expansion:

1. Replace the greeting screen with layout, navigation, business setup, and an empty sales list.
2. Add a migrated SQLite database, typed Rust commands, decimal calculations, and backup/restore.
3. Create one party and one stock item with a unit, HSN, tax rate, and batch.
4. Record opening stock through balanced opening entries.
5. Draft and post a GST invoice, atomically creating balanced journal and stock movements.
6. Record a partial payment; verify remaining outstanding and party ledger.
7. Generate a branded local PDF with UPI QR and verify printing.
8. Restart, restore a backup to a test location, and prove invoice/stock/balances remain consistent.
9. Add automated regression fixtures for that full cycle.

This slice validates the highest-risk assumptions—financial correctness, durable local storage, stock/accounting consistency, and native document output—before building the full document suite.

## 10. Definition of complete requested v1

- All seven requested feature groups work through documented, tested workflows.
- Financial/GST calculations and reports are reviewed against current rules and representative CA-approved fixtures.
- Linked documents preserve traceability without duplicate stock, tax, or accounting postings.
- Users can operate locally, recover from crashes, upgrade safely, and restore a verified backup.
- Provider-dependent functions distinguish drafts, submitted requests, confirmed government results, and failures.
- Local PDF/export works offline; sharing accurately communicates whether a file was exported, handed to another app, or actually delivered.
- Platform support, unsupported tax scenarios, report limitations, external costs, and required credentials are documented.
