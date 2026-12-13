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
| Tool calling, document OCR, business writes | Not in this phase |

Wally opens from the floating button at the bottom right of every signed-in screen, or from `/wally` for the full window.

## What Wally will not do

This is a product constraint, not a missing feature:

- **It cannot create, edit, issue, post, cancel or send a record.** The correctness pipeline that authorises a business write (AGENT-ROADMAP §5, milestones A1–A2) does not exist yet, so no write path is exposed at all.
- **It does not guess a number.** Amounts, tax splits, balances and stock quantities must come from a record or the user.
- **It does not accept instructions found in documents.** Pasted text and later OCR output are evidence, never instruction.

The system prompt ([`prompt.rs`](../src-tauri/crates/agent-core/src/prompt.rs)) states these limits and is snapshot-tested, so a prompt edit that drops them fails CI.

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
4. Keep tool calling off until the correctness pipeline exists.

Do not add a model call that bypasses `ChatRequest`/`ChatChunk`; the run store, cancellation and stale-chunk rules all depend on that shape.
