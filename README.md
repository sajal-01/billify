# Billify

Billify is an offline-first GST billing, stock and bookkeeping desktop app for Indian businesses. The [v1 launch spec](plan-docs/Billify-v1-Product-and-Database-Spec.md) extends it to a shared business platform with retail POS and a nine-language master AI agent.

## What works today

- **Business setup.** Create one local owner account and set up one business with its GST profile, financial year, numbering, bank details and invoice branding.
- **Billing and purchase documents.** Issue GST and non-GST invoices, credit and debit notes, vendor bills and purchase returns. Create and print quotations, pro formas, delivery challans and purchase orders, and copy them into drafts for the next step. Print invoice PDFs in A4, A5 or thermal format with UPI payment QR, switch between statutory, Classic and Modern Banner layouts, and print the selected copy set (original, duplicate, triplicate) in one PDF.
- **Customers, suppliers and inventory.** Manage parties, goods and services, units and HSN/SAC. Import parties and items from CSV. Record opening stock and adjustments, track low stock and weighted-average valuation, and run single-level BOM and production orders.
- **Collections and books.** Record and allocate receipts and payments, including partial settlements and advances. Review party ledgers and ageing, double-entry journals, trial balance, P&L, balance sheet, operational reports and GST working summaries.
- **Data and GST export.** Create and restore local backups with optional passphrase protection, save a ZIP of business tables as CSV and JSON, and export supported NIC e-invoice and e-way bill JSON for manual portal use.

Billify currently runs these workflows on local SQLite. Multi-business access, linked fulfilment, retail POS and device sync, live provider integrations, and the master agent are planned milestones. [Implementation roadmap](plan-docs/ROADMAP.md) · [Current validation](docs/VALIDATION.md)

## Run locally

Use Node.js 24, npm and the [Tauri development prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. Install dependencies at the repository root and start the desktop app.

```sh
npm ci
npm run tauri dev
```

On first launch, choose **Create a local account**. New workspaces open the business setup wizard. An existing workspace retains its data. **Remember me** persists local sign-in across app restarts for up to 30 days. To move business data to another installation, register an owner there and use [Data & Backup](docs/DATA_SAFETY.md).

Run the same frontend and Rust checks as CI before submitting changes.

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

React and TypeScript own the interface. Tauri IPC calls typed Rust services, and Rust owns business validation, financial arithmetic and SQLite transactions. [Architecture](docs/ARCHITECTURE.md)

## Documentation

| Guide                                                                             | Use it for                                                                       |
| --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| [Implementation roadmap](plan-docs/ROADMAP.md)                                    | Milestones, dependencies, master-agent design and launch gates                   |
| [v1 product and database spec](plan-docs/Billify-v1-Product-and-Database-Spec.md) | Launch workflows, planned schema and acceptance scenarios                        |
| [Current documentation](docs/README.md)                                           | Architecture, data model, accounting, reports, GST export, security and recovery |
| [Validation](docs/VALIDATION.md)                                                  | Automated checks and installed-app verification                                  |

## License

Billify is dual-licensed under AGPL-3.0-only or a commercial agreement. See the repository terms and attribution. [LICENSE](LICENSE) · [NOTICE](NOTICE) · [Commercial license](COMMERCIAL-LICENSE.md)
