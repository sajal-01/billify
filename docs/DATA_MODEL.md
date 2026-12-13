# Local SQLite data model

The current application uses the schema in [src-tauri/src/db](../src-tauri/src/db). SQLite `PRAGMA user_version` controls migration order. This guide describes business record relationships and posting behavior. The [v1 specification](../plan-docs/Billify-v1-Product-and-Database-Spec.md) defines the planned shared MongoDB model.

## Schema map

| Migration                            | Purpose                                                                                                         |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------------- |
| [0001](../src-tauri/src/db/0001.sql) | Application metadata and one persisted device identity                                                          |
| [0002](../src-tauri/src/db/0002.sql) | Business profile, fiscal years, parties and openings, items, states, units, taxes, document numbering and audit |
| [0003](../src-tauri/src/db/0003.sql) | Starter GST rates and HSN/SAC entries                                                                           |
| [0004](../src-tauri/src/db/0004.sql) | Sales invoices, credit and debit notes, lines and issuance snapshots                                            |
| [0005](../src-tauri/src/db/0005.sql) | Payment entries and allocations to sales invoices                                                               |
| [0006](../src-tauri/src/db/0006.sql) | Supplier bills and purchase returns, ITC, and allocations to vendor bills                                       |
| [0007](../src-tauri/src/db/0007.sql) | Warehouse and stock movement ledger, item tracking flags and negative-stock policy                              |
| [0008](../src-tauri/src/db/0008.sql) | Versioned BOMs, production orders, and production stock movements                                               |
| [0009](../src-tauri/src/db/0009.sql) | Chart of accounts, balanced journals and reversal references                                                    |
| [0010](../src-tauri/src/db/0010.sql) | Structured e-invoice address snapshots and reserved IRP registration storage                                    |
| [0011](../src-tauri/src/db/0011.sql) | Quotations, pro formas, delivery challans, purchase orders, numbering and per-document template configuration   |
| [0012](../src-tauri/src/db/0012.sql) | Wally conversations, append-only messages, installed model bundles and assistant settings                        |

The local account schema migrates independently in `auth.sqlite`. Business backups and exports cover `billing.sqlite`. [Authentication service](../src-tauri/src/services/auth.rs) · [Recovery scope](DATA_SAFETY.md)

```mermaid
erDiagram
    BUSINESS_PROFILE ||--o{ SALES_INVOICES : owns
    FINANCIAL_YEARS ||--o{ DOCUMENT_SERIES : groups
    DOCUMENT_SERIES ||--o{ SALES_INVOICES : numbers
    DOCUMENT_SERIES ||--o{ PURCHASE_BILLS : numbers
    PARTIES ||--o{ SALES_INVOICES : buys
    PARTIES ||--o{ PURCHASE_BILLS : supplies
    PARTIES ||--o{ PAYMENTS : settles
    SALES_INVOICES ||--o{ SALES_INVOICE_LINES : contains
    PURCHASE_BILLS ||--o{ PURCHASE_BILL_LINES : contains
    SALES_INVOICES ||--o| EINVOICE_ADDRESS_SNAPSHOTS : freezes
    PAYMENTS ||--o{ PAYMENT_ALLOCATIONS : allocates
    SALES_INVOICES |o--o{ PAYMENT_ALLOCATIONS : receives
    PURCHASE_BILLS |o--o{ PAYMENT_ALLOCATIONS : receives
    WAREHOUSES ||--o{ STOCK_MOVEMENTS : locates
    ITEMS ||--o{ STOCK_MOVEMENTS : moves
    ITEMS ||--o{ BOMS : produces
    BOMS ||--o{ PRODUCTION_ORDERS : versions
    JOURNAL_ENTRIES ||--o{ JOURNAL_LINES : contains
    ACCOUNTS ||--o{ JOURNAL_LINES : posts
```

The diagram shows principal links. Allocation constraints require exactly one sales invoice or purchase bill per allocation. The SQL files define every key, index and trigger.

## Catalogue and GST

- Items and services use one UQC unit in the local catalogue. Taxable catalog records require HSN/SAC. Rates use integer basis points and can carry a cess component. Seed entries provide a starting catalogue and must be reviewed for the actual supply and date.
- The Rust tax engine computes applicable CGST, SGST/UTGST or IGST with place of supply, GST registration and treatment. It handles discounts, inclusive or exclusive pricing, the supported cess/RCM cases and explicit round-off.
- Purchase lines separate eligible, ineligible and Section 17(5) blocked ITC. Vendor payable excludes self-assessed reverse-charge tax. For creditable and non-creditable costing, follow the [posting rules](ACCOUNTING_DESIGN.md#purchases).
- Money is stored as integer paise and transferred across IPC as decimal strings. Stock quantities use integer thousandths. Local document dates are `YYYY-MM-DD` and must fit the applicable fiscal period. Audit and system timestamps use UTC.

## Issued documents and payments

- Document identity is separate from the number. Number allocation and the financial-year lock check run inside the write transaction. Cancelled numbers remain allocated.
- Issuing or posting freezes the supplier, customer, item and tax data used for financial history. Governed cancellation preserves the record and adds compensating entries where the source posted to stock or accounts. Credit/debit notes and purchase returns reference their original document.
- Quotations, pro formas, delivery challans and purchase orders can be issued without stock or GL postings. Copy-to-draft actions carry fields into the next document. Linked fulfilment and receipt matching are in the [roadmap](../plan-docs/ROADMAP.md#m2--complete-manual-business-workflows).
- Payments have one recorded mode and can allocate partial or advance payments across multiple open items. Balances derive from source records and allocations. Reversals retain the original and create a compensating payment entry. Allocation edits deactivate earlier rows and insert new rows.
- `einvoice_address_snapshots` captures structured seller and buyer addresses at issuance for eligible invoices. Migration `0010` leaves older issued records intact. `einvoice_registrations` is reserved for live provider results. `document_template_configs` stores per-document layout and presentation overrides separately from posted financial data.

## Stock and manufacture

- Operations use a seeded `wh-main` warehouse. The stock ledger records the warehouse, date, item, direction, quantity, unit cost, running on-hand and weighted-average cost, and source document or adjustment.
- `inventory::record_stock_movement_tx` records all stock changes within the caller's transaction. It checks the fiscal-year lock, applies the configured `block`, `warn` or `allow` stock policy, and writes the audit event. Tests cover append-only history, rollback and concurrent adjustments. [Stock service](../src-tauri/src/services/inventory.rs) · [Inventory tests](../src-tauri/tests/inventory.rs)
- Batch, serial and expiry flags and opening or adjustment metadata are available. Transactional picking, batch balances, transfers and reservations are planned.
- A production order freezes the referenced BOM version. Starting checks material needs. Completing posts component consumption and finished output together with the related journal. Labor and overhead roll into cost. A fallback component purchase price marks estimated output cost, and rounding variance reconciles the movement value and cost. Completed orders use governed reversal.

The local accounting service posts and backfills balanced journals. Use the [reconciliations](ACCOUNTING_DESIGN.md#3-backfill--three-reconciliations) to verify receivables, stock and GST before a migration or restore.
