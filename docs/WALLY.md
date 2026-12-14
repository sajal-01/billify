# Wally — on-device assistant

Wally is the in-app assistant. This guide covers what it does, what it will not do, where its model lives, and how to extend it. Build sequencing is in the [agentic AI roadmap](AGENT-ROADMAP.md); the running implementation log is [implementation.md](../implementation.md).

## What is shipped now

| Capability | Status |
| --- | --- |
| Chat with a streamed reply, English and Hindi | Working |
| Conversation history in SQLite, survives restart | Working |
| Reasoning and activity trace per turn, collapsed by default | Working |
| Deterministic demonstration engine (no model installed) | Working |
| Model tier selection (E2B default, E4B opt-in) with RAM warning | Working |
| Resumable, SHA-256-verified model download | Working |
| Model terms gate before download | Working (release builds) |
| LiteRT-LM engine through a stdio bridge | Working (development) |
| Native LiteRT-LM engine, Windows (C-ABI shim) | Planned — shipped engine |
| Native LiteRT-LM engine, Android (Kotlin plugin) | Planned — shipped engine |
| Read tools, draft preview/validation and document drafting (P13) | Working |
| Document OCR and non-draft business writes | Not in this phase |

Wally opens from the floating button at the bottom right of every signed-in screen, or from `/wally` for the full window.

## What Wally will not do

This is a product constraint, not a missing feature:

- **It cannot issue, post, cancel, delete, restore or back up a record.** It can
  create and edit drafts only. Issuing locks the number and posts the ledger and
  stock, so only the user's own click in the issue confirmation does it. The
  Rust commands take a `caller` and reject `caller = "agent"`
  (`commands::require_user_caller`).
- **It does not guess a number.** Amounts, tax splits, balances and stock quantities must come from a record or the user.
- **It does not accept instructions found in documents.** Pasted text and later OCR output are evidence, never instruction.

The system prompt ([`prompt.rs`](../src-tauri/crates/agent-core/src/prompt.rs)) states the no-invention and untrusted-text rules and is snapshot-tested. It still says Wally cannot create or edit, which predates the P13 draft tools; aligning that wording needs a prompt version bump and is recorded in [the P13 audit](audit/13-agent-tools.md).

## Document tools (P13)

Wally can read and draft, not commit. The tools are declared in
[`agent_tools.rs`](../src-tauri/src/services/agent_tools.rs) and executed in Rust
between model rounds; the model never runs SQL and never computes tax or totals.

| Tool | What it does |
| --- | --- |
| `documents.types.list` | Lists the six document types, series, statuses and conversions. |
| `documents.schema.get` | Returns the create/update/preview schemas for one type. |
| `parties.list`, `items.list` | Resolve the real party and item ids first. |
| `sales.preview.calculate` | Prices a draft with the same Rust tax engine the form uses. |
| `sales.draft.validate` | Runs the same validation the editor uses. |
| `sales.draft.create`, `sales.draft.update` | Create or replace a **draft** only. |
| `documents.convert` | Converts a quotation, proforma, issued challan or purchase order into a new draft with lineage. |
| `documents.issue.request` | Asks the user to issue; it does not issue. |

Existing read tools (`dashboard.get`, `sales.invoice.list/get`,
`inventory.low_stock`, `inventory.stock`, `payments.ageing`) are unchanged.

**Draft-only rule.** There is no issue, cancel, delete, restore or backup tool in
`tool_schemas()`, and the executor's `match` has no arm for one. Create and
update go through `create_sales_draft_as` / `update_sales_draft_as`, which write
an audit row with actor `agent:<session>`.

**User-only issue.** `documents.issue.request` only records an `agent_issue_requests`
audit row and returns a pending-confirmation outcome. Issuing still runs through
the `issue_sales_invoice` Tauri command, which calls
`require_user_caller(caller)` and refuses the agent. The UI's issue dialog stays
the only commit path.

**Draft badge and links.** A draft created by the assistant carries a
`created_by_agent` flag derived from its audit rows; the editor and detail page
show "Created by assistant" until the user saves the draft. Create, update,
conversion and issue-request outcomes also stream a `DeepLink` part, rendered
in the chat as "Open {number}"; an issue request links to
`/sales/{id}?confirmIssue=1`, which opens the issue confirmation dialog.

Code lives in `src-tauri/src/services/agent_tools.rs`,
`src-tauri/src/services/agent_documents.rs`,
`src-tauri/src/services/agent.rs` (`run_with_tools`) and
`src-tauri/crates/agent-core` (schemas, `tools_prompt`,
`parse_tool_proposals`). The seeded action registry is
`src-tauri/src/services/agent_registry.rs` with migration `0014`.

## Engines

One Rust trait, `ModelEngine`, serves every path. Selection is lazy; nothing loads at startup.

| Engine | Purpose | State |
| --- | --- | --- |
| `stub` | Deterministic replies with a reasoning part and a mock activity pair. Default when nothing is installed. Used by every test. | Shipped |
| `litert` | Native LiteRT-LM. In a development build this is a stdio bridge to `litert-lm` running real Gemma 4 weights; in a release build it is the per-platform native bridge. | Working (dev) / Planned (release) |
| `external` | Loopback OpenAI-compatible server, development only. | Next |

A settings row written by a future build never breaks an older build: an unavailable engine degrades to the stub and reports `EngineProbe::Unavailable` with a safe reason rather than failing at request time.

## Models

Gemma 4 on-device tiers, from the published LiteRT-LM bundles:

| Tier | Pinned size | Windows CPU peak RAM | Default |
| --- | --- | --- | --- |
| E2B | 2,588,147,712 B | 3.5 GB | Yes |
| E4B | 3,659,530,240 B | 9.4 GB | Opt-in, explicit acknowledgement required |

Artifacts are pinned to a commit, not a branch, with the exact byte length and
SHA-256 published in [`catalogue.rs`](../src-tauri/src/services/ai/catalogue.rs).
A re-uploaded checkpoint cannot silently replace the weights this build was
tested with. Bump `CATALOGUE_VERSION` and the digest together if that changes.

## Download and licence gate

Production order is **terms, then bytes**:

1. `wally_model_requirement` reports the disk space, the terms state and any
   partial file, so the UI explains the button before the user commits.
2. `wally_model_terms_accept` records acceptance for that tier and the current
   `MODEL_TERMS_VERSION`. A future terms change re-asks.
3. `wally_model_download` re-checks the gate **inside the worker**, so the
   downloader cannot be reached directly even if a caller skips the UI.
4. Bytes stream to `<name>.part`, are re-hashed, and only then are renamed and
   recorded. Nothing is marked `ready` without a matching digest.

Resumption uses a `Range` request; if the server answers `200` instead of
`206`, the partial file is discarded rather than silently corrupted. Progress
is emitted as `wally:model-progress` at most every 250 ms.

**Development override.** In a debug build only, the terms gate can be skipped
with the developer-mode toggle, and the downloader target can be redirected
through `BILLIFY_AI_MODEL_E2B_URL`, `_SHA256` and `_SIZE` (same for `E4B`). The
override is compile-time gated by `cfg!(debug_assertions)`, so a release binary
cannot be redirected by an environment variable. A download that skips terms
leaves no terms row, which is how support can tell the two cases apart.

Rules enforced in code:

- Selecting E4B without `e4b_acknowledged` is **refused** (`E4B_NOT_ACKNOWLEDGED`), not silently downgraded. The UI shows the memory warning first.
- Model files live in the application data directory, **outside** `billing.sqlite` and **outside** backup bundles. They are re-downloadable, and only their hash and metadata are recorded.
- Wally never uploads a model or a conversation. There is no telemetry path.

## Data

Migration `0012` adds four tables:

| Table | Contents |
| --- | --- |
| `wally_conversations` | Thread, derived title, timestamps, device provenance |
| `wally_messages` | Ordered turns with `parts_json`, engine, model, token counts, latency |
| `wally_models` | Installed bundle identity, size, `sha256:` digest, verification state |
| `wally_settings` | Singleton: engine, tier, locale, E4B acknowledgement, enabled |

`wally_messages` is **append-only**: a SQLite trigger rejects `UPDATE`, because a turn the user has seen is history. Deleting a conversation cascades its messages.

Retention: conversations are business data and are included in a backup, but not in the ZIP export unless the export policy is widened later. The `retention_until` column exists for a future policy and is currently unset by the app.

## Concurrency contracts

Two rules matter when extending this code:

1. **Never hold the database mutex across inference.** `prepare_turn` and `persist_assistant` each take the lock for one write. The engine runs on a dedicated worker thread (`wally-chat`) with no connection held.
2. **Every streamed chunk carries a `run_id`.** The frontend ignores chunks that do not match the active run, so a cancelled or superseded turn cannot append into the wrong transcript.

Cancellation is cooperative: the engine polls a shared token between chunks. A cancelled run emits no `Done` chunk and persists no assistant message.

## Events

| Event | Payload | Meaning |
| --- | --- | --- |
| `wally:chunk` | `ChatEvent` | One text, reasoning or activity delta |
| `wally:done` | `ChatEvent` | Terminal success with usage |
| `wally:error` | `ChatFailure` | Typed failure with a safe message and optional hint |

Payload types are generated into `src/types/generated/bindings.ts` from the Rust structs, so the streaming contract is never hand-duplicated.

## Error codes

| Code | Numeric | Meaning |
| --- | --- | --- |
| `AI_UNAVAILABLE` | 1001 | No engine can serve this device |
| `AI_MODEL_MISSING` | 1002 | No verified bundle installed |
| `AI_MODEL_CORRUPT` | 1003 | Bundle failed verification |
| `AI_TIMEOUT` | 1004 | Engine timed out |
| `AI_CANCELLED` | 1005 | User stopped the run |
| `DEVICE_NOT_READY` | 1006 | Probe refused the tier |
| `DOWNLOAD_FAILED` | 1007 | Resumable download failure |
| `INVALID_INPUT` | 1008 | Rejected before the model |
| `INTERNAL` | 1099 | Logged with a static operation name only |

Messages never contain a path, URL or SQL fragment; `error.rs` asserts this.

## Extending to the native engine

The integration points, in order:

1. Implement `ModelEngine` for the shim in `services/ai` (or a new `ai-litert` crate) and return it from `ModelManager::active_engine`.
2. Emit `ChatChunk::Reasoning` from the model's thought channel, `Text` from the answer, and `Done` exactly once.
3. Add the downloader; call `ai::record_installed` only after a hash match.
4. Keep native tool calling on the same Rust executor. Add tools to
   `agent_tools::tool_schemas` and `agent_tools::run`; never add issue, cancel,
   delete, restore or backup. Those commands keep the `caller` guard even if a
   model asks for them.

Do not add a model call that bypasses `ChatRequest`/`ChatChunk`; the run store, cancellation and stale-chunk rules all depend on that shape.
