# Billify Data Model (Master Data Foundation)

This document captures the SQLite relational schema introduced in migrations `0001.sql` through `0009.sql`. All tables use `STRICT` typing, UUIDv7 `TEXT` primary keys for business records, UTC ISO-8601 `created_at`/`updated_at` timestamps, and `device_id` provenance (`docs/ARCHITECTURE.md`).

## Entity-Relationship Diagram

```mermaid
erDiagram
    app_meta {
        TEXT key PK
        TEXT value
    }

    device_info {
        INTEGER singleton PK
        TEXT device_id UK
        TEXT created_at
    }

    states {
        TEXT code PK
        TEXT name
        INTEGER is_ut
        INTEGER is_active
    }

    business_profile {
        TEXT id PK
        TEXT legal_name
        TEXT trade_name
        TEXT gstin
        TEXT pan
        TEXT registration_type
        TEXT state_code FK
        TEXT logo_path
        TEXT negative_stock_policy
        INTEGER is_active
        TEXT deleted_at
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    financial_years {
        TEXT id PK
        TEXT label UK
        TEXT start_date
        TEXT end_date
        INTEGER is_active
        INTEGER is_locked
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    units {
        TEXT code PK
        TEXT description
        INTEGER is_active
    }

    tax_rates {
        TEXT id PK
        INTEGER rate_bps
        INTEGER cess_bps
        TEXT description
        INTEGER is_active
        TEXT effective_from
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    hsn_sac_master {
        TEXT id PK
        TEXT code UK
        TEXT description
        TEXT type
        TEXT default_rate_id FK
        INTEGER is_active
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    parties {
        TEXT id PK
        TEXT name
        TEXT party_type
        TEXT gstin
        TEXT pan
        TEXT billing_state_code FK
        TEXT shipping_state_code FK
        INTEGER credit_days
        INTEGER credit_limit_paise
        INTEGER opening_balance_paise
        TEXT opening_balance_type
        INTEGER is_active
        TEXT deleted_at
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    items {
        TEXT id PK
        TEXT name
        TEXT sku
        TEXT hsn_sac_id FK
        TEXT unit_code FK
        TEXT tax_rate_id FK
        INTEGER sale_price_paise
        INTEGER purchase_price_paise
        INTEGER is_service
        INTEGER track_stock
        INTEGER reorder_level
        INTEGER tax_inclusive
        INTEGER is_active
        TEXT deleted_at
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    document_series {
        TEXT id PK
        TEXT doc_type
        TEXT prefix
        INTEGER next_number
        TEXT financial_year_id FK
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    audit_log {
        TEXT id PK
        TEXT entity
        TEXT entity_id
        TEXT action
        TEXT actor
        TEXT before_json
        TEXT after_json
        TEXT device_id
        TEXT at
    }

    sales_invoices {
        TEXT id PK
        TEXT doc_type
        TEXT linked_invoice_id FK
        TEXT series_id FK
        TEXT doc_number
        TEXT doc_date
        TEXT financial_year_id FK
        TEXT business_id FK
        TEXT party_id FK
        TEXT party_name_snapshot
        TEXT place_of_supply_state_code
        INTEGER total_taxable_paise
        INTEGER total_tax_paise
        INTEGER round_off_paise
        INTEGER grand_total_paise
        TEXT status
    }

    sales_invoice_lines {
        TEXT id PK
        TEXT invoice_id FK
        INTEGER line_no
        TEXT item_id FK
        TEXT item_name_snapshot
        TEXT hsn_sac_snapshot
        TEXT unit_code_snapshot
        TEXT quantity_str
        INTEGER unit_price_paise
        INTEGER taxable_value_paise
        INTEGER gst_rate_bps
        INTEGER cgst_paise
        INTEGER sgst_paise
        INTEGER igst_paise
        INTEGER cess_paise
        INTEGER line_total_paise
    }

    states ||--o{ business_profile : "state_code"
    states ||--o{ parties : "billing/shipping state"
    tax_rates ||--o{ hsn_sac_master : "default_rate_id"
    tax_rates ||--o{ items : "tax_rate_id"
    hsn_sac_master ||--o{ items : "hsn_sac_id"
    units ||--o{ items : "unit_code"
    financial_years ||--o{ document_series : "financial_year_id"
    business_profile ||--o{ sales_invoices : "business_id"
    financial_years ||--o{ sales_invoices : "financial_year_id"
    document_series ||--o{ sales_invoices : "series_id"
    parties ||--o{ sales_invoices : "party_id"
    sales_invoices ||--o{ sales_invoices : "linked_invoice_id (CN/DN)"
    sales_invoices ||--o{ sales_invoice_lines : "invoice_id"
    items ||--o{ sales_invoice_lines : "item_id"

    payments {
        TEXT id PK
        TEXT business_id FK
        TEXT financial_year_id FK
        TEXT party_id FK
        TEXT series_id FK
        TEXT doc_number
        TEXT payment_type
        TEXT payment_date
        TEXT mode
        TEXT cheque_status
        INTEGER amount_paise
        INTEGER tds_paise
        INTEGER discount_allowed_paise
        TEXT status
        INTEGER is_reversal
        TEXT reversed_payment_id FK
    }

    payment_allocations {
        TEXT id PK
        TEXT payment_id FK
        TEXT invoice_id FK
        TEXT purchase_bill_id FK
        INTEGER amount_paise
        INTEGER tds_paise
        INTEGER discount_allowed_paise
        INTEGER is_active
    }

    purchase_bills {
        TEXT id PK
        TEXT doc_type
        TEXT linked_bill_id FK
        TEXT series_id FK
        TEXT doc_number
        TEXT vendor_invoice_no
        TEXT vendor_invoice_date
        TEXT bill_date
        TEXT vendor_id FK
        TEXT supplier_registration_type
        INTEGER is_reverse_charge
        INTEGER total_taxable_paise
        INTEGER total_tax_paise
        INTEGER grand_total_paise
        INTEGER vendor_payable_paise
        INTEGER eligible_itc_paise
        INTEGER ineligible_itc_paise
        INTEGER blocked_itc_17_5_paise
        TEXT status
    }

    purchase_bill_lines {
        TEXT id PK
        TEXT bill_id FK
        INTEGER line_no
        TEXT item_id FK
        INTEGER taxable_value_paise
        INTEGER total_tax_paise
        INTEGER line_total_paise
        TEXT itc_eligibility
        TEXT itc_reason
    }

    parties ||--o{ payments : "party_id"
    financial_years ||--o{ payments : "financial_year_id"
    document_series ||--o{ payments : "series_id"
    payments ||--o| payments : "reversed_payment_id"
    payments ||--o{ payment_allocations : "payment_id"
    sales_invoices ||--o{ payment_allocations : "invoice_id"
    purchase_bills ||--o{ payment_allocations : "purchase_bill_id"
    parties ||--o{ purchase_bills : "vendor_id"
    financial_years ||--o{ purchase_bills : "financial_year_id"
    document_series ||--o{ purchase_bills : "series_id"
    purchase_bills ||--o{ purchase_bill_lines : "bill_id"
    items ||--o{ purchase_bill_lines : "item_id"

    warehouses {
        TEXT id PK
        TEXT name UK
        TEXT code UK
        INTEGER is_default
        INTEGER is_active
        TEXT deleted_at
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    stock_movements {
        TEXT id PK
        TEXT item_id FK
        TEXT warehouse_id FK
        TEXT movement_date
        TEXT direction
        INTEGER quantity_thousandths
        TEXT source_doc_type
        TEXT source_doc_id
        TEXT source_line_id
        INTEGER unit_cost_paise
        INTEGER running_stock_thousandths
        INTEGER running_wac_paise
        TEXT reason
        TEXT batch_no
        TEXT serial_no
        TEXT expiry_date
        TEXT idempotency_key UK
        TEXT device_id
        TEXT created_at
    }

    items ||--o{ stock_movements : "item_id"
    warehouses ||--o{ stock_movements : "warehouse_id"

    boms {
        TEXT id PK
        TEXT finished_item_id FK
        INTEGER version
        INTEGER is_active
        TEXT notes
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    bom_components {
        TEXT id PK
        TEXT bom_id FK
        INTEGER line_no
        TEXT component_item_id FK
        INTEGER qty_thousandths
        INTEGER scrap_bp
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    production_orders {
        TEXT id PK
        TEXT series_id FK
        TEXT doc_number UK
        TEXT status
        TEXT bom_id FK
        INTEGER bom_version
        TEXT finished_item_id FK
        TEXT financial_year_id FK
        INTEGER planned_qty_thousandths
        INTEGER produced_qty_thousandths
        TEXT start_date
        TEXT completion_date
        INTEGER labour_cost_paise
        INTEGER overhead_cost_paise
        INTEGER total_cost_paise
        INTEGER unit_cost_paise
        INTEGER rounding_remainder_paise
        INTEGER cost_estimated
        INTEGER wastage_qty_thousandths
        TEXT wastage_notes
        TEXT notes
        TEXT cancel_reason
        TEXT started_at
        TEXT completed_at
        TEXT cancelled_at
        TEXT idempotency_key UK
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    production_order_components {
        TEXT id PK
        TEXT production_order_id FK
        INTEGER line_no
        TEXT component_item_id FK
        TEXT item_name_snapshot
        TEXT unit_code_snapshot
        INTEGER bom_qty_thousandths
        INTEGER scrap_bp
        INTEGER required_qty_thousandths
        INTEGER consumed_qty_thousandths
        INTEGER unit_cost_paise
        INTEGER line_cost_paise
        INTEGER is_cost_estimated
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    items ||--o{ boms : "finished_item_id"
    boms ||--o{ bom_components : "bom_id"
    items ||--o{ bom_components : "component_item_id"
    document_series ||--o{ production_orders : "series_id"
    boms ||--o{ production_orders : "bom_id"
    items ||--o{ production_orders : "finished_item_id"
    financial_years ||--o{ production_orders : "financial_year_id"
    production_orders ||--o{ production_order_components : "production_order_id"
    items ||--o{ production_order_components : "component_item_id"

    accounts {
        TEXT id PK
        TEXT code UK
        TEXT name UK
        TEXT type
        TEXT parent_id FK
        INTEGER is_system
        INTEGER is_active
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    journal_entries {
        TEXT id PK
        TEXT entry_date
        TEXT source_doc_type
        TEXT source_doc_id
        TEXT narration
        TEXT financial_year_id FK
        TEXT status
        TEXT reverses_entry_id FK
        TEXT reversed_by_entry_id FK
        TEXT reversal_reason
        TEXT idempotency_key UK
        TEXT device_id
        TEXT created_at
        TEXT updated_at
    }

    journal_lines {
        TEXT id PK
        TEXT journal_entry_id FK
        INTEGER line_no
        TEXT account_id FK
        INTEGER debit_paise
        INTEGER credit_paise
        TEXT party_id FK
        TEXT description
        TEXT device_id
        TEXT created_at
    }

    accounts ||--o{ accounts : "parent_id"
    financial_years ||--o{ journal_entries : "financial_year_id"
    journal_entries ||--o{ journal_entries : "reverses_entry_id"
    journal_entries ||--o{ journal_lines : "journal_entry_id"
    accounts ||--o{ journal_lines : "account_id"
    parties ||--o{ journal_lines : "party_id"
```

## Key Invariants & Policies

1. **Snapshot Immutability for Historical Documents (`implementation.md` Section 4)**:
   - Master data records (`items`, `parties`, `hsn_sac_master`, `tax_rates`, `business_profile`) are mutable for **future** drafts and transactions only.
   - Changing `tax_rate_id`, `hsn_sac_id`, `sale_price_paise`, or `unit_code` on an item (or editing/deactivating a party) **never** alters previously posted documents.
   - `sales_invoices` and `sales_invoice_lines` store complete supplier, party, and item snapshots (`party_name_snapshot`, `party_gstin_snapshot`, `item_name_snapshot`, `hsn_sac_snapshot`, `unit_code_snapshot`, `gst_rate_bps`, etc.) refreshed at issue time and frozen thereafter by SQLite triggers (`sales_invoices_immutable_when_issued`, `sales_invoices_immutable_when_cancelled`, `sales_invoice_lines_no_*_non_draft`).
2. **Credit & Debit Notes (Single Table with `doc_type`)**:
   - `sales_invoices` handles `sales_invoice`, `credit_note`, and `debit_note` via `doc_type` and `linked_invoice_id`, reusing identical snapshot, GST split, round-off, numbering series, and immutability trigger machinery.
   - Notes must reference an `issued` `sales_invoice` for the same `party_id`, require `note_reason` on issue, and cumulative issued `credit_note` totals cannot exceed the linked invoice's `grand_total_paise`.
3. **Financial Year Lock & Back-Dating Rules**:
   - All mutations on `sales_invoices` refuse writes when `financial_years.is_locked = 1` (`FY_LOCKED`).
   - `doc_date` (`YYYY-MM-DD`) must fall within `[financial_years.start_date, financial_years.end_date]`. Back-dating within an unlocked FY is permitted (and notes cannot precede their linked invoice's `doc_date`).
4. **Gapless Numbering & Cancellation**:
   - `issue_sales_invoice` allocates `{prefix}-{next_number:04}` and increments `document_series.next_number` inside `TransactionBehavior::Immediate`.
   - `cancel_sales_invoice` requires a non-empty `cancel_reason`, preserves the allocated `doc_number`, and permanently locks the row. Hard deletion is blocked by `sales_invoices_no_delete`.
5. **Money, Rates & Quantities (`billing-core`)**:
   - All money columns (`*_paise`) are `INTEGER` paise; no `REAL` or floating-point columns exist anywhere.
   - All GST/cess rates (`rate_bps`, `cess_bps`) are `INTEGER` basis points (`100` bps = `1%`).
   - All stock quantities use **one fixed scale of 3 decimal places stored as integer thousandths** (`1.000` = `1_000` thousandths via `billing_core::stock::parse_quantity_thousandths`). `stock_movements.quantity_thousandths` (`> 0`) and `stock_movements.running_stock_thousandths` store integer thousandths; `sales_invoice_lines.quantity_str` and `purchase_bill_lines.quantity_str` enforce `scale() <= 3`; `items.reorder_level` is an integer unit threshold multiplied by `1000` in SQL comparisons.
6. **Soft Deletes & Append-Only Audit**:
   - Business master records (`business_profile`, `parties`, `items`) use `is_active` (`0`/`1`) and `deleted_at` instead of `DELETE`.
   - `audit_log` enforces append-only immutability via SQLite `BEFORE UPDATE` and `BEFORE DELETE` triggers (`audit_log_no_update`, `audit_log_no_delete`).
7. **Partial Uniqueness**:
   - `idx_parties_gstin`: `UNIQUE(gstin) WHERE gstin IS NOT NULL AND is_active = 1`.
   - `idx_items_sku`: `UNIQUE(sku) WHERE sku IS NOT NULL AND is_active = 1`.
   - `idx_sales_invoices_doc_number`: `UNIQUE(financial_year_id, doc_type, doc_number) WHERE doc_number IS NOT NULL`.
   - `idx_payments_doc_number`: `UNIQUE(financial_year_id, payment_type, doc_number)`.
   - `idx_payment_alloc_active`: `UNIQUE(payment_id, invoice_id) WHERE is_active = 1`.
8. **No Stored Mutable Party or Invoice Balances (`0005.sql`)**:
   - Party balances, open invoice dues, unallocated advances, historical ageing buckets, and chronological ledger running balances are always derived in Rust (`billing_core::ledger` + `services::payments`) from source records (`parties`, `sales_invoices`, `payments`, `payment_allocations`) and filtered by `as_of_date`. No cached balance columns exist on `parties` or `sales_invoices`.
9. **Immutability & Reversals for Payments**:
   - `payments_no_delete` and `payment_allocations_no_delete` block SQL `DELETE`.
   - `reverse_payment` marks the original row `status = 'reversed'`, soft-deactivates active allocations (`is_active = 0`), and inserts an immutable reversing `payments` entry (`is_reversal = 1`, `reversed_payment_id`) with its own gapless number so point-in-time historical ledgers remain accurate.
10. **Purchases, Vendor Invoice Uniqueness & Section 17(5) ITC (`0006.sql`)**:

- `purchase_bills` (`purchase_bill` | `purchase_return`) and `purchase_bill_lines` enforce immutability on `posted` and `cancelled` rows via SQLite triggers, and forbid `DELETE`.
- `idx_purchase_bills_vendor_inv_unique` prevents duplicate non-cancelled vendor invoice numbers (`COLLATE NOCASE`) within `(vendor_id, financial_year_id, doc_type)`.
- `payment_allocations` supports exactly one target (`invoice_id` XOR `purchase_bill_id`) via `CHECK` constraint and `idx_payment_alloc_bill_active` for vendor bill settlements.
- `eligible_itc_paise`, `ineligible_itc_paise`, and `blocked_itc_17_5_paise` store exact Rust ITC sums (`billing_core::itc::aggregate_purchase_itc`); `vendor_payable_paise` excludes self-assessed GST when `is_reverse_charge = 1`.

11. **Inventory, Warehouses & Append-Only Stock Ledger (`0007.sql`)**:

- `warehouses`: stores physical stock locations with a seeded default warehouse (`wh-main` / `MAIN`) and partial uniqueness `idx_warehouses_single_default` (`is_default = 1 AND is_active = 1`). Hard deletes are blocked by `warehouses_no_delete`.
- `stock_movements`: append-only ledger enforcing immutability via `stock_movements_no_update` and `stock_movements_no_delete`. Both `quantity_thousandths` and `running_stock_thousandths` store integer thousandths (3 decimal places); `unit_cost_paise` and `running_wac_paise` store integer paise.
- `stock_movements.source_doc_type` _(the schema column corresponding to `source_type`)_ restricts origin types via SQLite `CHECK` constraint to:
  - `'opening_stock'`
  - `'sales_invoice'`, `'sales_invoice_cancel'`
  - `'credit_note'`, `'credit_note_cancel'`
  - `'debit_note'`, `'debit_note_cancel'`
  - `'purchase_bill'`, `'purchase_bill_cancel'`
  - `'purchase_return'`, `'purchase_return_cancel'`
  - `'adjustment'`
  - `'production_consume'`, `'production_output'`, `'production_reversal'`
- Financial-year lock (`financial_years.is_locked = 1`) and `audit_log` (`entity = 'stock_movements'`) are enforced on every stock mutation inside `inventory::record_stock_movement_tx`.
- `items` adds optional `track_batch`, `track_serial`, and `has_expiry` flags (`0` by default); `business_profile` adds `negative_stock_policy` (`'block' | 'warn' | 'allow'`, defaulting to `'warn'`).

12. **Light Manufacturing, BOMs & Production Orders (`0008.sql`)**:

- `document_series` is rebuilt to allow `'production'` and backfills `'PROD'` per existing `financial_year`; `stock_movements` is rebuilt preserving all triggers and indexes to add `'production_consume'`, `'production_output'`, and `'production_reversal'`.
- `boms` & `bom_components`: single-level BOM (`component_item_id != finished_item_id` enforced by `bom_components_no_self_reference_insert/update` triggers), one active BOM per finished item (`idx_boms_one_active_per_item`), `scrap_bp` (`0..10000` basis points), and immutability once referenced by any production order (`bom_components_no_update_when_used`, `bom_components_no_delete_when_used`; editing creates a new version). Hard deletes are blocked by `boms_no_delete`.
- `production_orders` & `production_order_components`: `draft -> in_progress -> completed`, or `cancelled` from `draft` / `in_progress` / `completed`. Starting verifies component shortages per `business_profile.negative_stock_policy` without moving stock. Completing atomically posts all `production_consume` and `production_output` ledger entries via `inventory::post_stock_movements`, snapshots line costs (`WAC -> purchase_price_paise` fallback setting `cost_estimated = 1`; blocks if both `0`), adds optional `labour_cost_paise` and `overhead_cost_paise`, and computes integer `unit_cost_paise` (rounded half-up) plus exact `rounding_remainder_paise = total_cost_paise - stock_valuation_paise(produced_qty_thousandths, unit_cost_paise)`.
- Completed orders only allow governed transition to `cancelled` (with non-empty `cancel_reason`, preserving `doc_number`, posting compensating `production_reversal` movements); cancelled orders and all `production_order_components` rows are frozen by SQLite triggers. All write commands refuse locked financial years.

13. **Double-Entry Chart of Accounts & Append-Only Journals (`0009.sql`)**:

- `accounts`: seeds 30 Indian SME system accounts (`is_system = 1`) covering cash, bank, AR, AP, inventory, input/output CGST/SGST/IGST/Cess, RCM output payable, TDS receivable/payable, owner capital, opening balance equity, sales/returns/discounts, COGS, service purchases, inventory adjustments, round-off, production labour/overhead absorption, and production rounding variance. Custom (`is_system = 0`) accounts can be added or deactivated; `accounts_no_delete` forbids hard delete and `accounts_protect_system` forbids mutating or deactivating system accounts.
- `journal_entries` & `journal_lines`: every line stores integer `debit_paise` or `credit_paise` constrained by `CHECK ((debit_paise > 0 AND credit_paise = 0) OR (credit_paise > 0 AND debit_paise = 0))`. `accounting::post_journal_tx` enforces unlocked financial years, active accounts, strict `sum(debits) == sum(credits)` in Rust (`billing_core::accounting`) and via deferred SQLite verification in the same `Immediate` transaction.
- Immutability triggers (`journal_entries_no_delete`, `journal_entries_immutable_when_posted`, `journal_entries_immutable_when_reversed`, `journal_lines_no_update`, `journal_lines_no_delete`) prevent deleting or altering posted rows except governed `posted -> reversed` links paired with compensating reversing entries.
- Blocked 17(5) and ineligible purchase ITC taxes are added into the purchase line cost (`Inventory` or `Purchases & Service Expenses`), stock-linked entries sync to `stock_movements` valuation deltas (`Inventory GL == stock valuation`), and `backfill_on_open_connection` backfills prior documents idempotently on migration upgrade.
