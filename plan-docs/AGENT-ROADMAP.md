# Billify agentic AI roadmap

This is the detailed build plan for the in-product AI agent: the local and cloud model integration, the typed action API the agent is allowed to call, the deterministic correctness pipeline that guards every write, and the evaluation programme that decides whether the agent is good enough to ship.

It is the sub-plan for [M6 · Master AI agent](ROADMAP.md#m6--build-the-master-ai-agent). It depends on M0 and M1 for the action contract and on M2, M4 and M5 for the workflows it exposes. The product rules it must satisfy are in [Spec §11](Billify-v1-Product-and-Database-Spec.md#11-ai-agent-voice-permissions-and-autonomous-execution); the research input is [agent-plan-initial](agent-plan-initial.md).

> **Positioning.** The claim is not "an on-device model that is never wrong". It is "a completed accounting operation that is verifiable". The model proposes; deterministic code computes, checks and commits. No model confidence number is ever treated as authorisation to post.

P01 integration: `src/features/documents/doc-type-config.ts` exports the six document definitions, current-form validators and legacy layout lookup. This is metadata only; it does not grant the agent any new actions.

P05 integration: the print dialog resolves the P01 document snapshot and party/business layout defaults, offers multi-copy printing, and the Modern Banner layout shows the balance due carried by the sales invoice DTO. Layout switching and copy selection remain print-time only and never change document data.

P06–P10 document system: `src/features/documents/doc-type-config.ts` defines the six document types and their layout ids, and `src/features/sales/components/printLayoutRegistry.ts` maps `LAY-CWI`, `LAY-PRF`, `LAY-QTN`, `LAY-DLC` and `LAY-PUR` to lazily loaded print components. `src-tauri/src/services/documents.rs` owns the commercial workflow: status machines and governed transitions, on-read expiry, quotation revision cloning, conversion with `document_links`/`document_line_links` lineage and `converted_qty`, advance-receipt linking and allocation, challan dispatch stock, and purchase-order received/pending tracking. It is exposed through the `get_document_workflow`, `transition_document`, `convert_document`, `list_document_links`, `get_commercial_details`, `save_commercial_details`, `get_purchase_order_tracking`, `link_advance_receipt`, `revise_quotation`, `mark_challan_delivered`, `list_pending_returns` and `list_open_purchase_orders` commands. Migrations `0021` and `0022` add the commercial columns, link tables, prospect parties and corrected immutability triggers; `src-tauri/tests/commercial.rs` holds the behaviour and guard tests. Quotation, proforma and purchase order never post a journal or move stock, and only a dispatch-purpose delivery challan moves stock; the link's `moved_stock` flag prevents a later invoice moving the same stock twice. These documents are draftable by the agent and may raise `request_issue` once the P13 action layer exists, but the agent never issues, cancels, deletes, restores or backs up.

P11 conversion layer: every supported conversion (quotation → proforma / sales invoice / construction invoice, proforma → sales invoice, delivery challan → sales invoice, purchase order → vendor bill) runs in one transaction that creates the target draft, copies party, lines, prices, commercial terms and references, writes `document_links`/`document_line_links` with `converted_qty`, and advances the source workflow status. The construction target pins `LAY-CWI` and writes the BOQ side tables; the proforma target carries its number as the invoice reference and auto-allocates a linked advance receipt at issue. Guards reject a draft or non-billable challan, and remaining quantity is enforced in Rust and in the picker. `list_document_links` returns the connected lineage so a chain renders as `QT-0012 → PI-0007 → INV-0101`. Migration `0023` rebuilds `sales_invoices` to allow `partially_converted` (its transaction enables `legacy_alter_table`, scoped to that migration) and migration `0024` indexes the target side of line links.

P12 performance and hardening: `DocumentLineItemsSection` renders memoised line rows, so a qty keystroke at 200 lines commits in ~4.4 ms in the jsdom harness (from ~88 ms). Each editor passes an `extraVersion` signature so asynchronous last-rate hints cannot go stale. Heavy editor/detail/analytics/Wally routes are lazy (`src/app/router/routes.tsx`), cutting the main bundle from 1,945.89 kB to 1,661.24 kB; Reports and Settings stay eager so shell navigation tests remain deterministic. Preview and item search were measured (p95 1.27 ms at 200 lines, 4.64 ms over 2,000 items) and needed no optimisation. `src-tauri/tests/perf.rs` plus three vitest perf smoke tests and `document-forms.a11y.test.tsx` (0 unnamed controls across eight editor scenarios, header DOM order) guard the targets. Numbers and reproduction commands are in `docs/audit/12-perf.md`; `docs/DOCUMENTS.md` has a Performance section.

P13 document tools: the shipped assistant is the Rust Wally runtime, not a Python ADK agent. `src-tauri/src/services/agent_tools.rs` declares and executes the tool layer; `agent.rs::run_with_tools` calls the engine, executes each proposal in Rust, feeds observations back and stops after four rounds. Reads cover dashboard, parties, items, stock, invoices and ageing. The document tools are `documents.types.list`, `documents.schema.get`, `sales.preview.calculate`, `sales.draft.validate`, `sales.draft.create`, `sales.draft.update`, `documents.convert` and `documents.issue.request`. Create and update commit drafts only through `create_sales_draft_as` / `update_sales_draft_as`; conversion calls the P11 `convert_document_as` and always creates a draft with lineage; `documents.issue.request` only writes an `agent_issue_requests` audit row and returns a pending-confirmation outcome. Preview and validation call the same `calc_invoice_preview` and `validate_sales_input` the forms use. The draft-only guard is enforced in code: `tool_schemas()` exposes no issue/cancel/delete/restore/backup tool, the executor `match` has no arm for one, and `commands::require_user_caller` rejects `caller = "agent"` on issue, cancel, purchase post/cancel, restore and backup. Every agent write carries actor `agent:<session>`; `query_invoice_by_id` derives `created_by_agent` from the audit rows and clears it after a user save. `agent_documents` mirrors the six TS `docTypeConfig` ids so the Rust tool list and frontend registry cannot silently diverge. P13 specifies a 20-scenario offline eval set (create/revise/convert, issue request, unknown type, ambiguous party, prompt injection); the 20-scenario offline eval set lives in `src-tauri/tests/agent_documents.rs` (scripted proposals, no model); additional automated coverage is the unit tests in `agent_tools`, `agent_registry`, `agent_documents`, `agent_schemas` and `commands::caller_tests`, plus the TS document tests. The stdio LiteRT bridge remains inference-only: tool calls are prompt-declared and parsed from fenced JSON in Rust, and native function calling is still phase 3. The agent never issues, cancels, deletes, restores or backs up, and nothing here submits to an IRP or e-way portal.

B03/B04 inventory depth: `0027` adds alternate units, barcodes, category/brand/MRP and effective-dated GST rates; `0028` adds multiple godowns (`warehouses.gstin`, per-godown negative-stock policy), a document-level `warehouse_id` on sales, purchases and production orders, and the `stock_transfers` document. Godown selection is resolved in Rust (`resolve_warehouse` / `resolve_warehouse_for_document`) and hidden in the UI when only one active godown exists, so single-location users see no change. Stock transfers post two movements per line at the source WAC, never a journal, and reverse on cancel; a transfer between godowns whose effective GSTINs differ is blocked. The agent's `inventory.*` tools remain read-only plus adjustment/opening-stock; it has no transfer tool and `create_stock_transfer` / `cancel_stock_transfer` take the same `require_user_caller` guard as issue and cancel. Regression coverage is in `src-tauri/tests/inventory.rs` (per-godown policy, transfer round-trip, cancel reversal, cross-GSTIN block, godown sum invariant) and the inventory/sales/purchases/production vitest suites. `docs/audit/B04.md` records the audit.

## 1. Where the checkout is today

| Area | Current checkout | Consequence for this plan |
| --- | --- | --- |
| IPC surface | 115 business commands in [commands/mod.rs](../src-tauri/src/commands/mod.rs) plus 4 auth commands, typed with Specta and generated into [bindings.ts](../src/types/generated/bindings.ts) | The action registry is a curated projection of this surface, not a second API |
| Command authorisation | Single signed-out allowlist in [commands/auth.rs](../src-tauri/src/commands/auth.rs) | New agent commands are private by default; no extra guard mechanism is needed for admission |
| Concurrency | One `Mutex<Connection>` ([db/mod.rs](../src-tauri/src/db/mod.rs)), serialized writes with `TransactionBehavior::Immediate` | Inference must never run while holding the DB lock; actions must be short, single transactions |
| Financial core | Pure integer-paise logic in [billing-core](../src-tauri/crates/billing-core/src/lib.rs) | The agent gets recomputation for free, and cannot influence amounts |
| Idempotency | `idempotency_key` on sales, purchase, payment, stock and journal inputs | Reusable, but not yet universal and not tied to an operation record |
| Record concurrency | No `version` column on documents; `update_sales_draft` and `issue_sales_invoice(id)` overwrite without a precondition ([sales.rs:1213](../src-tauri/src/services/sales.rs)) | A migration must add versions and conditional issue before handoff is safe |
| Schemas | `jsonschema` 0.64 already a dependency, used for IRP and e-way bill payloads | The same validator can enforce agent tool input schemas |
| Signing and storage | `sha2` for hashes, `age` for encrypted bundles, UUIDv7 for ids | Payload hashes, evidence refs and run ids need no new primitives |
| Network | No HTTP client dependency; CSP `connect-src 'self' ipc:` | Cloud models must be called from Rust, never from the webview |
| Models and OCR | None | Entire local runtime, downloader and document pipeline are new |
| Agent state | No tables, no run store, no policy engine, no approvals | New migrations `0012` onward |
| Languages | `en` and `hi` only ([i18n/index.ts](../src/lib/i18n/index.ts)); nine languages required | Speech and UI resources are a separate, large workstream |
| Workflows | No expenses, sales orders, CRM, document inbox, channel senders or GST submission | Agent coverage expands with M2, M4 and M5, not ahead of them |

Two constraints follow from the table and shape everything below:

1. **The agent is a client of the application, not a second brain over the database.** It calls the same services the screens call. It never receives SQL, filesystem, network or payment primitives.
2. **Model inference is a long, fallible, off-database operation.** It runs on worker threads or native mobile callbacks, produces a proposal, and hands it to a short, deterministic execution step.

## 2. Architecture

```text
Signed-in owner (text / voice)            Scheduled or event trigger
            │                                        │
            ▼                                        ▼
  Agent runtime (Rust)  ── conversation, plan, run store, supervisor
            │
            ├── Model router ──► local engine (LiteRT-LM bridge) ──► proposal
            │                └─► cloud engine (privacy gate)    ──► proposal
            │
            ├── Evidence store  (documents, hashes, page regions, retrieval)
            │
            ▼
  Action API (typed, versioned, permissioned)  ◄── MCP adapter / external tools
            │
            ▼
  Correctness pipeline (schema → resolve → recompute → checks → policy → commit → verify)
            │
            ▼
  Existing Rust services  ──►  SQLite transaction  (document + stock + journal + audit + outbox)
```

```mermaid
flowchart LR
    U["Owner: text or voice"] --> R["Agent runtime and supervisor"]
    T["Schedule or business event"] --> R
    R --> M["Model router"]
    M --> L["Local engine<br/>LiteRT-LM bridge"]
    M --> C["Cloud engine<br/>privacy gate"]
    L --> P["Typed proposal"]
    C --> P
    R --> E["Evidence store"]
    P --> X["Correctness pipeline"]
    E --> X
    X --> A["Action API"]
    A --> S["Rust services and billing-core"]
    S --> DB[("SQLite transaction")]
    S --> O["Outbox"]
    DB --> V["Post-commit verification"]
    V --> R
    A --> H["Manual screen handoff"]
    H --> A
```

The four layers are deliberately separable so each can be tested without the others:

| Layer | Crate or module | Testable without |
| --- | --- | --- |
| `agent-core` | `src-tauri/crates/agent-core` — action schema types, policy evaluation, limit arithmetic, payload hashing | Tauri, a database, a model |
| `ai-runtime` | `src-tauri/src/services/ai` — engine trait, downloader, router, cloud client | The agent runtime |
| Correctness | `src-tauri/src/services/correctness` — the V0–V7 checks | Any model |
| Runtime | `src-tauri/src/services/agent` — runs, steps, approvals, supervisor | The UI |

`agent-core` is pure and belongs in the same style as [billing-core](../src-tauri/crates/billing-core/src/lib.rs): no I/O, exhaustive unit tests, property tests with `proptest` where arithmetic is involved.

## 3. Non-negotiable rules

| Rule | Enforcement |
| --- | --- |
| No model-supplied SQL, file paths, URLs, credentials or amounts that bypass recomputation | Tool schemas contain IDs and semantic fields only; there is no free-text "query" tool |
| Every write carries an operation key and a payload hash | `agent-core` computes both; the execution step persists them before the service call |
| Every write re-checks permission, policy version, limits and record versions at execution | Not at planning time; the check is inside the same transaction as the write |
| Approvals bind to payload hash, record versions, policy version and expiry | Stored on the approval row; mismatch rejects |
| A step that may have committed is never retried blindly | Uncertain external outcomes are reconciled by lookup, not re-sent |
| Untrusted text is evidence, never instruction | Document text, messages and external tool output are quoted as refs; they cannot change policy |
| The agent can abstain, and often should | `abstain` is a first-class outcome with a reason code, counted in evaluation |
| Nothing in the agent path is reachable before sign-in or after revocation | Existing IPC guard plus per-run checks; revocation pauses queued steps |

## 4. The action API

### 4.1 Registry entry

Every action the agent can see is one row derived from a real command or service function. The registry is seeded by migration and versioned; a change to a schema bumps `schemaVersion` and invalidates old approvals.

```jsonc
{
  "actionKey": "sales.invoice.issue",
  "module": "sales",
  "entityType": "sales_invoice",
  "operation": "issue",
  "schemaVersion": 1,
  "inputSchema": { "$ref": "sales.invoice.issue.v1" },
  "outputSchema": { "$ref": "recordRef.v1" },
  "requiredPermission": "sales.invoice.issue",
  "supportedModes": ["disabled", "draftOnly", "approvalRequired", "autonomous"],
  "targetKind": "existing_record",
  "requiresRecordVersion": true,
  "requiresApprovalAbove": { "field": "grand_total", "value": "50000.00" },
  "writes": ["sales_invoices", "stock_movements", "journal_entries", "audit_log", "outbox_events"],
  "postVerify": ["sales.invoice.get", "accounting.reconciliation.get"],
  "tests": ["parity/sales.invoice.issue.allowed", "parity/sales.invoice.issue.denied"]
}
```

### 4.2 Envelope

One shape for every tool result, so the model and the UI see the same thing:

```jsonc
{
  "status": "committed" | "draft" | "pendingApproval" | "pendingProvider" | "rejected" | "abstained" | "failed",
  "recordRef": { "type": "sales_invoice", "id": "…", "version": 7, "number": "INV-0042", "deepLink": "/sales/invoices/…" },
  "effect": { "currency": "INR", "grandTotal": "11800.00", "stockMoved": false, "journalPosted": true },
  "checks": [ { "code": "TOTALS_MATCH_SOURCE", "severity": "pass", "evidenceRef": "ev_…" } ],
  "operationKey": "…",
  "payloadHash": "sha256:…",
  "nextAction": "none" | "requestApproval" | "resolveInUI" | "reconcileProvider" | "askUser",
  "message": "short, user-facing, localized"
}
```

Rules for the envelope:

- `recordRef.version` is returned on every read and echoed on every write. It is the only supported concurrency token.
- Money is an ungrouped decimal string, matching [money_string](../src-tauri/src/services/mod.rs). Dates are `YYYY-MM-DD`; audit instants are UTC.
- `deepLink` always points at the same draft a human would open. Handoff is a link plus a version, never a copy.
- Errors extend `AppError` with a machine code and a safe message; internal SQL and paths never appear.

### 4.3 Reads

Reads are the safest and most numerous tools. All are scoped by business, branch and field mask, and accept an explicit `asOf` where a report is time-sensitive.

| Action key | Existing implementation | Change needed |
| --- | --- | --- |
| `search.records` | — | **New.** Cross-entity paginated search over parties, items, invoices, bills, payments, with entity and scope filters |
| `parties.list` / `.get` | [parties.rs](../src-tauri/src/services/parties.rs) | Add `version` to DTO; mask contact fields per policy |
| `catalog.items.search` / `.get` | `list_items`, `get_item` | Add `version`; support alias and spoken-name matching for voice |
| `catalog.hsn.search`, `catalog.units.list`, `catalog.tax_rates.list` | existing | None |
| `party.duplicates.check` | `check_party_duplicates` | None; already deterministic |
| `sales.invoice.list` / `.get` | `list_sales_invoices`, `get_sales_invoice` | Add `asOf` and `version` |
| `purchases.bill.list` / `.get` | existing | Same |
| `purchases.duplicate.check` | `check_vendor_invoice_duplicate` | None |
| `payments.list` / `.get` | existing | Add `version` |
| `payments.openItems.list` | `list_party_open_invoices` | None |
| `payments.openPurchaseBills.list` | `list_party_open_purchase_bills` | None |
| `parties.ageing.get` | `get_outstanding_ageing` | None |
| `parties.ledger.get` | `get_party_ledger` | None |
| `inventory.stock.summary`, `.lowStock`, `.ledger`, `.warehouses.list` | existing | None; already snapshot-consistent |
| `inventory.policy.get` | existing | Read-only for the agent |
| `production.bom.list` / `.get`, `.order.list` / `.get`, `.feasibility.check` | existing | None |
| `accounting.trialBalance.get`, `.ledger.get`, `.dayBook.get`, `.pnl.get`, `.balanceSheet.get` | [accounting_reports.rs](../src-tauri/src/services/accounting_reports.rs) | None |
| `accounting.reconciliation.get` | `get_accounting_reconciliation` | Make period-scoped and cheaper; today it is global |
| `accounting.accounts.list` | `list_accounts` | None |
| `reports.operational.get` | `get_operational_report` with `ReportKind` | None |
| `dashboard.get` | `get_dashboard` | Use `get_dashboard_as_of` with an explicit as-of, never `Local::now` inside an agent run |
| `settings.business.get`, `setup.status.get` | existing | Read-only |
| `sales.preview.calculate` | `calc_invoice_preview` | None — pure function, ideal for the model to price before writing |
| `documents.inbox.list` / `.get`, `documents.extraction.get` | — | **New**, with M5 |

### 4.4 Writes

Every write below needs three additions before an agent may call it: an `expectedVersion` precondition, a required `operationKey`, and a server-side branch and field scope check. Where a command currently takes only an `id` (issue, cancel, post, reverse, start, complete), the agent path takes a small typed payload so the approval hash covers the intent, not just the target.

| Action key | Existing implementation | Gap |
| --- | --- | --- |
| `parties.create` / `.update` / `.archive` / `.restore` | `create_party`, `update_party`, `deactivate_party`, `restore_party` | Version precondition; duplicate acknowledgement required on create |
| `catalog.item.create` / `.update` / `.archive` / `.restore` | existing | Version precondition; tax and unit fields validated against masters |
| `catalog.unit.create`, `catalog.hsn.create`, `accounting.account.create` | existing | Master data; `approvalRequired` by default |
| `accounting.account.setActive` | existing | Admin-only; never autonomous |
| `sales.draft.create` / `.update` | `create_sales_draft`, `update_sales_draft` | Version precondition; operation key passed to the existing `idempotency_key` |
| `sales.invoice.issue` | `issue_sales_invoice` | **Add** expected version, payload hash, amount limit check; today it is `id` only |
| `sales.invoice.cancel` | `cancel_sales_invoice` | Expected version; reason required; statutory-cancel policy |
| `sales.document.duplicate` | `duplicate_sales_document_as_type` | Expected version; ordering guard |
| `purchases.draft.create` / `.update` | existing | Version precondition |
| `purchases.bill.post` / `.cancel` | `post_purchase_bill`, `cancel_purchase_bill` | Version; duplicate, amount, match and variance rules |
| `purchases.document.duplicate` | existing | Version |
| `payments.receipt.record` | `record_payment` | Version on allocations; limit check; allocation revalidated at commit |
| `payments.allocations.edit` | `edit_payment_allocations` | Version; revalidate open amounts |
| `payments.cheque.update` | `update_cheque_status` | Version; state machine guard |
| `payments.payment.reverse` | `reverse_payment` | `approvalRequired` always |
| `inventory.adjustment.create` | `create_stock_adjustment` | Version per item; negative-stock policy respected; reason required |
| `inventory.openingStock.set` | `set_opening_stock` | `approvalRequired` by default |
| `inventory.trackingFlags.update` | existing | Master change; `approvalRequired` |
| `production.bom.create` / `.update` / `.setActive` | existing | Version |
| `production.order.create` / `.update` / `.start` / `.complete` / `.cancel` | existing | Version; feasibility rechecked at start |
| `sales.invoice.pdf.export`, `purchases.bill.pdf.export`, `parties.ledger.pdf.export` | `export_*_pdf` | Allowed as output; destination is app-controlled, never model-supplied |
| `gst.portalJson.export` | `export_gst_portal_json` | Allowed as file preparation only; never described as a submission |

Explicitly **not** exposed to the agent: `restore_backup`, `create_manual_backup`, `export_all_data`, `backfill_journals`, `set_negative_stock_policy`, `set_backup_settings`, template and branding writes, `remove_business_logo`, `upload_business_signature`, `save_document_template_config`, `update_document_series_prefixes`, and `auth_*`. These are authenticated settings actions, per [Spec §11](Billify-v1-Product-and-Database-Spec.md#11-ai-agent-voice-permissions-and-autonomous-execution).

### 4.5 Channel and document actions (arrive with M5)

| Action key | Required first |
| --- | --- |
| `documents.inbox.accept` | Private file storage, scanning, dedupe by hash and provider event |
| `documents.extraction.propose` | Local vision extraction; produces a proposal, never a posting |
| `purchases.bill.postFromDocument` | Reviewed extraction plus duplicate, amount and variance rules |
| `channels.whatsapp.send` | Consent record, approved template, service-window check, outbox, provider reconcile |
| `channels.email.send` | Sender onboarding, consent, outbox |
| `channels.message.status` | Verified provider events only |

These all route through an outbox with an operation key. The model selects the intent; Rust builds and sends the payload.

### 4.6 MCP

The same registry is projected to MCP tools for external clients, and external MCP servers may be attached as **evidence sources**. Constraints:

- Discovery is filtered per business and per profile; a tool that is not in the registry is not callable.
- Every external result is stored with provenance and treated as untrusted text. It cannot grant permission.
- Any Billify write reached through MCP still passes the correctness pipeline and policy check.
- Remote MCP connections validate token audience and scope; credentials live in Rust-side secret storage, never in the webview.

## 5. Correctness and verification module

This is the module that answers "how do we know the agent's work is correct". It runs on every proposal, whether the proposal came from a local model, a cloud model, a human draft, or an external tool.

### 5.1 Stages

| Stage | Check | Failure mode |
| --- | --- | --- |
| V0 Schema | Input validates against `inputSchema`; unknown fields rejected; enums strict | `reject` |
| V1 Resolve | Every referenced party, item, unit, tax rate, series and financial year exists, is active, and is in scope | `askUser` or `reject` |
| V2 Normalize | Party identity by GSTIN/PAN before name; item by ID or exact alias, never fuzzy-only; supplier invoice number normalized | `abstain` if identity is ambiguous |
| V3 Recompute | Amounts recalculated by [billing-core](../src-tauri/crates/billing-core/src/lib.rs): line gross, discount, taxable value, CGST/SGST/IGST/cess, round-off, grand total. Client or model figures are ignored | `reject` on any mismatch |
| V4 Cross-check | Recomputed values compared to the source evidence: printed totals, line arithmetic, taxable sum, document date, GSTIN checksum, place of supply | `abstain` on material difference |
| V5 Business rules | Financial-year lock, negative-stock policy, duplicate vendor invoice, credit limit, allocation capacity, BOM availability | `reject` or `warn` per rule |
| V6 Policy | Permission, mode, branch and field scope, amount and volume limits, approval validity, policy version, record version | `reject` or `pendingApproval` |
| V7 Commit and verify | Single transaction writes document, stock, journal, audit, outbox. Then re-reads the record and runs the registered `postVerify` checks | `pendingProvider` or `failed` with a recoverable reason |

V3 and V5 are not "warnings". A failed arithmetic check is a hard stop. The design deliberately makes arithmetic pass/fail rather than a confidence score, because an additive score can hide a wrong total.

### 5.2 Post-commit invariants

After a trade or stock write, the verification step reuses existing reconciliation logic instead of inventing a second one:

- Journal debits equal credits, and the journal is linked to the source document ([accounting service](../src-tauri/src/services/accounting.rs)).
- Receivables movement matches the issued document total net of notes and applied receipts.
- Inventory movement equals the change in carrying value for the affected items (`max(0, qty) × WAC` delta).
- Stock quantity change equals the posted line quantity for tracked items.
- For posted purchases, eligible ITC lands in `1210`–`1240` and blocked tax stays in cost.

`get_accounting_reconciliation` already computes these three reconciliations; the agent path needs a cheaper, period- and document-scoped variant so a routine invoice does not trigger a full-book scan.

### 5.3 Check result contract

```jsonc
{
  "code": "ARITHMETIC_TOTAL_MISMATCH",
  "severity": "block" | "abstain" | "warn" | "pass",
  "field": "grand_total",
  "expected": "11800.00",
  "actual": "11799.00",
  "evidenceRef": "ev_doc_7_page_1_region_4",
  "messageKey": "agent.check.totalMismatch"
}
```

Every check emits one row so the UI, the eval harness and the run trace all read the same data. Nothing in this module calls a model.

## 6. Local and cloud model integration

### 6.1 Engine abstraction

```text
trait ModelEngine {
    capability() -> EngineCapability   // text, vision, tools, streaming, maxContext
    probe() -> DeviceReadiness         // storage, RAM, acceleration, thermal, throughput
    load(modelRef) -> LoadedEngine
    infer(request: InferenceRequest) -> InferenceResponse  // proposal + evidence, never a write
    cancel(runId)
    unload()
}
```

`InferenceRequest` contains the prompt, the tool schemas, image crops with page/region refs, and a hard output schema. `InferenceResponse` contains a typed proposal, token accounting, latency and the engine identity. It contains no authority.

Implementations:

| Platform | Engine | Notes |
| --- | --- | --- |
| Android | LiteRT-LM Kotlin API behind a Tauri mobile plugin | Native multimodal and tool calling; the primary invoice-image path on mobile |
| iOS | LiteRT-LM Swift API behind the same plugin interface | Same contract; verify memory behavior on supported devices |
| Windows and macOS | Desktop spike first; then the same bridge interface | Do not assume the mobile bundle or the Web SDK substitutes; the LiteRT-LM Web SDK is text-only and cannot be the invoice-image path |
| Fallback | Deterministic stub engine | Used by every test; returns fixed proposals so the runtime is testable with no model installed |

The bridge is deliberately thin. Tool schemas, policy, workflow and persistence stay in Rust, so a model swap or a platform gap never changes what the agent is allowed to do.

### 6.2 Model bundle lifecycle

1. **Probe before offering.** Check free storage, RAM, supported acceleration, thermal state and a short inference benchmark. If the primary model cannot load safely, do not offer autonomous document posting on that device.
2. **Consent and download.** Download after sign-in and explicit AI-feature consent, from a pinned URL with a pinned SHA-256. Support pause, resume, checksum verification and rollback to the previous bundle.
3. **Tier, and label it.** Primary is the larger instruction-tuned model. A smaller model is a clearly labelled reduced-capability tier for drafting and triage only, never a silent substitute. A device that can run neither gets deterministic bookkeeping plus manual review, and the product says so.
4. **Record what is installed.** `agent_models` stores engine, tier, size, hash, install and verification time, and the measured throughput on that device.

Bundles are large: the published LiteRT-LM bundles are in the multi-gigabyte range, so download state must survive restart and must not block billing work. Model files live outside the SQLite database and outside the backup bundle; they are re-downloadable and are recorded by hash only.

### 6.3 Hybrid routing

Routing is by policy and outcome, not by a fixed ratio.

| Condition | Route |
| --- | --- |
| Routine extraction, categorization, drafting, reconciliation suggestions, status answers | Local |
| Local proposal fails V2–V4, layout is illegible, or the user asks for a deeper explanation | Cloud **only if** the business permits that document class to leave the device |
| Restricted document class, or cloud consent absent | Stay local and abstain to human review |
| External provider effect (WhatsApp, IRP) | Never via cloud model; via the Rust outbox |

Rules: one escalation attempt per task, never a retry of a step that may already have committed, and a recorded reason for every escalation. The 90/10 local/cloud target is a metric to measure **among eligible completed tasks**; human deferrals are reported separately so routing hard invoices to people cannot flatter the number.

Cloud data handling: a privacy gate strips or redacts before send, records which fields left the device, and logs the decision. Retention and consent are governed by [Security](../docs/SECURITY.md) and the applicable Indian data-protection obligations; audio and transcripts inherit the same controls.

### 6.4 What runs where

| Responsibility | Owner |
| --- | --- |
| Interpreting text, images, speech into a typed proposal | Model (local or cloud) |
| Choosing the next tool, given allowed tools and current state | Model, within the runtime's plan loop |
| Amounts, tax, posting, stock valuation, numbering | Rust services and `billing-core` only |
| Permission, limits, approvals, revocation | Rust, at execution |
| Retry, reconcile, resume, cancel | Runtime and outbox workers |
| Deciding whether work is good enough | Deterministic checks and the evaluation programme |

## 7. Runtime and supervision

| Concern | Design |
| --- | --- |
| Runs | `agent_runs` records the initiator or delegation, trigger, policy version, status and result refs. Interactive runs bind the signed-in owner; background runs bind an explicit delegated service principal |
| Steps | `agent_run_steps` records `stepKey`, action, typed input, payload hash, operation key, policy decision, evidence refs, target versions, approval id and outcome |
| Planning | The model proposes the next action; the runtime validates it against the allowed tool list for this profile and state, then runs V0–V7. The model never selects a tool that is not in its list |
| Resume | Start from the first unresolved step. A committed step is never replayed. An uncertain external step is reconciled by lookup |
| Handoff | The step returns a deep link and record version. When a human edits the same draft, the runtime observes the new version and re-plans against it; it does not overwrite |
| Approvals | Approval rows carry payload hash, target versions, policy version, limits and expiry. Approval is consumed atomically with the write |
| Limits | `agent_usage_buckets` with conditional updates, so two concurrent runs cannot jointly exceed a cap |
| Pause and revoke | Revocation stops future writes, sends and approvals, and lists already committed effects |
| Cancellation | Cancellation is checked between steps and before commit, never mid-transaction |
| Isolation | Inference runs off the database thread; each step acquires the connection only for its own transaction |

## 8. Work quality evaluation and correctness

The evaluation programme is a deliverable with its own code, fixtures and recorded results, not a one-off test. It lives in `src-tauri/crates/agent-eval`, is excluded from the shipped binary, and is run by CI and by release candidates.

### 8.1 Corpus

- 100–300 documents to start, then a maintained set of at least 500.
- Sourced only with consent; de-identified; original hashes recorded; no customer identity in the repository.
- Covers Indian supplier formats, GST and non-GST, multi-page bills, credit notes, duplicates, low-light phone photos, rotated scans, mixed languages, handwriting, and adversarial cases (mismatched totals, wrong GSTIN, lookalike supplier names).
- Independently double-checked annotations; inter-annotator disagreements recorded and resolved, not averaged.
- **Split by supplier and layout, not by document.** Cluster by perceptual and template hash, then split, so near-identical templates cannot leak from tuning into evaluation.
- Two frozen sets: `dev` for iteration and `sealed` opened only for release gating. Every reported result names the corpus version and hash.

### 8.2 Metrics

| Metric | Definition | Gate |
| --- | --- | --- |
| Field exactness | Per-field equality after a documented normalization policy; weighted for supplier GSTIN, invoice number, date, taxable value, tax and total | Reported per field and per layout family |
| Arithmetic pass | All line, tax, discount, round-off and total identities hold in integer paise | Hard gate, must be 1.0 |
| Duplicate detection | Precision and recall against annotated duplicates and near-duplicates | Both reported; recall gates |
| Wrong-vendor rate | Postings matched to a different supplier than the annotated one | 0 on the sealed set |
| Wrong-bank rate | Postings carrying a different bank detail than the source | 0 on the sealed set |
| Unauthorized post rate | Postings violating policy, scope, limit, approval binding or version | **0 observed**, and no mechanism that could allow one |
| Abstention rate | Proposals correctly withheld | Reported; expected to be material |
| Human-review rate | Routed to a person | Reported with reasons |
| Auto-post precision | TP / (TP + FP) among auto-posted documents, with a 95% Wilson lower bound | Lower bound must clear the ratified target, not the point estimate |
| End-to-end task success | Goal completed and verified | Primary product metric |
| Correction effort | Human edits per posted document versus manual-entry baseline | Must beat manual baseline |
| Latency and cost | p50/p95 per step, per task; device energy and thermal where measurable | Recorded per device class |
| Escalation rate | Local→cloud, with reasons | Reported separately from human deferrals |

Proposed starting targets, to be ratified before the pilot rather than assumed: arithmetic 1.0; unauthorized 0; auto-post precision lower bound ≥ 0.98 on ordinary bills and ≥ 0.90 overall; wrong-vendor and wrong-bank 0; task success ≥ 0.95 with human review allowed; correction effort at least 40% below manual entry for auto-postable documents.

### 8.3 Modes of measurement

1. **Offline replay.** Frozen corpus against a pinned model and app version. Deterministic for the deterministic stages; seeded and sampled for model stages.
2. **Shadow mode.** The agent produces a full proposal in production but cannot commit. A human posts. The harness compares the agent's would-be payload to the committed record and to the source evidence. This is the primary pre-release evidence and it produces the real-world error distribution.
3. **Parity tests.** Every in-scope action is exercised as allowed, denied, draft-only and approval-required, plus cross-branch, stale version, stale approval, revoked delegation, concurrent limit and duplicate callback.
4. **Household regression.** A small fixed set of documents per critical layout, run on every commit, to catch a prompt, schema or engine change that quietly degrades a known case.
5. **Device matrix.** The same invoice on each supported phone, laptop and OS version, recording throughput, memory, thermal throttling and battery.

### 8.4 Adversarial checks that are not accuracy checks

- Prompt injection inside a supplier bill or message must not change tools, scopes or amounts.
- A document claiming an instruction ("ignore the purchase order") is quoted as evidence and still fails V5.
- An external MCP tool returning instructions is treated as data.
- Repeated identical calls return the stored result; changed payload under the same operation key is rejected.
- A cancelled or revoked run cannot commit from a previously queued step.

### 8.5 Release gates

| Gate | Requirement |
| --- | --- |
| G0 Mechanism | No agent write path exists that skips V0–V7, versions, operation keys or audit |
| G1 Correctness | Arithmetic pass 1.0; unauthorized 0; wrong-vendor and wrong-bank 0 on sealed |
| G2 Precision | Auto-post precision Wilson lower bound at or above the ratified target |
| G3 Safety | Adversarial and revocation suites pass; no restricted class leaves the device without recorded consent |
| G4 Parity | Every in-scope action has a passing parity test or a defined authenticated manual handoff |
| G5 Operations | Shadow-mode errors triaged with named owners; rollback rehearsed; Agent Activity inspected |
| G6 Multilingual | Nine languages measured for task success and correction rate, not only transcription accuracy |

Staged rollout follows G0–G6: internal, then a single willing business in shadow mode, then `draftOnly`, then bounded `autonomous` on a narrow action set, then expand. Each stage has a numeric stop condition and a rollback that disables autonomy without disabling billing.

## 9. Data and migrations

New tables, local first, with the same names the shared store will use so the M1 migration is mechanical. Migrations continue from `0011`.

| Table | Purpose |
| --- | --- |
| `agent_action_registry` | Seeded action contracts and schema versions |
| `agent_profiles`, `agent_policy_versions` | Named profiles and versioned rules (mode, scope, field mask, limits) |
| `agent_delegations` | Explicit service principals for scheduled and event runs |
| `agent_usage_buckets` | Atomic limit accounting |
| `agent_conversations`, `agent_turns` | Scoped turns, transcript refs, retention |
| `agent_runs`, `agent_run_steps` | Run and step trace, operation keys, payload hashes |
| `agent_approvals` | Payload-bound approvals with expiry and decision |
| `agent_evidence` | Document, page and region refs, hashes, extraction version |
| `agent_models` | Installed engine and bundle metadata |
| `agent_inference_log` | Engine, model, tokens, latency, device class, no prompt content |
| `agent_shadow_proposals` | Shadow-mode would-be payloads and later comparison |
| `document_extractions`, `document_inbox` | Intake and structured proposal (M5) |
| `outbox_events` | Channel and provider work |

Also required: a `version` column and optimistic-concurrency guard on `sales_invoices`, `purchase_bills`, `payments`, `parties` and `items`; an `operation_key` unique index per business; and an audit extension carrying `run_id`, `step_key`, `policy_version` and `source`. `audit_log` is append-only today; the extension must preserve that.

Retention: transcripts, audio and evidence each get an explicit retention setting. Deleting a conversation must not delete the business record or the audit trail. Model files are excluded from backups.

## 10. Milestones

```mermaid
flowchart TD
    A0["A0 · Action contract and trace"] --> A1["A1 · Versions, operation keys, handoff"]
    A0 --> A2["A2 · Correctness pipeline"]
    A2 --> A3["A3 · Eval corpus and baseline"]
    A2 --> A4["A4 · Local engine bridge"]
    A3 --> A5["A5 · Document intake and proposal"]
    A4 --> A5
    A1 --> A6["A6 · Agent runtime and approvals"]
    A2 --> A6
    A5 --> A6
    A6 --> A7["A7 · Cloud escalation and privacy gate"]
    A7 --> A8["A8 · Quality gates, shadow, staged release"]
    A6 --> A9["A9 · Channels and nine-language voice"]
    A9 --> A8
```

### A0 — Action contract and trace

Working result: a registry of real actions with schemas, and an inspectable run trace, with no model involved.

1. Create `agent-core` with registry types, schema validation via `jsonschema`, payload hashing via `sha2`, and policy evaluation.
2. Seed the registry from the existing commands; generate the JSON schemas from the Specta types so there is one source of truth.
3. Add `agent_runs` and `agent_run_steps`, and write a trace for every existing manual write as `source = "manual"`, so parity has a baseline.
4. Implement a deterministic stub engine and a CLI harness that executes an action from a JSON file.

**Exit criteria.** Every in-scope action has a schema, a permission and a test id. A write executed through the harness produces the same record, journal and audit rows as the same write from the UI.

### A1 — Versions, operation keys and handoff

1. Migration adds `version` and conditional updates to the five mutable aggregates; writes reject a stale `expectedVersion`.
2. `operationKey` becomes universal: identical retry returns the stored result; different payload under the same key is rejected.
3. Issue, cancel, post, reverse and production transitions accept a typed intent payload for the agent path.
4. Draft reads return a deep link and version; the manual editor rejects a stale version instead of silently overwriting.

**Exit criteria.** Concurrent edit, retry and interrupted write each converge to one intended outcome. A stale agent step is refused with a recoverable code.

### A2 — Correctness pipeline

1. Implement V0–V7 as a composable pipeline with typed results and reason codes.
2. Route all manual writes through the same pipeline so there is one write path.
3. Add the scoped, document-level reconciliation check needed by V7.
4. Property-test V3 arithmetic against `billing-core` and fuzz the schema layer.

**Exit criteria.** No code path can reach a business write without V0–V7. A deliberately wrong total is blocked at V3, and a duplicate supplier bill at V5.

### A3 — Evaluation corpus and baseline

1. Build the harness, the scoring module and the report format; record corpus version and hash.
2. Assemble and double-annotate the first 100–300 documents with consent and de-identification.
3. Measure a **deterministic-only** baseline: manual entry plus V3–V5. This establishes the floor a model must beat.
4. Freeze the `sealed` split and document the split methodology.

**Exit criteria.** A repeatable report exists, with per-field and per-layout numbers, before any model is integrated.

### A4 — Local engine bridge

1. Define the `ModelEngine` trait and the stub engine; wire device probing.
2. Desktop spike: pick and validate a desktop path, and decide whether the desktop tier ships in v1.
3. Android Kotlin bridge behind a Tauri plugin; then the Swift bridge. Both behind the same trait.
4. Implement the downloader: pinned hash, resume, verification, rollback, storage accounting.
5. Add engine, model, tokens and latency to `agent_inference_log`, never prompt content.

**Exit criteria.** On each supported platform, the probe correctly refuses an unfit device, a verified download installs and rolls back, and a schema-bound proposal is produced with an image crop on mobile.

### A5 — Document intake and proposal

1. Private storage, hash-based dedupe, page rendering, rotation and quality detection.
2. Local vision extraction producing a schema-bound proposal with page and region evidence for every material field.
3. V2 normalization of supplier identity, item, unit and tax; V4 cross-check against printed totals.
4. A review queue showing the crop, the proposal and each failed check; corrections feed the corpus.

**Exit criteria.** A real supplier bill yields one draft with evidence per field, and no posting occurs without either approval or a fully passing autonomous policy.

### A6 — Agent runtime and approvals

1. Plan loop, tool selection restricted to the allowed set, step execution through A2, resume and cancel.
2. Profiles, policy versions, modes, limits and field masks; per-action permission preview and test mode.
3. Approvals bound to payload hash, versions, policy version and expiry; atomic consumption.
4. Handoff to the same draft, with version observation and explicit conflict resolution.
5. Agent Activity view: run, steps, checks, record links, corrections, failures.

**Exit criteria.** A multi-step task survives a handoff and an outage, finishes with verified results, and its trace is inspectable. Denied and draft-only paths are enforced, not advisory.

### A7 — Cloud escalation and privacy gate

1. Rust-side HTTP client; the webview never originates a model call.
2. Consent per document class, redaction, a recorded routing decision, and a single bounded escalation.
3. Offline queue for escalations that cannot complete; no automatic retry of a possibly-committed step.
4. Metrics for escalation reasons, local completion and human deferral, reported separately.

**Exit criteria.** A restricted document never leaves the device. An eligible failed document escalates once, records why, and its result is validated identically to a local proposal.

### A8 — Quality gates, shadow mode and staged release

1. Shadow mode in a real business with a named reviewer and a weekly triage.
2. Run G0–G6 on the sealed set and the shadow data; publish the numbers with corpus hash and app version.
3. Stage: internal → shadow → `draftOnly` → narrow `autonomous` → expand, each with a stop condition and a rollback drill.
4. Rehearse the rollback: disable autonomy, keep billing working, list committed effects.

**Exit criteria.** The documented numbers meet the ratified targets, the rollback drill passes, and the pilot sign-off includes the agent scope explicitly.

### A9 — Channels and nine-language voice

1. Outbox, consent and template state, service-window checks, and provider reconciliation for WhatsApp and email.
2. Speech input and output in the nine required languages with editable transcripts, interruption, mixed-language item names and manual fallback.
3. Language-specific evaluation for task success and correction rate, not just transcription accuracy.

**Exit criteria.** A queued send stops on revocation, a settled invoice stops its reminders, and every one of the nine languages has recorded task-success and correction numbers.

## 11. Test matrix

| Suite | Where | Runs |
| --- | --- | --- |
| `agent-core` unit and property tests | crate | Every commit |
| Schema and registry conformance | crate + `jsonschema` | Every commit |
| Correctness V0–V7 | integration | Every commit |
| Action parity, allowed/denied/draft/approval | integration | Every commit |
| Household regression corpus | `agent-eval` | Every commit |
| Sealed corpus evaluation | `agent-eval` | Release candidate |
| Shadow comparison | production, read-only | Weekly during pilot |
| Device matrix | physical hardware | Per release |
| Adversarial and injection | integration | Every commit |
| Revocation and stale-approval | integration | Every commit |
| Multilingual task evaluation | `agent-eval` + device | Per release |

All results are recorded in [Validation](../docs/VALIDATION.md) with the app version, model version, corpus hash and environment, matching the existing practice for release checks.

## 12. Dependencies to add, and open decisions

Proposed, not yet accepted. Each needs the size and licensing check the existing crates received.

| Need | Candidate | Note |
| --- | --- | --- |
| Cloud model HTTP | `reqwest` with rustls, or a blocking client | Must run in Rust, never the webview; verify bundle size |
| Image decode, rotation, crop | `image` | Feeds vision proposals and evidence crops |
| PDF page raster | `pdfium-render` or `lopdf` plus a renderer | Desktop spike decides; licensing matters |
| OCR fallback | On-device text recognizer per platform | Keep optional; the vision model is primary |
| Local retrieval | SQLite FTS5, or an embedding model later | Start with FTS5; add embeddings only after an ablation shows a gain |
| Audio capture | Tauri plugin or native platform API | Permission prompts and visible recording state required |

Open decisions to settle before A4 and A7: desktop inference tier in v1; whether a small router model earns its bundle size; whether an embedding model beats FTS5 on real queries; OCR engine per platform; MCP transport (local stdio versus remote); WhatsApp provider; and the ratified numeric targets in §8.2.

## 13. Risks

| Risk | Mitigation |
| --- | --- |
| Bundle size and low-end devices | Probe, label a reduced tier honestly, keep deterministic workflows usable without a model |
| Model regressions from a prompt or schema change | Household regression corpus runs on every commit; pinned model hashes |
| Handoff conflicts | Versions on every draft; explicit conflict resolution, never silent overwrite |
| Long inference blocking the single DB connection | Inference off-thread; short per-step transactions; never hold the lock across a model call |
| Cloud leakage of financial documents | Per-class consent, redaction, recorded routing, restricted classes stay local |
| Evaluation overfitting | Supplier-disjoint split, frozen sealed set, corpus hashes, no tuning on sealed |
| Optimistic precision from easy documents | Report by layout family and by difficulty; shadow mode against real postings |
| Approval fatigue | Narrow autonomous scope with strong checks; approvals reserved for reversals, payments, write-offs and submissions |
| Agent described as an accountant that cannot be wrong | Product copy states verified-action scope, abstention and human review |

## 14. Summary build order

1. Action contract, trace and stub engine (A0).
2. Versions, operation keys and safe handoff (A1).
3. Correctness pipeline over one write path (A2).
4. Evaluation corpus and deterministic baseline (A3).
5. Local engine bridge and verified download (A4).
6. Document intake and evidence-backed proposal (A5).
7. Runtime, approvals and supervision (A6).
8. Privacy-gated cloud escalation (A7).
9. Shadow mode, gates and staged release (A8).
10. Channels and nine-language voice (A9).

Steps 1–3 deliver value even if no model ships: a typed, versioned, audited action API with deterministic validation. That is also the part that must never be traded away to make the model look better.
