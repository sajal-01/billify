# Platform foundations (steps 2–4)

Step 4 replaces the greeting demo with a hash-router AppShell. Desktop navigation
starts at 1024px; smaller screens use a horizontally scrollable bottom navigation.
All navigation/actions have at least 44px touch targets. Business/FY labels are
explicit setup placeholders, not an invented active context. Dashboard reads
actual device metadata and Rust SQLite quick_check through the existing hooks,
with independent loading/error/retry states. Sales is empty; parties, items and
settings retain their placeholders. Other sections share a Coming soon page.
There are no billing features. Unknown routes keep the shell; root route errors
and a React boundary provide safe recovery without exposing exception details.

Ctrl/Cmd+K opens an inline cmdk palette (no dialog) for navigation, theme and
language. Escape closes it. Zustand remains the preference authority; providers
apply light/dark/system including live OS changes and document language. Navigation
has English/Hindi translations. Windows CI validates frontend and Rust without
building or launching the native application; installed-app checks remain required.

## Ownership and state

- Rust is authoritative for validation, financial calculations, transactions,
  SQLite, audit, and posting. No frontend SQL or duplicate financial engine.
- Feature `api` modules will call typed IPC contracts; `types/generated` is reserved
  for generated contracts, not manually invented backend interfaces.
- TanStack Query owns fetched records, loading/error state, and invalidation.
  Queries disable focus refetch and retry; mutations disable retry too. Each
  feature exports its own key factory. Every list/detail key includes business
  and financial-year IDs and every list filter. Context switches must not reuse
  another business's cached records; future session teardown must clear caches.
- Zustand contains ephemeral UI/session state only: sidebar, theme, language,
  command palette, active business and financial-year IDs. Only sidebar/theme/
  language preferences persist, with whitelisted hydration. Never store records,
  financial totals, credentials, or session/business/FY IDs in localStorage.
- Forms will use React Hook Form plus Zod later; Rust revalidates all commands.
  Form drafts remain local to the form, not in the global UI store.

## Exact formatting and calendars

`formatINR` accepts strict ungrouped rupee decimal strings with at most two decimal
places, pads cents, groups Indian digits, and never coerces money through Number,
parseFloat, or Intl. Excess precision is rejected, not silently rounded. Integer
paise in Rust storage must be converted to decimal strings before crossing IPC.
`formatQuantity` preserves decimal precision with Indian grouping. Negative zero
is displayed without a minus sign. Signs other than minus, whitespace, exponent
notation, leading zeroes, and pre-grouped input are rejected.

Business dates are validated `YYYY-MM-DD` calendar strings, never Date objects or
timezone conversions. Display is `dd/MM/yyyy`; `fyOf` defaults to April and returns
labels such as `2026-27`. UTC timestamps are distinct from business calendar dates.
Navigation translations are English and minimal Hindi only; language comes from
the UI store. Intl `en-IN` is appropriate for nonfinancial counts, never money.

## Motion

GSAP and useGSAP are registered once in `lib/animation`. Opt-in reveal hooks use
scoped useGSAP cleanup and gsap.matchMedia, reverting on preference changes and
unmount. Presets animate only transforms/opacity, at most 300ms including list
stagger. Reduced motion skips animation. `countUp` reveals static text, never
interpolates numeric money. Do not animate data-entry fields, validation, typing,
focus, calculations, totals changing during entry, or posting feedback.

## Sync-readiness conventions (planned, not implemented)

- UUIDv7 IDs stored as SQLite TEXT primary keys, independent of document numbers.
- Business tables include UTC `created_at`, `updated_at`, and originating
  `device_id`; business-owned records also carry business scope. Clock timestamps
  alone are not conflict resolution or a reliable total ordering.
- No hard delete: use tombstones/archival and audit history. Posted records stay
  immutable; corrections are governed reversals/cancellations or credit notes.
- Money uses integer paise, never REAL/binary floating point. Quantities and rates
  use explicit fixed-scale decimals. Rust owns rounding policy.
- Plan device-specific document series, allocated atomically within business,
  financial year, document type, and series. Preserve cancelled numbers. Final
  numbering/legal constraints must be designed before multi-device posting.
- Immutable document/export snapshots carry `snapshot_id`, `parent_snapshot_id`
  (nullable root), `device_id`, `schema_version`, `app_version`, and `checksum`.
  Define canonical serialization and checksum algorithm before implementation;
  verify integrity on import. Parent references preserve lineage, not automatic
  merge permission. Never silently merge competing posted financial documents.
- These conventions reserve future sync boundaries. Step 3 implements only device
  identity and the initial metadata migration, not sync transport or conflict
  resolution. Never synchronize live SQLite files through cloud folders or network
  shares.

## Backend foundation (step 3)

`src-tauri` is a workspace containing the Tauri host and pure `billing-core`.
The latter owns strict decimal-string parsing, half-up integer paise conversion,
Indian amount words, and fixed-scale Decimal primitives with string serde.
No domain money value crosses IPC as a JavaScript number.

Thin `commands` schedule blocking work; `services` own metadata/health operations;
`db` owns connection configuration and versioned SQL; `integrations` reserves the
adapter boundary. One Mutex-protected connection serializes writes. Every DB
operation runs off the runtime/UI thread, including startup and online backups.
A future read pool must preserve per-connection PRAGMAs and transaction ownership.
Only app_meta and singleton device_info exist; no billing tables/features yet.

Specta-generated commands/types live in `src/types/generated/bindings.ts` and
regenerate at desktop debug startup or `cargo test --workspace`. `src/lib/ipc` unwraps
command Results into typed IpcError and exposes useAppInfo/useDbHealth with
application-level query keys. These device-level keys intentionally have no
business/FY scope; business record keys still require both. Step 4 wires these
hooks into the dashboard without introducing frontend database access.

See [DECISIONS](DECISIONS.md) for the historical dependency checks, rounding policy
and recovery constraints, and [SECURITY](SECURITY.md) for CSP, capabilities,
logging, plaintext-storage limitations and release TODOs.

## Operational backup and restore (step 14)

Rust owns the native pickers, verified SQLite snapshots, bundle format, retention,
and atomic startup restore. The dashboard and Settings share an application-level
TanStack Query key for backup status. Passwords are transient form inputs, not query
or mutation variables. The restore uses a verified staging copy and an audited
marker in the replacement DB to prevent replay. See [Data & Backup](DATA_SAFETY.md)
for format, key handling and the supported recovery workflow.
