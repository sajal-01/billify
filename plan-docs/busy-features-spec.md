# Billify: BUSY feature gap analysis and implementation plan

Prepared 13 December 2026. Companion to `plan-docs/invoice-templates-spec.md` (the "old spec"). It does not replace it.

## 1. Read this first

1. **RCM self-invoices come under e-invoicing on 1 January 2027** (voluntary from 15 December 2026) for businesses above the e-invoice threshold, and the INV-01 schema moves to v1.2. Billify has neither. Run B00 to B02 before feature work.
2. **The old spec and its prompts are not in the GitHub checkout**, although `CLAUDE.md` points to them. Commit them before running any agent.
3. **`CLAUDE.md` describes a Python Google ADK agent, but the code is a Rust agent** (`crates/agent-core`, `ai-runtime`, LiteRT-LM). Fix that section, or old prompt P13 will mislead the agent.
4. **The checkout is not green.** `docs/audit/P01.md` records 17 failing frontend tests and 2 clippy errors.
5. **`plan-docs/ROADMAP.md` plans a shared MongoDB backend; `CLAUDE.md` says offline-first.** This plan assumes the current local SQLite desktop app. If the backend move comes first, re-plan M1 onward.

## 2. Sources and limits

- BUSY: home, pricing, HSN, features, POS and invoicing pages on busy.in, read with Firecrawl. These are vendor claims. I did not use the product, and BUSY publishes no per-feature sales figures, so "top selling" means what it promotes most.
- Billify: a shallow clone of `sajal-01/billify` (README, roadmap, migrations 0001 to 0017, command list, selected services, P01 audit). I did not run the app or tests. Every prompt starts with an audit.
- E-invoicing: your GSTN overview PDF, the repo's `docs/EINVOICE.md`, and the sources in section 8.
- Your PDF says "5 crore and above"; the repo's reading of Notification 10/2023 says "over 5 crore". Follow the notification and confirm with your CA.

## 3. Gap matrix

Status: **Have** (reuse), **Partial**, **Missing**. Old IDs are from the old spec.

| BUSY capability | Billify today | Status | Plan |
| --- | --- | --- | --- |
| GST invoices, notes, inclusive/exclusive, round-off | billing-core | Have | Old P02 to P05 polish |
| Quotation, proforma, challan, PO | Print and copy to draft | Partial | Old P07 to P11 |
| Invoice layouts | Registry (P01 done) | Partial | Old P03 to P05 |
| E-invoice and e-way bill | Offline NIC JSON export | Partial | B01, B02 |
| IRN and QR on bill | `einvoice_registrations` table reserved | Missing | B02 |
| RCM self-invoice e-invoice | RCM on vendor bills only | Missing | B01 |
| HSN finder, GSTIN/HSN validation | HSN search, GSTIN checksum | Partial | B03 |
| Multiple units, barcode, category, brand, MRP | One unit per item, SKU | Missing | B03 |
| Multi-godown, stock transfer | One seeded warehouse | Partial | B04 |
| Batch, expiry, serial, IMEI, warranty | Item flags only | Partial | B05 |
| Variants (size, colour) | None found | Missing | B06 |
| Stock ageing, dead stock, reorder | Low stock, WAC | Partial | B06 |
| Price lists, party/qty/date price, schemes | One sale price per item | Missing | B07 |
| Credit limit, price and stock warnings | `credit_limit_paise` stored; no check found in sales service | Partial | B07 |
| POS, barcode billing, split payment | 80 mm print only | Missing | B08 |
| WhatsApp/email share, payment reminders | Planned | Missing | B09 |
| Bank reconciliation, statement import, PDC | Cheque status only | Partial | B10 |
| Users, roles, approval, audit trail view | One owner; append-only `audit_log` | Partial | B11 |
| GSTR-2A/2B reconciliation, IMS | B12a: normalised CSV/XLSX import, matching buckets, IMS decision worksheet, ITC summary, supplier follow-up. B12b (official portal parsers/upload) blocked on samples | Partial | B12 |
| GSTR-1/3B filing files | B13: pre-filing checks, GSTR-3B summary with B12a ITC, books-versus-return differences, drill-down, working sections. GSTR-1 export blocked (official format unverified) | Partial | B13 |
| Sales orders, salesman/broker, cost centre, expenses | B14: sales orders with partial fulfilment + pending report, salesman commission report (no posting), cost-centre tags, expense vouchers with explicit ITC and journal posting, recurring invoice drafts | Have | B14 |
| Profitability, MSME report, ledgers, ageing | Core reports | Partial | B15 |
| BOM and production | Single-level | Have | Multi-level: later |
| Backup | Local verified backup | Have | None |

### Deliberately excluded for now

| Feature | Reason |
| --- | --- |
| Direct GSTR upload, live IRN/EWB API, party return status, online GSTIN lookup, IMS download | Need GSP/IRP credentials and network calls, which the offline rule forbids. Use file export and import. |
| Google Drive backup, BUSY Online, mobile app, branch data merging | Need the shared backend (roadmap M1). |
| AI voucher scan | Needs on-device OCR, and Wally has no write path yet. Do after roadmap M6 foundations. |
| Payroll, multi-GSTIN, multi-currency, TDS/TCS filing, royalty, call management | Lower value for a first release, or separate products. |

## 4. Design rules for every module

- Follow `CLAUDE.md`: integer paise, quantities in thousandths, Rust does all arithmetic, new migrations only, issued documents immutable, EN and HI strings.
- Stock stays append-only. Godown, batch and serial are dimensions of a movement, never editable balances.
- **Valuation stays weighted average.** BUSY offers FIFO/LIFO; changing valuation would disturb the books. FIFO is used only to age stock.
- A price engine only *suggests* a price. The issued line stores what was charged and why.
- Imports (bank, 2B, IMS, IRN response) are untrusted files: size limit, schema check, preview, idempotent commit.
- Never guess a government file format. Get the official sample; if none can be obtained, stop and report.
- Every feature is optional per business, so a small trader is not shown batch or godown fields.

## 5. Module notes

### Compliance (CMP)

- **CMP-01 RCM self-invoice:** raised by the recipient from a posted RCM vendor bill, with its own series. No second ledger or ITC posting.
- **CMP-02 RCM e-invoice:** `SupTyp` RCMDOM or RCMIMP, `RegRev` Y, seller GSTIN `URP`, document types INV/CRN/DBN. RCMIMP is services only, IGST only, supplier state 96, PIN 999999, place of supply your state. RCMDOM uses CGST+SGST when supplier state equals place of supply, else IGST.
- **CMP-03 Schema version gate:** v1.2 takes effect 1 January 2027. The upload format was unverified in the repo's 1 December research.
- **CMP-04 IRN import:** user uploads JSON to the portal, then imports the signed response. Store IRN, ack and signed QR outside the immutable invoice. Print the QR.
- **CMP-05 Deadline tracker:** `docs/EINVOICE.md` records a 30-day reporting limit for turnover of 10 crore or more. Show days left.

### Inventory (ITM, GDN, BAT, VAR, STK)

Unit conversions use exact integer ratios with a base unit. Barcodes are a separate table (many per item). A transfer is two movements in one transaction with no GST or ledger effect inside one GSTIN. Batch picking defaults to first-expiry-first-out. A serial can be in stock only once. Variants are child items of a parent, so existing stock, tax and reports keep working.

### Selling (PRC, POS, SHR)

Price precedence: manual entry, party-item price, party price list, quantity slab, item price, each filtered by date. A free-quantity scheme prints as its own line; its GST treatment needs CA confirmation. POS is a second screen over the same issue service, never a second billing engine. Sharing saves the PDF and opens `wa.me` or `mailto:`; the user presses send. No automated sending in an offline app.

### Control and reconciliation (BNK, USR, ITC, GST, ORD, MIS)

Matching only proposes; the user confirms. Roles are enforced in Rust, not by hiding buttons. A 2B or IMS match never posts to the books by itself. Orders never appear in registers or GST views.

## 6. Milestones

| Milestone | Prompts | Needs from old prompts | Done when |
| --- | --- | --- | --- |
| M0 Baseline and compliance (now) | B00, B01, B02 | None | Checks green; RCM files validate; IRN QR prints |
| M1 Inventory depth | B03 to B06 | None | Carton-to-piece sale from a chosen godown and batch reconciles |
| M2 Selling speed | B07, B08, B09 | **P02** before B08 | Scan-to-printed-bill works from the keyboard |
| M3 Money and control | B10, B11 | None | Bank balance explained; cashier blocked from restricted actions |
| M4 GST reconciliation | B12, B13 | B01, B02 | A month's 2B matched; return totals equal the books |
| M5 Operations and insight | B14, B15 | **P11** before B14 | Order to invoice tracked; profit by bill, party, item |

Order: B00, B01, B02, then old P02 to P05, then B03 to B11, old P06 to P11, then B12 to B15. B12 can move earlier if ITC is your customers' biggest problem.

## 7. Confirm with your CA

1. Whether your customers' turnover brings them under e-invoicing and RCM self-invoicing, and who files before 1 January.
2. v1.2 acceptance rules, and whether v1.1 files are accepted after the change.
3. GST treatment of free-quantity schemes, discounts and MRP-inclusive billing.
4. ITC rules to apply to 2B mismatches and IMS accept/reject/pending.
5. MSME payment-period rules used in the B15 report.

## 8. Sources

- https://busy.in/ , https://busy.in/pricing/ , https://busy.in/hsn/
- https://busy.in/busy-features-and-faqs/
- https://busy.in/accounting-software/invoicing-and-gst-billing/
- https://busy.in/accounting-software/pos-billing-software/
- NIC sandbox release notes (read through search excerpts): https://einv-apisandbox.nic.in/release-notes.html
- GSTN self-invoice advisory (mirror): https://avantiscdnprodstorage.blob.core.windows.net/legalupdatedocs/60524/GSTN-Introduction-of-e-Invoicing-for-Recipient-Generated-Self-Invoices-under-Reverse-Charge-Mechanism-OCT2026.pdf
- Field rules as summarised by ClearTax: https://docs.cleartax.in/cleartax-docs/e-invoicing-api/e-invoicing-api-reference/rcm-self-invoicing-purchase-documents-clear-schema
