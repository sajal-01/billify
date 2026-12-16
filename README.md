# Billify

Billify is an offline-first GST billing, stock and bookkeeping desktop app for Indian businesses. The [v1 launch spec](plan-docs/Billify-v1-Product-and-Database-Spec.md) extends it to a shared business platform with retail POS and a nine-language master AI agent.

## What works today

- **Business setup.** Create one local owner account and set up one business with its GST profile, financial year, numbering, bank details and invoice branding.
- **Billing and purchase documents.** Issue GST and non-GST invoices, credit and debit notes, vendor bills and purchase returns. Raise an immutable recipient-generated RCM self-invoice (`RCMDOM` or `RCMIMP`) from a posted reverse-charge vendor bill under its own `RCM` series. Bill construction work against projects and work orders with running-account quantities, retention and other deductions. Draft quotations, pro formas, delivery challans and purchase orders as non-accounting documents with their own series and statuses, then convert them into the next draft with lineage: quotation to pro forma, invoice or construction invoice, pro forma to invoice, challan to invoice, and purchase order to vendor bill. Print invoice PDFs in A4, A5 or thermal format with UPI payment QR, switch between statutory, Classic and Modern Banner layouts, and print the selected copy set (original, duplicate, triplicate) in one PDF.
- **Commercial document behaviour.** Quotations keep revisions and expire; pro formas request an advance under a "not a tax invoice" legend and lock once paid or converted; delivery challans move stock by purpose, print consignee, transporter and consignor copies, and record receiver acknowledgement; purchase orders track received and pending quantities from linked vendor bills. Quotations, pro formas and purchase orders never enter sales or purchase registers, GST views, ageing, journals or stock; of these documents, only a stock-moving challan changes stock, and an invoice raised from it does not move the same stock again.
- **Assistant document drafting.** Wally can resolve parties and items, price and validate a draft with the same Rust tax engine the forms use, create or update a draft, and convert a quotation, pro forma, issued challan or purchase order into the next draft. The agent has no issue, cancel, delete, restore or backup tool: every agent write is audit-logged as `agent:<session>`, drafts carry a `created_by_agent` flag until the user saves them, and only the user's own issue confirmation can issue a document.
- **Customers, suppliers and inventory.** Manage parties, goods and services, units and HSN/SAC, with category, brand and MRP on each item. Give an item a base unit plus up to two alternates with exact integer ratios (buy in cartons, sell in pieces), store many barcodes per item for keyboard-wedge scanning, and print Code128 barcode labels. GST rates can be effective-dated per HSN so an issued document keeps the rate it was billed at. Bulk-edit price, tax rate, category and brand; import and export items from CSV including the new fields. Record opening stock and adjustments, track low stock and weighted-average valuation, and run single-level BOM and production orders. Keep several godowns with their own GSTIN and negative-stock policy; choose the godown on sales, purchase and production documents (hidden when only one exists), filter the stock summary and item ledger by godown, and move stock between godowns with a printable transfer note that posts two ledger movements and reverses on cancel without touching GST, journals or valuation. Track batches, expiry dates and serial numbers per item: receipts create the batch and serial register entries, issues pick a batch with a first-expiry-first-out suggestion, an over-pick or a second receipt of the same serial is refused, expired batches block or warn by setting, and every issued line keeps the batch and serial it was billed with. Search serial history, record warranty dates, see batches expiring in 30/60/90 days, and assign existing stock to a batch or serial before turning tracking on. Build a variant matrix from size, colour or custom axes, where each variant is an ordinary child item with its own SKU, barcode, price and stock, and enter variant quantities on a sales or purchase line from one grid. Run quantity-slab price lists with effective dates, assign them to parties, and set party-item special prices; one resolver picks the price by precedence (typed, party-item, party list, default list, item) and records the source on every issued line. Apply compound discounts in order, run buy-X-get-Y and date-bound item or category schemes with free goods printed as their own zero-priced line, and warn or block at issue on a credit limit or overdue invoices. Analyse stock with FIFO-layer ageing buckets, slow-moving and dead stock over a configurable window, and a per-godown reorder report with suggested quantities; the analyses read the ledger only and never change weighted-average valuation.
- **POS counter billing.** Open the full-screen POS counter from Sales for a keyboard-only till: scan a barcode or search an item (Enter adds, quantity and price editable), default to the shared walk-in customer or switch to a named party, and split payment across cash, card, UPI and bank. Checkout issues the GST invoice and records each tender as a posted receipt allocated to that bill in one Rust transaction, so a failed tender leaves no bill and no receipt; an idempotency key stops a double submit billing twice, and an issued bill keeps its immutability triggers. Hold and recall carts without consuming a number or moving stock. Print the 80 mm thermal receipt on issue; a UPI QR with the exact amount is shown only when the cashier confirms the UPI tender, and returns or exchanges open the existing credit-note service linked to the bill. The walk-in customer is counter-only: it cannot be billed on credit and is excluded from ageing, reminders and credit-limit checks.
- **Sharing and payment reminders.** Share an invoice, purchase bill or party ledger from an offline Share dialog: save the PDF on this device, reveal it in the folder, edit a message and open WhatsApp (`wa.me`) or email (`mailto:`) with the user pressing send (Billify cannot attach the file for them). The Payment reminders page lists overdue bills by age bucket (0–30, 31–60, 61–90, 90+) with phone/email, per-party opt-out and last-reminded date, and English/Hindi templates; only an explicit user action marks a party reminded, and a settled bill drops off the list. Bills falling due (within a configurable window, default 7 days) are computed once when the app opens and appear as in-app notifications. Phone numbers are normalised with the existing phone helper, and share URLs are built and allowlisted in Rust so only `https://wa.me/` and `mailto:` can open.
- **Collections and books.** Record and allocate receipts and payments, including partial settlements and advances. Review party ledgers and ageing, double-entry journals, trial balance, P&L, balance sheet, operational reports and GST working summaries.
- **Data and GST export.** Create and restore local backups with optional passphrase protection, save a ZIP of business tables as CSV and JSON, and export supported NIC e-invoice and e-way bill JSON for manual portal use. RCM self-invoices export as `RCMDOM`/`RCMIMP` only when the business profile marks e-invoicing as applicable; NIC has not published an RCM bulk template, so confirm portal acceptance. After registering on the IRP, import the signed response to store the IRN and signed QR, print them on every A4, A5 and 80 mm layout and PDF, track invoices still missing an IRN against the 30-day reporting limit when the business declares turnover of ₹10 crore or more, and record a portal cancellation within 24 hours as a separate audit event. Signature verification is labelled "unverified" because no official public key is published offline. Delivery-challan e-way export stays disabled until verified NIC challan codes are added, and the command reports `GST_EXPORT_UNSUPPORTED` rather than guessing them.
- **Performance.** Invoice editors stay responsive with 200 lines: memoised line rows, a debounced preview call and route-level code splitting cut the main bundle by 13%. Targets, measurements and reproducibility notes live in [docs/audit/12-perf.md](docs/audit/12-perf.md).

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
| [Commercial documents](docs/DOCUMENTS.md)                                         | Document types, statuses, conversions, stock effects and guard rules             |
| [Validation](docs/VALIDATION.md)                                                  | Automated checks and installed-app verification                                  |

## License

Billify is dual-licensed under AGPL-3.0-only or a commercial agreement. See the repository terms and attribution. [LICENSE](LICENSE) · [NOTICE](NOTICE) · [Commercial license](COMMERCIAL-LICENSE.md)
