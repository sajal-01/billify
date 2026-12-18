// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Extended agent tools (AGENT-MEGA Stages 2–5).
//!
//! This module owns the full read/draft/prepare tool catalogue beyond the P13
//! sales slice. Read tools call the same Rust services the screens call and
//! return compact JSON with an `as_of` timestamp and paging. Write tools are
//! mapped to an action key and payload for the authorization layer; they are
//! never executed here directly.

use crate::{
    db::Database,
    services::{
        AppError, agent_policy, documents, inventory, orders, payments, pricing, reports, sales,
    },
};
use agent_core::{ActionOutcome, CheckResult, NextAction, OutcomeStatus, RecordRef, ToolSchema};
use chrono::Local;
use serde_json::{Value, json};

/// Result shape returned by every tool executor arm.
type ToolRunResult = Result<(String, String, Option<ActionOutcome>), AppError>;

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> ToolSchema {
    ToolSchema {
        name: name.into(),
        description: description.into(),
        input_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": required,
            "properties": properties,
        })
        .to_string(),
    }
}

fn s(max: usize) -> Value {
    json!({ "type": ["string", "null"], "maxLength": max })
}
fn req_s(max: usize) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": max })
}
fn id() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": 128 })
}
fn opt_id() -> Value {
    json!({ "type": ["string", "null"], "maxLength": 128 })
}
fn date() -> Value {
    json!({ "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" })
}
fn limit() -> Value {
    json!({ "type": ["integer", "null"], "minimum": 1, "maximum": 50 })
}
fn offset() -> Value {
    json!({ "type": ["integer", "null"], "minimum": 0 })
}
fn money() -> Value {
    json!({ "type": ["string", "null"], "pattern": "^-?(0|[1-9][0-9]*)(\\.[0-9]{1,2})?$" })
}
fn req_money() -> Value {
    json!({ "type": "string", "pattern": "^-?(0|[1-9][0-9]*)(\\.[0-9]{1,2})?$" })
}
fn quantity() -> Value {
    json!({ "type": "string", "pattern": "^(0|[1-9][0-9]*)(\\.[0-9]{1,3})?$" })
}
fn op_key() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": 128, "pattern": "^[A-Za-z0-9_.-]+$" })
}
fn expected_version() -> Value {
    json!({ "type": ["integer", "null"], "minimum": 1 })
}

/// The extended tool catalogue.
pub fn schemas() -> Vec<ToolSchema> {
    let empty = json!({});
    vec![
        // ------------------------------------------------------------------
        // Core (always offered by the router)
        // ------------------------------------------------------------------
        tool(
            "records.search",
            "Search parties, items and sales documents by text. Returns ids and names; use before naming a record.",
            json!({ "search": req_s(120), "limit": limit() }),
            &["search"],
        ),
        tool(
            "records.get",
            "Read one record by type and id. Types: sales_invoice, quotation, proforma_invoice, delivery_challan, sales_order, credit_note, debit_note, purchase_bill, purchase_order, payment, party, item, production_order, stock_transfer.",
            json!({ "record_type": req_s(40), "id": id() }),
            &["record_type", "id"],
        ),
        tool(
            "ask.user",
            "Ask the user one clear question when a required field is missing or a name is ambiguous. Never guess.",
            json!({ "question": req_s(500) }),
            &["question"],
        ),
        tool(
            "show.record",
            "Open a record in the document preview panel for the user to review. Validates the record exists and is readable.",
            json!({ "doc_type": req_s(40), "id": id() }),
            &["doc_type", "id"],
        ),
        // ------------------------------------------------------------------
        // Sales
        // ------------------------------------------------------------------
        tool(
            "sales.document.list",
            "List sales documents (invoices, quotations, proformas, challans, credit/debit notes, sales orders) with filters and paging.",
            json!({
                "doc_type": { "type": ["string", "null"], "enum": ["all", "sales_invoice", "credit_note", "debit_note", "quotation", "proforma_invoice", "delivery_challan", "sales_order", null] },
                "status": { "type": ["string", "null"], "enum": ["all", "draft", "issued", "cancelled", null] },
                "party_id": opt_id(),
                "search": s(120),
                "date_from": date(),
                "date_to": date(),
                "limit": limit(),
                "offset": offset()
            }),
            &[],
        ),
        tool(
            "sales.document.get",
            "Read one sales document in full: lines, tax split, totals, version and status.",
            json!({ "invoice_id": id() }),
            &["invoice_id"],
        ),
        tool(
            "sales.order.list",
            "List pending sales orders with their party and remaining quantity.",
            json!({ "party_id": opt_id() }),
            &[],
        ),
        tool(
            "sales.document.workflow",
            "Read the workflow state, allowed transitions and links for one sales document.",
            json!({ "doc_type": req_s(40), "id": id() }),
            &["doc_type", "id"],
        ),
        // ------------------------------------------------------------------
        // Purchases
        // ------------------------------------------------------------------
        tool(
            "purchases.bill.list",
            "List vendor bills and purchase returns with status, party and totals.",
            json!({
                "doc_type": { "type": ["string", "null"], "enum": ["all", "purchase_bill", "purchase_return", null] },
                "status": { "type": ["string", "null"], "enum": ["all", "draft", "posted", "cancelled", null] },
                "vendor_id": opt_id(),
                "search": s(120),
                "date_from": date(),
                "date_to": date(),
                "limit": limit(),
                "offset": offset()
            }),
            &[],
        ),
        tool(
            "purchases.bill.get",
            "Read one purchase bill in full with lines, tax, totals and status.",
            json!({ "bill_id": id() }),
            &["bill_id"],
        ),
        tool(
            "purchases.order.list",
            "List open purchase orders with pending quantities.",
            json!({}),
            &[],
        ),
        tool(
            "purchases.draft.validate",
            "Validate a purchase draft through the Rust validation without saving it.",
            json!({
                "doc_type": { "type": ["string", "null"], "enum": ["purchase_bill", "purchase_return", null] },
                "vendor_id": id(),
                "vendor_invoice_no": req_s(60),
                "vendor_invoice_date": date(),
                "bill_date": date(),
                "lines": { "type": "array", "minItems": 1, "maxItems": 200, "items": json!({ "type": "object", "additionalProperties": false, "required": ["item_id", "quantity"], "properties": { "item_id": id(), "quantity": quantity(), "unit_price": money(), "itc_eligibility": { "type": ["string", "null"], "enum": ["eligible", "ineligible", "blocked_17_5", null] } } }) }
            }),
            &[
                "vendor_id",
                "vendor_invoice_no",
                "vendor_invoice_date",
                "lines",
            ],
        ),
        tool(
            "purchases.draft.create",
            "Create a DRAFT vendor bill or purchase return. Never posts. Resolve vendor and items first.",
            json!({
                "operation_key": op_key(),
                "doc_type": { "type": ["string", "null"], "enum": ["purchase_bill", "purchase_return", null] },
                "vendor_id": id(),
                "vendor_invoice_no": req_s(60),
                "vendor_invoice_date": date(),
                "bill_date": date(),
                "due_date": date(),
                "notes": s(2000),
                "is_reverse_charge": { "type": ["boolean", "null"] },
                "lines": { "type": "array", "minItems": 1, "maxItems": 200, "items": json!({ "type": "object", "additionalProperties": false, "required": ["item_id", "quantity"], "properties": { "item_id": id(), "quantity": quantity(), "unit_price": money(), "itc_eligibility": { "type": ["string", "null"], "enum": ["eligible", "ineligible", "blocked_17_5", null] } } }) }
            }),
            &[
                "vendor_id",
                "vendor_invoice_no",
                "vendor_invoice_date",
                "lines",
            ],
        ),
        tool(
            "purchases.draft.update",
            "Replace an existing DRAFT vendor bill. Never posts.",
            json!({
                "operation_key": op_key(),
                "bill_id": id(),
                "vendor_id": id(),
                "vendor_invoice_no": req_s(60),
                "vendor_invoice_date": date(),
                "bill_date": date(),
                "lines": { "type": "array", "minItems": 1, "maxItems": 200, "items": json!({ "type": "object", "additionalProperties": false, "required": ["item_id", "quantity"], "properties": { "item_id": id(), "quantity": quantity(), "unit_price": money() } }) }
            }),
            &[
                "bill_id",
                "vendor_id",
                "vendor_invoice_no",
                "vendor_invoice_date",
                "lines",
            ],
        ),
        // ------------------------------------------------------------------
        // Payments
        // ------------------------------------------------------------------
        tool(
            "payments.list",
            "List receipts and payments with filters and paging.",
            json!({
                "party_id": opt_id(),
                "payment_type": { "type": ["string", "null"], "enum": ["all", "receipt", "payment", null] },
                "status": { "type": ["string", "null"], "enum": ["all", "posted", "reversed", null] },
                "date_from": date(),
                "date_to": date(),
                "search": s(120),
                "limit": limit(),
                "offset": offset()
            }),
            &[],
        ),
        tool(
            "payments.get",
            "Read one receipt or payment with allocations.",
            json!({ "payment_id": id() }),
            &["payment_id"],
        ),
        tool(
            "payments.prepare",
            "Prepare a receipt or payment for the user to approve. Validates the party and amount strings; never records it directly.",
            json!({
                "operation_key": op_key(),
                "payment_type": { "type": "string", "enum": ["receipt", "payment"] },
                "party_id": id(),
                "payment_date": date(),
                "mode": { "type": "string", "enum": ["cash", "bank", "upi", "cheque", "card", "other"] },
                "amount": req_money(),
                "reference": s(120),
                "bank_account": s(120),
                "cheque_number": s(60),
                "cheque_date": date(),
                "notes": s(1000),
                "allocations": { "type": "array", "maxItems": 100, "items": json!({ "type": "object", "additionalProperties": false, "required": ["invoice_id", "cash_amount"], "properties": { "invoice_id": id(), "cash_amount": req_money(), "tds_amount": money(), "discount_allowed": money() } }) }
            }),
            &["payment_type", "party_id", "payment_date", "mode", "amount"],
        ),
        tool(
            "payments.reverse.prepare",
            "Prepare a payment reversal for approval.",
            json!({
                "operation_key": op_key(),
                "payment_id": id(),
                "reversal_date": date(),
                "reason": req_s(500),
                "mark_cheque_bounced": { "type": ["boolean", "null"] }
            }),
            &["payment_id", "reversal_date", "reason"],
        ),
        tool(
            "payments.cheque.prepare",
            "Prepare a cheque status change (pending or cleared) for approval.",
            json!({
                "operation_key": op_key(),
                "payment_id": id(),
                "cheque_status": { "type": "string", "enum": ["pending", "cleared"] }
            }),
            &["payment_id", "cheque_status"],
        ),
        tool(
            "payments.ledger",
            "Read a party's ledger lines and running balance.",
            json!({ "party_id": id(), "from_date": date(), "to_date": date(), "limit": limit(), "offset": offset() }),
            &["party_id"],
        ),
        // ------------------------------------------------------------------
        // Parties
        // ------------------------------------------------------------------
        tool(
            "parties.get",
            "Read one party with GSTIN, address, credit terms and balances.",
            json!({ "party_id": id() }),
            &["party_id"],
        ),
        tool(
            "parties.ledger",
            "Read a party's ledger and balance as of today.",
            json!({ "party_id": id(), "from_date": date(), "to_date": date(), "limit": limit(), "offset": offset() }),
            &["party_id"],
        ),
        tool(
            "parties.create",
            "Create a customer or vendor. Low-risk write; shows an approval card in Ask mode.",
            json!({
                "operation_key": op_key(),
                "name": req_s(200),
                "party_type": { "type": "string", "enum": ["customer", "vendor", "both"] },
                "gstin": s(15),
                "pan": s(10),
                "phone": s(20),
                "email": s(120),
                "billing_address_line1": s(200),
                "billing_city": s(80),
                "billing_state_code": { "type": ["string", "null"], "pattern": "^[0-9]{2}$" },
                "billing_pincode": s(10),
                "credit_days": { "type": ["integer", "null"], "minimum": 0, "maximum": 365 },
                "credit_limit": money()
            }),
            &["name", "party_type"],
        ),
        tool(
            "parties.update",
            "Edit a party. Low-risk write.",
            json!({
                "operation_key": op_key(),
                "id": id(),
                "name": s(200),
                "party_type": { "type": ["string", "null"], "enum": ["customer", "vendor", "both", null] },
                "gstin": s(15),
                "phone": s(20),
                "email": s(120),
                "billing_address_line1": s(200),
                "billing_city": s(80),
                "billing_state_code": { "type": ["string", "null"], "pattern": "^[0-9]{2}$" },
                "credit_days": { "type": ["integer", "null"], "minimum": 0, "maximum": 365 },
                "credit_limit": money()
            }),
            &["id"],
        ),
        // ------------------------------------------------------------------
        // Items and pricing
        // ------------------------------------------------------------------
        tool(
            "items.get",
            "Read one item with HSN, tax rate, price, unit and stock flags.",
            json!({ "item_id": id() }),
            &["item_id"],
        ),
        tool(
            "items.create",
            "Create an item or service in the catalogue. Low-risk write.",
            json!({
                "operation_key": op_key(),
                "name": req_s(200),
                "sku": s(60),
                "hsn_sac_id": opt_id(),
                "unit_code": s(10),
                "tax_rate_id": opt_id(),
                "sale_price": req_money(),
                "purchase_price": money(),
                "is_service": { "type": ["boolean", "null"] },
                "track_stock": { "type": ["boolean", "null"] },
                "reorder_level": { "type": ["integer", "null"], "minimum": 0 },
                "tax_inclusive": { "type": ["boolean", "null"] }
            }),
            &["name", "sale_price"],
        ),
        tool(
            "items.update",
            "Edit an item. Low-risk write.",
            json!({
                "operation_key": op_key(),
                "id": id(),
                "name": s(200),
                "sku": s(60),
                "hsn_sac_id": opt_id(),
                "unit_code": s(10),
                "tax_rate_id": opt_id(),
                "sale_price": money(),
                "purchase_price": money(),
                "is_active": { "type": ["boolean", "null"] }
            }),
            &["id"],
        ),
        tool(
            "pricing.resolve",
            "Resolve the price and scheme discounts for items for a party using the pricing engine. Never compute prices yourself.",
            json!({
                "party_id": opt_id(),
                "doc_date": date(),
                "lines": { "type": "array", "minItems": 1, "maxItems": 100, "items": json!({ "type": "object", "additionalProperties": false, "required": ["item_id", "quantity"], "properties": { "item_id": id(), "quantity": quantity() } }) }
            }),
            &["lines"],
        ),
        tool(
            "pricing.credit_check",
            "Check whether a party can take a document total against its credit limit and overdue bills.",
            json!({ "party_id": id(), "document_total": req_money() }),
            &["party_id", "document_total"],
        ),
        // ------------------------------------------------------------------
        // Stock and inventory
        // ------------------------------------------------------------------
        tool(
            "inventory.stock.summary",
            "Stock summary with quantity on hand and value. Optionally filter by item name, godown or low stock.",
            json!({ "search": s(120), "warehouse_id": opt_id(), "low_stock_only": { "type": ["boolean", "null"] }, "limit": limit(), "offset": offset() }),
            &[],
        ),
        tool(
            "inventory.by_godown",
            "Stock by godown for an item or search text.",
            json!({ "search": s(120), "warehouse_id": opt_id(), "limit": limit() }),
            &[],
        ),
        tool(
            "inventory.ledger",
            "Read the append-only stock ledger for one item with paging.",
            json!({ "item_id": id(), "warehouse_id": opt_id(), "from_date": date(), "to_date": date(), "limit": limit(), "offset": offset() }),
            &["item_id"],
        ),
        tool(
            "inventory.batches",
            "List batches for an item or godown with derived balances and expiry dates.",
            json!({ "item_id": opt_id(), "warehouse_id": opt_id(), "search": s(120), "include_empty": { "type": ["boolean", "null"] }, "limit": limit() }),
            &[],
        ),
        tool(
            "inventory.serials",
            "List serial numbers with status and warranty.",
            json!({ "item_id": opt_id(), "serial_no": s(80), "status": { "type": ["string", "null"], "enum": ["all", "in_stock", "sold", "returned", null] }, "limit": limit() }),
            &[],
        ),
        tool(
            "inventory.expiring",
            "List batches expiring within 30, 60 or 90 days.",
            json!({ "within_days": { "type": ["integer", "null"], "enum": [30, 60, 90, null] }, "warehouse_id": opt_id(), "limit": limit() }),
            &[],
        ),
        tool(
            "inventory.adjust.prepare",
            "Prepare a stock adjustment for approval. Never posts directly.",
            json!({
                "operation_key": op_key(),
                "item_id": id(),
                "warehouse_id": opt_id(),
                "movement_date": date(),
                "direction": { "type": "string", "enum": ["in", "out"] },
                "quantity": quantity(),
                "unit_cost": money(),
                "reason": req_s(500),
                "batch_no": s(60),
                "serial_no": s(80),
                "expiry_date": date()
            }),
            &[
                "item_id",
                "movement_date",
                "direction",
                "quantity",
                "reason",
            ],
        ),
        tool(
            "inventory.transfer.prepare",
            "Prepare a stock transfer between godowns for approval.",
            json!({
                "operation_key": op_key(),
                "transfer_date": date(),
                "from_warehouse_id": id(),
                "to_warehouse_id": id(),
                "notes": s(1000),
                "lines": { "type": "array", "minItems": 1, "maxItems": 200, "items": json!({ "type": "object", "additionalProperties": false, "required": ["item_id", "quantity"], "properties": { "item_id": id(), "quantity": quantity(), "batch_no": s(60), "expiry_date": date() } }) }
            }),
            &["from_warehouse_id", "to_warehouse_id", "lines"],
        ),
        tool(
            "inventory.transfer.list",
            "List stock transfers with filters and paging.",
            json!({ "status": { "type": ["string", "null"], "enum": ["all", "posted", "cancelled", null] }, "search": s(120), "limit": limit(), "offset": offset() }),
            &[],
        ),
        tool(
            "inventory.transfer.get",
            "Read one stock transfer with lines.",
            json!({ "id": id() }),
            &["id"],
        ),
        // ------------------------------------------------------------------
        // Production
        // ------------------------------------------------------------------
        tool(
            "production.list",
            "List production orders with status and paging.",
            json!({ "status": { "type": ["string", "null"], "enum": ["all", "draft", "in_progress", "completed", "cancelled", null] }, "search": s(120), "limit": limit(), "offset": offset() }),
            &[],
        ),
        tool(
            "production.get",
            "Read one production order with components and costs.",
            json!({ "id": id() }),
            &["id"],
        ),
        tool(
            "production.feasibility",
            "Check whether enough components exist to produce a quantity of a finished item.",
            json!({ "finished_item_id": id(), "quantity": quantity() }),
            &["finished_item_id", "quantity"],
        ),
        tool(
            "production.draft.create",
            "Create a DRAFT production order. Never starts it.",
            json!({
                "operation_key": op_key(),
                "finished_item_id": id(),
                "bom_id": opt_id(),
                "planned_qty": quantity(),
                "start_date": date(),
                "labour_cost": money(),
                "overhead_cost": money(),
                "notes": s(1000)
            }),
            &["finished_item_id", "planned_qty"],
        ),
        tool(
            "production.draft.update",
            "Update a DRAFT production order.",
            json!({
                "operation_key": op_key(),
                "id": id(),
                "finished_item_id": id(),
                "bom_id": opt_id(),
                "planned_qty": quantity(),
                "start_date": date(),
                "labour_cost": money(),
                "overhead_cost": money()
            }),
            &["id", "finished_item_id", "planned_qty"],
        ),
        tool(
            "production.start.prepare",
            "Prepare starting a production order for approval.",
            json!({ "operation_key": op_key(), "id": id(), "allow_negative_stock_warning": { "type": ["boolean", "null"] } }),
            &["id"],
        ),
        tool(
            "production.complete.prepare",
            "Prepare completing a production order for approval.",
            json!({
                "operation_key": op_key(),
                "id": id(),
                "produced_qty": quantity(),
                "completion_date": date(),
                "labour_cost": money(),
                "overhead_cost": money(),
                "allow_negative_stock_warning": { "type": ["boolean", "null"] }
            }),
            &["id", "completion_date"],
        ),
        // ------------------------------------------------------------------
        // Reports
        // ------------------------------------------------------------------
        tool(
            "reports.dashboard",
            "Today's business snapshot: sales, receivables, payables, low stock and recent invoices.",
            empty.clone(),
            &[],
        ),
        tool(
            "reports.sales",
            "Sales report for a date range with paging.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.purchases",
            "Purchase report for a date range with paging.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.gst_summary",
            "GST summary report for a date range.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.receivables",
            "Receivables report by customer.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.payables",
            "Payables report by vendor.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.stock",
            "Stock valuation report.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        tool(
            "reports.profit",
            "Profit report for a date range.",
            json!({ "date_from": date(), "date_to": date(), "page": { "type": ["integer", "null"], "minimum": 0 } }),
            &[],
        ),
        // ------------------------------------------------------------------
        // GST
        // ------------------------------------------------------------------
        tool(
            "gst.gstr1_preflight",
            "Read GSTR-1 preflight checks for a return period (YYYY-MM).",
            json!({ "period": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$" } }),
            &["period"],
        ),
        tool(
            "gst.gstr3b_summary",
            "Read the GSTR-3B summary for a return period (YYYY-MM).",
            json!({ "period": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$" } }),
            &["period"],
        ),
        tool(
            "gst.gstr2b_reconciliation",
            "Read GSTR-2B reconciliation rows for a GSTIN and period.",
            json!({ "gstin": { "type": "string", "pattern": "^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$" }, "period": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$" } }),
            &["gstin", "period"],
        ),
        tool(
            "gst.itc_summary",
            "Read the input tax credit summary for a GSTIN and period.",
            json!({ "gstin": { "type": "string", "pattern": "^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$" }, "period": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$" } }),
            &["gstin", "period"],
        ),
        tool(
            "gst.export.prepare",
            "Prepare a GST export file (e-invoice JSON, e-way JSON, GSTR-3B CSV or GSTR-1 section CSVs) for approval.",
            json!({
                "operation_key": op_key(),
                "kind": { "type": "string", "enum": ["einvoice", "eway", "gstr3b_csv", "gstr1_csvs"] },
                "invoice_id": opt_id(),
                "period": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}$" },
                "transport": { "type": ["object", "null"] }
            }),
            &["kind"],
        ),
        // ------------------------------------------------------------------
        // Banking
        // ------------------------------------------------------------------
        tool(
            "banking.accounts",
            "List bank accounts and their ledger mapping.",
            empty.clone(),
            &[],
        ),
        tool(
            "banking.reconciliation",
            "Read bank reconciliation status and match proposals for a bank account.",
            json!({ "bank_account_id": id(), "as_of_date": date() }),
            &["bank_account_id"],
        ),
        tool(
            "banking.drafts",
            "List bank drafts awaiting posting.",
            json!({ "line_id": opt_id(), "bank_account_id": opt_id() }),
            &[],
        ),
        tool(
            "banking.pdc",
            "List post-dated cheques in the PDC register.",
            json!({ "as_of_date": date(), "status": { "type": ["string", "null"], "enum": ["all", "pending", "cleared", "bounced", null] }, "bank_account_id": opt_id() }),
            &[],
        ),
        // ------------------------------------------------------------------
        // Reminders
        // ------------------------------------------------------------------
        tool(
            "reminders.list",
            "List overdue unpaid invoices with party contact details and ageing.",
            json!({ "as_of_date": date(), "include_opted_out": { "type": ["boolean", "null"] } }),
            &[],
        ),
        tool(
            "reminders.mark_reminded",
            "Mark a party as reminded today. Low-risk write.",
            json!({ "operation_key": op_key(), "party_id": id(), "reminded_on": date() }),
            &["party_id", "reminded_on"],
        ),
        // ------------------------------------------------------------------
        // Safe settings read
        // ------------------------------------------------------------------
        tool(
            "settings.business",
            "Read safe business profile settings (name, GSTIN, state, registration type).",
            empty.clone(),
            &[],
        ),
        tool(
            "settings.tax_rates",
            "List configured GST tax rates.",
            empty.clone(),
            &[],
        ),
        tool(
            "settings.units",
            "List active units of measure.",
            empty.clone(),
            &[],
        ),
        tool(
            "settings.warehouses",
            "List godowns/warehouses.",
            empty.clone(),
            &[],
        ),
        // ------------------------------------------------------------------
        // Sensitive writes (always routed through approval/authorization)
        // ------------------------------------------------------------------
        tool(
            "sales.invoice.issue",
            "Issue a sales document draft. Sensitive write: shows an approval card unless Full access. Locks the number, posts the ledger and moves stock.",
            json!({ "operation_key": op_key(), "invoice_id": id(), "expected_version": expected_version() }),
            &["invoice_id"],
        ),
        tool(
            "sales.invoice.cancel",
            "Cancel an issued sales document. Sensitive write: shows an approval card unless Full access.",
            json!({ "operation_key": op_key(), "invoice_id": id(), "expected_version": expected_version(), "reason": req_s(500) }),
            &["invoice_id", "reason"],
        ),
        tool(
            "purchases.bill.post",
            "Post a draft vendor bill. Sensitive write: shows an approval card unless Full access.",
            json!({ "operation_key": op_key(), "bill_id": id(), "expected_version": expected_version() }),
            &["bill_id"],
        ),
        tool(
            "purchases.bill.cancel",
            "Cancel a posted vendor bill. Sensitive write: shows an approval card unless Full access.",
            json!({ "operation_key": op_key(), "bill_id": id(), "expected_version": expected_version(), "reason": req_s(500) }),
            &["bill_id", "reason"],
        ),
        tool(
            "inventory.transfer.cancel",
            "Cancel a posted stock transfer. Sensitive write.",
            json!({ "operation_key": op_key(), "id": id(), "reason": req_s(500) }),
            &["id", "reason"],
        ),
        tool(
            "production.cancel",
            "Cancel a production order. Sensitive write.",
            json!({ "operation_key": op_key(), "id": id(), "reason": req_s(500), "cancellation_date": date(), "allow_negative_stock_warning": { "type": ["boolean", "null"] } }),
            &["id", "reason"],
        ),
    ]
}

fn now_as_of() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn with_as_of(mut value: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.insert("as_of".into(), Value::String(now_as_of()));
    }
    value
}

fn arg<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}

fn arg_id(arguments: &Value, key: &str) -> Result<String, AppError> {
    arg(arguments, key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError {
            code: "INVALID_INPUT".into(),
            message: format!("{key} is required."),
            fields: None,
        })
}

fn page_limit(arguments: &Value) -> u32 {
    arguments
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| (value as u32).clamp(1, 50))
        .unwrap_or(20)
}

fn page_offset(arguments: &Value) -> u32 {
    arguments
        .get("offset")
        .and_then(Value::as_u64)
        .map(|value| u32::try_from(value).unwrap_or(0))
        .unwrap_or(0)
}

fn today() -> String {
    Local::now().date_naive().to_string()
}

fn active_scope_ids(db: &Database) -> Result<(String, String), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy: String = conn
        .query_row(
            "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError {
            code: "NO_ACTIVE_FINANCIAL_YEAR".into(),
            message: "Choose an active financial year in Billify first.".into(),
            fields: None,
        })?;
    let business: String = conn
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError {
            code: "NOT_CONFIGURED".into(),
            message: "Finish business setup first.".into(),
            fields: None,
        })?;
    Ok((business, fy))
}

fn compact_sales_list(db: &Database, arguments: &Value) -> ToolRunResult {
    let result = sales::list_sales_invoices(
        db,
        sales::ListSalesInvoicesInput {
            financial_year_id: None,
            doc_type: arg(arguments, "doc_type").map(str::to_string),
            status: Some(arg(arguments, "status").unwrap_or("all").to_string()),
            workflow_status: None,
            party_id: arg(arguments, "party_id").map(str::to_string),
            date_from: arg(arguments, "date_from").map(str::to_string),
            date_to: arg(arguments, "date_to").map(str::to_string),
            min_amount: None,
            max_amount: None,
            search: arg(arguments, "search").map(str::to_string),
            project_id: None,
            sort_by: Some("date".into()),
            sort_dir: Some("desc".into()),
            limit: Some(page_limit(arguments)),
            offset: Some(page_offset(arguments)),
        },
    )?;
    let rows: Vec<Value> = result
        .items
        .iter()
        .map(|invoice| {
            json!({
                "id": invoice.id,
                "number": invoice.doc_number,
                "type": invoice.doc_type,
                "date": invoice.doc_date,
                "party": invoice.party_name_snapshot,
                "status": invoice.status,
                "workflow_status": invoice.workflow_status,
                "total": invoice.grand_total,
            })
        })
        .collect();
    let body = with_as_of(json!({
        "total": result.total,
        "page": { "limit": page_limit(arguments), "offset": page_offset(arguments) },
        "documents": rows,
    }));
    Ok((
        body.to_string(),
        format!("Found {} sales documents", result.items.len()),
        None,
    ))
}

fn is_read_tool(name: &str) -> bool {
    matches!(
        name,
        "records.search"
            | "records.get"
            | "ask.user"
            | "show.record"
            | "sales.document.list"
            | "sales.document.get"
            | "sales.order.list"
            | "sales.document.workflow"
            | "purchases.bill.list"
            | "purchases.bill.get"
            | "purchases.order.list"
            | "purchases.draft.validate"
            | "payments.list"
            | "payments.get"
            | "payments.ledger"
            | "parties.ledger"
            | "parties.get"
            | "items.get"
            | "pricing.resolve"
            | "pricing.credit_check"
            | "inventory.stock.summary"
            | "inventory.by_godown"
            | "inventory.ledger"
            | "inventory.batches"
            | "inventory.serials"
            | "inventory.expiring"
            | "inventory.transfer.list"
            | "inventory.transfer.get"
            | "production.list"
            | "production.get"
            | "production.feasibility"
            | "reports.dashboard"
            | "reports.sales"
            | "reports.purchases"
            | "reports.gst_summary"
            | "reports.receivables"
            | "reports.payables"
            | "reports.stock"
            | "reports.profit"
            | "gst.gstr1_preflight"
            | "gst.gstr3b_summary"
            | "gst.gstr2b_reconciliation"
            | "gst.itc_summary"
            | "banking.accounts"
            | "banking.reconciliation"
            | "banking.drafts"
            | "banking.pdc"
            | "reminders.list"
            | "settings.business"
            | "settings.tax_rates"
            | "settings.units"
            | "settings.warehouses"
    )
}

/// Execute a read or orchestration tool. Returns `None` when the tool is a
/// write tool handled by the authorization layer.
pub fn run(
    db: &Database,
    action_key: &str,
    arguments: &Value,
    session_id: &str,
) -> Option<ToolRunResult> {
    if !is_read_tool(action_key) {
        return None;
    }
    Some(run_known(db, action_key, arguments, session_id))
}

fn run_known(
    db: &Database,
    action_key: &str,
    arguments: &Value,
    _session_id: &str,
) -> ToolRunResult {
    match action_key {
        "records.search" => records_search(db, arguments),
        "records.get" => records_get(db, arguments),
        "ask.user" => {
            let question = arg(arguments, "question").unwrap_or("What would you like to do?");
            Ok((
                json!({ "question": question, "instruction": "Ask the user and wait for the answer." })
                    .to_string(),
                format!("Asked the user: {question}"),
                Some(ActionOutcome {
                    status: OutcomeStatus::Abstained,
                    record: None,
                    effect: None,
                    checks: vec![CheckResult::abstain("ASK_USER", question)],
                    operation_key: None,
                    payload_hash: agent_core::payload_hash(arguments),
                    next_action: NextAction::AskUser,
                    message: question.to_string(),
                }),
            ))
        }
        "show.record" => show_record(db, arguments),
        "sales.document.list" => compact_sales_list(db, arguments),
        "sales.document.get" => {
            let id = arg_id(arguments, "invoice_id")?;
            match sales::get_sales_invoice(db, id) {
                Ok(dto) => Ok((
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    format!(
                        "Read {}",
                        dto.doc_number
                            .clone()
                            .unwrap_or_else(|| dto.doc_type.clone())
                    ),
                    None,
                )),
                Err(error) => Err(error),
            }
        }
        "sales.order.list" => orders::list_pending_sales_orders(
            db,
            orders::PendingOrdersInput {
                financial_year_id: None,
                party_id: arg(arguments, "party_id").map(str::to_string),
            },
        )
        .map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} pending sales orders", rows.len()),
                None,
            )
        }),
        "sales.document.workflow" => {
            let doc_type = arg_id(arguments, "doc_type")?;
            let id = arg_id(arguments, "id")?;
            documents::get_document_workflow(db, doc_type, id).map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read document workflow".into(),
                    None,
                )
            })
        }
        "purchases.bill.list" => {
            let result = crate::services::purchases::list_purchase_bills(
                db,
                crate::services::purchases::ListPurchaseBillsInput {
                    financial_year_id: None,
                    doc_type: arg(arguments, "doc_type").map(str::to_string),
                    status: Some(arg(arguments, "status").unwrap_or("all").to_string()),
                    vendor_id: arg(arguments, "vendor_id").map(str::to_string),
                    date_from: arg(arguments, "date_from").map(str::to_string),
                    date_to: arg(arguments, "date_to").map(str::to_string),
                    search: arg(arguments, "search").map(str::to_string),
                    sort_by: Some("date".into()),
                    sort_dir: Some("desc".into()),
                    limit: Some(page_limit(arguments)),
                    offset: Some(page_offset(arguments)),
                },
            )?;
            let rows: Vec<Value> = result
                .items
                .iter()
                .map(|bill| {
                    json!({
                        "id": bill.id,
                        "number": bill.doc_number,
                        "type": bill.doc_type,
                        "date": bill.bill_date,
                        "vendor": bill.vendor_name_snapshot,
                        "status": bill.status,
                        "total": bill.grand_total,
                    })
                })
                .collect();
            Ok((
                with_as_of(json!({ "total": result.total, "bills": rows })).to_string(),
                format!("Found {} purchase documents", result.items.len()),
                None,
            ))
        }
        "purchases.bill.get" => {
            let id = arg_id(arguments, "bill_id")?;
            crate::services::purchases::get_purchase_bill(db, id).map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read purchase bill detail".into(),
                    None,
                )
            })
        }
        "purchases.order.list" => active_scope_ids(db).and_then(|(business, fy)| {
            documents::list_open_purchase_orders(db, business, fy).map(|rows| {
                (
                    with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                    format!("Found {} open purchase orders", rows.len()),
                    None,
                )
            })
        }),
        "purchases.draft.validate" => validate_purchase_draft(db, arguments),
        "payments.list" => payments::list_payments(
            db,
            payments::ListPaymentsInput {
                financial_year_id: None,
                party_id: arg(arguments, "party_id").map(str::to_string),
                payment_type: arg(arguments, "payment_type").map(str::to_string),
                mode: None,
                status: arg(arguments, "status").map(str::to_string),
                date_from: arg(arguments, "date_from").map(str::to_string),
                date_to: arg(arguments, "date_to").map(str::to_string),
                unallocated_only: None,
                search: arg(arguments, "search").map(str::to_string),
                sort_by: Some("date".into()),
                sort_dir: Some("desc".into()),
                limit: Some(page_limit(arguments)),
                offset: Some(page_offset(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(json!({
                    "total": result.total,
                    "payments": result.items.iter().map(|p| json!({
                        "id": p.id, "number": p.doc_number, "type": p.payment_type,
                        "date": p.payment_date, "party": p.party_name, "mode": p.mode,
                        "amount": p.amount, "status": p.status
                    })).collect::<Vec<_>>()
                }))
                .to_string(),
                format!("Found {} payments", result.items.len()),
                None,
            )
        }),
        "payments.get" => arg_id(arguments, "payment_id")
            .and_then(|id| payments::get_payment(db, id))
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read payment detail".into(),
                    None,
                )
            }),
        "payments.ledger" | "parties.ledger" => party_ledger(db, arguments),
        "parties.get" => arg_id(arguments, "party_id")
            .and_then(|id| crate::services::parties::get_party(db, id))
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    format!("Read party {}", dto.name),
                    None,
                )
            }),
        "items.get" => arg_id(arguments, "item_id")
            .and_then(|id| crate::services::catalog::get_item(db, id))
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    format!("Read item {}", dto.name),
                    None,
                )
            }),
        "pricing.resolve" => resolve_prices(db, arguments),
        "pricing.credit_check" => {
            let party_id = arg_id(arguments, "party_id")?;
            let document_total = arg(arguments, "document_total").unwrap_or("0.00");
            pricing::get_credit_check(
                db,
                pricing::CreditCheckInput {
                    party_id,
                    document_total: document_total.to_string(),
                },
            )
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Checked party credit".into(),
                    None,
                )
            })
        }
        "inventory.stock.summary" | "inventory.by_godown" => {
            let summary = inventory::get_stock_summary(
                db,
                inventory::ListStockSummaryInput {
                    search: arg(arguments, "search").map(str::to_string),
                    warehouse_id: arg(arguments, "warehouse_id").map(str::to_string),
                    low_stock_only: arguments.get("low_stock_only").and_then(Value::as_bool),
                    include_untracked: Some(false),
                    limit: Some(page_limit(arguments)),
                    offset: Some(page_offset(arguments)),
                },
            )?;
            Ok((
                with_as_of(serde_json::to_value(&summary).unwrap_or(Value::Null)).to_string(),
                "Read stock summary".into(),
                None,
            ))
        }
        "inventory.ledger" => {
            let item_id = arg_id(arguments, "item_id")?;
            inventory::get_item_stock_ledger(
                db,
                inventory::ItemStockLedgerInput {
                    item_id,
                    warehouse_id: arg(arguments, "warehouse_id").map(str::to_string),
                    from_date: arg(arguments, "from_date").map(str::to_string),
                    to_date: arg(arguments, "to_date").map(str::to_string),
                    limit: Some(page_limit(arguments)),
                    offset: Some(page_offset(arguments)),
                },
            )
            .map(|result| {
                (
                    with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                    format!("Read {} stock movements", result.movements.len()),
                    None,
                )
            })
        }
        "inventory.batches" => crate::services::batches::list_item_batches(
            db,
            crate::services::batches::ListItemBatchesInput {
                item_id: arg(arguments, "item_id").map(str::to_string),
                warehouse_id: arg(arguments, "warehouse_id").map(str::to_string),
                search: arg(arguments, "search").map(str::to_string),
                include_empty: arguments.get("include_empty").and_then(Value::as_bool),
                limit: Some(page_limit(arguments)),
                offset: Some(page_offset(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                format!("Found {} batches", result.batches.len()),
                None,
            )
        }),
        "inventory.serials" => crate::services::batches::list_item_serials(
            db,
            crate::services::batches::ListItemSerialsInput {
                item_id: arg(arguments, "item_id").map(str::to_string),
                serial_no: arg(arguments, "serial_no").map(str::to_string),
                status: arg(arguments, "status").map(str::to_string),
                limit: Some(page_limit(arguments)),
                offset: Some(page_offset(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                format!("Found {} serials", result.serials.len()),
                None,
            )
        }),
        "inventory.expiring" => crate::services::batches::get_expiring_batches(
            db,
            crate::services::batches::GetExpiringBatchesInput {
                within_days: arguments
                    .get("within_days")
                    .and_then(Value::as_u64)
                    .map(|value| value as u32),
                warehouse_id: arg(arguments, "warehouse_id").map(str::to_string),
                limit: Some(page_limit(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                format!("Found {} expiring batches", result.batches.len()),
                None,
            )
        }),
        "inventory.transfer.list" => inventory::list_stock_transfers(
            db,
            inventory::ListStockTransfersInput {
                financial_year_id: None,
                warehouse_id: None,
                status: arg(arguments, "status").map(str::to_string),
                limit: Some(page_limit(arguments)),
                offset: Some(page_offset(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                format!("Found {} stock transfers", result.transfers.len()),
                None,
            )
        }),
        "inventory.transfer.get" => arg_id(arguments, "id")
            .and_then(|id| inventory::get_stock_transfer(db, id))
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    format!("Read stock transfer {}", dto.transfer_no),
                    None,
                )
            }),
        "production.list" => crate::services::manufacturing::list_production_orders(
            db,
            crate::services::manufacturing::ListProductionOrdersInput {
                financial_year_id: None,
                status: arg(arguments, "status").map(str::to_string),
                finished_item_id: None,
                date_from: None,
                date_to: None,
                search: arg(arguments, "search").map(str::to_string),
                limit: Some(page_limit(arguments)),
                offset: Some(page_offset(arguments)),
            },
        )
        .map(|result| {
            (
                with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
                format!("Found {} production orders", result.items.len()),
                None,
            )
        }),
        "production.get" => arg_id(arguments, "id")
            .and_then(|id| crate::services::manufacturing::get_production_order(db, id))
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    format!(
                        "Read production order {}",
                        dto.doc_number.clone().unwrap_or_default()
                    ),
                    None,
                )
            }),
        "production.feasibility" => {
            let item_id = arg_id(arguments, "finished_item_id")?;
            let quantity = arg(arguments, "quantity").unwrap_or("1").to_string();
            crate::services::manufacturing::check_production_feasibility(db, item_id, quantity).map(
                |dto| {
                    (
                        with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                        "Checked production feasibility".into(),
                        None,
                    )
                },
            )
        }
        "reports.dashboard" => reports_dashboard(db),
        "reports.sales"
        | "reports.purchases"
        | "reports.gst_summary"
        | "reports.receivables"
        | "reports.payables"
        | "reports.stock"
        | "reports.profit" => reports_operational(db, action_key, arguments),
        "gst.gstr1_preflight" => gst_filing(db, arguments).and_then(|input| {
            crate::services::gstr_preparation::get_gstr1_preflight(db, input).map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read GSTR-1 preflight".into(),
                    None,
                )
            })
        }),
        "gst.gstr3b_summary" => gst_filing(db, arguments).and_then(|input| {
            crate::services::gstr_preparation::get_gstr3b_summary(db, input).map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read GSTR-3B summary".into(),
                    None,
                )
            })
        }),
        "gst.gstr2b_reconciliation" => {
            let gstin = arg_id(arguments, "gstin")?;
            let period = arg_id(arguments, "period")?;
            crate::services::received_invoices::get_gstr2b_reconciliation(
                db,
                crate::services::received_invoices::ReconciliationInput {
                    gstin,
                    tax_period: period,
                    date_tolerance_days: None,
                    amount_tolerance_paise: None,
                },
            )
            .map(|rows| {
                (
                    with_as_of(json!({ "rows": rows })).to_string(),
                    format!("Read {} reconciliation rows", rows.len()),
                    None,
                )
            })
        }
        "gst.itc_summary" => {
            let gstin = arg_id(arguments, "gstin")?;
            let period = arg_id(arguments, "period")?;
            crate::services::received_invoices::get_itc_summary(
                db,
                crate::services::received_invoices::PeriodInput {
                    gstin,
                    tax_period: period,
                },
            )
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read ITC summary".into(),
                    None,
                )
            })
        }
        "banking.accounts" => crate::services::banking::list_bank_accounts(db, false).map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} bank accounts", rows.len()),
                None,
            )
        }),
        "banking.reconciliation" => {
            let bank_account_id = arg_id(arguments, "bank_account_id")?;
            let as_of_date = arg(arguments, "as_of_date")
                .map(str::to_string)
                .unwrap_or_else(today);
            crate::services::banking_reconcile::get_reconciliation_statement(
                db,
                crate::services::banking_reconcile::ReconciliationStatementInput {
                    bank_account_id,
                    as_of_date,
                },
            )
            .map(|dto| {
                (
                    with_as_of(serde_json::to_value(&dto).unwrap_or(Value::Null)).to_string(),
                    "Read bank reconciliation".into(),
                    None,
                )
            })
        }
        "banking.drafts" => crate::services::banking_reconcile::list_bank_drafts(
            db,
            crate::services::banking_reconcile::ListBankDraftsInput {
                line_id: arg(arguments, "line_id").map(str::to_string),
                bank_account_id: arg(arguments, "bank_account_id").map(str::to_string),
            },
        )
        .map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} bank drafts", rows.len()),
                None,
            )
        }),
        "banking.pdc" => crate::services::banking_reconcile::list_pdc_register(
            db,
            crate::services::banking_reconcile::PdcRegisterInput {
                as_of_date: arg(arguments, "as_of_date")
                    .map(str::to_string)
                    .unwrap_or_else(today),
                status: arg(arguments, "status").map(str::to_string),
                bank_account_id: arg(arguments, "bank_account_id").map(str::to_string),
            },
        )
        .map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} post-dated cheques", rows.len()),
                None,
            )
        }),
        "reminders.list" => crate::services::reminders::list_payment_reminders(
            db,
            crate::services::reminders::PaymentRemindersInput {
                as_of_date: arg(arguments, "as_of_date")
                    .map(str::to_string)
                    .unwrap_or_else(today),
                include_opted_out: arguments.get("include_opted_out").and_then(Value::as_bool),
            },
        )
        .map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} overdue invoices", rows.len()),
                None,
            )
        }),
        "settings.business" => settings_business(db),
        "settings.tax_rates" => crate::services::catalog::list_tax_rates(db).map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} tax rates", rows.len()),
                None,
            )
        }),
        "settings.units" => crate::services::catalog::list_units(db, true).map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} units", rows.len()),
                None,
            )
        }),
        "settings.warehouses" => inventory::list_warehouses(db).map(|rows| {
            (
                with_as_of(serde_json::to_value(&rows).unwrap_or(Value::Null)).to_string(),
                format!("Found {} warehouses", rows.len()),
                None,
            )
        }),
        other => Err(AppError {
            code: "UNKNOWN_TOOL".into(),
            message: format!("No tool named {other}."),
            fields: None,
        }),
    }
}

fn records_search(db: &Database, arguments: &Value) -> ToolRunResult {
    let search = arg(arguments, "search").unwrap_or("").to_string();
    let limit = page_limit(arguments);
    let parties = crate::services::parties::list_parties(
        db,
        crate::services::parties::ListPartiesInput {
            search: Some(search.clone()),
            party_type: None,
            active_filter: Some("active".into()),
            sort_by: Some("name".into()),
            sort_dir: Some("asc".into()),
            limit: Some(limit),
            offset: Some(0),
        },
    )?;
    let items = crate::services::catalog::list_items(
        db,
        crate::services::catalog::ListItemsInput {
            search: Some(search.clone()),
            item_type: None,
            active_filter: Some("active".into()),
            low_stock_only: None,
            sort_by: Some("name".into()),
            sort_dir: Some("asc".into()),
            limit: Some(limit),
            offset: Some(0),
        },
    )?;
    let invoices = sales::list_sales_invoices(
        db,
        sales::ListSalesInvoicesInput {
            financial_year_id: None,
            doc_type: None,
            status: Some("all".into()),
            workflow_status: None,
            party_id: None,
            date_from: None,
            date_to: None,
            min_amount: None,
            max_amount: None,
            search: Some(search.clone()),
            project_id: None,
            sort_by: Some("date".into()),
            sort_dir: Some("desc".into()),
            limit: Some(limit),
            offset: Some(0),
        },
    )?;
    let body = with_as_of(json!({
        "parties": parties.items.iter().map(|p| json!({ "id": p.id, "name": p.name, "type": p.party_type, "gstin": p.gstin })).collect::<Vec<_>>(),
        "items": items.items.iter().map(|i| json!({ "id": i.id, "name": i.name, "sku": i.sku, "sale_price": i.sale_price })).collect::<Vec<_>>(),
        "documents": invoices.items.iter().map(|d| json!({ "id": d.id, "number": d.doc_number, "type": d.doc_type, "party": d.party_name_snapshot, "status": d.status, "total": d.grand_total })).collect::<Vec<_>>(),
    }));
    let count = parties.items.len() + items.items.len() + invoices.items.len();
    Ok((
        body.to_string(),
        format!("Found {count} matching records"),
        None,
    ))
}

fn records_get(db: &Database, arguments: &Value) -> ToolRunResult {
    let record_type = arg_id(arguments, "record_type")?;
    let id = arg_id(arguments, "id")?;
    let value = match record_type.as_str() {
        "sales_invoice" | "quotation" | "proforma_invoice" | "delivery_challan" | "sales_order"
        | "credit_note" | "debit_note" => {
            serde_json::to_value(sales::get_sales_invoice(db, id)?).unwrap_or(Value::Null)
        }
        "purchase_bill" | "purchase_order" | "purchase_return" => {
            serde_json::to_value(crate::services::purchases::get_purchase_bill(db, id)?)
                .unwrap_or(Value::Null)
        }
        "payment" => serde_json::to_value(payments::get_payment(db, id)?).unwrap_or(Value::Null),
        "party" => serde_json::to_value(crate::services::parties::get_party(db, id)?)
            .unwrap_or(Value::Null),
        "item" => {
            serde_json::to_value(crate::services::catalog::get_item(db, id)?).unwrap_or(Value::Null)
        }
        "production_order" => serde_json::to_value(
            crate::services::manufacturing::get_production_order(db, id)?,
        )
        .unwrap_or(Value::Null),
        "stock_transfer" => {
            serde_json::to_value(inventory::get_stock_transfer(db, id)?).unwrap_or(Value::Null)
        }
        other => {
            return Err(AppError {
                code: "UNSUPPORTED_RECORD_TYPE".into(),
                message: format!("Unknown record type {other}."),
                fields: None,
            });
        }
    };
    Ok((
        with_as_of(value).to_string(),
        format!("Read {record_type}"),
        None,
    ))
}

/// Validate that a record exists and the signed-in user may read it, then
/// return a previewable `RecordRef`. This is what creates a `document_ref`
/// message part: the model never supplies HTML, URLs or paths.
fn show_record(db: &Database, arguments: &Value) -> ToolRunResult {
    let doc_type = arg_id(arguments, "doc_type")?;
    let id = arg_id(arguments, "id")?;
    let (record_type, number, title, deep_link, total) = match doc_type.as_str() {
        "sales_invoice" | "quotation" | "proforma_invoice" | "delivery_challan" | "sales_order"
        | "credit_note" | "debit_note" => {
            let dto = sales::get_sales_invoice(db, id.clone())?;
            let deep_link = format!("/sales/{}", dto.id);
            (
                dto.doc_type.clone(),
                dto.doc_number.clone(),
                dto.doc_number
                    .clone()
                    .unwrap_or_else(|| format!("Draft {}", dto.doc_type)),
                deep_link,
                dto.grand_total.clone(),
            )
        }
        "purchase_bill" | "purchase_order" | "purchase_return" => {
            let dto = crate::services::purchases::get_purchase_bill(db, id.clone())?;
            let deep_link = format!("/purchases/{}", dto.id);
            (
                dto.doc_type.clone(),
                dto.doc_number.clone(),
                dto.doc_number
                    .clone()
                    .unwrap_or_else(|| format!("Draft {}", dto.doc_type)),
                deep_link,
                dto.grand_total.clone(),
            )
        }
        "payment" => {
            let dto = payments::get_payment(db, id.clone())?;
            (
                "payment".into(),
                Some(dto.doc_number.clone()),
                dto.doc_number.clone(),
                format!("/payments/{}", dto.id),
                dto.amount.clone(),
            )
        }
        other => {
            return Err(AppError {
                code: "NOT_PREVIEWABLE".into(),
                message: format!("{other} has no preview layout."),
                fields: None,
            });
        }
    };
    let outcome = ActionOutcome {
        status: OutcomeStatus::Committed,
        record: Some(RecordRef {
            record_type: record_type.clone(),
            id: id.clone(),
            version: 1,
            number,
            deep_link,
        }),
        effect: Some(agent_core::Effect {
            grand_total: total,
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass(
            "READABLE",
            "The signed-in user may read this record.",
        )],
        operation_key: None,
        payload_hash: agent_core::payload_hash(arguments),
        next_action: NextAction::None,
        message: format!("Showing {title}"),
    };
    Ok((
        with_as_of(json!({ "shown": true, "doc_type": record_type, "id": id, "title": title }))
            .to_string(),
        format!("Showing {title}"),
        Some(outcome),
    ))
}

fn party_ledger(db: &Database, arguments: &Value) -> ToolRunResult {
    let party_id = arg_id(arguments, "party_id")?;
    let ledger = payments::get_party_ledger(
        db,
        payments::PartyLedgerInput {
            party_id,
            from_date: arg(arguments, "from_date").map(str::to_string),
            to_date: arg(arguments, "to_date").map(str::to_string),
            project_id: None,
        },
    )?;
    Ok((
        with_as_of(serde_json::to_value(&ledger).unwrap_or(Value::Null)).to_string(),
        "Read party ledger".into(),
        None,
    ))
}

fn resolve_prices(db: &Database, arguments: &Value) -> ToolRunResult {
    let line_values = arguments
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut lines = Vec::with_capacity(line_values.len());
    for line in &line_values {
        lines.push(pricing::ResolvePricesLine {
            item_id: line
                .get("item_id")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError {
                    code: "INVALID_INPUT".into(),
                    message: "Each line needs an item_id.".into(),
                    fields: None,
                })?
                .to_string(),
            quantity: line
                .get("quantity")
                .and_then(Value::as_str)
                .unwrap_or("1")
                .to_string(),
            unit_code: None,
        });
    }
    let result = pricing::resolve_prices(
        db,
        pricing::ResolvePricesInput {
            party_id: arg(arguments, "party_id").map(str::to_string),
            doc_date: arg(arguments, "doc_date")
                .map(str::to_string)
                .unwrap_or_else(today),
            lines,
        },
    )?;
    Ok((
        with_as_of(serde_json::to_value(&result).unwrap_or(Value::Null)).to_string(),
        "Resolved prices with the pricing engine".into(),
        None,
    ))
}

fn validate_purchase_draft(db: &Database, arguments: &Value) -> ToolRunResult {
    // Validate references and required fields without writing anything.
    let vendor_id = arg_id(arguments, "vendor_id")?;
    let mut problems: Vec<Value> = Vec::new();
    if crate::services::parties::get_party(db, vendor_id).is_err() {
        problems.push(json!({ "field": "vendor_id", "message": "Vendor was not found." }));
    }
    let lines = arguments
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if lines.is_empty() {
        problems.push(json!({ "field": "lines", "message": "At least one line is required." }));
    }
    for (index, line) in lines.iter().enumerate() {
        let item_id = line.get("item_id").and_then(Value::as_str).unwrap_or("");
        if item_id.is_empty()
            || crate::services::catalog::get_item(db, item_id.to_string()).is_err()
        {
            problems.push(json!({ "field": format!("lines[{index}].item_id"), "message": "Item was not found." }));
        }
        if let Some(qty) = line.get("quantity").and_then(Value::as_str)
            && billing_core::stock::parse_quantity_thousandths(qty).is_err()
        {
            problems.push(json!({ "field": format!("lines[{index}].quantity"), "message": "Quantity must be a positive decimal string." }));
        }
    }
    if let Some(no) = arg(arguments, "vendor_invoice_no") {
        let date = arg(arguments, "vendor_invoice_date").unwrap_or("");
        if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
            problems.push(
                json!({ "field": "vendor_invoice_date", "message": "Use YYYY-MM-DD format." }),
            );
        }
        let _ = no;
    }
    let body = json!({ "valid": problems.is_empty(), "problems": problems });
    Ok((
        body.to_string(),
        if problems.is_empty() {
            "Purchase draft validation passed".into()
        } else {
            "Purchase draft validation found problems".into()
        },
        None,
    ))
}

fn reports_dashboard(db: &Database) -> ToolRunResult {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy: String = conn
        .query_row(
            "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError {
            code: "NO_ACTIVE_FINANCIAL_YEAR".into(),
            message: "Choose an active financial year in Billify first.".into(),
            fields: None,
        })?;
    drop(conn);
    let dashboard = reports::get_dashboard_as_of(db, &fy, Local::now().date_naive())?;
    Ok((
        with_as_of(serde_json::to_value(&dashboard).unwrap_or(Value::Null)).to_string(),
        "Read today's dashboard".into(),
        None,
    ))
}

fn reports_operational(db: &Database, action_key: &str, arguments: &Value) -> ToolRunResult {
    let kind = match action_key {
        "reports.sales" => reports::ReportKind::Sales,
        "reports.purchases" => reports::ReportKind::Purchases,
        "reports.gst_summary" => reports::ReportKind::Gst,
        "reports.receivables" => reports::ReportKind::Receivables,
        "reports.payables" => reports::ReportKind::Payables,
        "reports.stock" => reports::ReportKind::Stock,
        "reports.profit" => reports::ReportKind::Profit,
        _ => reports::ReportKind::Sales,
    };
    let page = reports::get_operational_report(
        db,
        reports::ReportInput {
            kind,
            financial_year_id: None,
            date_from: arg(arguments, "date_from").map(str::to_string),
            date_to: arg(arguments, "date_to").map(str::to_string),
            page: arguments
                .get("page")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(0),
        },
    )?;
    Ok((
        with_as_of(serde_json::to_value(&page).unwrap_or(Value::Null)).to_string(),
        format!("Read {} report", action_key),
        None,
    ))
}

fn gst_filing(
    db: &Database,
    arguments: &Value,
) -> Result<crate::services::gstr_preparation::GstfilingInput, AppError> {
    let (business_id, financial_year_id) = active_scope_ids(db)?;
    let period = arg_id(arguments, "period")?;
    Ok(crate::services::gstr_preparation::GstfilingInput {
        business_id,
        financial_year_id,
        period,
    })
}

fn settings_business(db: &Database) -> ToolRunResult {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let row = conn
        .query_row(
            "SELECT legal_name, trade_name, gstin, pan, registration_type, city, state_code,
                    pincode, phone, email
             FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |row| {
                Ok(json!({
                    "legal_name": row.get::<_, String>(0)?,
                    "trade_name": row.get::<_, Option<String>>(1)?,
                    "gstin": row.get::<_, Option<String>>(2)?,
                    "pan": row.get::<_, Option<String>>(3)?,
                    "registration_type": row.get::<_, String>(4)?,
                    "city": row.get::<_, Option<String>>(5)?,
                    "state_code": row.get::<_, String>(6)?,
                    "pincode": row.get::<_, Option<String>>(7)?,
                    "phone": row.get::<_, Option<String>>(8)?,
                    "email": row.get::<_, Option<String>>(9)?,
                }))
            },
        )
        .map_err(|_| AppError {
            code: "NOT_CONFIGURED".into(),
            message: "Finish business setup first.".into(),
            fields: None,
        })?;
    Ok((
        with_as_of(row).to_string(),
        "Read business settings".into(),
        None,
    ))
}

// ---------------------------------------------------------------------------
// Write-tool mapping for the authorization layer
// ---------------------------------------------------------------------------

/// True when the tool is a write that must pass policy and approvals.
pub fn is_write_tool(name: &str) -> bool {
    matches!(
        name,
        "sales.draft.create"
            | "sales.draft.update"
            | "sales.invoice.issue"
            | "sales.invoice.cancel"
            | "parties.create"
            | "parties.update"
            | "items.create"
            | "items.update"
            | "purchases.draft.create"
            | "purchases.draft.update"
            | "payments.prepare"
            | "payments.reverse.prepare"
            | "payments.cheque.prepare"
            | "inventory.adjust.prepare"
            | "inventory.transfer.prepare"
            | "inventory.transfer.cancel"
            | "production.draft.create"
            | "production.draft.update"
            | "production.start.prepare"
            | "production.complete.prepare"
            | "production.cancel"
            | "documents.convert"
            | "reminders.mark_reminded"
            | "purchases.bill.post"
            | "purchases.bill.cancel"
            | "gst.export.prepare"
    )
}

/// Map a write tool and its arguments to the canonical action key and payload.
///
/// Fills `operation_key` when absent, fills `expected_version` for issue/cancel
/// actions from the current record, and fills active scope ids. Returns `None`
/// for non-write tools.
pub fn action_for_write_tool(
    db: &Database,
    tool_name: &str,
    arguments: &Value,
) -> Result<Option<(String, Value)>, AppError> {
    if !is_write_tool(tool_name) {
        return Ok(None);
    }
    let mut payload = arguments.clone();
    let object = payload.as_object_mut().ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "Tool arguments must be an object.".into(),
        fields: None,
    })?;
    object
        .entry("operation_key".to_string())
        .or_insert_with(|| Value::String(format!("op-{}", agent_core::new_id())));
    let mut action_key = match tool_name {
        "payments.prepare" => "payments.record",
        "payments.reverse.prepare" => "payments.reverse",
        "payments.cheque.prepare" => "update_cheque_status",
        "inventory.adjust.prepare" => "inventory.adjust",
        "inventory.transfer.prepare" => "inventory.transfer.create",
        "production.start.prepare" => "production.start",
        "production.complete.prepare" => "production.complete",
        "gst.export.prepare" => match arg(arguments, "kind").unwrap_or("einvoice") {
            "gstr3b_csv" => "gst.export_gstr3b_csv",
            "gstr1_csvs" => "gst.export_gstr1_csvs",
            _ => "gst.export_portal_json",
        },
        other => other,
    }
    .to_string();

    // Fill defaults the services need.
    match action_key.as_str() {
        "payments.record" => {
            object
                .entry("payment_date".to_string())
                .or_insert_with(|| Value::String(today()));
            if !object.contains_key("financial_year_id") {
                let (_, fy) = active_scope_ids(db)?;
                object.insert("financial_year_id".into(), Value::String(fy));
            }
            if !object.contains_key("allocations") {
                object.insert("allocations".into(), Value::Array(Vec::new()));
            }
        }
        "payments.reverse" => {
            object
                .entry("reversal_date".to_string())
                .or_insert_with(|| Value::String(today()));
        }
        "inventory.adjust" => {
            object
                .entry("movement_date".to_string())
                .or_insert_with(|| Value::String(today()));
        }
        "inventory.transfer.create" => {
            if !object.contains_key("transfer_date") {
                object.insert("transfer_date".into(), Value::String(today()));
            }
            if !object.contains_key("financial_year_id") {
                let (_, fy) = active_scope_ids(db)?;
                object.insert("financial_year_id".into(), Value::String(fy));
            }
        }
        "production.draft.create"
        | "production.draft.update"
        | "production.start"
        | "production.complete"
        | "production.cancel" => {
            if !object.contains_key("financial_year_id")
                && action_key.starts_with("production.draft")
            {
                let (_, fy) = active_scope_ids(db)?;
                object.insert("financial_year_id".into(), Value::String(fy));
            }
            if !object.contains_key("start_date") && action_key == "production.draft.create" {
                object.insert("start_date".into(), Value::String(today()));
            }
            if action_key == "production.draft.create" || action_key == "production.draft.update" {
                object
                    .entry("labour_cost".to_string())
                    .or_insert_with(|| Value::String("0.00".into()));
                object
                    .entry("overhead_cost".to_string())
                    .or_insert_with(|| Value::String("0.00".into()));
            }
            if action_key == "production.complete" {
                object
                    .entry("completion_date".to_string())
                    .or_insert_with(|| Value::String(today()));
            }
            if action_key == "production.cancel" {
                object
                    .entry("cancellation_date".to_string())
                    .or_insert(Value::Null);
            }
            object
                .entry("allow_negative_stock_warning".to_string())
                .or_insert_with(|| Value::Bool(false));
        }
        "reminders.mark_reminded" => {
            object
                .entry("reminded_on".to_string())
                .or_insert_with(|| Value::String(today()));
        }
        "gst.export_portal_json" => {
            if !object.contains_key("business_id") || !object.contains_key("financial_year_id") {
                let (business_id, financial_year_id) = active_scope_ids(db)?;
                object
                    .entry("business_id".to_string())
                    .or_insert_with(|| Value::String(business_id));
                object
                    .entry("financial_year_id".to_string())
                    .or_insert_with(|| Value::String(financial_year_id));
            }
        }
        "gst.export_gstr3b_csv" | "gst.export_gstr1_csvs" => {
            if !object.contains_key("business_id") || !object.contains_key("financial_year_id") {
                let (business_id, financial_year_id) = active_scope_ids(db)?;
                object
                    .entry("business_id".to_string())
                    .or_insert_with(|| Value::String(business_id));
                object
                    .entry("financial_year_id".to_string())
                    .or_insert_with(|| Value::String(financial_year_id));
            }
        }
        "sales.draft.create"
        | "sales.draft.update"
        | "sales.invoice.issue"
        | "sales.invoice.cancel" => {
            if !object.contains_key("doc_date") && action_key.starts_with("sales.draft") {
                object.insert("doc_date".into(), Value::String(today()));
            }
            if action_key == "sales.invoice.issue" || action_key == "sales.invoice.cancel" {
                let id = arg(arguments, "invoice_id").unwrap_or("").to_string();
                if !object.contains_key("expected_version") {
                    let version: Option<i64> = {
                        let conn =
                            db.0.lock()
                                .map_err(|_| AppError::internal("database_lock"))?;
                        conn.query_row(
                            "SELECT version FROM sales_invoices WHERE id = ?1",
                            [&id],
                            |row| row.get(0),
                        )
                        .ok()
                    };
                    if let Some(version) = version {
                        object.insert("expected_version".into(), Value::from(version));
                    }
                }
            }
        }
        "purchases.bill.post" | "purchases.bill.cancel" => {
            let id = arg(arguments, "bill_id").unwrap_or("").to_string();
            if !object.contains_key("expected_version") {
                let version: Option<i64> = {
                    let conn =
                        db.0.lock()
                            .map_err(|_| AppError::internal("database_lock"))?;
                    conn.query_row(
                        "SELECT version FROM purchase_bills WHERE id = ?1",
                        [&id],
                        |row| row.get(0),
                    )
                    .ok()
                };
                if let Some(version) = version {
                    object.insert("expected_version".into(), Value::from(version));
                }
            }
        }
        "documents.convert" => {
            object
                .entry("target_doc_date".to_string())
                .or_insert_with(|| Value::String(today()));
        }
        _ => {}
    }
    // Remove helper-only fields that services do not accept.
    object.remove("kind");
    // The action key for gst export is internal; keep the payload clean.
    if action_key.starts_with("gst.export") {
        // `kind` was removed above.
    }
    // Production draft create/update need an operation key for idempotency only
    // in our layer; strip it from the service payload if the struct does not
    // declare it (serde would reject unknown fields? all are optional, but
    // serde ignores unknown by default).
    let _ = &mut action_key;
    Ok(Some((action_key, payload)))
}

/// A plain-language description of the effect, for the approval card.
pub fn describe_effect(db: &Database, action_key: &str, payload: &Value) -> String {
    let id_of = |key: &str| arg(payload, key).unwrap_or("").to_string();
    match action_key {
        "sales.invoice.issue" => {
            let id = id_of("invoice_id");
            match sales::get_sales_invoice(db, id.clone()) {
                Ok(dto) => format!(
                    "Issues {} for Rs {}, posts to the ledger and reduces stock.",
                    dto.doc_number
                        .unwrap_or_else(|| format!("draft {}", dto.doc_type)),
                    dto.grand_total
                ),
                Err(_) => format!("Issues sales document {id}."),
            }
        }
        "sales.invoice.cancel" => {
            let id = id_of("invoice_id");
            let number = sales::get_sales_invoice(db, id.clone())
                .ok()
                .and_then(|dto| dto.doc_number)
                .unwrap_or_else(|| id.clone());
            format!("Cancels {number}, reverses the ledger and restores stock.")
        }
        "purchases.bill.post" => {
            let id = id_of("bill_id");
            match crate::services::purchases::get_purchase_bill(db, id.clone()) {
                Ok(dto) => format!(
                    "Posts vendor bill {} for Rs {}, posts to the ledger and adds stock.",
                    dto.doc_number.unwrap_or_else(|| "draft".into()),
                    dto.grand_total
                ),
                Err(_) => format!("Posts vendor bill {id}."),
            }
        }
        "purchases.bill.cancel" => {
            let id = id_of("bill_id");
            format!("Cancels vendor bill {id}, reverses the ledger and stock.")
        }
        "payments.record" => format!(
            "Records {} of Rs {} for party {}.",
            arg(payload, "payment_type").unwrap_or("payment"),
            arg(payload, "amount").unwrap_or("0.00"),
            id_of("party_id")
        ),
        "payments.reverse" => format!("Reverses payment {}.", id_of("payment_id")),
        "update_cheque_status" => {
            format!("Updates cheque status for payment {}.", id_of("payment_id"))
        }
        "inventory.adjust" => format!(
            "Adjusts stock of item {} {} by {}.",
            id_of("item_id"),
            arg(payload, "direction").unwrap_or("out"),
            arg(payload, "quantity").unwrap_or("0")
        ),
        "inventory.transfer.create" => format!(
            "Transfers stock from godown {} to {}.",
            id_of("from_warehouse_id"),
            id_of("to_warehouse_id")
        ),
        "inventory.transfer.cancel" => format!("Cancels stock transfer {}.", id_of("id")),
        "production.draft.create" => format!(
            "Creates a production order draft for item {}.",
            id_of("finished_item_id")
        ),
        "production.draft.update" => format!("Updates production order draft {}.", id_of("id")),
        "production.start" => format!("Starts production order {}.", id_of("id")),
        "production.complete" => format!("Completes production order {}.", id_of("id")),
        "production.cancel" => format!("Cancels production order {}.", id_of("id")),
        "sales.draft.create" => format!(
            "Creates a draft {} for party {}.",
            arg(payload, "doc_type").unwrap_or("sales_invoice"),
            id_of("party_id")
        ),
        "sales.draft.update" => format!("Updates draft {}.", id_of("invoice_id")),
        "parties.create" => format!("Creates party {}.", arg(payload, "name").unwrap_or("")),
        "parties.update" => format!("Updates party {}.", id_of("id")),
        "items.create" => format!("Creates item {}.", arg(payload, "name").unwrap_or("")),
        "items.update" => format!("Updates item {}.", id_of("id")),
        "purchases.draft.create" => format!(
            "Creates a purchase draft for vendor {}.",
            id_of("vendor_id")
        ),
        "purchases.draft.update" => format!("Updates purchase draft {}.", id_of("bill_id")),
        "documents.convert" => format!(
            "Converts {} {} into a new {} draft.",
            arg(payload, "source_doc_type").unwrap_or("document"),
            id_of("source_doc_id"),
            arg(payload, "target_doc_type").unwrap_or("document")
        ),
        "reminders.mark_reminded" => format!("Marks party {} as reminded.", id_of("party_id")),
        "gst.export_portal_json" => format!(
            "Creates a GST export file for invoice {}.",
            id_of("invoice_id")
        ),
        "gst.export_gstr3b_csv" => "Creates the GSTR-3B CSV export file.".into(),
        "gst.export_gstr1_csvs" => "Creates the GSTR-1 section CSV export files.".into(),
        other => format!("Runs {other}."),
    }
}

/// The record reference an approval is bound to, when there is one.
pub fn record_ref_for_action(
    db: &Database,
    action_key: &str,
    payload: &Value,
) -> Option<RecordRef> {
    let arg = |key: &str| arg(payload, key).map(str::to_string);
    match action_key {
        "sales.invoice.issue" | "sales.invoice.cancel" | "sales.draft.update" => {
            let id = arg("invoice_id")?;
            let dto = sales::get_sales_invoice(db, id.clone()).ok()?;
            let version = {
                let conn = db.0.lock().ok()?;
                conn.query_row(
                    "SELECT version FROM sales_invoices WHERE id = ?1",
                    [&id],
                    |row| row.get::<_, i64>(0),
                )
                .ok()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(1)
            };
            let deep_link = format!("/sales/{}", dto.id);
            Some(RecordRef {
                record_type: dto.doc_type,
                id: dto.id,
                version,
                number: dto.doc_number,
                deep_link,
            })
        }
        "purchases.bill.post" | "purchases.bill.cancel" | "purchases.draft.update" => {
            let id = arg("bill_id")?;
            let dto = crate::services::purchases::get_purchase_bill(db, id.clone()).ok()?;
            let version = {
                let conn = db.0.lock().ok()?;
                conn.query_row(
                    "SELECT version FROM purchase_bills WHERE id = ?1",
                    [&id],
                    |row| row.get::<_, i64>(0),
                )
                .ok()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(1)
            };
            let deep_link = format!("/purchases/{}", dto.id);
            Some(RecordRef {
                record_type: dto.doc_type,
                id: dto.id,
                version,
                number: dto.doc_number,
                deep_link,
            })
        }
        "payments.reverse" | "update_cheque_status" => {
            let id = arg("payment_id")?;
            Some(RecordRef {
                record_type: "payment".into(),
                id: id.clone(),
                version: 1,
                number: None,
                deep_link: format!("/payments/{id}"),
            })
        }
        "production.start"
        | "production.complete"
        | "production.cancel"
        | "production.draft.update" => {
            let id = arg("id")?;
            Some(RecordRef {
                record_type: "production_order".into(),
                id: id.clone(),
                version: 1,
                number: None,
                deep_link: format!("/production/{id}"),
            })
        }
        "inventory.transfer.cancel" => {
            let id = arg("id")?;
            Some(RecordRef {
                record_type: "stock_transfer".into(),
                id: id.clone(),
                version: 1,
                number: None,
                deep_link: format!("/inventory/transfers/{id}"),
            })
        }
        "parties.update" => {
            let id = arg("id")?;
            Some(RecordRef {
                record_type: "party".into(),
                id: id.clone(),
                version: 1,
                number: None,
                deep_link: format!("/parties/{id}"),
            })
        }
        "items.update" => {
            let id = arg("id")?;
            Some(RecordRef {
                record_type: "item".into(),
                id: id.clone(),
                version: 1,
                number: None,
                deep_link: format!("/catalog/{id}"),
            })
        }
        _ => None,
    }
}

/// True when a tool result record type can be previewed in the side panel.
pub fn is_previewable_record(record_type: &str) -> bool {
    matches!(
        record_type,
        "sales_invoice"
            | "quotation"
            | "proforma_invoice"
            | "delivery_challan"
            | "sales_order"
            | "credit_note"
            | "debit_note"
            | "purchase_bill"
            | "purchase_order"
            | "purchase_return"
            | "payment"
            | "construction_invoice"
    )
}

/// Best-effort action class for a tool name, used by the mode matrix test.
pub fn action_key_for_tool(tool_name: &str) -> Option<&'static str> {
    match tool_name {
        "payments.prepare" => Some("payments.record"),
        "payments.reverse.prepare" => Some("payments.reverse"),
        "payments.cheque.prepare" => Some("update_cheque_status"),
        "inventory.adjust.prepare" => Some("inventory.adjust"),
        "inventory.transfer.prepare" => Some("inventory.transfer.create"),
        "production.start.prepare" => Some("production.start"),
        "production.complete.prepare" => Some("production.complete"),
        "gst.export.prepare" => Some("gst.export_portal_json"),
        other => {
            // The tool name equals the action key for most writes.
            if is_write_tool(other) {
                Some(match other {
                    "sales.draft.create" => "sales.draft.create",
                    "sales.draft.update" => "sales.draft.update",
                    "sales.invoice.issue" => "sales.invoice.issue",
                    "sales.invoice.cancel" => "sales.invoice.cancel",
                    "parties.create" => "parties.create",
                    "parties.update" => "parties.update",
                    "items.create" => "items.create",
                    "items.update" => "items.update",
                    "purchases.draft.create" => "purchases.draft.create",
                    "purchases.draft.update" => "purchases.draft.update",
                    "inventory.transfer.cancel" => "inventory.transfer.cancel",
                    "production.draft.create" => "production.draft.create",
                    "production.draft.update" => "production.draft.update",
                    "production.cancel" => "production.cancel",
                    "documents.convert" => "documents.convert",
                    "reminders.mark_reminded" => "reminders.mark_reminded",
                    "purchases.bill.post" => "purchases.bill.post",
                    "purchases.bill.cancel" => "purchases.bill.cancel",
                    _ => return None,
                })
            } else {
                None
            }
        }
    }
}

/// Classify a tool for the mode matrix: read, draft or sensitive write.
pub fn tool_class(tool_name: &str) -> Option<agent_core::ActionClass> {
    if let Some(key) = action_key_for_tool(tool_name) {
        return Some(agent_policy::class_for_action_key(key));
    }
    if schemas().iter().any(|schema| schema.name == tool_name) {
        return Some(agent_core::ActionClass::Read);
    }
    None
}
