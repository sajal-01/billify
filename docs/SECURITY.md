# Security foundation (step 3)

## Trust boundary

Rust owns database access, validation and financial arithmetic. The frontend has
no SQL, filesystem, dialog or opener plugin. Only app_info and db_health are
registered. The main-window capability grants no
plugin/core permissions: current frontend calls only application commands.
Future commands require explicit validation, business/FY authorization and
parameterized SQL; this foundation does not implement authentication.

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
Backups stay alongside the DB and are not protection against disk loss, theft or
ransomware. Manual encrypted off-device backup, retention, integrity metadata and
a user-facing safe restore workflow remain future work. No destructive restore
command exists. Migration tests demonstrate restore into temporary databases,
not a complete disaster-recovery product.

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
code signing, release installer validation, a supported backup/restore workflow,
and any encryption/authentication requirements. No updater, network provider,
sharing, export, billing or tax feature is introduced here.
