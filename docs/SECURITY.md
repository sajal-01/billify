# Security foundation (step 3)

## Trust boundary

Rust owns database access, validation and financial arithmetic. The frontend has
no SQL, filesystem, dialog or opener privileges. The main-window capability
grants no plugin/core permissions. Step 14's native backup and restore pickers
are invoked by Rust; the webview cannot submit arbitrary filesystem paths.
Commands require explicit validation, business/FY scoping where applicable,
and parameterized SQL. This foundation does not implement authentication.

Production CSP is restricted to local assets and Tauri IPC: default-src 'self';
script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:;
font-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost;
object-src 'none'; base-uri 'self'. No remote scripts, eval or remote data APIs.
Development alone allows localhost:1420 and WebSocket HMR on 1420/1421. A remote
TAURI_DEV_HOST is intentionally not allowlisted; explicitly review devCsp before
using remote-device development. Native Windows dev and release smoke checks
verified dashboard rendering and IPC under the configured policies, including a
release launch with Vite stopped. This is not an exhaustive CSP audit. Live
edit-to-WebView HMR remains unverified; serving the HMR client alone is not proof.
See [VALIDATION](VALIDATION.md) for the tested scope.

## Storage and recovery

SQLite is stored in the OS app-data directory, not the installation/project.
SQLite, logs and migration backups are plaintext. Rely on OS account permissions
and full-disk encryption for now; a UI password would not encrypt copied files.
No secrets, credentials, financial records or PII are logged. Do not cloud-sync a
live DB or use network shares. UUID device identity is persistent metadata, not
a credential or authorization token. Restored backups preserve identity; a future
multi-device clone/import workflow must explicitly distinguish restore from
provisioning a new device.

WAL, foreign keys, a 5-second busy timeout and FULL synchronization apply on each
connection. SQLite's online backup precedes a pending migration on an existing
file. Failures stop startup instead of proceeding with unprotected migration.
Local rolling and safety copies stay alongside the DB and do not protect against
disk loss, theft or ransomware. Step 14 adds user-selected manual backups (with
optional age passphrase encryption), integrity-checked restore, and complete
portable exports. Restore stages a verified candidate, verifies accounting, then
atomically applies it on restart after retaining a separate safety copy. Plain
checksums detect corruption but not intentional rewriting. See [Data & Backup](DATA_SAFETY.md)
for key handling, Android provider limitations, plaintext staging and recovery drills.

## Errors and diagnostics

IPC failures serialize only `{ code, message, fields? }`. Internal SQL, paths,
stack traces and command arguments never enter user messages. Known safe static
operation labels go to tracing, not raw SQLite error strings or user inputs.
Daily nonblocking backend logs live in app-data/logs, retaining at most seven
files, without ANSI or target metadata. A managed guard flushes logging on normal
shutdown. No telemetry or network log shipping. Review every future trace field
for PII/secret exposure. Frontend wrappers throw typed IpcError and normalize
framework/transport failures to a generic safe message.

Automatic debug-startup binding export is desktop-only; Android runtime never
writes to the build machine's source path. Export tests can regenerate contracts
explicitly. Normalization rejects generator drift unless exactly one expected
Result assertion is present, and rejects any remaining `any` token.

## Release limitations

TODO: replace product/identifier placeholders before real user data (see
DECISIONS), installed Windows second-instance/resize and exhaustive CSP checks,
code signing, release installer validation (including backup/restore on installed
Windows and Android), and any live database encryption/authentication requirements.
No updater or network provider is introduced here.

## GST portal files (step 15)

Rust validates the issued invoice and writes only to a native picker destination. The webview receives only saved/cancelled status, not the file contents or destination. Audit metadata identifies the export kind, not an address, vehicle, path, registration response, or payload. Desktop publishes a temporary file in the chosen directory; Android uses a user-selected document provider, whose write behavior may differ. The filesystem/provider and SQLite audit cannot commit atomically together. Direct adapters are inert; see [EINVOICE](EINVOICE.md) for future OS credential-store requirements.
