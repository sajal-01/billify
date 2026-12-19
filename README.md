# Billify

Billify is an offline-first desktop app for GST billing, inventory and bookkeeping for Indian businesses. It runs one active business per installation and stores business data locally.

## What works today

- **Billing and purchases.** Issue GST and non-GST invoices, credit and debit notes, vendor bills and purchase returns. Prepare reverse-charge self-invoices from eligible posted vendor bills and bill construction work against projects and work orders. Create quotations, pro formas, delivery challans and purchase orders, and convert supported documents into a new draft. Print invoices in A4, A5 or thermal format.
- **Counter billing.** Scan barcodes or search items, hold carts, and split a sale across cash, card, UPI and bank payments. Print thermal receipts and process returns through linked credit notes.
- **Inventory.** Manage items, alternate units, barcodes, price lists, discounts, variants and multiple stock locations. Track batches, expiry dates and serial numbers, and review stock ageing and reorder reports. Record transfers and single-level production orders.
- **Books and payments.** Allocate receipts and payments, review ageing and financial statements, reconcile imported bank statements, and track post-dated cheques. Track sales order fulfilment, commissions, cost centres and expenses. Recurring schedules create drafts for review, not issued invoices.
- **GST preparation.** Review GSTR-1 pre-filing checks, GSTR-3B values by official V5.8 table/row/column labels and printable/CSV working reports, and export GSTR-1 section CSV files in the official V2.2 layout (direct portal JSON remains blocked until an official-tool-generated JSON is supplied). Reconcile purchase bills against mapped CSV/XLSX data, Purchase Register v2.4 files or the verified IMS Offline Utility download JSON. Flag possible matches and duplicates for review, record IMS accept/reject/pending decisions, export a reconciliation XLSX report, the Purchase Register v2.4 template and the verified IMS decision JSON, and export supported e-invoice and e-way bill files for manual portal use. Billify does not file returns or submit documents to the portal.
- **Insight and GSTIN checks.** Profitability by bill, party, item and godown using the cost recorded at sale, top/slow sellers, cash-versus-credit and payment-mode summaries, MSME payables ageing with "Confirm with CA", and CSV/XLSX exports. Validate GSTINs offline, look up status on the GST portal, record verification status, and create or update parties from imported files (an optional user-configured licensed lookup provider is off by default).
- **Editions, notifications and OTA updates.** One binary runs in a Free (offline) or Cloud edition, shown in the account menu; the developer switch is available only in `dev` channel builds. The notification center persists system items and supports configurable toast notifications (on/off, six positions). The Tauri updater handles signed full-package updates with a version chip and update panel in the header for Cloud and a manual Updates section in Settings for both editions; Free makes no background network calls. See `docs/RELEASING.md` and `docs/DEV-FEATURES.md` at the workspace root for the release process and build-channel rules.
- **Local controls and recovery.** Set up user roles and approvals, review the audit log, and create or restore local backups. Save PDFs for manual sharing and prepare payment reminders without sending them automatically.
- **Wally.** The in-app assistant can look up records, prepare drafts, record receipts/payments, adjust stock, convert documents and run multi-step jobs through the same Rust services as the screens, under the Agent mode you choose (Ask for approval, Approve for me, Full access). Sensitive writes are bound to an approval card and verified from committed records; delete, restore, backup, data export, users/roles, licences and mode/policy changes stay user-only in every mode. The full-screen chat includes a document preview panel and approvals inbox.

See [Release status](documentation/RELEASE_STATUS.md) for supported workflows and limits, and [Performance notes](documentation/audit/12-perf.md) for recorded measurements.

## Run locally

Use Node.js 24, npm and the [Tauri development prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. From the repository root:

```sh
npm ci
npm run tauri dev
```

On first launch, choose **Create a local account** and complete business setup. An existing workspace retains its data. **Remember me** keeps you signed in locally for up to 30 days. To move business data to another installation, register an owner there and follow [Data & Backup](documentation/DATA_SAFETY.md).

Run the same frontend and Rust checks as CI before submitting changes:

```sh
npm run typecheck
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The interface uses React and TypeScript. Typed Tauri commands call Rust services that validate business records, calculate amounts and handle SQLite transactions. See [Architecture](documentation/ARCHITECTURE.md).

## Documentation

| Guide | Use it for |
| --- | --- |
| [Documentation index](documentation/README.md) | Browse user and developer guides |
| [Product overview](documentation/PRODUCT_OVERVIEW.md) | Understand the desktop workflows and how data is stored |
| [Release status](documentation/RELEASE_STATUS.md) | Check what's available and what still requires manual work |
| [Wally assistant](documentation/WALLY.md) | See what the assistant can draft and what requires your confirmation |
| [Native Wally release gate](documentation/WALLY-RELEASE-GATE.md) | Build and verify the packaged offline assistant |
| [Commercial documents](documentation/DOCUMENTS.md) | Understand document types, conversions and stock effects |
| [Validation](documentation/VALIDATION.md) | Automated checks and installed-app verification |

## License

Billify is available under the [GNU AGPL v3.0](LICENSE), with the additional terms in [NOTICE](NOTICE), or under a separate [commercial agreement](documentation/COMMERCIAL-AGREEMENT.md). See the [distribution terms](documentation/DISTRIBUTION_TERMS.md) for details.

For vulnerability reporting and desktop security, see [Security](SECURITY.md).
