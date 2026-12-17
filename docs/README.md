# Billify documentation

Start with the [public documentation index](../documentation/README.md) for the product overview and release status. This page links to the more detailed technical guides.

| Guide                                 | What it covers                                                                   |
| ------------------------------------- | -------------------------------------------------------------------------------- |
| [Architecture](ARCHITECTURE.md)       | React, Tauri and Rust boundaries, session and state ownership, and storage       |
| [Data model](DATA_MODEL.md)           | SQLite migrations, record relationships, dates, precision and posting invariants |
| [Accounting](ACCOUNTING_DESIGN.md)    | Account codes, posting rules, historical backfill and reconciliations            |
| [Reports](REPORTS.md)                 | Dashboard, operational registers, GST working views and CSV outputs              |
| [GST portal JSON](EINVOICE.md)        | Supported NIC formats, applicability limits and manual upload workflow           |
| [Data & Backup](DATA_SAFETY.md)       | Backup formats, recovery drills, rolling retention and ZIP export                |
| [Security](SECURITY.md)               | Local owner sign-in, native permissions, data protection and diagnostics         |
| [Validation](VALIDATION.md)           | Verification commands, observed results and installed-app checks                 |
| [Engineering decisions](DECISIONS.md) | Current design choices and their rationale                                       |
| [Wally](WALLY.md)                     | On-device assistant: scope, engines, models, data and error codes                |

For what the assistant can do in the desktop app, see the [Wally quick guide](../documentation/WALLY.md).

[sample-tax-invoice-a4.pdf](samples/sample-tax-invoice-a4.pdf) is an example of the local A4 tax-invoice output. The SQL migrations and Rust services define the current schema and behavior. Start with the [project README](../README.md) for setup and development.
