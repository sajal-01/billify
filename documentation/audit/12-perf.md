# P12 performance audit

Measured 14 December 2026 on Windows 11. Backend numbers are from a debug
Rust build; frontend numbers are from vitest + jsdom, which is slower than the
Tauri WebView, so the recorded values are conservative.

## Baseline note

The P00 prompt did not ship measurement scripts (`documentation/audit/` has
`P01`–`P11` but no `P00`), so this audit establishes the first reproducible
baseline and records the after-fix numbers against the P12 targets.

## Results against the targets

| Check | P12 target | Baseline | After | Verdict |
| --- | --- | --- | --- | --- |
| Qty keystroke commit, 50 lines (whole-form watch) | < 16 ms | 31.5 ms wall / 21.0 ms Profiler | 3.3 ms wall / 1.8 ms Profiler | Met |
| Qty keystroke commit, 200 lines | < 16 ms | 88.4 ms wall / 49.8 ms Profiler | 4.4 ms wall / 1.8 ms Profiler | Met |
| Invoice preview, 50 lines, p50 / p95 | p95 < 50 ms | — | 0.287 ms / 0.336 ms | Met |
| Invoice preview, 200 lines, p50 / p95 | p95 < 50 ms | — | 1.167 ms / 1.267 ms | Met |
| Item search over 2,000 items, p50 / p95 | < 50 ms | — | 3.781 ms / 4.637 ms | Met |
| 20-line A4 PDF | < 1 s | — | 123.9 ms median, 501.9 ms worst (quiet); 237.6 / 979.6 ms under CPU load | Met |
| Open an invoice form | < 300 ms | — | 119.4 ms median, 252.7 ms worst (quiet); 159.8 / 330.5 ms under CPU load | Met |
| Main JS chunk (route splitting) | report | 1,945.89 kB | 1,697.26 kB (gzip 498.33 kB), −248.63 kB / −12.8% | Met |
| Accessibility sweep, 8 editor scenarios | every control named | — | 0 unnamed controls | Met |

## What changed

1. **Memoised line rows.** `DocumentLineItemsSection` now renders each line
   through a `memo` row with a comparator over the painted values
   (`item_id`, item name, HSN, discount kind, preview line total, error
   messages, the remove-button state and an `extraVersion` signature). Register
   callbacks and the `fields` array are deliberately ignored. The two editors
   pass an `extraVersion` per line so asynchronously resolved "last rate"
   hints and extra-field errors cannot go stale.
2. **No virtualisation.** After memoisation the 200-line commit is ~4.4 ms,
   comfortably under the 16 ms target, so the extra complexity of windowing
   was not added. The perf test will catch a regression if this changes.
3. **Route-level code splitting.** Heavy editor/detail/analytics/Wally pages
   are `React.lazy` routes behind a shared `Suspense` fallback. Small register
   pages stay eager. `ReportsPage`, `SettingsPage` and `SystemHealthPage`
   deliberately stay eager: shell tests navigate to them and assert immediately
   after the location change, and a lazy transition keeps the previous page
   mounted until the chunk resolves. The main entry chunk fell from 1,945.89 kB
   to 1,697.26 kB (−248.63 kB, −12.8%). New on-demand chunks include the sales
   editor (85.68 kB), the purchase editor (36.23 kB) and the sales detail page
   (30.87 kB).
4. **No search/FTS change.** A `LIKE` scan over 2,000 items measures ~4.6 ms
   p95, far inside the target, so no index or FTS table was justified.
5. **Accessibility.** The new sweep asserts every `input`/`select`/`textarea`
   in all eight editor scenarios has an accessible name and that header
   controls keep a sensible DOM order. No unnamed controls were found; the two
   editor pages needed no label changes.

## Reproducing the numbers

- `cd src-tauri && cargo test --test perf -- --nocapture`
  (preview 50/200 lines and item search p50/p95)
- `npx vitest run src/components/common/DocumentLineItemsSection.perf.test.tsx`
  (qty keystroke at 50 and 200 lines; prints `[P12 perf]` medians)
- `npx vitest run src/features/sales/pdf/pdf.perf.test.tsx`
  (20-line A4 PDF)
- `npx vitest run src/features/sales/pages/SalesInvoiceEditorPage.perf.test.tsx`
  (form open)
- `npx vitest run src/features/documents/document-forms.a11y.test.tsx`
  (accessibility sweep)

The vitest files use generous CI ceilings (jsdom is slower than the WebView)
and print the measured medians so a regression is visible even when it stays
under the ceiling. All measurements are offline and add no network access.
