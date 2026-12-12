# Data & Backup

Open **Settings → Data & Backup**. The dashboard also shows the last completed verified backup and a freshness warning when applicable. The timestamp records creation. Keep an off-device copy for disk loss or a replacement installation.

## Back up and recover

1. Choose **Create backup** and save a new `.billify` file using the native picker. Desktop preserves existing files. Android uses the selected document provider, so discard an incomplete destination if a provider write is interrupted.
2. Optionally protect a manual backup with a long passphrase. Store it separately from the backup. Restoring an encrypted bundle requires that passphrase.
3. Choose **Restore backup**, confirm replacement, select the file and enter its passphrase when needed. Billify checks format, checksum, schema, identity, SQLite integrity, foreign keys and accounting consistency. It migrates a supported older snapshot in staging before applying it.
4. Restart Billify. Desktop requests a restart through the app. On Android, close it using the native prompt and reopen it. The existing database stays active until restart. Before replacement, startup rechecks the staged copy and keeps a safety backup in `backups/safety/`. The SQLite online backup destination transaction applies the replacement atomically. A committed marker prevents reapplying the same staged restore. Startup keeps the original data if validation fails.

On a fresh installation, register a local owner and finish setup before restoring. Business backups and exports cover business data and keep the destination's separate owner account in `auth.sqlite`.

For a recovery drill, take a manual backup and restore it into a separate test installation or OS profile. Reopen the app and compare invoice numbers, stock, allocations, trial balance and reports. The `billing.pre-migration-*.sqlite` copies serve as internal recovery points.

## Automatic backups

While Billify runs, it checks at startup and about every 15 minutes for the daily backup, with one automatic daily point per UTC day. The app also attempts a backup on normal exit. Forced exit and some mobile lifecycle transitions may interrupt this attempt.

Rolling backups live in `backups/rolling/`. The defaults are seven files and a seven-day freshness warning. Both settings accept 1–365. Retention prunes managed rolling files after a successful backup. Manual, pre-migration and safety copies have separate lifecycles.

Business backups include persisted business tables and embedded branding. The snapshot captures a supported legacy on-disk logo when available. Keep exported PDFs, prior exports, logs and other installation files separately if needed. [Backup service](../src-tauri/src/services/data_safety.rs)

## Bundle protection and format

- Bundle version 1 starts with the 8-byte `BILLIFY` magic and version, followed by a mode byte. The body holds big-endian metadata and SQLite lengths, UTF-8 JSON metadata, the SQLite bytes, and a SHA-256 trailer. The checksum covers the magic, mode, lengths, metadata bytes and SQLite payload.
- Encrypted bundles protect the body with [age](https://age-encryption.org/) scrypt passphrase encryption. A reader verifies age authentication, checksum and end of file. A plain bundle's checksum detects accidental damage. Keep plaintext backups, staging, and exports under OS account and disk protection.
- Snapshots carry an ID, optional parent snapshot, device ID, schema and app versions, and a UTC timestamp. A restore retains device provenance and starts later lineage from the restored snapshot. [Bundle implementation](../src-tauri/src/services/backup_bundle.rs)

## Portable export

**Export all data** saves an unencrypted ZIP to a destination selected in the app. It contains a `manifest.json` and one CSV and JSON file per exported SQLite table. The manifest maps stored filenames to tables and explains the encodings. Export includes inactive records, settings, inventory, manufacturing, accounting and audit. The ZIP is for analysis and data portability. Restore uses `.billify` bundles.

Use the JSON for exact values, including typed integer decimal strings and hex-encoded blobs. Stored units stay unchanged. For example, money stays in paise. CSV neutralizes formula-like text by prefixing it with an apostrophe. The manifest's checksum describes the source snapshot. Protect the ZIP as sensitive business data. [Export implementation](../src-tauri/src/services/data_export.rs)
