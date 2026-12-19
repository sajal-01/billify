# Wally assistant

Wally is Billify’s in-app assistant. Open it from the floating launcher on a signed-in screen. It can look up business records such as items, invoices, stock and ageing, and help create or update supported document drafts. It can also turn a supported quotation, pro forma, issued challan or purchase order into a new draft.

## Review a draft before issuing

- Check the customer or supplier, items, quantities and totals before acting. Billify uses the same validation and calculation services for the assistant and the document editor.
- Wally can open an issue confirmation, but it cannot confirm it for you. It cannot post, cancel or delete a record, or perform a backup or restore.
- Text pasted into chat is reference material, not permission to take an action.

On Windows x64, Wally uses the bundled LiteRT-LM CPU runtime and a verified, installed Gemma bundle. The first chat request loads the selected model. Without a verified model or usable runtime, Wally reports the problem instead of sending a demonstration reply. Cloud entries are previews, not active integrations. See the [Windows native inference release gate](WALLY-RELEASE-GATE.md) for validation and platform limits.

## Review a supplier invoice

1. In Wally, attach one supplier invoice (up to 5 MiB) and choose **Extract invoice**. This can be done without sending a chat message or loading a model.
2. Choose **Review vendor bill**. Billify opens a new, unsaved purchase-bill form with the extracted fields and unambiguous active catalog matches. Check the invoice number and date, supplier, items, quantities, prices, tax treatment and place of supply against the source; resolve anything blank or unmatched.
3. Use the editor's normal **Save Draft** or posting flow only when the bill is correct. Attaching, extracting, and reviewing create no bill, ledger posting, or stock movement.

CSV and XLSX use the existing tabular importer. For best results, include headers such as `Supplier`, `Invoice No`, `Invoice Date`, `Item`, `Quantity`, and `Rate`. DOCX tables and PDFs with selectable text are supported on a best-effort basis. On Windows, PNG/JPEG scans use the system's installed OCR language pack. Image-only PDFs are not currently rasterized; export the scan as a supported image first. No file is sent to a remote service.

## What Wally stores

| Store | Contents and retention |
| --- | --- |
| `wally-context/preferences.sqlite` in app data | Explicit **Reply style** and **Reuse chat context** settings, editable in Wally. The model never writes preferences. |
| `wally-context/retrieval.sqlite` in app data | Bounded chat summaries assembled from regular chat requests, successful tool names, and typed record references. SQLite FTS5 recalls relevant summaries from that account and business; repeat tool sequences can prioritize already-offered tools. Historical context is a hint, never evidence of a current amount or permission to repeat a write. |
| `wally-documents/reviews.sqlite` in app cache | Extracted invoice candidates only. Original file bytes are processed in memory and not copied to disk. A review expires after 24 hours, is cleaned up on startup/access, and can be discarded sooner. The purchase editor also discards it after a successful save. |

These databases are separate from `billing.sqlite` and are not included in Billify's billing backups or exports. The attachment workflow does not copy file contents into chat, retrieval, or preferences. Explicitly saved vendor bills are normal billing records and are backed up as such. Turning off **Reuse chat context** clears that user's derived summaries and tool-use counts, not the canonical chat history. Existing conversations are indexed on subsequent use, not by copying old chat content into a new user's index.

See [Commercial documents](DOCUMENTS.md) for supported workflows and [Security](SECURITY.md) for local account and data controls.
