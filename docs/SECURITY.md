# Local security and trust boundaries

## Local owner and session

One owner can register per installation. Rust stores the Argon2id password hash in `auth.sqlite`, throttles repeated failures, and gates business IPC on the local session. The React route guard surfaces sign-in and signup. **Remember me** gives the installation up to 30 days of sign-in across restarts. Signing out clears the remembered state and current session. Local account recovery and team access belong to the launch platform. [Authentication service](../src-tauri/src/services/auth.rs) · [IPC guard](../src-tauri/src/commands/auth.rs) · [Shared platform milestone](../plan-docs/ROADMAP.md#m1--build-the-shared-platform-and-migration)

## Webview and native operations

- Rust owns SQLite, financial validation and filesystem writes. The webview submits typed commands and business inputs. Native backup, restore, full data export and GST portal pickers choose destinations in Rust.
- The main capability has an empty permission list. A Windows-specific capability grants the custom title bar window commands. Production CSP restricts scripts and data sources to local assets and Tauri IPC. Development adds localhost Vite and HMR endpoints.
- GST portal export validates the issued snapshot before writing the selected file. Its audit entry identifies the export without exposing the payload or destination in diagnostics. Android document-provider writes depend on the selected provider. [Tauri configuration](../src-tauri/tauri.conf.json) · [Capabilities](../src-tauri/capabilities) · [GST export](EINVOICE.md)

## Storage, logs and recovery

- The live business database, automatic and safety backups, and portable exports rely on OS account permissions and disk protection. Manual `.billify` bundles support optional passphrase encryption. Keep verified copies off the operating disk and restrict access to recovery and export files.
- Device identity and backup lineage are provenance. Use [Data & Backup](DATA_SAFETY.md) for device recovery and the [shared platform plan](../plan-docs/ROADMAP.md#m1--build-the-shared-platform-and-migration) for migration and counter sync.
- Commands return structured error codes, safe messages and optional field feedback. Rust tracing uses static operation names for internal errors. The business audit table stores actor/device provenance and can contain sensitive before and after values. SQLite triggers protect its append-only behavior through the application.
- A business restore keeps the destination installation's owner account. Business backup and export scope excludes `auth.sqlite`. [Recovery steps](DATA_SAFETY.md#back-up-and-recover)

Validate the installed application, access boundaries, upgrades and restarts on each supported platform. [Validation](VALIDATION.md)
