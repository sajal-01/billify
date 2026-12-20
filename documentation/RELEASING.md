# Publish a Billify release

Billify publishes installers and `latest.json` to [GitHub Releases in `sajal-01/billify`](https://github.com/sajal-01/billify/releases). Update clients use these HTTPS feeds without credentials, so both the repository and the published assets must be publicly downloadable. Drafts do not serve the updater.

| Channel | Tag | Manifest |
| --- | --- | --- |
| Production | `vX.Y.Z`, published as Latest | `https://github.com/sajal-01/billify/releases/latest/download/latest.json` |
| Dev | `dev-channel`, published as a prerelease | `https://github.com/sajal-01/billify/releases/download/dev-channel/latest.json` |

## First-time setup

1. Use Windows with Node.js 24, Git, PowerShell, the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows), the `x86_64-pc-windows-msvc` Rust target, and [Minisign](https://github.com/jedisct1/minisign/releases) on `PATH`. Run `npm ci`. The Tauri wrapper stages the pinned native Wally runtime; a cold cache needs network access. Install and authenticate [GitHub CLI](https://cli.github.com/) with release write access only if publishing.
2. If a trusted signing key already exists, use it. Otherwise generate one on a trusted machine with `npm run tauri signer generate -- -w "$HOME/.tauri/billify.key"` and set a non-empty password when prompted. Keep an encrypted backup of the key and password. Copy only the `.pub` file contents (not the path) into `plugins.updater.pubkey` in [`tauri.conf.json`](../src-tauri/tauri.conf.json), then commit that public key before tagging. The checked-in empty value is not a trusted key and blocks signed release builds through `release.ps1`.
3. For a signed build, inject `TAURI_SIGNING_PRIVATE_KEY` (key contents or an absolute path outside the checkout) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` into the release shell from your secret store. Do not put key material in the repository, CLI arguments, logs, or release assets. Clear those environment variables when done. Existing installations trust the key and endpoint embedded in their build; changing either may require a manual installer migration. Do not replace a previously trusted key as routine release setup.

The release overlay enables Tauri v2 updater artifacts. The detached `.sig` covers the installer and its version, not the release notes or the entire manifest. This is **not** Windows Authenticode signing and does not establish a Windows publisher identity or guarantee SmartScreen reputation. NSIS installs for the current user. The updater invokes it in passive mode (progress UI, no wizard interaction); opening the installer normally is still interactive. To exercise the installer directly in passive mode on a test VM, pass `/P`.

## Prepare and verify a Windows-only candidate

1. On `main` or `release/*`, run `node scripts/sync-version.mjs --version 1.2.3` (use the intended version). Bring `package-lock.json` and `src-tauri/Cargo.lock` into sync before committing the version change. The release script builds the tagged source without rewriting tracked version files. Run CI checks and the [native Wally release gate](WALLY-RELEASE-GATE.md) where applicable. Use a fresh version higher than the current version on the selected feed.
2. With a clean checkout, place the corresponding tag at `HEAD` (e.g. `git tag -a v1.2.3 -m "Billify 1.2.3"`). Run these from the repository root in PowerShell, using that same version:

   ```powershell
   .\scripts\release.ps1 -Version 1.2.3 -Title 'Billify 1.2.3' -Description 'Describe what changed.' -Flag feature -SkipAndroid -BuildOnly -DryRun
   .\scripts\release.ps1 -Version 1.2.3 -Title 'Billify 1.2.3' -Description 'Describe what changed.' -Flag feature -SkipAndroid -BuildOnly
   ```

   `-DryRun` prints the plan and performs no build, network calls, or writes; the public key and signing credentials may be absent. `-BuildOnly` performs a real, signed build and verification without uploading to GitHub; dependency downloads may still occur. No Android SDK, NDK, keystore, or signing variables are needed with `-SkipAndroid`. To include an APK, omit the switch and configure Android release signing (`keystore.properties` or the four `BILLIFY_ANDROID_KEY*` settings listed in `release.ps1`), plus SDK build-tools with `apksigner`. Release notes can be supplied with `-NotesFile`.
3. Review the staged `Billify_1.2.3_x64-setup.exe`, matching `.exe.sig`, `latest.json`, and local `release-report.txt`. The default staging location is `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/release-staging`. Confirm that the manifest has the expected `version`, `billify.channel`, `platforms.windows-x86_64` URL and signature, and no `billify.android` entry for this build. Run install and upgrade checks in a clean Windows x64 VM with disposable data. For OTA validation on a test feed, check acceptance of the exact signed installer, rejection of a modified installer or mismatched manifest version, passive update progress, and data retention after relaunch.

## Publish deliberately

Push only the intended tag to `origin`. To publish in one build-and-publish invocation, run the `-BuildOnly` command above **without** `-BuildOnly`. It verifies that the remote tag matches the checkout, verifies the signed artifact, and creates the release without overwriting an existing versioned release. Use `-Prerelease` on a versioned tag to keep that release off the stable feed.

To publish the **exact assets already tested** without rebuilding, verify that the pushed tag points to the tested commit and upload from its staging directory after reviewing the report:

```powershell
Push-Location src-tauri/target/x86_64-pc-windows-msvc/release/bundle/release-staging
try {
    gh release create v1.2.3 Billify_1.2.3_x64-setup.exe Billify_1.2.3_x64-setup.exe.sig latest.json --repo sajal-01/billify --verify-tag --latest --title 'Billify 1.2.3' --notes-file release-notes.md
} finally {
    Pop-Location
}
```

Confirm the stable manifest and its asset URL can now be downloaded without authentication. Do not upload the report as a feed asset or modify/re-sign the installer after generating its updater signature. Ship fixes under a new version rather than replacing a versioned release.

For a dev build, add `-Channel dev` and place the local `dev-channel` tag at the intended `HEAD`. Keep that release a prerelease, never Latest. Updating this feed requires permission to move the remote dev tag and replace its manifest; this is incompatible with an immutable published `dev-channel` release. Use a new app version for each dev update. The publishing script does **not** use `tauri.dev.conf.json`, which permits HTTP for local developer testing only. Ordinary Tauri builds do not generate signed updater artifacts unless the release overlay is supplied.

## In-app controls and activity retention

- The Wi-Fi menu controls Billify’s own internet operations, not Windows networking or browsers opened separately. It starts off, is owner-controlled and persisted, and reports whether the configured release server responded. Switching off cancels asynchronous updater requests and signals active Wally model downloads to stop. An already downloaded and verified update can be installed offline.
- **Settings → Software updates** has interval jobs. Opting in checks once immediately; an already-online launch checks after about 30 seconds. Subsequent checks and cleanup jobs use stored UTC deadlines. After sleep or a closed app, overdue runs are coalesced; Billify does not register an OS service or run arbitrary command strings. Pausing the default job pauses its recurring checks, not the one-time launch and opt-in checks.
- The local `automation.sqlite` activity history records operational metadata (such as command admission, updater stages, and scheduler outcomes), not command payloads, prompts, or credentials. An `accepted` entry means Rust admitted a command, not that the business operation succeeded. Events older than seven days are deleted at startup, during maintenance, and before activity reads. The existing, separate financial audit trail is not purged by this policy.

## Updater maintenance and validation

- `build.rs` derives `STABLE_MANIFEST_URL`, `DEV_MANIFEST_URL`, and `RELEASE_HOST_PREFIX` in `src-tauri/src/services/update.rs` from `releases.config.json`. No production constant changes are needed there. Keep the fallback installer URL allowlist exact; do not add a broad GitHub or CDN exception.
- Billify checks the configured feed only when the owner enables internet access. A check announces the update; the first click downloads and verifies the package and the second click authorizes installation. Verify the complete path on a Windows VM with a previous build that trusts the same release key. Windows NSIS owns the installer handoff and relaunch. Android installation still requires OS consent. A bug-fix release is a normal signed full installer with a newer version and can be marked `-Flag bugfix`; there is no separate delta-patch feed.
- Run `npm test -- src/test/release-manifest.test.ts` and `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib services::update::tests` before tagging.
