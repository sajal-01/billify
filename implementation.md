# Billify implementation

This is the running implementation log: what shipped, when, how it maps to the roadmap, and what was deliberately deferred. Read it alongside the [implementation roadmap](plan-docs/ROADMAP.md) and the [agentic AI roadmap](plan-docs/AGENT-ROADMAP.md).

The [documentation index](docs/README.md) links the architecture, SQLite schema, accounting rules, recovery and validation. [Wally](docs/WALLY.md) covers the on-device assistant.

## How to read this

| Column | Meaning |
| --- | --- |
| Status | `done`, `partial`, `planned`, `deferred` |
| Target | The roadmap milestone this work belongs to |
| Variance | What differs from what the roadmap specified, and why |

Variance is recorded rather than hidden. A mismatch between the plan and the code is a decision, not an accident, and the reason matters more than the delta.

## Feature log

| Feature | Status | Started | Target | Variance and reason |
| --- | --- | --- | --- | --- |
| `agent-core` crate (message, model, prompt, error types) | done | 2026-12-12 | A0 | Pure crate, no I/O, mirroring `billing-core`. Roadmap placed types in `services/ai`; a separate crate keeps them testable without Tauri and reusable by the future eval harness. |
| `ai-runtime` crate (engine trait, cancellation, stub engine) | done | 2026-12-12 | A4 (partial) | `StubEngine` is the always-available fallback; the real engine sits behind the same trait. |
| Wally conversation store (migration `0012`) | done | 2026-12-12 | A0/A6 | Four tables, not the full §9 set: there is no action, approval or run-step table because no write path exists. |
| Streaming IPC (`wally:chunk` / `done` / `error`) | done | 2026-12-12 | A0/A6 | `run_id`-scoped events. Roadmap did not specify the scoping; it is required so a cancelled run cannot write into another transcript. |
| Wally chat UI (transcript, trace, composer, history) | done | 2026-12-12 | A6 (partial) | Built on shadcn **base** primitives (`Message`, `Trace`, `Skeleton`, `Alert`, `Badge`, `Sheet`) rather than the AI-Elements registry, because that registry pulls Radix into a `@base-ui/react` project. |
| Floating launcher + `/wally` page | done | 2026-12-12 | A6 (partial) | One panel component used in both places, so the two views cannot drift. |
| Model tier selection with E4B acknowledgement | done | 2026-12-12 | A4 (partial) | The acknowledgement gate is enforced in Rust (`E4B_NOT_ACKNOWLEDGED`), not only in the UI. |
| Model download + verification | done | 2026-12-12 | A4 | Resumable, pinned-commit, SHA-256 verified. Terms gate in release builds; developer override in debug builds. |
| LiteRT-LM engine, development bridge | done | 2026-12-12 | A4 | Real Gemma 4 E2B weights through `litert-lm`, over a stdio bridge. Verified generating a real answer ("CGST is the Central Goods and Services Tax…", 33 tokens, 2.6 s). Not the shipped engine: a release build links the native bridge per platform. |
| Native LiteRT-LM engine, Windows (C-ABI shim) | planned | — | A4 | Requires the C++ shim in `native/litert-lm-shim` and a Bazel/MSVC build. |
| Native LiteRT-LM engine, Android (Kotlin plugin) | planned | — | A4 | Official Maven artifact; lowest-risk native path. |
| Tool calling and business writes | deferred | — | A1, A2, A6 | Blocked by the correctness pipeline by design. |
| Voice input/output, nine languages | deferred | — | A9 | `en` and `hi` only, matching `src/lib/i18n`. |
| Phase-2 plan document | done | 2026-12-13 | A0–A2 scope | [AGENT-IMPLEMENTATION-PLAN-PHASE-2.md](plan-docs/AGENT-IMPLEMENTATION-PLAN-PHASE-2.md). Decisions: sales slice as the vertical, writes approval-required by default, manual path flag-gated, no HTTP client. |
| Action registry + schema validation | done | 2026-12-13 | A0 | 7 sales actions seeded from Rust (`db/agent_seed.rs` → `agent_action_registry`), so stored schemas cannot drift from the ones the pipeline validates. Registry rows are immutable at the SQL layer. |
| Policy evaluation (`agent-core`) | done | 2026-12-13 | A0/A6 | Pure `evaluate()`: denial first, then clamping to supported modes, volume limits, amount thresholds and rule limits. Exact decimal comparison, never `f64`. |
| Operation-key binding | done | 2026-12-13 | A1 | `agent_operations` table; `OperationKey` rejects paths, URLs and SQL; identical payload replays, a changed payload conflicts. |
| Agent tools + read/draft execution | done | 2026-12-13 | A6 (partial) | Nine tools: dashboard, parties, items, low stock, stock, invoice list/get, ageing, and a draft-only invoice proposal. Reads call the same services the screens call; drafts return `pendingApproval` and write nothing. |
| Tool-call protocol | done | 2026-12-13 | A6 | `agent-core::tools` parses fenced JSON calls, strips them from the answer, and renders observations. `ToolStreamFilter` hides blocks while streaming so raw JSON never flashes in the transcript. |
| Agentic loop | done | 2026-12-13 | A6 | Bounded at four tool rounds; the model must answer with the data after that. The loop feeds compact JSON observations back and never lets a proposal reach a service directly. |
| Voice input (local STT) | partial | 2026-12-13 | A9 | Composer mic button with live interim text. Uses the runtime's on-device `SpeechRecognition`; no audio leaves the device. No recogniser in this WebView2 build, so the button reports unavailable and text entry remains. A native local STT is the remaining step. |

## Roadmap comparison — M6 (master agent)

`plan-docs/ROADMAP.md` defines M6 in six sub-steps. Current state:

| M6 sub-step | Planned | Built | Status |
| --- | --- | --- | --- |
| 1. Publish function and MCP contracts | Typed action registry, versioned schemas, MCP adapter | Nothing | Not started — correctly blocked on A0/A1 |
| 2. Context memory and live data retrieval | Scoped turns, summaries, RAG, live reads | Conversation turns and titles persisted, scoped by conversation id | Partial: storage only, no retrieval or live reads |
| 3. Enforce policy and approval at execution | Profiles, modes, limits, approvals | None | Not started — no write path to police |
| 4. Supervise work across steps and sessions | Run and step store, resume, handoff | Run ids, cancellation, streaming lifecycle | Partial: transport-level supervision only |
| 5. Contextual chat and nine-language voice | Agent Home, push-to-talk, nine languages | Chat panel, floating entry, en/hi text | Partial: no voice, two languages |
| 6. Prove parity and deploy | Parity suite, nine-language measurement | No parity suite (nothing to compare yet) | Not started |

The roadmap's exit criteria for M6 are not met and are not meant to be at this stage: no in-scope manual action has an agent parity test, so M6 remains open.

## Roadmap comparison — AGENT-ROADMAP A0–A9

| Milestone | Specified | Built | Delta |
| --- | --- | --- | --- |
| A0 Action contract and trace | Registry, schema validation, payload hashing, run trace, stub engine | Stub engine, payload hashing (`canonical_json`, `payload_hash`), stable error taxonomy, run id + cancellation, chat trace | **Partial.** No action registry and no schema validation: nothing calls an action yet. Hashing and ids are in place for when approvals arrive. |
| A1 Versions and operation keys | `version` columns, universal `operation_key`, typed intent payloads | None | Not started. Note: `wally_messages` is append-only, which is the same discipline A1 needs. |
| A2 Correctness pipeline (V0–V7) | Schema → resolve → recompute → policy → commit → verify | None | Not started. This is the gate that keeps writes off. |
| A3 Evaluation corpus and baseline | Harness, corpus, deterministic baseline | `transcript.test.ts`; loopback-server download tests; no invoice corpus | **Partial.** The downloader has real end-to-end tests. No model-quality corpus yet. |
| A4 Local engine bridge | `ModelEngine`, probe, per-platform bridge, downloader | Trait, probe, RAM/disk probes, stub engine, catalogue, terms gate, resumable verified downloader, and a working LiteRT-LM development bridge | **Partial.** The shipped per-platform native bridges (Windows C-ABI shim, Android Kotlin plugin) remain; the development bridge proves the model path. |
| A5 Document intake | Storage, dedupe, vision extraction, review queue | None | Not started. |
| A6 Runtime and approvals | Plan loop, profiles, approvals, handoff, activity view | Conversation runtime, streaming, cancellation, trace UI, history | **Partial.** No planning, policy, approvals or handoff. |
| A7 Cloud escalation and privacy gate | HTTP client, consent, redaction | None | Not started. No network dependency was added. |
| A8 Quality gates and staged release | Shadow mode, gates G0–G6, rollback | None | Not started. |
| A9 Channels and nine-language voice | Outbox, WhatsApp/email, nine languages | None | Not started. |

## Deviations from the approved plan

| Plan item | Decision taken | Why |
| --- | --- | --- |
| Use the AI-Elements registry (`MessageScroller`, `PromptInput`, `Reasoning`…) | Used shadcn **base** primitives instead | The registry items depend on Radix; the project is on `@base-ui/react`. Two primitive libraries in one app is a maintenance and accessibility hazard. The visual and interaction goals were kept. |
| `WallyStatus.total_ram_bytes` as `i64` | Exported as a decimal string | Specta refuses `i64`/`u64` to avoid JavaScript precision loss, and the project's binding normaliser rejects the generated escape hatch. Matches `AppInfo.database_size_bytes`. |
| Add `reqwest` for the external engine | Deferred | No cloud or sidecar path ships in phase 1, so the project stays free of a network dependency for now. |
| `ScrollArea` for the transcript | Native overflow container | `ScrollArea` adds no behaviour here; the transcript needs the actual scroll element for stick-to-bottom. |

## Verification

Recorded on 2026-12-12 after the change:

| Check | Result |
| --- | --- |
| `cargo test -p agent-core -p ai-runtime` | 29 passed |
| `cargo test -p billify --lib` | 74 passed (includes the binding export test) |
| `cargo clippy -p agent-core -p ai-runtime --all-targets -D warnings` | Clean |
| `cargo clippy -p billify --lib -D warnings` | Clean, excluding the pre-existing `pdf_export.rs` argument-count lint tracked in [Validation](docs/VALIDATION.md) |
| `cargo fmt --all --check` | Clean |
| `npx tsc --noEmit` | 13 pre-existing errors in sales/setup/PageActions and one test; **zero** in Wally, the new primitives, i18n, routes or AppShell |
| `npx vitest run src/features/wally` | 6 passed |
| `npx eslint src/features/wally` | Clean |
| Full `vitest run` | 15 pre-existing failures (navigation label drift, `replaceAll` lib target), none in Wally; tracked in [Validation](docs/VALIDATION.md) |

Installed-app and device checks are still open: no native engine is linked yet, so there is nothing to verify beyond the stub path.

## Changelog

| Date | Change |
| --- | --- |
| 2026-12-12 | Added `agent-core` and `ai-runtime` crates with the `ModelEngine` trait, cancellation and deterministic stub engine. |
| 2026-12-12 | Added migration `0012` (Wally conversations, messages, models, settings) and bumped the schema to 12. |
| 2026-12-12 | Added twelve `wally_*` IPC commands behind the existing sign-in guard, plus `run_id`-scoped streaming events. |
| 2026-12-12 | Added the Wally panel, floating launcher, `/wally` page, English and Hindi strings, shimmer utility and transcript tests. |
| 2026-12-12 | Added [Wally documentation](docs/WALLY.md) and rewrote this log with the roadmap comparison. |
| 2026-12-12 | Added migration `0013`: model terms acceptance per tier, download progress, revision pinning and a developer override. |
| 2026-12-12 | Added the pinned model catalogue (E2B 2,588,147,712 B, E4B 3,659,530,240 B, both SHA-256 pinned to a commit) and a resumable, hash-verified downloader with a terms gate enforced inside the worker. |
| 2026-12-12 | Added six download/terms/developer-mode commands and `wally:model-progress` / `-installed` / `-error` events. |
| 2026-12-12 | Added the LiteRT-LM development bridge (`native/wally_bridge.py`, stdio, no HTTP) and verified real Gemma 4 inference end to end. |
| 2026-12-12 | Added the terms dialog, live download progress, cancel/resume and developer-mode toggle to the model card. |
| 2026-12-12 | **Fixed a reply-delivery defect.** Streamed chunks reached the UI only through Tauri events, and `capabilities/default.json` granted no `core:event` permission, so a reply could be produced and never shown. Chunks are now buffered per run and read with `wally_chat_poll`; events remain a best-effort accelerator. Added the missing event permission as well, and the error banner now shows the real message instead of only the first line. |
| 2026-12-12 | **Fixed the stuck model controls.** The download button disabled itself and only unlocked on a `wally:model-installed` event, so without that event every control stayed disabled. Busy state is now derived from the polled catalogue, and accepting terms starts the download directly. |
| 2026-12-12 | Chat input pinned to the bottom; four starter cards added for P&L, overdue receivables, low stock and GST split. |
