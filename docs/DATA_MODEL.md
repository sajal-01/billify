# Billify Data Model (Master Data Foundation)

This document captures the SQLite relational schema introduced in migrations `0001.sql`, `0002.sql`, and `0003.sql`. All tables use `STRICT` typing, UUIDv7 `TEXT` primary keys for business records, UTC ISO-8601 `created_at`/`updated_at` timestamps, and `device_id` provenance (`docs/ARCHITECTURE.md`).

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

    states ||--o{ business_profile : "state_code"
    states ||--o{ parties : "billing/shipping state"
    tax_rates ||--o{ hsn_sac_master : "default_rate_id"
    tax_rates ||--o{ items : "tax_rate_id"
    hsn_sac_master ||--o{ items : "hsn_sac_id"
    units ||--o{ items : "unit_code"
    financial_years ||--o{ document_series : "financial_year_id"
```

## Key Invariants & Policies

1. **Snapshot Immutability for Historical Documents (`implementation.md` Section 4)**:
   - Master data records (`items`, `parties`, `hsn_sac_master`, `tax_rates`, `business_profile`) are mutable for **future** drafts and transactions only.
   - Changing `tax_rate_id`, `hsn_sac_id`, `sale_price_paise`, or `unit_code` on an item (or editing/deactivating a party) **never** alters previously posted documents.
   - All posted sales/purchase documents snapshot item description, HSN/SAC code, unit code, price in paise, tax rate in basis points, and party GSTIN/address at posting time.
2. **Money & Rates**:
   - All money columns (`*_paise`) are `INTEGER` paise; no `REAL` or floating-point columns exist anywhere.
   - All GST/cess rates (`rate_bps`, `cess_bps`) are `INTEGER` basis points (`100` bps = `1%`).
3. **Soft Deletes & Append-Only Audit**:
   - Business master records (`business_profile`, `parties`, `items`) use `is_active` (`0`/`1`) and `deleted_at` instead of `DELETE`.
   - `audit_log` enforces append-only immutability via SQLite `BEFORE UPDATE` and `BEFORE DELETE` triggers (`audit_log_no_update`, `audit_log_no_delete`).
4. **Partial Uniqueness**:
   - `idx_parties_gstin`: `UNIQUE(gstin) WHERE gstin IS NOT NULL AND is_active = 1`.
   - `idx_items_sku`: `UNIQUE(sku) WHERE sku IS NOT NULL AND is_active = 1`.
