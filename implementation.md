# Billify implementation notes

This historical log records early Wally desktop changes and the checks run at the time. For current behavior, see the [Wally guide](documentation/WALLY.md). For the rest of the desktop app, see the [documentation index](documentation/README.md) and [release status](documentation/RELEASE_STATUS.md).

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
| 2026-12-12 | Added [Wally documentation](docs/WALLY.md). |
| 2026-12-12 | Added migration `0013`: model terms acceptance per tier, download progress, revision pinning and a developer override. |
| 2026-12-12 | Added the pinned model catalogue (E2B 2,588,147,712 B, E4B 3,659,530,240 B, both SHA-256 pinned to a commit) and a resumable, hash-verified downloader with a terms gate enforced inside the worker. |
| 2026-12-12 | Added six download/terms/developer-mode commands and `wally:model-progress` / `-installed` / `-error` events. |
| 2026-12-12 | Added the LiteRT-LM development bridge (`native/wally_bridge.py`, stdio, no HTTP) and verified real Gemma 4 inference end to end. |
| 2026-12-12 | Added the terms dialog, live download progress, cancel/resume and developer-mode toggle to the model card. |
| 2026-12-12 | **Fixed a reply-delivery defect.** Streamed chunks reached the UI only through Tauri events, and `capabilities/default.json` granted no `core:event` permission, so a reply could be produced and never shown. Chunks are now buffered per run and read with `wally_chat_poll`; events remain a best-effort accelerator. Added the missing event permission as well, and the error banner now shows the real message instead of only the first line. |
| 2026-12-12 | **Fixed the stuck model controls.** The download button disabled itself and only unlocked on a `wally:model-installed` event, so without that event every control stayed disabled. Busy state is now derived from the polled catalogue, and accepting terms starts the download directly. |
| 2026-12-12 | Chat input pinned to the bottom; four starter cards added for P&L, overdue receivables, low stock and GST split. |
