# Billify Billing Software

Offline-first GST billing, invoicing and inventory management desktop app for Indian SMEs and manufacturers.

## Features

### Platform Foundations

- ✅ Responsive app shell with a desktop sidebar and compact navigation drawer
- ✅ Local owner signup, sign-in, and logout with protected business routes
- ✅ Command palette (Ctrl+K) with navigation, theme, language
- ✅ Light / Dark / System theme with persistence
- ✅ English / Hindi language support (navigation)
- ✅ SQLite database with versioned migrations and pre-migration backups
- ✅ Device identity (UUIDv7, persisted singleton)
- ✅ Typed IPC with auto-generated TypeScript bindings (specta)
- ✅ Live business dashboard: monthly/FY sales, receivables/payables, low stock, book ITC, production in progress, ledger profit, sales trend, and recent invoices; DB diagnostics remain available
- ✅ GSAP animation system with reduced-motion support
- ✅ CSP hardened (restrictive production + dev policies)
- ✅ Single-instance enforcement (desktop)
- ✅ Branding: Billify identity, green accent color system (WCAG AA verified)
- ✅ CI workflow (GitHub Actions: typecheck, lint, test, build, cargo checks)

### Data Safety

- ✅ Native manual backup with optional age passphrase encryption and verified snapshot metadata
- ✅ Daily and normal-exit rolling backups with configurable retention and freshness warnings in Application diagnostics
- ✅ Validated restore with pre-restore safety backup, accounting checks, and atomic SQLite replacement
- ✅ Full CSV/JSON export, including inventory, manufacturing, accounting, and audit tables

See [Data & Backup](docs/DATA_SAFETY.md) for recovery steps, key handling, retention, and platform limitations.

### Core Data (Master Data Foundation)

- ✅ Business profile schema (legal/trade name, GSTIN, PAN, addresses, bank details)
- ✅ Financial years with locking support
- ✅ GST-aligned tax rates (post-rationalization: 0%, 0.25%, 3%, 5%, 18%, 40%)
- ✅ UQC-aligned units of measurement
- ✅ HSN/SAC master (user-extendable, with default tax rates)
- ✅ Indian states and union territories (GST codes 01–38 + 97, 99)
- ✅ Parties (customers/vendors/both) with credit terms and opening balances
- ✅ Items/services with HSN, tax, pricing, stock tracking
- ✅ Document series (per-device, per-FY numbering)
- ✅ Append-only audit log with trigger-enforced immutability
- ✅ Soft-delete via is_active / deleted_at across all business entities

### Financial Engine

- ✅ Pure integer-paise money with strict decimal-string parsing (billing-core)
- ✅ Half-up rounding, overflow protection, negative-zero normalization
- ✅ Indian amount-in-words (lakh/crore grouping)
- ✅ INR formatting with Indian digit grouping (no float coercion)
- ✅ GST calculation engine (GSTIN/PAN checksum, CGST/SGST/UTGST/IGST, inclusive/exclusive, cess, HSN summary, rupee round-off, `calc_invoice_preview`)
- ✅ Chart of accounts and double-entry journal

### Business Setup

On first launch, choose **Create a local account** to register the owner of
this installation. New workspaces open the setup wizard next; existing
workspaces retain their business data and skip completed setup. Only one
owner can register. On the sign-in page, **Remember me** keeps you signed in
when reopening Billify on this device for up to 30 days. Without it, closing
the app ends the session. Logging out clears the remembered sign-in.

The account database (`auth.sqlite`) stays on this installation and is not
included in business backups or exports. Restoring business data does not
restore or replace account credentials. There is no password reset or cloud
account recovery in this release. The app sign-in does not encrypt the local
business database or replace operating-system access controls.

- ✅ Setup wizard UI (registration, GSTIN, addresses, FY, bank/UPI, numbering, router guard)
- ✅ Business profile & logo upload settings
- ✅ Party CRUD screens with address management, duplicate checks, quick-add dialog, and CSV import/export
- ✅ Item/service CRUD with HSN/SAC picker, UQC unit manager, GST rate selection, ItemPicker, and CSV import/export

### Sales & Invoicing

- ✅ Sales invoice & credit/debit note backend (draft/issue/cancel/duplicate, atomic gapless numbering, snapshot & SQLite trigger immutability, FY locks)
- ✅ Sales invoice creation UI with line editor, live Rust preview, autosave, cancel & credit/debit note flows
- ✅ GST-compliant invoice PDF generation (A4, A5 compact, 80 mm thermal, Rule 46/48/53, HSN summary, offline Noto Sans & Devanagari fonts, app exports folder & print preview)
- ✅ UPI QR code on invoices

### Connected Documents

- ⏹️ Quotation → Sales Order → Delivery Challan → Invoice flow
- ✅ Credit/debit notes (backend + UI linked to issued sales invoices)
- ⏹️ Partial fulfilment and document linking

### Purchases & Expenses

- ✅ Vendor bills & purchase returns (debit notes, Section 17(5) ITC classification, reverse-charge self-assessment, vendor invoice duplicate check, vendor ledger integration)
- ⏹️ Expense recording with categories

### Inventory

- ✅ Stock movement ledger (append-only, transactional sales/purchase/return/cancel hooks, opening stock, adjustments)
- 🟡 Batch / serial / expiry tracking (optional per-item flags & movement metadata implemented; per-invoice batch picking deferred)
- ✅ Stock reports (on-hand, low-stock alerts, weighted average cost valuation, configurable negative-stock policy)

### Manufacturing (Light)

- ✅ Single-level BOMs with auto-versioning on referenced edits, basis-point scrap allowances, and self-reference prevention
- ✅ Read-only production feasibility & material requirement calculator with estimated vs WAC costing
- ✅ Production orders (`draft` → `in_progress` → `completed` / governed `cancelled`) with atomic batch stock consumption/output, labour & overhead roll-up, and wastage notes
- ⏹️ Job-work challans (documented future work)

### Payments & Ledgers

- ✅ Receipts and payments with allocation (multi-invoice, partial/advance, TDS & discount adjustments, cheque tracking, governed reversals)
- ✅ Party ledgers and ageing reports (running balance oracle, historical as-of ageing buckets, printable A4 ledger statement)

### Reports & Accounting

- ✅ Double-entry Chart of Accounts (`accounts` with 30 seeded Indian SME accounts + custom accounts) and append-only `journal_entries` / `journal_lines` posted transactionally on every business document
- ✅ Read-only Accounting Reports (`/reports`): Trial Balance, Account Ledger, Day Book, Profit & Loss, Balance Sheet, and live Receivables / Inventory / GST three-way reconciliations
- ✅ Sales/purchase registers, party/item sales, and standalone HSN/SAC summary
- ✅ GST book summary and read-only GSTR-1 / GSTR-3B working views (not filing or portal upload)
- ✅ Receivables/payables ageing and manufacturing-aware stock valuation, production reporting, and gross profit estimate vs ledger P&L
- ✅ Local CSV and Excel-compatible CSV for operational reports (app-controlled exports folder)
- ⏹️ GST Offline Tool JSON (compatible schema not verified)

See [Reports](docs/REPORTS.md) for source dates, report definitions, and reconciliation and export limits.

### Integrations

- ✅ Offline NIC IRP1 e-invoice and standalone NIC e-way bill JSON for supported issued sales invoices ([formats, workflow, and limits](docs/EINVOICE.md))
- ⏹️ Live e-invoice and e-way bill submission, cancellation, and registration intake (design only)
- ⏹️ WhatsApp / email sharing

## Tech Stack

| Layer          | Technology                                             |
| -------------- | ------------------------------------------------------ |
| Frontend       | React 19, TypeScript 6, Vite 8                         |
| Native Runtime | Tauri 2, Rust (Edition 2024)                           |
| Database       | SQLite (rusqlite, bundled)                             |
| Styling        | Tailwind CSS 4, shadcn/ui                              |
| State          | TanStack Query (server), Zustand (UI)                  |
| Forms          | React Hook Form + Zod                                  |
| Navigation     | React Router (hash)                                    |
| IPC Codegen    | tauri-specta / specta                                  |
| Money          | billing-core (integer paise, decimal strings over IPC) |

## Development

```bash
# Frontend
npm ci
npm run dev

# Tauri desktop
npm run tauri dev

# Checks
npm run typecheck
npm run lint
npm run test
npm run build

# Rust (from src-tauri/)
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## License

Check the LICENSE file.
