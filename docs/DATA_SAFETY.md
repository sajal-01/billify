# Data & Backup

Open **Settings → Data & Backup**. On the dashboard, expand **Application diagnostics** to see the last successfully verified backup and any warning when none is recorded or the configured age is exceeded. That timestamp records creation, not a guarantee that a file still exists or is stored off-device.

## Back up and recover

1. Choose **Create backup** and select a new `.billify` file in the native save picker. Use a separate drive or other trusted location for disaster recovery. Desktop does not overwrite an existing file. Android uses a native document provider; if the provider write is interrupted, discard the incomplete destination and retry.
2. Optionally choose a long passphrase for a manual backup. Keep it separately in a password manager; it cannot be recovered or reset. A plain backup is not password-protected.
3. To restore, explicitly confirm replacement and choose the `.billify` file in the native open picker. Enter the passphrase if encrypted. Billify rejects unsupported newer schemas, invalid hashes, mismatched schema/identity, SQLite or FK errors, and unbalanced accounting. Older supported bundles are migrated in a private working copy before validation and replacement.
4. Billify restarts on desktop. On Android, close it using the prompt and reopen it. Until restart, the existing database is unchanged. Before applying, Billify verifies the staged copy again and saves the current database in `backups/safety/`. The actual replacement uses a single SQLite online-backup destination transaction. An interruption before commit leaves the old database; an applied-operation marker committed in the replacement prevents stale staging from replaying afterward. A rejected startup restore keeps the original data and is shown in backup status.

Local sign-in credentials are stored separately from business data and are not included in `.billify` bundles, rolling backups, or exports. Restoring business data keeps the destination installation's owner account. For recovery into a fresh installation, register a local owner and finish setup before opening **Settings → Data & Backup** to restore the original business.

For a recovery drill, keep the live installation untouched: make a manual bundle and restore it into a separate test installation/profile, then check invoices, stock, and reports. Raw `billing.pre-migration-*.sqlite` files are internal recovery points, not `.billify` bundle inputs.

## Automatic backups and retention

- The app runs a daily check at startup and about every 15 minutes while running (one automatic daily point per UTC day). It also attempts another backup on normal app exit. There is no scheduled job while the app is closed. Force-quit, OS suspend/kill and some mobile lifecycle transitions cannot guarantee an exit backup.
- Rolling files live under `backups/rolling/`. Defaults are seven rolling files and a seven-day freshness warning. Both settings accept 1–365; retention is applied after a successful rolling backup. Pruning targets managed rolling filenames only. Manual, pre-migration, and before-restore safety copies are never auto-pruned. Monitor free space and manage those separately.
- Snapshots use SQLite's online backup API, not a live-file copy. The SQLite copy is checked with `quick_check` and `foreign_key_check`; restore uses `integrity_check`, FK and accounting checks. Stock/GL reconciliation is covered in the restore fixture and remains available in Reports.
- Logos uploaded in this version are stored with business settings. An existing supported on-disk logo is captured in the snapshot when available. Printed PDFs, prior exports, logs, and installation assets are not part of a data backup; copy separately if needed.

## Protection and format

`BILLIFY` bundle version 1 is a single file. After the 8-byte magic (`BILLIFY` + version byte), a mode byte selects plaintext or binary [age](https://age-encryption.org/) scrypt passphrase encryption for the entire body. The body contains big-endian metadata and SQLite byte lengths (u32 and u64), UTF-8 JSON metadata, SQLite bytes, and a 32-byte SHA-256 trailer. The checksum covers magic, mode, both lengths, exact JSON bytes and SQLite bytes; it is represented as lowercase hex in snapshot metadata/audit. Plain bundles detect accidental damage; they are **not** authenticated against deliberate modification. The reader verifies the operation's age authentication, checksum and EOF before admitting an encrypted snapshot.

Each snapshot carries a UUIDv7 `snapshot_id`, nullable `parent_snapshot_id`, `device_id`, `schema_version`, `app_version`, UTC creation time and checksum. A restore retains the snapshot's device identity and starts subsequent lineage from the restored snapshot. Lineage is provenance only, not sync or authentication.

Passwords are submitted only for the chosen action, kept out of preferences, logs, audit and query caches, and held in an age secret in Rust. JavaScript and IPC cannot guarantee zeroized copies. age uses scrypt (`log₂ N = 17`, approximately 128 MiB work memory); the reader bounds work factor, metadata and payload size (8 GiB SQLite). There is no password escrow. The live database, local automatic/safety copies, and portable exports remain plaintext. Private restore staging must hold decrypted SQLite data; a process or power loss can leave temporary plaintext behind. Use OS disk protection and protect access to the app-data directory.

## Portable export

**Export all data** writes an app-data `exports/data-<snapshot-id>/` directory with `manifest.json` and one CSV plus one JSON file per SQLite user table, including inactive records, settings, audit, accounting, BOMs, production-order component snapshots, and stock movements. Copy the whole directory for portability. On Android, that directory can be app-private; the native backup picker is the supported path for creating a user-accessible recovery file. Export is not an import or restore format.

CSV is for viewing and neutralizes formula-like text. Use JSON for exact values: integers are tagged decimal strings, stored business units are not converted (money remains paise), and blobs use lowercase hex. The manifest's source checksum identifies the verified SQLite snapshot, not the individual export files. Treat the unencrypted export as sensitive financial and personal data.

## Dependency recheck (2026-12-01)

`cargo search`, `cargo info tauri-plugin-dialog@2`, and `cargo tree --locked --target all -i gtk-sys` confirmed stable dialog `2.9.0` uses `rfd 0.18.0` and resolves with Tauri's `gtk-sys 0.19.0`. Android selected documents use the Rust `tauri-plugin-fs 2.8.0` file descriptor API. There is no frontend dialog/filesystem scope or opener plugin. Backup protection uses `age 0.12.1` and checksum support uses `sha2 0.10.9`; the existing `tempfile 3.27.0` is used at runtime.
