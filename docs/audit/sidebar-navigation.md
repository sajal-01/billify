# Sidebar panel routing and sub-menu fixes — audit and implementation

Date: 2026-12-16. Scope: `src/app/layout/AppShell/AppShell.tsx`, `src/styles/index.css`, the sales and purchase document editors, and sidebar regression tests. No Rust or database change.

## Audit findings

| Area | Reality found |
| --- | --- |
| Route → section mapping | `sectionFromPath` compared only the first URL segment against the ten rail sections and defaulted to `"dashboard"`. Sidebar destinations `/pos`, `/pricing`, `/reminders` and `/banking` are not section names, so opening any of them snapped the secondary sidebar back to the Dashboard panel. |
| Active sub-menu class | `SecondarySidebar` rendered `` `secondary-sidebar-link${isActive ? "active" : ""}` `` with no separator, producing `secondary-sidebar-linkactive`. Active links lost the `.secondary-sidebar-link` box styles (40px rows collapsed to 24px text-height links with no padding) and no active rule matched. |
| Active match | `NavLink` matches pathname prefixes and ignores query strings. On `/sales/new`, "Sales invoices", "New invoice", "Proforma invoice", "Quotations" and "Delivery challans" all became active together; on `/settings?section=business-profile`, "Settings" was also active. |
| Editor docType query | `SalesInvoiceEditorPage` and `PurchaseBillEditorPage` read `docType` from `useSearchParams` only into form defaults at mount. The router reuses the same editor route for `/sales/new?docType=...`, so switching from New invoice to Proforma/Quotation/Challan (or Record purchase to Purchase orders) changed the URL and sidebar but left the form's Document type unchanged. |
| Sub-menu colours | `.secondary-sidebar-link` hover/active inherited `--chrome-selected`. The request is a primary-coloured surface. Solid `--primary` with `--primary-foreground` fails WCAG AA in several palettes (dark rose 2.79:1, ember dark 3.77:1); a `color-mix` of `--primary` into `--chrome-bg` keeps `--chrome-fg` text at ≥8.6:1 across every palette in light and dark. |
| Live reproduction | Headless Chrome against the Vite dev server (mocked Tauri IPC) reproduced: `/pos`, `/pricing`, `/reminders`, `/banking` switching the panel to "Dashboard menu"; malformed `secondary-sidebar-linkactive` classes and 24px collapsed link rects after New invoice; and `doc_type` staying `sales_invoice` when clicking Proforma, Quotations and Delivery challans back to back. |

## Changes

- `AppShell.tsx`
  - Added an explicit section route-prefix table covering every sidebar destination and detail route: `/sales` + `/pos` → sales, `/items` + `/pricing` → items, `/payments` + `/reminders` + `/banking` → payments, etc. Unknown routes keep the Dashboard fallback.
  - Added `isDestinationActive(location, to)` comparing normalised pathname and sorted query parameters so exactly one sub-menu row is active, including `?docType=` and `?section=`.
  - Sub-menu rows render as `Link` with `secondary-sidebar-link` plus a space-separated `active` class and `aria-current="page"`. The panel keeps one `h2` heading followed by the section's sub-menu list.
- `src/styles/index.css`
  - Removed `.secondary-sidebar-link` from the generic `--chrome-selected` hover/active groups; hover and active now use a `color-mix` of `var(--primary)` into `var(--chrome-bg)` (14% hover, 22% active) with `--chrome-fg` text, plus a visible `:focus-visible` outline.
- `SalesInvoiceEditorPage.tsx`, `PurchaseBillEditorPage.tsx`
  - Sync `doc_type` and reset the selected template when the `docType` query parameter changes after mount, so back-to-back sub-menu clicks update the open editor.
- Tests: `src/test/sidebar-navigation.test.tsx` covers the route mapping, exact active matching, the single heading, sub-menu links keeping the base class and staying clickable back to back, doc-type sync, and the primary-coloured hover/active CSS.

## Verification

- Re-ran the headless Chrome check against the Vite dev server after the change: `/pos`, `/pricing`, `/reminders`, `/banking` each keep their own section panel, every sub-menu row keeps `secondary-sidebar-link` at 40px height, exactly one `active` row is present, and New invoice → Proforma → Quotations → Delivery challans sets `doc_type` to `sales_invoice`, `proforma_invoice`, `quotation`, `delivery_challan` in turn.
- `npm run typecheck`, `npm run lint`, `npm run test` (51 files, 451 tests) and `npm run build` pass.
- No Rust, database or IPC binding changes were made.
