# Native Wally release gate

This is the acceptance gate for shipping Wally as a tool-using assistant. Pass it on Windows x64 first. Repeat it against each platform's own installer/package before advertising native Wally support on macOS, Linux, Android or iOS. Application releases without a native Wally backend must report that inference is unavailable, not use a demo as a fallback.

## Reproducible Windows build

Build a signed Windows x64 candidate using `release.ps1 -BuildOnly -SkipAndroid` as described in [Publish a Billify release](RELEASING.md). The Windows x64 wrapper stages the pinned LiteRT-LM 0.20.1 native CPU DLL and its license via `scripts/stage-litert-windows.ps1`. It verifies the upstream archive and the extracted DLL. The weight download is separate from the installer. Build-time download access is required on a cold staging cache; Python is not needed on the installed machine.

For a local model integration run, stage the DLL with the same script, then from the repository root in PowerShell:

```powershell
$env:BILLIFY_TEST_MODEL = Join-Path $env:APPDATA 'com.tectune.billify/models/gemma-4-E2B-it.litertlm'
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --test agent_mega windows_native_billing_release_gate -- --ignored --nocapture
```

The native integration test creates a temporary business database. It is not a substitute for testing the installer. It checks live model tool selection and observed stock, zero writes on cancellation at proposal time, persisted quotation totals and type, a real issue approval, and a replay with one stock movement.

## Clean installation acceptance

1. Use a fresh Windows x64 machine or VM with WebView2, no Python or LiteRT installation, and no existing Billify data. Install the exact candidate NSIS package. Verify `native/litert/litert-lm.dll` is present next to the executable under the indicated subfolder. Record installer SHA-256, OS, CPU/RAM, and the pinned model revision. Do not sign off on an unpackaged development run.
2. Create a disposable business. Seed a local registered buyer and an in-state GST stock item priced at ₹100 before tax (18% GST), with 100 units on hand. Install Gemma 4 E2B through Wally and accept terms. Disconnect networking **before** inference and restart Billify. Verify Wally does not show `Ready · stub`; real readiness follows successful native generation.
3. **Stock:** ask how many units are in stock. Require a successful inventory tool result, an answer of 100, and agreement with the Inventory screen. No mutation is permitted.
4. **Quotation:** in **Approve for me**, request a dated quotation for two units at ₹100 before tax. On a first attempt click Stop while inference is running, before a write is dispatched, and verify no quotation was created. Retry and open the saved record from the preview. Require exactly one draft with taxable amount ₹200, GST ₹36 and total ₹236; verify no stock or ledger posting. Cancellation does not undo a transaction that already committed.
5. **Issue with approval:** create a separate draft sales invoice via the editor. In **Ask for approval**, ask Wally to issue that existing invoice. Require a pending approval linked to the correct record/version, with no change to status, number, journal or inventory before approval. Approve; confirm one issued document, journal posting and stock movement. Reopen/replay the same approval (the native integration test exercises the service replay) and verify there is no duplicate posting or stock movement.
6. **Fail closed:** uninstall or remove the selected model using Wally. Verify the next request reports a model/runtime error rather than returning demo text. With a valid model, verify the app still works with no Python executable on `PATH`.

Record the test output and installed-app evidence alongside the exact candidate package. If a required check fails or wasn't run, the native Wally gate is **not passed** for that platform. Do not publish native Wally as supported based on the scripted agent tests or a successful text-only prompt.
