# [BASE APP DETAILS]
- App name: Billify (working name)
- productName: Billify
- identifier: com.tectune.billify (placeholder; replace before release)
- Brand tokens (green accent revision):
  primary #0F5E7A / #4DB6D6 (dark)
  primary-foreground #FFFFFF / #06222C
  accent #2F7D5B / #7CC4A0 (dark)
  accent-foreground #FFFFFF / #06221A
  warning #F59E0B / #FBBF24   (moved from accent; overdue, low stock)
  background #FAFBFC / #0E1418
  foreground #0F172A / #E6EDF2
  muted #EEF2F5 / #18222A
  border #D9E1E7 / #27343D
  success #15803D / #4ADE80   (status only: paid, completed)
  destructive #DC2626 / #F87171
  Rules: accent is for selection, focus rings and active nav only, never for status.
  Verify WCAG AA for every text/background pair in both modes and report any failures.
  - E-invoicing: offline JSON export only for now; no GSP selected.
  - Batch/expiry: NOT in v1; keep track_stock flag and note a hook in DATA_MODEL.md.

# COMMON HEADER
Repo: Tauri 2 + React 19 + TS + Vite offline-first GST billing app for Indian SMEs/manufacturers. Windows first, Android second (keep Android-compatible), no iOS. implementation.md in the repo root is the source of truth; read the sections relevant to this task first. If this prompt conflicts with it, stop and tell me.
Rules:
- Never downgrade deps; before adding a package run `npm view <pkg> version peerDependencies`. On a conflict, stop and report. Never use --force or --legacy-peer-deps. Use `cargo add`; pin pre-1.0 crates; commit lockfiles.
- Money crosses IPC as decimal strings only; money is stored as integer paise; no floats anywhere. Frontend has no SQL access. Rust revalidates every input.
- Follow docs/ARCHITECTURE.md (TanStack Query for DB data, Zustand for ephemeral UI only, RHF+Zod for forms) and docs/SECURITY.md.
- Business records are never hard-deleted. Tables use UUIDv7 TEXT PKs, created_at/updated_at (UTC ISO-8601), device_id.
- No `any`. Thin command handlers; logic in services; pure logic in billing-core.
- Run typecheck, lint, test, build, cargo fmt --check, clippy -D warnings, cargo test after each step; fix before moving on. One logical commit per step.
- Do not build anything outside this prompt's scope.
- End with a FINAL REPORT: versions added, deviations (with reasons), decisions I must make, anything not verified.


#  ~~0: Unblock and finish scaffolding (steps 3, 4 and CI)~~

<!--CONTEXT
Steps 1 and 2 of the scaffolding are done. Step 3 was blocked: tauri-plugin-dialog 2.8.4 -> rfd 0.17 -> gtk-sys 0.18 conflicts with Tauri 2.13.0 -> gtk-sys 0.19 (Cargo `links` conflict). Decision: DEFER tauri-plugin-dialog. Do not add it, do not downgrade Tauri. First run `cargo tree -i gtk-sys` and `cargo search`/crates.io info to check whether a newer tauri-plugin-dialog or rfd already resolves it; if one does, use it, otherwise defer and record it in docs/DECISIONS.md with the exact conflict and the condition for revisiting.

TASK
Complete the original STEP 3 (Rust workspace, billing-core, db layer, migrations, AppError, tauri-specta commands app_info and db_health, tauri.conf.json with CSP and devCsp, capabilities, docs/SECURITY.md, sync-readiness conventions in docs/ARCHITECTURE.md), STEP 4 (AppShell, routes, ErrorBoundary, command palette, remove greet demo), and TESTS AND CI, exactly as specified in the first prompt (re-read it in the repo or my earlier message if present; the spec is unchanged except that tauri-plugin-dialog is excluded).
Also: fix the countUp preset so money values are never numerically interpolated: either reveal as static, or animate only a wrapper's opacity/transform.

ACCEPTANCE
All first-prompt acceptance criteria except dialog. `npm run tauri dev` shows schema version, device_id, quick_check OK; DB in OS app-data dir; device_id stable across restarts. Production build also works with the strict CSP. Report Android check as verified or NOT verified.-->

#  ~~1: Core schema and migrations (master data foundation)~~

<!--TASK: Database schema for master data only (no transactions yet). Add migration 0002 (and further numbered files if cleaner) creating:
- business_profile (legal name, trade name, GSTIN nullable for unregistered/composition, PAN, address lines, state_code, pincode, phone, email, registration_type: regular|composition|unregistered, logo as blob or path decision documented, bank details, invoice terms/footer text)
- financial_years (label '2026-27', start_date, end_date, is_active, is_locked)
- units (UQC-aligned codes, e.g. NOS, KGS, MTR, BOX, with description)
- tax_rates (GST slabs 0, 0.1, 0.25, 3, 5, 12, 18, 28 + cess; rate stored as basis points or integer; verify the current slab structure and any recent GST council changes via web search and record the source/date in docs/DECISIONS.md)
- hsn_sac_master (code, description, default_rate; seed only a small starter set, make it user-extendable)
- states (GST state/UT codes 01-38 etc., verify the current list)
- parties (customer/vendor/both, name, GSTIN, PAN, billing/shipping addresses, state_code, credit_days, credit_limit_paise, opening_balance_paise + dr/cr, is_active)
- items (name, sku, hsn_sac, unit, tax_rate, sale_price_paise, purchase_price_paise, is_service, track_stock, reorder_level, is_active, tax_inclusive flag)
- document_series (doc_type, prefix, next_number, financial_year, device_id; per-device series ready)
- audit_log (entity, entity_id, action, actor, before/after JSON, at) - append-only, enforced by triggers that block UPDATE/DELETE
Add indexes, CHECK constraints (e.g., paise >= 0 where applicable, valid enums), UNIQUE(gstin) where sensible per party, soft-delete via is_active/deleted_at.
Write the audit helper in Rust (services layer) used by later modules.
Tests (src-tauri/tests): fresh migrate, upgrade from 0001 with data present, backup is taken before migrate, audit_log immutability, constraint violations.
Document the ER diagram as Mermaid in docs/DATA_MODEL.md.-->




#  ~~2: GST engine in billing-core (pure Rust)~~

<!--TASK: Implement the GST calculation engine in crates/billing-core, pure Rust, no DB/Tauri deps, heavily tested.
- GSTIN validation (format + checksum), PAN validation, state-code extraction from GSTIN.
- Place of supply: intra-state -> CGST+SGST, inter-state -> IGST; handle UT/exports/SEZ/unregistered buyer flags as explicit enum inputs; document each rule in code comments referencing the section of implementation.md.
- Line calculation: qty (decimal, up to 3 dp), rate, discount (percent or amount), tax-inclusive vs exclusive pricing, cess, taxable value, tax split, with explicit rounding rules (state them; round half-up; per-line vs per-invoice rounding decision documented; invoice round-off to the nearest rupee as a separate line).
- Invoice totals aggregation including tax summary grouped by HSN + rate (needed for GSTR-1 HSN table and the printed invoice).
- Reverse charge flag, composition-dealer invoice (bill of supply, no tax) handling.
- All amounts as integer paise; rates as basis points; qty as scaled integer or rust_decimal with documented scale.
Tests: table-driven cases covering inclusive/exclusive, discounts, mixed rates, cess, rounding edge cases, plus proptests (total = taxable + taxes + round-off; sum of splits equals the whole; CGST == SGST always).
Expose via a thin Tauri command `calc_invoice_preview` (decimal strings in/out) so the UI can preview totals, while the authoritative calculation is re-run on save. Generate bindings.-->

#  3: First-run setup wizard and business profile

TASK: features/setup + features/settings (business section).
- Rust: services + commands to create/read/update business_profile, create the first financial year, seed default document series, units, and tax rates. Idempotent; refuses to run setup twice. Validate GSTIN/PAN using billing-core. All errors as AppError with `fields`.
- Frontend: a multi-step setup wizard (Business -> Tax registration -> Address & bank -> Financial year & numbering -> Review), RHF + Zod (mirror Rust validation, Rust is authoritative), field-level errors from AppError.fields, keyboard-friendly, 44px touch targets. No animation inside form fields.
- Router guard: if setup is incomplete, redirect to the wizard; otherwise to the dashboard. Active business/FY IDs go in the UI store (IDs only), data via TanStack Query with the key factory.
- Settings page: edit the business profile, logo upload (via a Rust command taking bytes, validating type/size; no broad fs scope), invoice terms, numbering prefixes.
- Tests: Rust service tests; Zod schema tests; RTL test of the wizard happy path and validation errors with mocked IPC.

#  4: Parties module (customers and vendors)

TASK: features/parties end to end.
- Rust: CRUD services/commands (create, update, deactivate, restore, get, list with search/filter/sort/pagination, duplicate GSTIN/name warnings), GSTIN validation + state auto-fill, audit_log entries on every change. Opening balance handling.
- Frontend: party list using TanStack Table + react-virtual (search with debounce, filter by type/active, sortable columns, keyboard navigation), create/edit form (RHF + Zod, GSTIN auto-fills state, multiple addresses: billing and shipping), party detail page (header + tabs placeholder for Ledger/Invoices which later modules fill in).
- Quick-add party dialog reusable from invoice entry later (export it from components).
- CSV import for parties: Rust command taking file bytes, dry-run validation report with row-level errors, then commit; CSV export. No raw file paths from the frontend.
- Empty/loading/error states. i18n keys for en and the navigation-level hi strings.
- Tests: Rust service + integration; frontend tests for the list, form validation, and the import report.

#  5: Items and catalog

TASK: features/catalog end to end.
- Rust CRUD for items, HSN/SAC lookup + user-added HSN, units management, tax-rate selection, services vs goods, price lists optional (keep to a single sale/purchase price unless implementation.md says otherwise), deactivate/restore, audit log, search.
- Frontend: items list (virtualized table, search, filters: goods/services, active, low stock placeholder), item form (HSN picker with cmdk, unit select, tax rate select, inclusive/exclusive toggle, track-stock toggle, reorder level), bulk CSV import/export with dry-run report.
- Reusable `ItemPicker` combobox (keyboard-first, type-to-search, shows price/unit/stock placeholder) exported for invoice entry.
- Validate that changing tax rate/HSN on an item never alters past documents (documents will snapshot; note this in docs/DATA_MODEL.md).
- Tests: Rust service + integration, frontend list/form/import tests.

#  6: Sales invoice backend (documents, numbering, immutability)

TASK: Rust side of sales invoices only (no UI).
- Schema: sales_invoices, sales_invoice_lines, with full SNAPSHOT of party name/GSTIN/address/state, item name/HSN/unit/rate at the time of issue; tax fields per line (taxable, cgst, sgst, igst, cess, in paise); totals, round-off, place of supply, reverse charge flag, notes, status (draft|issued|cancelled), doc_number, doc_date (YYYY-MM-DD), due_date, financial_year_id, device_id.
- Services: create draft, update draft, issue (assign gapless number per series/FY/device inside the transaction, lock the document), cancel (reason required, never delete, number stays used), duplicate as draft. Issued invoices are immutable: enforce in service AND with SQLite triggers. Recompute everything server-side with billing-core; ignore client totals (reject on mismatch in preview vs save only as a warning log, not PII).
- Credit notes and debit notes as linked documents against an invoice (reuse the tables with a doc_type column or separate tables; decide and document).
- Financial-year lock: refuse writes into locked FYs. Back-dating rules documented.
- List/search/filter by date, party, status, amount, with pagination. Money as decimal strings at the IPC boundary.
- Tests: concurrency of numbering (threads), immutability triggers, rounding totals vs billing-core, cancel flows, FY lock, migration from the prior schema with data.

#  7: Sales invoice entry UI

TASK: features/sales UI on top of Prompt 6's commands.
- Invoice list page (virtualized, status chips, filters, search, empty state, keyboard navigation, quick actions).
- Invoice editor: RHF + Zod with useFieldArray for lines; keyboard-first entry (Enter/Tab flow, add line shortcut, delete line, ItemPicker and party quick-add reuse), live totals preview via calc_invoice_preview (debounced, never computed in JS floats; display only strings), place-of-supply auto from party state with override, discount per line and invoice level, tax-inclusive toggle, notes/terms, save draft / issue with confirm dialog, autosave draft to Rust (not localStorage).
- Issued invoice view (read-only), cancel dialog with reason, create credit note, duplicate.
- No animation in data-entry paths; allow subtle pageEnter on route change only.
- Accessibility: labels, focus management, error summaries; 44px touch targets; works at 1024px and on a narrow Android viewport (layout stacks).
- Tests: RTL tests for the line editing flow, validation, issue flow with mocked IPC; a regression test proving no Number/parseFloat on money paths (lint rule or grep test).


#  8: Printing and PDF (invoice output)

TASK: Invoice PDF generation. Now allowed to add pdfmake and qrcode (check peers first).
- Decide and document in docs/DECISIONS.md whether PDF is generated in the frontend (pdfmake) or in Rust (e.g. printpdf/typst); prefer the option that works on Android too and keeps money as strings.
- Templates: A4 standard GST invoice (all mandatory fields per current GST invoice rules; verify via web search, cite the rule source and date in the docs), A5 compact, thermal 80 mm receipt. Tax summary by HSN, amount in words (billing-core amount_in_words_inr), UPI QR for the payment (QR built from the business UPI ID), bank details, terms, signature block, logo, "Original/Duplicate/Triplicate" copies option, cancelled watermark.
- Fonts: bundle an Indic-capable font (e.g., Noto Sans / Noto Sans Devanagari) via assets, no CDN; works offline; CSP-safe.
- Save/print/share: save through a Rust command that writes to a user-chosen location via the dialog plugin ONLY IF the dependency conflict from Prompt 0 is resolved; otherwise provide in-app preview + browser print + a Rust command writing into an app-controlled exports folder, and report the limitation.
- Tests: snapshot tests of the document definition (not binary PDFs), rounding/amount-in-words cases, a visual sample PDF committed under docs/samples.


#  9: Payments, receipts and party ledger

TASK: features/payments + ledger.
- Schema: payments (receipt/payment, party, date, mode: cash|bank|UPI|cheque|card|other, reference, amount_paise, bank account optional, notes), payment_allocations (payment -> invoice/bill, amount_paise), advance/unallocated balance handling, cheque status optional (decide and document).
- Services: record receipt against one or many invoices, partial payments, advances, over-payment rules, reversal (never delete: a reversing entry), allocation edit rules, TDS/discount-allowed field as an adjustment (document the decision).
- Derived data: invoice outstanding, due/overdue ageing buckets (0-30/31-60/61-90/90+), party ledger statement with opening balance and running balance (computed in Rust from source records; no stored mutable balances unless justified in DATA_MODEL.md).
- Frontend: record receipt dialog (from invoice, party, or payments page), payments list, party ledger tab filled in on the party detail page, outstanding/ageing view, printable ledger statement (reuse the PDF infra).
- Tests: allocation arithmetic and property tests (allocations never exceed the payment or the invoice due), reversals, ledger running balance vs a brute-force oracle.


#  10: Purchases and vendor bills

TASK: features/purchases end to end, mirroring sales where sensible.
- Schema + services: purchase_bills (vendor invoice number/date entered manually, uniqueness per vendor+FY, snapshots, tax split, ITC eligibility flag per line: eligible|ineligible|blocked-17(5) with a reason field; verify the current rules via web search), purchase_returns/debit notes, reverse-charge purchases, payment allocation reuse from Prompt 9.
- Frontend: bills list, bill editor (reuse the line-editor components; keep shared pieces in features/common or components/common), vendor payments, vendor ledger.
- Stock impact is NOT wired yet; leave a clearly marked integration point (service-level event hook) for Prompt 11.
- Tests as in earlier prompts, including ITC totals aggregation in billing-core.


#  11: Inventory and stock ledger

TASK: features/inventory.
- Schema: stock_movements (append-only ledger: item, date, qty in/out, source doc type/id, warehouse optional, cost), opening stock, stock adjustments with reasons (damage, count correction), warehouses/locations (single default now, structure ready for multiple), batch/serial/expiry as optional flags per item (decide scope against implementation.md; implement batch/expiry only if specified there).
- Valuation: weighted average cost (document the choice; FIFO only if the spec demands). Costing computed deterministically in Rust with integer arithmetic; document the rounding.
- Wire into sales issue/cancel, purchase bill post/cancel, returns, via a transactional service hook (same DB transaction). Negative stock policy as a setting (block/warn/allow).
- Frontend: stock summary, item stock ledger/drill-down, adjustment dialog, low-stock list, the stock column in ItemPicker.
- Tests: ledger reconciliation (sum of movements == current stock), cancel/reverse flows, concurrency, negative stock policy, a property test against a naive oracle.


#  12: Manufacturing (BOM and production)

TASK: Light manufacturing support for SME manufacturers (scope strictly per implementation.md; if it is not specified, implement only the minimum below and list the open questions).
- Schema: bom (finished item, version, components with qty and scrap %), production_orders (draft|in-progress|completed|cancelled), production consumption/output movements into stock_movements, by-product/wastage optional, job-work flag/challans as a documented future item only.
- Services: complete production = consume components + add finished goods in one transaction; cost roll-up of finished goods from component cost + optional labour/overhead as integer paise; shortage check before start.
- Frontend: BOM editor, production order list/detail, a "can I produce N units?" shortage calculator.
- Tests: cost roll-up, scrap math, transactionality (failure mid-way leaves no partial movements), property tests.


#  13: Reports and dashboard

TASK: features/reports + a real dashboard. Now allowed to add one chart library (check peers; prefer a light one that works offline).
- Rust report services (SQL aggregates, paginated, date-range and FY filters): sales register, purchase register, GST summary (output tax vs eligible ITC vs net payable), HSN-wise summary, GSTR-1-style tables (B2B, B2C large/small, CDNR, HSN) and a GSTR-3B-style summary as VIEWS ONLY (no filing). Verify current return formats and thresholds via web search; cite the source/date in docs/REPORTS.md.
- Receivables/payables ageing, party-wise sales, item-wise sales, stock valuation, profit estimate (sales minus cost, labelled an estimate).
- Exports: CSV and XLSX-compatible CSV via Rust (no fs scopes); JSON export in the GST portal offline-tool format only if you can verify the schema from official docs, otherwise list it as NOT done.
- Dashboard: KPIs (sales this month/FY, outstanding, low stock, ITC), a small trend chart, recent invoices; ensure the numbers come from Rust as strings; countUp must not interpolate money.
- Tests: SQL aggregate tests against fixture data, reconciliation tests (register totals == dashboard == ledger totals).


#  14: Backup, restore, export and data safety

TASK: Data safety.
- Manual backup (SQLite online backup API) to a user-chosen location, automatic scheduled/rolling backups on app close and daily to an app-controlled folder with retention settings, integrity check (quick_check/integrity_check + foreign_key_check) after each backup, a checksum + snapshot_metadata (snapshot_id, parent_snapshot_id, device_id, schema_version, app_version, checksum) per the sync-readiness conventions, optional password encryption of backups (choose a vetted Rust crate e.g. age/chacha20poly1305; no homemade crypto; document the key handling).
- Restore: validate the backup (schema_version <= app, checksum), take a safety backup of the current DB first, swap atomically, restart the app; refuse unknown newer schema versions.
- File dialogs: re-attempt adding tauri-plugin-dialog now (check whether the gtk-sys conflict from Prompt 0 is resolved). If not, implement a documented alternative (an export to an app-controlled folder + reveal-in-explorer command via tauri-plugin-opener, narrowly scoped) and report it.
- Full data export (CSV/JSON bundle) for portability.
- UI: Settings > Data & Backup, last-backup status on the dashboard, warnings if no backup in N days.
- Tests: backup/restore round trip with data, corrupted file rejected, newer-schema rejected, interrupted restore leaves the original intact.


#  15: E-invoicing and e-way bill (integration readiness)

TASK: Research and design FIRST, then implement only what can be verified. Use web search for the CURRENT (as of today's date) e-invoice (IRN) turnover thresholds, e-way bill rules/value limits, and the official API/schema versions. Write findings with sources and dates to docs/EINVOICE.md. Do not rely on memory.
- Implement an `integrations/einvoice` module that builds the IRP-compliant invoice JSON from an issued invoice (schema-validated against the official schema if obtainable), plus the same for e-way bill JSON, exportable as a file for manual upload to the portal. This is the offline-first path.
- Direct API integration (GSP/IRP credentials, auth, IRN/QR/ack storage on the invoice, cancellation within the allowed window) only as a design doc plus trait/interface and stubs; secrets must be stored via the OS credential store (not SQLite, not logs, not localStorage). List which GSP to pick as a decision for me.
- Store IRN, ack no/date and signed QR on the invoice via an additive migration that does not break immutability rules (separate table).
- Tests: JSON builder against sample invoices, a schema validation test, secret-handling test (nothing sensitive in logs).


#  16: Android adaptation

TASK: Make the app genuinely usable on Android (Tauri 2 mobile). First check that the Android SDK/NDK/JDK exist; if not, tell me what to install and stop at what you can verify.
- `tauri android init`, Rust targets, `cargo check --target aarch64-linux-android` for the workspace; fix desktop-only code with #[cfg(desktop)] / #[cfg(mobile)] (single-instance etc.); app-data DB path on Android; rusqlite bundled builds with the NDK.
- Responsive UI audit: bottom nav, drawers, 44px targets, virtual keyboard handling in the invoice editor, safe-area insets, back-button behaviour in the hash router, no hover-only interactions.
- File import/export and share-sheet via the appropriate Tauri 2 mobile plugins (check compatibility and the capability scopes); PDF print/share on Android.
- Performance check on a mid-range device/emulator profile: list virtualization, startup time, DB open time; record the numbers in docs/PERFORMANCE.md.
- Signing config as a documented TODO (do not invent keystores).
- Report exactly what was verified on an emulator/device and what was only compile-checked.


#  17: Security hardening, audit and quality pass

TASK: Hardening pass, no new features.
- Re-audit CSP, capabilities (only what is used), IPC command surface (each command validates input, returns safe errors), logging (no PII/credentials; log rotation), panic handling, a DB lock/contention review, and SQL injection review (all queries parameterised).
- `cargo audit`, `cargo deny` (licences/advisories), `npm audit` triage; document the accepted risks. Add them to CI (non-blocking first, then blocking if clean).
- Optional app lock (PIN) with a hashed PIN (argon2) and auto-lock timeout; roles (owner/staff) ONLY if implementation.md specifies; otherwise document as future.
- Audit-log viewer in Settings (read-only, filterable).
- Performance: seed a 50k-invoice / 200k-line fixture DB with a script, measure list/search/report queries, add missing indexes, record results in docs/PERFORMANCE.md; ensure no UI list blocks on large data.
- Accessibility pass (axe tests in RTL for key pages), keyboard-only walkthrough, and i18n completeness check (en/hi key parity test).
- Add Playwright or tauri-driver E2E smoke tests for: setup -> add party -> add item -> issue invoice -> record payment -> backup, only if feasible on windows-latest; otherwise document the gap.


#  18: Packaging, release and updates

TASK: Release engineering.
- Windows installer (NSIS and/or MSI per Tauri 2 bundler), WebView2 bootstrapper handling for offline installs, installer metadata with placeholders for name/identifier/publisher (list as TODOs for me), app icons generation from a single source file I will supply (placeholder for now).
- Code signing: documented process and CI wiring with secrets placeholders; do not invent certificates.
- Auto-update via tauri-plugin-updater with signed update manifests (keys generated by me; document the process). Updates must never run a DB migration without the pre-migration backup (verify with a test).
- Versioning: a single source of truth for the version across package.json/Cargo/tauri.conf; a changelog; a GitHub Actions release workflow (tag -> build artifacts -> draft release).
- Uninstall behaviour: user data retained by default; document it.
- Crash/diagnostic bundle: a user-initiated "export diagnostics" (logs with PII scrubbed + app_info), no telemetry.
- Licensing/activation is OUT of scope; list it as a decision for me.


#  19: Multi-device sync (later, only when you decide)

TASK: Design first, implement only after I approve the design. Read implementation.md's sync section and the sync-readiness conventions in docs/ARCHITECTURE.md.
- Produce docs/SYNC_DESIGN.md comparing options (LAN peer sync, a user-hosted server, cloud relay, snapshot-based sync with the planned snapshot metadata) with the conflict-resolution strategy for each business entity (append-only documents, per-device number series, party/item edits), security (E2E encryption, key management), failure modes, and a migration path. Include the effort estimate and what must change in the current schema (if anything).
- Stop after the design and list the questions I must answer. Do not write sync code yet.
Suggested order

0 → 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → (12 if you serve manufacturers) → 13 → 14 → 15 → 16 → 17 → 18 → 19.
