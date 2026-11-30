# Scaffolding validation — 2026-11-30

## Automated checks

Passed locally on Windows:

- Clean `npm ci`.
- `npm run typecheck`, `npm run lint`, `npm run test` (61 tests), `npm run build`.
- In `src-tauri`: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo test --workspace --locked` (13 tests).
- `npm run tauri build -- --no-bundle` produced the optimized Windows executable.
  The first cold build timed out at 200 seconds; retry with a longer limit passed.

Windows GitHub Actions runs frontend and workspace checks. The workflow itself
has not yet run on GitHub; local checks do not prove hosted runner execution.

## Native Windows smoke

Bounded process harnesses launched `npm run tauri dev` twice and the release
`src-tauri/target/release/my-app.exe` once. Native UI Automation verified dashboard
application/version, schema version `1`, device identity, and
`Database quick_check passed`. Independent read-only SQLite inspection verified
`PRAGMA quick_check = ok`, schema version `1`, and only `app_meta`/`device_info`.

The database was created at the OS application-data path:

```text
C:\Users\sajal\AppData\Roaming\com.example.billing.todo\billing.sqlite
```

The device ID matched across both full dev process restarts and the release
launch. No business records were created or read. Harness-owned processes were
terminated after each test; temporary harnesses were not committed.

The release dashboard worked while the Vite server was unreachable, proving
packaged assets and diagnostics IPC work with the configured production CSP.
Development served the page, Vite client and route module over localhost with
HTTP 200. Live edit-to-WebView HMR and exhaustive CSP enforcement are not tested.

The first dev launch emitted a missing-log-directory diagnostic, without blocking
startup or diagnostics; it did not recur on the second launch or release launch.

## Android compilation — VERIFIED

SDK/NDK were present. Installed the `aarch64-linux-android` Rust target (first
download timed out; retry succeeded). Workspace compilation passed with NDK
30.0.16248370, API-24 clang and explicit compiler/archive/linker paths.

Successful command from `src-tauri`, with this machine's literal paths:

```sh
env ANDROID_HOME=C:/Users/sajal/AppData/Local/Android/Sdk ANDROID_NDK_HOME=C:/Users/sajal/AppData/Local/Android/Sdk/ndk/30.0.16248370 CC_aarch64_linux_android=C:/Users/sajal/AppData/Local/Android/Sdk/ndk/30.0.16248370/toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android24-clang.cmd AR_aarch64_linux_android=C:/Users/sajal/AppData/Local/Android/Sdk/ndk/30.0.16248370/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-ar.exe CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=C:/Users/sajal/AppData/Local/Android/Sdk/ndk/30.0.16248370/toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android24-clang.cmd cargo check --workspace --target aarch64-linux-android
```

## Not verified / release work

- Android APK packaging, device runtime and mobile UI behavior.
- Windows installer generation/install/upgrade, signing and uninstall behavior.
- Single-instance focus behavior, native resize limits and manual accessibility.
- Live HMR, exhaustive CSP negative tests and hosted GitHub Actions execution.
- Disaster recovery UI, encryption and user-facing backup retention (out of scope).

Product name, identifier and brand colours still require owner decisions. Settle
identifier before real data: changing it changes the OS app-data location.
