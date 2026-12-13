# Wally agent + on-device AI — implementation plan (phase 1)

Status: **proposed, awaiting approval.** No code written yet.

Companion docs: [agentic AI roadmap](AGENT-ROADMAP.md) · [v1 roadmap](ROADMAP.md) · [spec §11](Billify-v1-Product-and-Database-Spec.md#11-ai-agent-voice-permissions-and-autonomous-execution)

---

## 0. Research basis (verified today)

| Fact | Source |
| --- | --- |
| LiteRT-LM is planned/permitted; supports Windows, Android, iOS, macOS, Linux | [LiteRT-LM overview](https://developers.google.com/edge/litert-lm/overview) |
| Gemma 4 **E2B** = 2.58 GB, **E4B** = 3.65 GB; LiteRT-LM supports E2B and E4B today | [Gemma 4 on LiteRT-LM](https://developers.google.com/edge/litert-lm/models/gemma-4) |
| Windows x64 CPU: E2B 30 tk/s decode, 2.4 s TTFT, 3.5 GB peak; E4B 17 tk/s, 6.0 s TTFT, **9.4 GB peak** | same page |
| Android S26 Ultra GPU: E2B 52 tk/s, E4B 22 tk/s | same page |
| Android/JVM Kotlin API ships on Google Maven as `com.google.ai.edge.litertlm:litertlm-android` / `litertlm-jvm` | [Android guide](https://developers.google.com/edge/litert-lm/android) |
| Kotlin API supports streaming (`Flow`), tools (`ToolSet` + `@Tool`), multimodality, thinking channel, MTP | same |
| C++ API: `Engine` → `Conversation` → `SendMessageAsync`, tools in `Preface`, constrained decoding, MTP via `AdvancedSettings` | [C++ guide](https://developers.google.com/edge/litert-lm/cpp) |
| **No prebuilt LiteRT-LM C API is published.** Only LiteRT (core runtime) has prebuilt DLLs; LiteRT-LM itself is built with Bazel (`--config=windows`) | [C++ SDK prebuilts](https://developers.google.com/edge/litert/next/cpp_sdk) · [NPU/Windows build](https://developers.google.com/edge/litert/next/litert_lm_npu) |
| CLI `litert-lm serve` exposes an OpenAI-compatible loopback server | [CLI](https://developers.google.com/edge/litert-lm/cli) |
| ADK has a Kotlin LiteRT-LM adapter (`google-adk-kotlin-litertlm`) and an Android artifact (`google-adk-kotlin-core-android`) | [ADK LiteRT-LM](https://adk.dev/agents/models/litert-lm/) · [ADK Android](https://developer.android.com/ai/adk) |
| Repo currently has **no** HTTP client, **no** model code, and CSP `connect-src 'self' ipc:` | `src-tauri/Cargo.toml`, `tauri.conf.json` |

**Consequence:** "native LiteRT-LM on Windows" cannot be satisfied by downloading a DLL. It needs a build step. That is the single biggest decision in this plan.

---

## 1. Decisions I need you to approve

### D1 — Windows desktop integration: custom C-ABI shim (recommended)

Three options:

| Option | How | Verdict |
| --- | --- | --- |
| **A. C-ABI shim (recommended)** | Small C++20 `litert_lm_shim` in `native/litert-lm-shim/`, built with CMake/Bazel against the LiteRT-LM runtime, exposing ~15 C functions (`engine_create`, `conversation_send_stream`, `cancel`, `destroy`). Rust binds via `build.rs` + `extern "C"`. | True native, lowest latency, no HTTP, no extra process. Cost: toolchain + build script, must be built per architecture. |
| B. Sidecar process | Ship `litert_lm_main`/`lit serve` and talk over loopback HTTP. | Fastest to prototype, but it is a second process with an HTTP surface inside a desktop app whose CSP forbids network access. Not "optimized native". |
| C. JVM bridge | Use `litertlm-jvm` via JNI. | Adds a JVM to a Rust-Tauri app. Rejected. |

**Recommendation: A**, with **B as a dev-only fallback** behind the same `ModelEngine` trait so UI work is never blocked by the C++ build.

### D2 — Android integration: Tauri mobile plugin + Kotlin LiteRT-LM
Official Maven artifact, coroutines `Flow` for streaming, `ToolSet`/`@Tool` for tools. Bridged to Rust through a Tauri plugin (`mobile/tauri-plugin-litert-lm`). No Bazel needed for Android. This is the low-risk path.

### D3 — Do **not** embed the ADK runtime (recommended)
ADK's LiteRT-LM support is real, but:
- ADK Kotlin's LiteRT-LM adapter is JVM-oriented; Android uses `google-adk-kotlin-core-android` and on-device support is documented for **Gemini Nano via ML Kit**, not Gemma 4 via LiteRT-LM.
- Our orchestration must live in Rust anyway (AGENT-ROADMAP §3: policy, versions, correctness in Rust).
- Embedding ADK adds a JVM/Kotlin agent runtime alongside a Rust one, duplicating the run store.

**Recommendation:** keep the `ModelEngine` trait in Rust; use ADK only as (a) a reference for prompt/tool-call structure and (b) an optional offline evaluation harness. This matches "framework decision is open" in the roadmap — I am proposing to close it as *no embedded framework in v1*.

### D4 — Model tiering
| Platform | Default | Opt-in |
| --- | --- | --- |
| Windows x64, ≥16 GB RAM, discrete/Vulkan GPU | **E4B** (GPU) | — |
| Windows x64, CPU-only or <16 GB RAM | **E2B** (CPU) | E4B with explicit warning (9.4 GB peak) |
| Android, ≤6 GB RAM | **E2B** (GPU where available) | — |
| Android, ≥8 GB RAM | **E4B** | — |

Both weights are >2.5 GB: **never bundled in the installer.** Downloaded post-sign-in with pinned SHA-256, resumable, verified, rollback-able, stored in app-data outside SQLite and outside backups.

### D5 — Phase 1 scope: text only
Basic text generation only, as you asked. No vision, no tools, no writes. Tool calling and document extraction stay behind the phase-2 gate (AGENT-ROADMAP A5/A6). The UI is built to display tool/trace/reasoning elements now so phase 2 is additive, not a rewrite.

---

## 2. Module layout ("microservices" as workspace packages)

Each cluster is a separately buildable package with a narrow public surface; shared code lives in `agent-core`.

```
src-tauri/
  crates/
    agent-core/          # pure Rust, no I/O. Chat types, engine trait,
                         # prompt templates, session/run ids, payload hashing.
                         # Deps: serde, thiserror, sha2, uuid. (mirrors billing-core)
    ai-runtime/          # orchestration: ModelManager, model registry,
                         # downloader+verifier, engine selection, streaming fan-out.
                         # Deps: agent-core, reqwest (only crate with network).
    ai-litert/           # desktop FFI bindings + build.rs for the C-ABI shim.
                         # cfg(windows|macos|linux). Returns "engine unavailable"
                         # gracefully when the shim was not built.
    agent-eval/          # excluded from ship. Prompt-set regression runner.
  native/
    litert-lm-shim/      # C++20 shim: include/ (C header), src/, CMakeLists.txt
  src/
    services/ai/         # thin Tauri-facing service; owns ModelManager singleton
    commands/ai.rs       # IPC commands (typed, specta-generated)
    plugins/litert-lm/   # Android Kotlin bridge (Tauri mobile plugin)
  mobile/                # generated plugin scaffolding for android

src/features/wally/      # frontend feature package
  api/                   # invoke wrappers + query keys + event subscription
  components/            # chat surface, composer, model card, traces
  hooks/                 # streaming state machine
  WallyLauncher.tsx      # floating action button (bottom-right)
  WallyPanel.tsx         # Sheet-based chat panel
  wally.test.tsx
```

Rule: only `ai-runtime` may perform network I/O. Only `ai-litert` and the Android plugin may touch the native engine. `agent-core` stays dependency-light so it can also be compiled into `agent-eval` and future mobile targets.

---

## 3. Phase 1 deliverables

### W1 — Backend skeleton + stub engine (no model needed)
1. `agent-core`: `ChatMessage`, `ChatRole`, `ChatChunk`, `EngineCapability`, `ModelPreset`, `ModelTier`, `AgentError` (codes only, no leaked paths).
2. `ai-runtime`: `ModelEngine` trait, `StubEngine` (deterministic canned replies + simulated token delay), `ModelManager` (single active engine, load/unload, status), engine registry.
3. `ai-litert`: trait impl that reports `Unavailable { reason: ShimNotBuilt }` until the shim exists. This lets W1 ship and be tested immediately.
4. Migration `0012`:
   - `wally_conversations(id, title, created_at, updated_at, retention_until)`
   - `wally_messages(id, conversation_id, role, content, tokens, engine, model, latency_ms, created_at)`
   - `wally_models(id, engine, tier, file_name, size_bytes, sha256, state, installed_at, verified_at)`
   - follow existing conventions: `STRICT`, integer ms/tokens, UTC ISO timestamps, `device_id` provenance.
5. IPC commands (all go through existing auth guard, all typed):
   | Command | Purpose |
   | --- | --- |
   | `wally.status` | engine availability, active model, RAM/disk probe, tier decision |
   | `wally.conversation.create` / `.list` / `.get` / `.delete` | history |
   | `wally.chat.send` | starts a run, returns `run_id`; streams via events |
   | `wally.chat.cancel` | cancels the active run |
   | `wally.models.list` / `.download` / `.cancelDownload` / `.remove` | bundle lifecycle |
6. Streaming via Tauri events: `wally://chunk`, `wally://done`, `wally://error`, `wally://model-progress`. Payloads carry `run_id` so stale chunks are dropped.
7. Regenerate bindings (`cargo test export_bindings`).

### W2 — Real engine
1. **Android:** Kotlin plugin using `litertlm-android`; `ConversationConfig` with system instruction and `SamplerConfig`; `sendMessageAsync` → `Flow` → JNI callbacks → Tauri events.
2. **Windows:** C++ shim over the LiteRT-LM `Engine`/`Conversation` C++ API, C ABI, `build.rs` link + DLL copy next to the exe via Tauri `resources`. Backend selection: GPU if probe passes, else CPU; E4B/E2B per D4.
3. Dev fallback: `BILLIFY_AI_ENGINE=stub|external` env switch; `external` points at `litert-lm serve` on loopback for UI work.
4. Model downloader: pinned URL + SHA-256, `Range` resume, atomic rename, verify, rollback, progress events.
5. Device probe: total/free RAM, free disk, backend availability; refuse with a typed code instead of crashing.

### W3 — Wally chat UI
Compose from shadcn **base** primitives where AI Elements does not fit our `@base-ui/react` base:

| Need | Component |
| --- | --- |
| Transcript container + auto-scroll | `MessageScroller`, `Message`, `MessageContent`, `Bubble` |
| Streaming shimmer on active line | `Shimmer` utility via `TraceLine status="running"` |
| Reasoning preview | `Reasoning` → collapsed `Trace` + `TraceCollapsible` |
| Plan / checkpoints (phase 2 placeholders, wired now) | `Plan`, `Checkpoint`, `Task` |
| Tool calls | `Tool` → `TraceLine` with `status`, expandable payload |
| Citations / sources | `InlineCitation`, `Sources` |
| Confirmation for risky actions | `Confirmation` (dialog), gated by mode |
| Model picker | `ModelSelector` fed by `wally.models.list` |
| Composer | `PromptInput` + `Queue` + `Suggestion` |
| Loading states | `Skeleton` |
| History list | `ScrollFade` + `Marker` for date separators |
| Floating launcher | `Button` (fixed bottom-right), `Sheet` for the panel |

Empty state: `Empty` with three suggestions. Errors: `Alert` with typed code and a retry. No custom-styled divs where a primitive exists.

**Registry risk to verify at add time:** AI Elements currently installs from `registry.ai-sdk.dev`; some items pull Radix primitives. Our base is `@base-ui/react`. I will add items one at a time with `--dry-run` and, where a Radix primitive would be duplicated, compose the equivalent from `@shadcn/base` (`message`, `bubble`, `marker`, `trace`, `skeleton`, `questionnaire`) instead. No component will be added that introduces a second primitive library.

### W4 — Docs
`implementation.md` rewritten as the living implementation log: scope, decisions, module map, timeline, and a **side-by-side table vs `ROADMAP.md`** (M6 sub-steps and AGENT-ROADMAP A0–A9), with current state, deltas, and dates. New `docs/WALLY.md` for user/admin-facing behaviour, model storage, and privacy. Update `docs/ARCHITECTURE.md`, `docs/DATA_MODEL.md` (migration 0012), `docs/VALIDATION.md` (new checks).

---

## 4. Timeline

| Step | Work | Est. |
| --- | --- | --- |
| W1a | `agent-core` + `ai-runtime` + stub engine + tests | 1 session |
| W1b | migration 0012 + `commands/ai.rs` + streaming events + bindings | 1 session |
| W3a | Wally UI against stub engine (shippable, verifiable) | 1–2 sessions |
| W1c | model downloader + probe + model card UI | 1 session |
| W2a | Android Kotlin plugin + real E2B inference | 1–2 sessions |
| W2b | Windows C++ shim build + FFI + E2B inference | 2–3 sessions (build toolchain risk) |
| W4 | docs, implementation.md comparison, validation record | 1 session |

W1–W3a is the natural review checkpoint: a working Wally chat that streams from a stub, fully tested, with no native build risk.

---

## 5. How this maps to the roadmap

| Roadmap item | This phase | Delta |
| --- | --- | --- |
| AGENT-ROADMAP A0 (action contract, trace) | **Not started** — no action registry this phase | Chat only; no tools. Correct per "basic text generation for now". |
| A4 (local engine bridge, downloader) | W2 covers Windows+Android **text** path, probe, download, verify, rollback | Vision, NPU and iOS deferred |
| A3 (eval corpus) | `agent-eval` crate scaffolded, prompt-set only | No invoice corpus yet |
| A2 (correctness pipeline) | Not started | Correct: nothing writes yet |
| M6 (master agent, tools, voice, nine languages) | Not started | Wally is chat + model plumbing; no writes, no voice, `en`/`hi` only |

Explicit non-goals for this phase: no action execution, no invoices from chat, no OCR, no WhatsApp, no cloud model, no voice.

---

## 6. Risks

| Risk | Mitigation |
| --- | --- |
| Windows LiteRT-LM build is heavy (Bazel/MSVC, C++20, abseil/flatbuffers) | Shim isolated in `native/`; `StubEngine` + `external` fallback keep the app working; ship without the DLL and degrade to a typed "model unavailable" state |
| 2.5–3.7 GB model download | Post-sign-in, resumable, verified, progress UI, explicit consent, no bundling |
| E4B 9.4 GB peak RAM on Windows CPU | Tier by probe; warn before enabling E4B on CPU |
| AI Elements registry pulls Radix into a Base UI project | Add item-by-item with `--dry-run`; compose from `@shadcn/base` when a conflict appears |
| Single `Mutex<Connection>` under a streaming run | Inference off-thread; DB touched only to persist finished messages; chunks held in memory |
| Chat content is business-sensitive | Local-only by default, no telemetry, retention setting, conversations excluded from export unless opted in |

---

## 7. What I need from you

1. **D1** — approve C-ABI shim for Windows (with sidecar as dev fallback), or choose the sidecar only?
2. **D3** — confirm no embedded ADK runtime in v1?
3. **D4** — confirm E2B as safe default and E4B opt-in on Windows?
4. Confirm scope order **W1 → W3a (UI on stub) → W2 (real engines) → W4 (docs)**, so you can see and judge Wally before the native build work.
5. Confirm the agent name **"Wally"** appears in UI copy as "Wally", and whether it should also speak as the Billify assistant in Hindi (existing `hi` locale).

On approval I will start with W1a and W1b, and write `implementation.md` + `docs/WALLY.md` in the same pass.
