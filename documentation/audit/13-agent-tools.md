# P13 audit — agent document tools

Read-only audit of the shipped assistant before exposing document drafting to it, followed by the change set.

**Architecture note.** P13 is written for a Python Google ADK agent. The shipped
assistant is not that. It is a Rust runtime ("Wally") in
`src-tauri/src/services/agent.rs` with tools in
`src-tauri/src/services/agent_tools.rs`, schemas in
`src-tauri/src/services/agent_schemas.rs`, a seeded action registry in
`src-tauri/src/services/agent_registry.rs`, a pure contract crate in
`src-tauri/crates/agent-core`, and an engine trait in
`src-tauri/crates/ai-runtime`. There is no Python agent, no ADK runtime and no
Pydantic layer. The development LiteRT-LM path is a stdio bridge
(`src-tauri/native/wally_bridge.py`); Rust executes every tool between model
rounds.

## 1. How the agent reaches the database

- `agent_tools::execute` receives the shared `db::Database` and calls the same
  Rust services the screens call. Examples: `parties::list_parties`,
  `catalog::list_items`, `sales::create_sales_draft_as`,
  `sales::update_sales_draft_as`, `sales::validate_sales_input`,
  `gst_preview::calc_invoice_preview`, and `documents::convert_document_as`.
- Every business-table write goes through a service that owns an `IMMEDIATE`
  SQLite transaction. The tool layer never issues `INSERT`/`UPDATE`/`DELETE`
  against a business table. The only direct SQL in `agent_tools.rs` is
  read-only support (the business registration row in `preview_document`, the
  version/device lookup in `request_issue`, and the active financial year in
  `active_scope`) plus the append-only `record_audit` INSERT written by
  `request_issue`.
- There is no HTTP or loopback call in the tool path. `agent_tools.rs` imports
  no network client, and the model engine is invoked through the
  `ai_runtime::ModelEngine` trait. The LiteRT development bridge writes JSON
  lines over stdio; no port is opened. (`reqwest` exists in the crate for the
  model downloader, not for tool execution.)
- The executor is synchronous and is called from the model worker thread, so it
  holds the database mutex only for the duration of one service call
  (`agent_tools.rs` module comment; `agent.rs::run_with_tools`).

## 2. Tool surface

### Before this change (HEAD)

`agent_tools::tool_schemas` offered nine tools:

| Tool | Kind |
| --- | --- |
| `dashboard.get` | read |
| `parties.list` | read |
| `items.list` | read |
| `inventory.low_stock` | read |
| `inventory.stock` | read |
| `sales.invoice.list` | read |
| `sales.invoice.get` | read |
| `payments.ageing` | read |
| `sales.draft.create` | **preview only** |

The old `sales.draft.create` ran `draft_invoice`, which resolved the party and
line items and returned a proposal with `OutcomeStatus::PendingApproval`. It
wrote nothing: no invoice row, no audit row. (`git show HEAD:…/agent_tools.rs`.)

### After this change

Reads retained: `dashboard.get`, `parties.list`, `items.list`,
`inventory.low_stock`, `inventory.stock`, `sales.invoice.list`,
`sales.invoice.get`, `payments.ageing`.

Added:

| Tool | Behaviour | Implementation |
| --- | --- | --- |
| `documents.types.list` | Lists the six registry document types, series prefix, statuses, supported conversions and whether create accepts the type. | `agent_tools::run` → `services::agent_documents::document_types` |
| `documents.schema.get` | Returns the create, update and preview JSON schemas for one type. | `run` → `draft_input_schema` / `draft_update_input_schema` / `agent_schemas::preview_schema` |
| `sales.preview.calculate` | Prices a draft with the real Rust tax engine and returns decimal strings. Resolves item HSN, rate and price from the item master. | `preview_document` → `gst_preview::calc_invoice_preview` |
| `sales.draft.validate` | Runs the same validation the editor uses, without saving. | `validate_draft` → `sales::validate_sales_input` |
| `sales.draft.create` | **Now commits a draft** through `create_sales_draft_as`, attributed to the agent session. Never issues. | `create_draft` |
| `sales.draft.update` | Replaces an existing draft (rejects a non-draft) through `update_sales_draft_as`. Never issues. | `update_draft` |
| `documents.convert` | Calls the P11 conversion service to create a new draft with lineage. Never issues the target. | `convert_document_tool` → `documents::convert_document_as` |
| `documents.issue.request` | Writes an `agent_issue_requests` audit row (action `create`, actor `agent:<session>`) and returns `PendingApproval`; it does **not** change document state. | `request_issue` |

`documents.convert` supports quotation → proforma / sales invoice /
construction invoice, proforma → sales invoice, issued delivery challan →
sales invoice, and purchase order → vendor bill, matching
`documents::conversion_supported`.

## 3. Hard-rule enforcement evidence

| Rule | Evidence |
| --- | --- |
| Agent may not issue, cancel, post a purchase bill, restore or back up. | `commands::require_user_caller` in `src-tauri/src/commands/mod.rs` rejects `caller == "agent"` with `FORBIDDEN_CALLER`. It guards `restore_party` (:487), `restore_item` (:679), `issue_sales_invoice` (:784), `cancel_sales_invoice` (:799), `post_purchase_bill` (:1526), `cancel_purchase_bill` (:1541), `create_manual_backup` (:2210) and `restore_backup` (:2265). Unit tests `commands::caller_tests` cover agent, user, missing and whitespace-padded callers. |
| The agent cannot even select a commit tool. | `agent_tools::run` is a whitelist `match` on `action_key`; an unknown key returns `UNKNOWN_TOOL`. `tool_schemas()` contains no issue, cancel, delete, restore or backup tool. The seeded registry in `agent_registry::SEEDS` still describes `sales.invoice.issue` / `sales.invoice.cancel` for a future runtime, but they are not in the model's tool list and have no executor arm. |
| Agent writes are audit-logged as the agent session. | `agent_actor(session_id)` returns `format!("agent:{session_id}")`. `create_sales_draft_as` passes it to `create_sales_draft_tx_as`, whose `record_audit(..., "create", Some(audit_actor), ...)` writes the actor; `update_sales_draft_as` writes the `update` row the same way; `documents::convert_document_as` receives the same actor; `request_issue` writes an `agent_issue_requests` create row with `agent:<session>` (the audit `action` CHECK allows create/update/delete/restore, so a dedicated entity records the request without widening the audit schema). Audit is `services::audit::record_audit`, an append-only INSERT into `audit_log` (migration `0002.sql`). |
| Agent-created drafts are distinguishable and the flag clears on a user save. | `SalesInvoiceDto.created_by_agent` (`sales.rs`) is computed in `query_invoice_by_id` as: a `create` audit row with `actor LIKE 'agent:%'` exists **and** no `create`/`update` row exists with a non-agent actor. The tool response includes `created_by_agent`. |
| Preview and validation use the real engine, not agent arithmetic. | `sales.preview.calculate` calls `calc_invoice_preview`; `sales.draft.validate` calls `validate_sales_input`; create/update call `compute_authoritative_invoice` inside the sales service. The tool layer performs no tax, total or rounding arithmetic and returns service-produced decimal strings. Inputs are ids, decimal quantity/price strings and dates. |
| Product/notes text is data, not instruction. | Draft tools accept only ids, quantities, prices, dates and a bounded `notes` string. No tool interprets party names or notes as commands. |
| Offline at runtime. | The tool path makes no network call. The model engine is local (stub or LiteRT stdio bridge). |

The caller guard is defence in depth: the agent's own executor never calls the
guarded Tauri commands, so the whitelist is the primary control and the caller
field protects any future path that does.

## 4. Adaptation notes — ADK/Pydantic docs vs the shipped Rust agent

- P13 asked for current Google ADK guidance (tool functions with schemas and a
  `ToolContext`) and Gemma 4 native function calling. The relevant distinction
  is that ADK and LiteRT-LM both separate "declare tools" from "execute tools":
  a model returns a structured `tool_call`, and the host runs it. That shape is
  what the Rust runtime implements, with Rust as the host.
- The stdio LiteRT bridge is inference-only. Its request payload carries
  `prompt`, `system`, `history`, `max_tokens` and `locale`; it has no `tools`
  field and never executes a tool. `ai/sidecar.rs` instead appends
  `agent_core::tools_prompt(&request.tools)` to the system prompt and parses
  fenced `{"tool": ..., "arguments": ...}` blocks back with
  `agent_core::parse_tool_proposals`. This is prompt-level tool calling, not
  native function calling.
- `agent.rs::run_with_tools` is the loop: call the engine, execute each proposal
  via `agent_tools::execute`, append `agent_core::render_observations`, and stop
  after `MAX_TOOL_ROUNDS = 4`. Tools are executed in Rust between rounds.
- Tool JSON Schemas are hand-authored (`agent_tools.rs` and
  `agent_schemas.rs`), not generated from Pydantic. The registry rows are seeded
  from the Rust `SEEDS` table by `db::agent_seed::seed_agent_registry` after
  every migration, so a stored schema cannot drift from the Rust constant.
- Drift guards:
  - `agent_documents` tests assert the six registry ids, uniqueness, and that
    `is_creatable` matches the sales service enum.
  - `agent_registry` tests compare every seeded schema with the Rust constant
    and reject registry UPDATE.
  - `agent_tools::tests::every_tool_schema_is_valid_json_schema` compiles every
    live tool schema; `no_tool_schema_accepts_a_query_path_or_url_field` rejects
    free-text query/path/URL fields.
  - `src/features/documents/doc-type-config.test.ts` holds the frontend
    document-type and layout expectations; `agent_documents.rs` mirrors the six
    ids rather than reading TypeScript at runtime.

## 5. Known limits and contradictions found

1. **The system prompt is updated for drafting.** `WALLY_SYSTEM_PROMPT_V2`
   (`crates/agent-core/src/prompt.rs`) allows draft creation/update and
   conversion, forbids issue/cancel/delete/restore/backup, tells the model to
   ask when a required field is missing, and forbids doing money arithmetic.
   The snapshot test now asserts the draft-only rules rather than the old
   no-write wording.
2. **The visible badge is rendered.** `SalesInvoiceEditorPage` shows "Created by
   assistant" for an agent-created draft, and `SalesInvoiceDetailPage` shows it
   wherever `created_by_agent` is true. The flag is derived from the audit rows
   in `query_invoice_by_id`; a user save writes a device-attributed `update`
   row, so the badge disappears on the next refetch.
3. **`documents.issue.request` opens the user's confirmation.** The tool writes
   an `agent_issue_requests` audit row and returns a `DeepLink` part
   (`/sales/{id}?confirmIssue=1`). The Wally transcript renders "Open {number}".
   The detail page derives `IssueConfirmDialog` from that query parameter; only
   its "Issue document" click calls `issue_sales_invoice`, which also rejects
   `caller = "agent"`.
4. **Registry and live tool schemas are separate layers.** The registry keeps
4. **Registry and live tool schemas are separate layers.** The registry keeps
   `operation_key` on writes and `expected_version` on updates for any future
   autonomous mode; the live tools use a compact schema and draft-only writes.
   `sales.draft.update` does not use optimistic concurrency, but it rejects a
   non-draft and replaces the draft in one transaction.
5. **Executor schema validation is enforced.** `agent_tools::run` validates
   the payload against the exact schema the model was shown before any service
   call, then re-checks the fields it uses. Unknown keys and type errors are
   observed as tool failures.
6. **Document-type lookups resolve every advertised type.** The lookup
   synthesises credit/debit-note descriptors and maps lowercase
   `construction_invoice` to the construction card; `sales_invoice` still
   resolves to the tax-invoice card. Create for `purchase_order` and
   `construction_invoice` remains intentionally conversion-only.
7. **The P13 eval set is implemented.** `src-tauri/tests/agent_documents.rs`
   holds 24 offline scenarios driven by fixed `ToolCallProposal` lists (no
   model): registry/schema reads, preview parity with `calc_invoice_preview`,
   draft creation, validation, update and badge clearing, the four conversions
   (including stock-once), the user-only issue request, absence of destructive
   tools, prompt injection, schema drift and no model-supplied money.
8. **Native tool calling remains a phase-3 item.** The bridge sends no tools;
   the prompt/fenced-JSON protocol is the only path. The deterministic stub can
   emit a tool call only when the prompt contains `STUB_TOOL:<action_key>`
   (`ai-runtime/src/stub.rs`), and with empty arguments.
9. **No live IRP or e-way submission.** Nothing in this change set submits to a
   portal, and no tool exposes submission.

## 6. What this change set added

- `documents.types.list`, `documents.schema.get`, `sales.preview.calculate`,
  `sales.draft.validate`, `sales.draft.update`, `documents.convert` and
  `documents.issue.request`.
- `sales.draft.create` changed from a preview-only proposal to a committed
  draft via `create_sales_draft_as`.
- Agent actor plumbing: `agent_tools::agent_actor`, the `*_as` service variants
  in `sales.rs`, and `documents::convert_document_as`.
- `created_by_agent` derivation in `query_invoice_by_id`.
- `src-tauri/src/services/agent_documents.rs` (new) as the Rust mirror of the
  six document types.
- Caller guard on the privileged Tauri commands and its unit tests.
- Unit tests for schema validity, unknown-tool failure, malformed arguments,
  missing financial year and missing item.

## 7. Verification (14 December 2026)

- `npm run typecheck` and `npm run lint` — pass.
- `npm run test` — 41 files, 377 tests pass (includes the badge, issue dialog,
  deep-link transcript, and the P12 performance smoke tests).
- `npm run build` — pass; main chunk 1,697.26 kB after the route split.
- `cargo fmt --all --check` — pass.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — pass
  (one pre-existing `tauri-plugin-os` manifest warning).
- Rust integration tests — 101 pass across 14 binaries, including the 24
  `agent_documents` eval scenarios.
- Lib unit tests — 252 pass. Three pre-existing tests remain skipped: the `age`
  encryption round-trip blocks in this environment and two data-safety bundle
  tests run over 60 s each; none involves the agent tool layer.
