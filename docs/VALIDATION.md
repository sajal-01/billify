# Validation and release checks

## Latest recorded checkout review

On 2026-12-11, the offline desktop working tree was reviewed at version `0.1.0` on Windows. The following failures are tracked by the [desktop baseline milestone](../plan-docs/ROADMAP.md#m0--stabilize-the-desktop-baseline).

| Check               | Result                                                                                                                               |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `npm run typecheck` | Failed on unused imports in the sales UI and `PageActions` and a test using `String.replaceAll` beyond its configured library target |
| `npm run lint`      | Failed with 15 errors, including unused imports and React hook rules                                                                 |
| `npm test`          | 185 passed, 18 failed across 203 tests                                                                                               |

A 2026-11-30 scaffolding run launched a Windows executable and confirmed startup, IPC, SQLite checks and device identity across restart. It also compiled the Android target. Installed-app acceptance on the current checkout, Windows installer and upgrade verification, and Android runtime and device checks remain open.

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
