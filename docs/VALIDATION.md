# Validation and release checks

## Latest recorded checkout review

On 2026-12-11, the offline desktop working tree was reviewed at version `0.1.0` on Windows. The following failures are tracked by the [desktop baseline milestone](../plan-docs/ROADMAP.md#m0--stabilize-the-desktop-baseline).

| Check               | Result                                                                                                                               |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `npm run typecheck` | Failed on unused imports in the sales UI and `PageActions` and a test using `String.replaceAll` beyond its configured library target |
| `npm run lint`      | Failed with 15 errors, including unused imports and React hook rules                                                                 |
| `npm test`          | 185 passed, 18 failed across 203 tests                                                                                               |

A 2026-11-30 scaffolding run launched a Windows executable and confirmed startup, IPC, SQLite checks and device identity across restart. It also compiled the Android target. Installed-app acceptance on the current checkout, Windows installer and upgrade verification, and Android runtime and device checks remain open.

## Wally review (2026-12-12)

Added the on-device assistant: `agent-core` and `ai-runtime` crates, migration `0012`, twelve `wally_*` commands, streaming events, and the chat UI. Only the deterministic `stub` engine is linked; the native LiteRT-LM engine and the model downloader are the next step.

| Check | Result |
| --- | --- |
| `cargo test -p agent-core -p ai-runtime` | 29 passed |
| `cargo test -p billify --lib` | 74 passed, including the binding export test |
| `cargo clippy -p agent-core -p ai-runtime --all-targets -D warnings` | Clean |
| `cargo clippy -p billify --lib -D warnings` | Clean; the workspace-wide pass still stops on a pre-existing `too_many_arguments` lint at `services/pdf_export.rs:90` |
| `cargo fmt --all --check` | Clean |
| `npx vitest run src/features/wally` | 6 passed |
| `npx eslint src/features/wally` | Clean |
| `npx vite build` | Built |

### Model download and real inference (same day, follow-up)

| Check | Result |
| --- | --- |
| Downloaded Gemma 4 E2B through the app's own pinned URL | 2,588,147,712 bytes, exactly the pinned length |
| SHA-256 of the downloaded file | `sha256:181938…a63c`, matches the pinned digest |
| LiteRT-LM engine load (CPU, XNNPACK) | 0.3 s warm, 4,096-token context |
| Real generation through the stdio bridge | "CGST is the Central Goods and Services Tax…", 33 tokens, 2.58 s |
| Download/renew/corrupt/terms/cancel suites | 6 passed against a loopback HTTP server |
| `cargo test --lib` | 99 passed, 1 ignored (opt-in live network test) |
| Live pinned-URL range test (`--ignored`) | Passed: `206`, correct total, real binary payload |

### Reply delivery and model controls (follow-up)

| Check | Result |
| --- | --- |
| Root cause | `capabilities/default.json` declared `"permissions": []`, so `listen()` failed and no chunk reached the UI; the failure was swallowed in a `catch` |
| Fix | Chunks buffered per run and read via `wally_chat_poll`; events kept as an accelerator; `core:event:allow-listen` granted |
| Stuck download controls | Busy state derived from the polled catalogue instead of a single install event |

Open for this area: the shipped per-platform native bridges (Windows C-ABI shim, Android Kotlin plugin). The development bridge proves the model, download, verification and chat paths today. The frontend failures and TypeScript errors recorded above are unchanged by this work.

## Phase 2 — agent write path, part 1 (P0 + P1) (2026-12-13)

Added the phase-2 plan document and the action contract foundation. No business write path is enabled yet; this records P0 (documentation) and P1 (registry and schema validation).

| Check | Result |
| --- | --- |
| `cargo test -p agent-core` | 57 passed (action modes/clamping, policy ordering, exact decimal comparison, operation-key validation, schema validation) |
| `cargo test --lib agent_` | 18 passed (registry seeding, schema conformance, immutability trigger) |
| `cargo test --workspace` | Green: 122 lib, 57 `agent-core`, 8 `ai-runtime`, and all integration suites |
| `cargo clippy -p agent-core -p ai-runtime --all-targets -- -D warnings` | Clean |
| `cargo clippy --lib -D warnings -A clippy::too_many_arguments` | Clean; the `pdf_export.rs` argument-count lint is pre-existing |
| `cargo fmt --all --check` | Clean |
| Migrations | `0014` (registry), `0015` (versions + operation keys), `0016` (profiles + approvals); `user_version` is now 16 |

Schema versions referenced by `src-tauri/tests/database.rs` and `src-tauri/tests/sales.rs` were updated from 11 to 16; the migration tests themselves are unchanged in intent.

## Routine checks

The [CI workflow](../.github/workflows/ci.yml) runs the frontend and Rust checks on Windows. To verify a release candidate, run:

```sh
npm run typecheck
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The Rust workspace includes tests for exact GST amounts, migration and recovery, document issue and reversal, concurrent stock writes, allocation, ledger reconciliation and portal JSON formatting. The binding export test regenerates the frontend IPC contracts. [Rust tests](../src-tauri/tests) · [Generated bindings](../src/types/generated/bindings.ts)

## Installed-app checklist

1. Build the desktop bundle using `npm run tauri build`. Install, upgrade and uninstall on a clean Windows test machine or profile. Check app-data retention and the window and single-instance behavior against the supported platform.
2. Create a local owner and business. Exercise restart and login, buy → stock → sell → part pay → return, and compare stock, party balances, GST and journal totals.
3. Verify permissions, failure messages and production CSP in the installed build. Test native pickers and Unicode and multi-page PDFs, a physical print and a UPI QR scan on supported devices.
4. Restore an encrypted backup into a separate test profile. Reopen and compare business records, inventory, settlements and reports. Exercise a bad passphrase and an interrupted restore. [Data & Backup](DATA_SAFETY.md)
5. Run launch hardware, mobile behavior, representative dataset performance, and the pilot acceptance scenarios when their milestones land. [Pilot and release](../plan-docs/ROADMAP.md#m8--pass-the-pilot-and-release)
