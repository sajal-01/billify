# Step 3 foundation decisions

## Scope and placeholders

Backend/IPC foundations and the responsive application shell are implemented.
The greeting demo is removed. There is no billing workflow, accounting, GST,
import/export, or restore UI.
TODO before release: choose the real `productName` (currently `my-app`) and
`identifier` (currently `com.example.billing.todo`) in `tauri.conf.json`. These are
placeholders, not branding. Changing the identifier changes the app-data location;
settle it before storing real data and design a data relocation if needed.

## Dependencies checked 2026-11-30

Dependencies were added using `cargo add`, without downgrading Tauri 2.13.0.
Current additions: rusqlite 0.43.0 (`bundled`, `backup`), rusqlite_migration 2.9.0,
rust_decimal 1.43.0 (`serde-str`, in pure billing-core), uuid 1.29.3 (`v7`, `serde`),
chrono 0.4.45 (`serde`), thiserror 2.0.21, tracing 0.1.44,
tracing-subscriber 0.3.23, tracing-appender 0.2.5, tempfile 3.27.0 and
proptest 1.12.0. Newly added pre-1.0 dependencies are exactly pinned as well.
Existing serde/serde_json remain. Single-instance 2.5.5 is a
desktop-only dependency and plugin; Cargo uses OS target predicates because
Tauri's generated `cfg(desktop)` cannot select Cargo dependencies.

The compatible current Specta family is exactly pinned:
`tauri-specta =2.0.0-rc.29`, `specta =2.0.0-rc.28`, and
`specta-typescript =0.0.15`. Earlier family pins were replaced together during
resolution, not by downgrading existing dependencies. The current family builds
and exports successfully; no ts-rs fallback is necessary. Results use Specta's
Result mode. rc.29 emits `error: e as any` in its generic runtime; the Rust export
helper reproducibly normalizes that single assertion to `error: e as E`. The
custom-runtime hook was investigated but emits an additional unused `any`-typed
contract assertion incompatible with strict project settings. No compiler/lint
rules are relaxed. Generated contracts are emitted at desktop debug startup and by the
Rust export test; Android runtime never attempts host-side source generation.
Do not manually edit `src/types/generated/bindings.ts`.

No npm packages were added; the unused opener package was removed from Rust,
JavaScript and capabilities. Consequently no new npm peer resolution is needed.

## Dialog remains deferred

Investigation: `cargo tree --target all -i gtk-sys`,
`cargo info tauri-plugin-dialog`, `cargo info tauri-plugin-dialog@2`,
`cargo info tauri-plugin-dialog@2.8.4`, `cargo info rfd`,
`cargo info rfd@0.17`, and `cargo info rfd@0.18`.

The exact old default-GTK conflict remains:

- stable `tauri-plugin-dialog 2.8.4 -> rfd 0.17 -> gtk-sys 0.18`;
- `Tauri 2.13 -> gtk/gtk-sys 0.19`.

The two gtk-sys versions claim the same native `links = "gtk-3"`, so Cargo
cannot resolve both. Windows-only `cargo tree -i gtk-sys` showing nothing does
not establish cross-target compatibility; the all-target tree confirms 0.19.0.
The registry's latest plugin is `3.0.0-alpha.4`, an unstable incompatible major;
it is not a suitable Tauri 2 replacement. `rfd 0.18.0` alone being available does
not update stable dialog's `0.17` dependency. No dialog or direct rfd was added.
Revisit when a stable Tauri-2-compatible dialog release uses a compatible GTK
stack, and verify the all-target graph without downgrades before installation.
An alternate portal-only backend needs a separate supported-platform decision,
not an implicit workaround here.

## Database and recovery boundary

One Mutex-protected write connection; no connection pool yet. All production DB
work, including startup/migration/backup, runs in `spawn_blocking`. Startup waits
for readiness before showing usable commands. A future read pool must apply the
same per-connection PRAGMAs and preserve serialized writes/transactions.

Database: OS app-data `billing.sqlite`. Every open sets foreign_keys ON,
journal_mode WAL, busy_timeout 5000 ms, synchronous FULL. Only migration `0001`
exists: app_meta and singleton device_info; UUIDv7 is generated only if missing,
with UTC creation timestamp. `user_version` is migration authority; app_meta
contains the initial schema metadata. Future migrations must update that metadata.

Before applying the pending first migration to an existing database, rusqlite's
online backup writes a UUID-named sibling recovery point. Backup failure aborts
migration; previous backups are never overwritten. No copy of the live file is
used. Tests restore into a temporary location, check integrity/content, migrate
it, and verify device identity survives a current-schema backup. No command
replaces a live database; operational restore/retention UX remains future work.
Pending-version detection compares user_version with the migration list length,
so future entries retain the pre-migration backup gate automatically.

## Money policy

Pure billing-core accepts only ungrouped decimal strings: optional minus, no
plus, whitespace, exponent, empty fraction, leading zeroes or separators.
Any fractional precision is accepted and rounded to integer i64 paise half-up
(ties away from zero); overflow is rejected, negative zero normalizes to zero.
No floating-point arithmetic occurs. Quantity/rate Decimal serde uses strings.
The money primitive is not a tax/line/document rounding policy. IPC will carry
money as decimal strings, never JS numbers or JSON integer paise. No money
commands are exposed in this step. Amount words use Indian lakh/crore grouping;
very large supported values recursively group crore rather than adding new units.
