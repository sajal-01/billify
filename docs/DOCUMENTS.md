# Commercial documents

Billify separates a **document type** (the fields it holds, how it validates, and
what it does to the books and stock) from a **layout** (how it prints). A layout
may show or hide data the document already holds; it never adds an input. Money,
tax, round-off and totals come from Rust `billing-core`; the frontend renders
decimal strings and never does money arithmetic.

The document registry is `src/features/documents/doc-type-config.ts`. The layout
registry is `src/features/sales/components/printLayoutRegistry.ts`.

## At a glance

| Document type | Purpose | Series | Ledger / GST | Stock | Editable after issue | Statuses | Conversions | Layout(s) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Sales Tax Invoice | Everyday B2B/B2C tax document and ITC evidence | INV | Posts | Out | Locked; cancel or credit note | draft, issued, cancelled | None | LAY-TGB, LAY-TIF, LAY-CLS, LAY-MBL |
| Construction Invoice | Running-account work billing against a project and work order | INV | Posts | None in this build | Locked | draft, issued, cancelled | None | LAY-CWI |
| Proforma Invoice | Non-accounting advance or prepayment request | PI | None | None | While draft or sent, until paid or converted | draft, sent, paid, rejected, expired, converted, cancelled | Sales Tax Invoice | LAY-PRF |
| Quotation | Revisioned, expiring price offer | QT | None | None | By revision; the previous revision is superseded and read-only | draft, sent, accepted, rejected, expired, converted, cancelled | Proforma Invoice, Sales Tax Invoice, Construction Invoice | LAY-QTN |
| Delivery Challan | Proof of goods movement when no invoice accompanies the goods | DC | None | By purpose at dispatch | Governed edits until billed or cancelled | draft, issued, delivered, returned, partially_billed, billed, cancelled | Sales Tax Invoice | LAY-DLC |
| Purchase Order | Buyer's commitment to a vendor | PO | None | None until a linked bill | Draft; posted commercial fields freeze, workflow status advances | draft, approved, sent, partially_received, closed, cancelled | Vendor Bill | LAY-PUR |

"Posts" means a journal entry and a GST liability. "None" means a commercial
commitment only: no journal, no GST liability, no register and no ageing row.

## What each type does

### Sales Tax Invoice

The accounting document. It posts the receivable, stock and GST, appears in the
sales register and GSTR working views, and feeds e-invoice and e-way bill JSON
for manual portal use. Once issued it is immutable; corrections use a credit or
debit note. Four print layouts share the same document data.

### Construction Invoice (P06)

Built for contractors, sub-contractors and material suppliers. It adds:

- projects and work orders, with an auto RA bill number per work order;
- previous, this-bill and cumulative quantities, with the cumulative quantity
  capped at the contract quantity unless the line is flagged as a variation;
- group headers (material, labour, equipment, sub-contract, extras) with
  subtotals;
- a deductions block after tax (retention, advance recovery, other deductions,
  labour cess, TDS shown for information);
- GST always computed on gross, with `net_payable = grand_total - deductions`;
- a project filter in the invoice list and party ledger;
- an accent print layout with the running-bill summary box.

The current implementation never moves stock, including for material lines.

### Proforma Invoice (P07)

A non-accounting request for money. It carries a validity date whose expiry is
computed on read, a purpose, an advance request (percent or amount), an EarlyPay
discount that is display-only, and a payment block whose UPI QR carries the
advance amount (or the document total when no advance is requested). It prints a
fixed "PROFORMA INVOICE — NOT A TAX INVOICE" legend.

A linked advance receipt moves the proforma to `paid`; converting it to a tax
invoice records lineage and automatically allocates that linked receipt to the
new invoice. Commercial fields stay editable while the document is draft or
sent, and lock once it is paid or converted.

### Quotation (P08)

A revisioned price offer. The quotation number stays fixed while `revision`
increases; the print shows `QT-0012 Rev 2` only when the revision is above zero,
and the previous revision becomes `superseded` and read-only. It adds validity
and on-read expiry, enquiry reference and date, kind attention, subject, project,
a commercial-terms block and a print-only acceptance block.

Optional or alternative lines print but are excluded from document totals and
from conversion unless selected. A prospect party may be created with a name and
phone only, without a GSTIN; it stays out of ledgers and ageing until it appears
on an issued sales invoice. The list filters by workflow status and expiry.
Converting to a proforma or invoice records lineage and converted quantity.

### Delivery Challan (P09)

Purpose comes first, and the purpose config decides required fields and stock
behaviour:

| Purpose | Billable later | Returnable | Value required | Stock at dispatch |
| --- | --- | --- | --- | --- |
| Supply, invoice to follow | Yes | No | Yes | Out |
| Job work out | No | Yes | Yes | To At Party / In Transit |
| Job work in | No | No | No | In from At Party / In Transit |
| Stock transfer | No | No | Yes | Between locations |
| On approval | Maybe | Yes | Yes | To At Party / In Transit |
| Sales return | No | No | Yes | In |
| Other | No | Maybe | No | Per setting |

Returnable stock leaves on-hand quantity but stays in valuation through the
seeded `AT-PARTY` transit warehouse. A return restores stock and a cancellation
reverses the movements. A later invoice raised from a stock-moving challan does
not move the same stock again, because the document link records which document
owned the movement.

The document records dispatch date and time, consignee type, ship-from and
ship-to, reference document, expected return date when returnable, packages and
weights, per-line batch/serial/expiry/condition notes, optional line values and a
consignment total. It prints three copies labelled Original for Consignee,
Duplicate for Transporter and Triplicate for Consignor, and stores a receiver
acknowledgement with a mark-delivered action. A pending-returns list ages
returnable challans past their expected return date.

E-way bill export from a challan is gated. Only the supply-invoice-to-follow
purpose is even considered, and because the current builder emits sales-invoice
NIC codes, the export command returns `GST_EXPORT_UNSUPPORTED` rather than
guessing challan codes.

### Purchase Order (P10)

A commitment document. It adds delivery location, expected delivery date, vendor
quote reference and date, indent number, cost centre or project, payment and
delivery terms, quality requirements, test-certificate flag and approval fields.
Each line can carry a vendor part code and required-by date.

Received and pending quantities are derived from posted linked vendor bills; the
ordered quantity is the purchase-order line quantity. Over-receipt raises a
warning against a configurable tolerance but does not block. The status machine
runs draft → approved → sent → partially_received → closed, with cancellation
from the open states. An open-PO list highlights overdue deliveries where the
expected date has passed and pending quantity remains. Converting to a vendor
bill records lineage.

## Guard rules

- Quotations, proformas, challans and purchase orders never appear in sales or
  purchase registers, GST working views, receivables or payables ageing, journals,
  or stock ledgers. The exception is the dispatch stock of a stock-moving challan.
- Issued sales invoices and posted vendor bills remain immutable. Commercial
  documents lock once they reach a terminal workflow state, but
  `workflow_status` itself stays outside the frozen-column list so a conversion
  can move a paid proforma or accepted quotation forward.
- Only one document in a chain moves stock. `document_links.moved_stock` records
  which one.
- Quotation revisions share one number; uniqueness is
  `(financial_year, doc_type, doc_number, revision)` for quotations and
  unchanged for every other type.
- Prospect parties are hidden from ledgers and ageing until used on an issued
  sales invoice.
- The e-way bill exporter accepts only issued sales invoices, credit notes and
  debit notes. Any delivery-challan request returns `GST_EXPORT_UNSUPPORTED`.
- Quantities are tracked per source line as `converted_qty`, so partial and
  repeated conversions cannot exceed the source quantity.

## What is not built

- Consolidated billing from many challans.
- Job-work return time-limit alerts.
- Barcode scanning and proof-of-delivery photo capture.
- Vendor performance analytics.
- Export invoice fields (currency, Incoterms, port, shipping bill).
- The in-app agent tool layer (P13).
- Quotation internal margin view.
- Recurring documents and letterhead mode.
- Live IRP or e-way bill submission; Billify prepares JSON for manual upload.
- Delivery-challan e-way bill export, until verified NIC challan codes are added.
- Purchase-order amendments beyond the draft.

## Performance

Document editors keep a whole-form watch for totals and validation, so line
rows are memoised and compare only the values they paint. A qty keystroke at
200 lines commits in roughly 4 ms in the jsdom smoke test, under the 16 ms
target. Heavy editor, detail, report, settings and assistant pages are
lazy-loaded per route; the small register pages stay eager.

The P12 measurements and reproduction commands are in
`docs/audit/12-perf.md`. Regression smoke tests live in:

- `src/components/common/DocumentLineItemsSection.perf.test.tsx` — qty
  keystroke at 50 and 200 lines.
- `src/features/sales/pdf/pdf.perf.test.tsx` — 20-line A4 PDF.
- `src/features/sales/pages/SalesInvoiceEditorPage.perf.test.tsx` — form open.
- `src/features/documents/document-forms.a11y.test.tsx` — accessible names and
  focus order for every document editor.
- `src-tauri/tests/perf.rs` — preview round-trip and item search percentiles.

## Where to look

- Document registry: `src/features/documents/doc-type-config.ts`
- Layout registry: `src/features/sales/components/printLayoutRegistry.ts`
- Commercial workflow, conversion and stock: `src-tauri/src/services/documents.rs`
- Schema: `src-tauri/src/db/0021.sql` and `src-tauri/src/db/0022.sql`
- Behaviour and guard tests: `src-tauri/tests/commercial.rs`
- E-way bill gating: `src-tauri/src/services/gst_export.rs`
