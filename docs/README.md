# Billify documentation

Use these guides for the local desktop app. The [v1 product and database spec](../plan-docs/Billify-v1-Product-and-Database-Spec.md) defines the launch target, and the [implementation roadmap](../plan-docs/ROADMAP.md) gives the build order and exit criteria.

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

The planned AI agent — its typed action API, correctness pipeline, local and cloud model integration, and quality evaluation — has its own [agentic AI roadmap](../plan-docs/AGENT-ROADMAP.md) under the master-agent milestone. Phase 2, which builds the versioned write path and correctness pipeline, is scoped in the [phase-2 implementation plan](../plan-docs/AGENT-IMPLEMENTATION-PLAN-PHASE-2.md); phase 1 is the [original plan](../plan-docs/AGENT-IMPLEMENTATION-PLAN.md).

[sample-tax-invoice-a4.pdf](samples/sample-tax-invoice-a4.pdf) is an example of the local A4 tax-invoice output. The SQL migrations and Rust services define the current schema and behavior. Start with the [project README](../README.md) for setup and development.
