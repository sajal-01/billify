# Billify v1 implementation roadmap

The [v1 product and database spec](Billify-v1-Product-and-Database-Spec.md) defines the commercial launch. This roadmap orders the work from the current offline desktop app through a pilot with an Indian retailer. Wholesale, distribution, and service workflows use the same business modules. The restaurant and expanded manufacturing packages are launch commitments only when offered to customers.

## Starting point

| Area                    | Current checkout                                                                                                                               | Launch work                                                                                                                                |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Platform                | React/Tauri desktop client, Rust services, SQLite migrations through `0011`, one local owner and business, app-level navigation search         | Shared backend, business switcher, branches and GST registrations, team access, live record search, mobile field workflows                 |
| Billing and procurement | GST and non-GST invoices, notes, supplier bills and returns, printable quotations, pro formas, challans and purchase orders                    | Sales orders, linked partial fulfilment, goods receipts and bill matching, expenses, CRM, projects and recurring billing                   |
| Inventory and payments  | Single default warehouse, weighted-average stock ledger, adjustments, light BOM and production orders, manual receipts, allocations and ageing | Full location, batch and serial workflows, POS, offline multi-counter replay, bank and provider reconciliation                             |
| Accounts and GST        | Double-entry journals, core statements, reconciliations, GSTR-1/3B working views, supported NIC JSON export                                    | Vouchers, accountant close, filing exports, GSTR-2B/IMS and live statutory submissions                                                     |
| Recovery and delivery   | Local verified backups, restore, ZIP data export and local PDFs                                                                                | Shared database and file recovery, verified delivery, OCR inbox, recipient access and subscriptions                                        |
| AI                      | The checked-in routes, commands and dependencies cover manual business workflows. The master agent and its runtime are planned.                | Typed function calls, MCP tools, task supervision, conversation context, small knowledge retrieval, nine-language voice and manual handoff |

The current frontend verification and native release gaps are in [Validation](../docs/VALIDATION.md). The financial rules and local storage behavior to carry forward are in [Architecture](../docs/ARCHITECTURE.md) and [Accounting](../docs/ACCOUNTING_DESIGN.md).

## Milestone order

| Milestone                                                                   | Depends on                                                               | Working result                                                              |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------- |
| [M0 · Desktop baseline](#m0--stabilize-the-desktop-baseline)                | Current checkout                                                         | Green checks and a repeatable installed Windows billing workflow            |
| [M1 · Shared platform](#m1--build-the-shared-platform-and-migration)        | M0                                                                       | Scoped backend actions and a reconciled SQLite migration                    |
| [M2 · Business workflows](#m2--complete-manual-business-workflows)          | M1                                                                       | Linked trade and stock flows, expenses, CRM and service billing             |
| [M3 · Retail counter](#m3--ship-pos-and-offline-checkout)                   | M1, M2                                                                   | A full cash shift on launch hardware, including reconnect and replay        |
| [M4 · Finance and GST](#m4--complete-finance-payments-and-gst)              | M1, M2                                                                   | Accountant close and verified payment and GST integrations                  |
| [M5 · Documents and channels](#m5--connect-documents-channels-and-partners) | M1, M2 and verified collections from M4 for reminders and payment links  | Supplier intake, tracked delivery, customer access and partner events       |
| [M6 · Master AI agent](#m6--build-the-master-ai-agent)                      | M1 action contracts and delegated access, plus each workflow as it lands | Manual action parity, nine-language voice, supervised execution and handoff |
| [M7 · Commercial operations](#m7--prepare-commercial-operations)            | M1 for foundations and M2–M6 for operational coverage                    | Supported installers, subscriptions, recovery and support                   |
| [M8 · Pilot and launch](#m8--pass-the-pilot-and-release)                    | M2–M7                                                                    | Evidence for every commercial launch acceptance scenario                    |

```mermaid
flowchart TD
    M0["M0 · Desktop baseline"] --> M1["M1 · Shared platform"]
    M1 --> M2["M2 · Manual workflows"]
    M1 --> M6["M6 · Master agent"]
    M2 --> M3["M3 · POS and sync"]
    M2 --> M4["M4 · Finance and GST"]
    M2 --> M5["M5 · Documents and channels"]
    M2 -->|Trade and service actions| M6
    M4 -->|Verified collections| M5
    M3 -->|Counter actions| M6
    M4 -->|Finance actions| M6
    M5 -->|Channel actions| M6
    M6 --> M7["M7 · Commercial operations"]
    M7 --> M8["M8 · Pilot and launch"]
```

Start GST, payments, WhatsApp, email and hardware evaluation in M0. Build the M6 action contract, test harness, and one contact-to-invoice workflow once M1 is usable. Extend agent coverage with each business milestone. Begin M7 recovery and deployment work alongside the platform.

## M0 — Stabilize the desktop baseline

1. Fix the outstanding TypeScript, lint and frontend test failures. Run the full frontend and Rust checks and record the commit, environment, and results in [Validation](../docs/VALIDATION.md).
2. Replace example notifications and diagnostic history with actual events or an accurate empty state. Verify navigation and search labels, print and PDF save behavior, and what the sharing UI delivers.
3. Build and install on Windows. Exercise first-run setup, restart and login, purchase → stock → sale → partial receipt → return, accounting reconciliation, and restore into a separate profile. Archive the fixture and the recorded totals for backend parity tests.
4. Agree the pilot retailer, supported scanners, printer, cash drawer and scale, mobile field tasks, supported GST cases and representative dataset. Identify provider onboarding, sandbox and certification requirements. Confirm whether either specialized package belongs in the launch.

**Exit criteria.** CI is green. The installed app passes the recorded workflow and restore drill. Hardware, platform, provider and pilot scope have named owners.

## M1 — Build the shared platform and migration

1. Put a versioned application API in front of the MongoDB collections in the spec. Set up transaction-capable environments, schema validation, tenant-scoped uniqueness and queue indexes. Reuse or port the tested Rust pricing, tax, posting and stock rules with identical results on the M0 fixture.
2. Introduce business creation and switching, financial years and timezones, branches, warehouses, GST registrations, and document series. Add invitations, session revocation, MFA and step-up for sensitive changes. Enforce role, branch, resource and field access in the service, including queries, search, reports, files and jobs.
3. Define typed queries and actions for each business workflow. Use the same pricing and validation for preview and commit. Use record versions for edits, tenant-scoped operation keys for retries, and an append-only audit trail for user and delegated actions. Return the original result for an identical retry and reject operation key reuse with a different payload. Commit document, stock, ledger, balances, audit and outbox records together where the action requires them.
4. Build durable outbox workers and verified inbound event handling. Track provider status separately from document and settlement state. Resolve uncertain outcomes by lookup before retrying an external send, submission or payment.
5. Migrate a verified SQLite snapshot into a test tenant. Preserve source identifiers, issued numbers, historical snapshots, reversals, allocations and attachment links. Convert paise to exact INR `Decimal128` and quantities from thousandths without rounding. Compare counts, trial balance, AR/AP, stock quantities and valuation, tax by head, and next document numbers.
6. Move manual screens onto the shared actions in vertical slices. Rehearse a cutover with export, validation, one authoritative writer and rollback checkpoints. Retain local SQLite for enrolled offline checkout data under the M3 sync rules. Keep the legacy snapshot for comparison and recovery.

**Exit criteria.** A migrated business reconciles to the desktop fixture. Manual issue and receipt use the new API. Cross-tenant and cross-branch reads and writes are rejected. Concurrent edits, retries, and interrupted migrations leave a consistent outcome. [Spec §§1–2](Billify-v1-Product-and-Database-Spec.md#1-shared-data-and-posting-rules)

## M2 — Complete manual business workflows

1. Extend the catalogue with categories, variants, photos, pack conversions, scannable barcodes, spoken aliases, price lists, and effective-dated schemes. Add locations, reservations, batch and serial allocation, expiry, transfers with in-transit stock, counts and replenishment proposals. Use weighted-average valuation consistently in stock and finance.
2. Add quote acceptance and revisions, sales orders, and line-level links through dispatch, challan and invoice. Support partial fulfilment and preserve issued snapshots and numbering. Complete the invoice variants in scope, including bills of supply and currency/rate snapshots. Link returns, notes and refunds to the original sale and account for physical movement separately.
3. Link purchase orders, partial goods receipts, supplier bills and returns. Enforce cumulative line quantities, match receipts and bills, review discrepancies and allocate eligible landed costs. Post stock for each received quantity once, including when a direct bill posts the receipt.
4. Add expense records, categories, claims, approvals, reimbursements, attachments and recurrence. Add party merge and history, contact preferences, CRM enquiries and follow-ups, and project/time/milestone billing. Support retaining and applying deposits, recurring invoices and project reporting.
5. Bring these workflows into the party activity, home and record search screens. Give each manual action a typed contract, permissions, expected posting effects and a parity test identifier for M6.

**Exit criteria.** A wholesale fixture covers partial receipt and bill matching, transfer, partial dispatch and credit sale. A service fixture covers a quote, recurring invoice, deposit application and collection. Stock, tax and journals reconcile through returns and claimed expenses. [Spec §§3–7](Billify-v1-Product-and-Database-Spec.md#3-customers-suppliers-crm-and-service-work)

## M3 — Ship POS and offline checkout

1. Build keyboard-first checkout for walk-in and named sales. Add barcode and item search, editable and parked carts, authorized discounts, split tender, receipt printing, returns and exchanges. Keep the cart available to the agent through its record ID and version.
2. Enroll counters and devices by branch. Implement opening float, paid-in and paid-out, shift close, expected versus counted cash and variance review. Verify launch hardware in an installed app, including USB/Bluetooth scanners, camera scanning, thermal printer, drawer and scale.
3. Cache approved catalogue, pricing and tax snapshots. Persist eligible offline sales and a sync journal locally. Use reserved numbering ranges only where the statutory and device rules support final issuance. Use local draft identifiers for other offline work and show outstanding online payment or GST confirmation.
4. Replay by sale key and client operation ID with conflict resolution for numbering, inventory, stale prices and payment status. Preserve the original sale and action history. Bring in verified split-tender payment outcomes from M4 and voice cart entry from M6.

**Exit criteria.** A cashier completes an installed shift with model services unavailable. Disconnect with pending sales, reconnect and replay, then reconcile printed numbers, tenders, shift cash, stock and journals without duplicates. [Spec §5](Billify-v1-Product-and-Database-Spec.md#5-pos-counter-hardware-and-offline-checkout)

## M4 — Complete finance, payments and GST

1. Extend receipts and allocations with money accounts, split settlement, credits, verified payment intents and gateway/UPI confirmations, supplier payment and reimbursement, and partial or full refunds against original payments. Keep payment, refund and return states linked and independently reconcilable.
2. Import bank statements, match transactions to one or more entries, post charges and gateway fees, and expose unresolved differences. Add ageing and reminder rules against open items, including disputes and settlements.
3. Add accountant-scoped vouchers, balanced opening entries, cost centres, adjustments and audited period lock/reopen. Extend reports with cash flow, project and branch filters, drill-down and exports. Keep existing ledger, stock, ageing and GST reconciliation fixtures working.
4. Integrate authorized GSTIN, IRP and e-way bill services as applicable. Save verified IRN, signed QR, e-way bill and cancellation details with provider references. Cover retries, provider timeouts and lookup, and the applicable INV-01 schema. Verify the v1.2 transition and submission formats with the provider.
5. Complete filing exports and return snapshots by registration and tax period. Import GSTR-2B, match purchases, review ITC and exclusions, and support IMS actions where integrated. Ask the pilot accountant to validate the fixture and actual close.

**Exit criteria.** A representative period closes with balanced journals, matched bank and GST evidence, and role-gated audited reopening. Provider confirm, rejection, cancellation and timeout-after-success cases reconcile against the books. [Spec §§8–9](Billify-v1-Product-and-Database-Spec.md#8-collections-supplier-payments-refunds-and-banking) · [Existing GST export limits](../docs/EINVOICE.md)

## M5 — Connect documents, channels and partners

1. Add private file storage and authorized preview and download links. Route uploads, inbound email and WhatsApp attachments to one inbox. Scan files, deduplicate by file and provider event, keep source provenance, and retain originals per policy.
2. Extract supplier documents with field and page evidence, arithmetic checks and suggested party, item, order and receipt matches. Give staff a review and correction queue. Route reviewed entries to Purchases or Expenses through the shared actions. Enable low-risk autonomous posting through M6 policy.
3. Onboard email senders and inbound addresses and WhatsApp Business numbers, branch routes and approved templates. Implement opt-in and opt-out, the WhatsApp service window, recipient verification, consent-aware fallback, human handoff and delivery history from verified events. Route voice notes and customer enquiries to the permitted workflow.
4. Send quotes, invoices, orders, receipts and reminders from record detail or the outbox. Recheck recipient consent, template state, balance, dispute and quiet hours before sending. Stop reminders on settlement or opt-out. Handle duplicate and out-of-order webhooks and reconcile ambiguous sends.
5. Add the customer portal and expiring recipient links for quote acceptance, invoices, receipts, order status, balances and payment. Add scoped partner credentials and signed, retryable webhooks over the same actions. Provide per-branch integration health and recoverable exception queues.
6. Extend M1 migration into import history for CSV/Excel and supported competitor exports. Preview mappings and balances, retain per-row provenance, retry failed rows by stable source key, and reverse posted corrections through the books. Add scoped, audited accountant and business exports.

**Exit criteria.** A supplier attachment yields one matched draft with source evidence. A verified customer sees only their scope. Manual and queued sends respect consent, payment state, handoff and verified delivery. Migration replay and partner retries create one intended outcome. [Spec §§10, 12–13](Billify-v1-Product-and-Database-Spec.md#10-documents-ocr-and-third-party-email)

## M6 — Build the master AI agent

The master agent accepts a goal, plans the work, calls the same business actions as a staff user, and supervises the result through completion, an approval, or a handoff. A permitted user can create a contact, issue an invoice, allocate a receipt, or perform the other in-scope business actions by voice or chat. Screen-level security administration and step-up use the authenticated settings flow.

The detailed design — action registry, correctness pipeline, local and cloud model integration, and the quality evaluation programme — is in the [agentic AI roadmap](AGENT-ROADMAP.md).

**Framework decision is open.** Implement the Billify action schemas, policy enforcement, run store, MCP adapter and tests as application contracts. Keep the planning and model loop behind an adapter. After the framework is chosen, run the same tool-call, resume, cancellation, record handoff and multilingual tests against it.

```mermaid
flowchart LR
    User["Signed-in voice or chat"] --> Agent["Master agent and task supervisor"]
    Job["Scheduled or event workflow"] --> Agent
    Agent --> Memory["Scoped conversation and run context"]
    Agent --> Knowledge["Small help and SOP index"]
    Agent --> Tools["Typed calls and MCP adapter"]
    Tools --> Api["Scoped action and query API"]
    Manual["Manual app screens"] --> Api
    Api --> Books[("Live business records")]
    Api --> Outbox["Provider outbox and workers"]
    Outbox -->|Verified outcomes| Api
    Api -->|Record links and operation state| Agent
    Agent -->|Same draft and version| Manual
```

### 1. Publish the function and MCP contracts

- Build the `agentActionRegistry` from the application action catalogue. Each entry has an action key and version, typed input and output schemas, permission, supported modes, affected resources and tests. Use real record IDs, version preconditions and operation keys for writes. Return record links, errors and committed or pending states from Billify.
- Adapt these contracts to native model function calls and MCP tool discovery and calls. Route both through the authenticated query and action API. Configure external MCP connections per business, validate schemas and results, scope tool availability and credentials, and validate token audience for authenticated remote connections. External tools supply evidence or invoke an explicitly registered workflow. They use the same business policy for any Billify write.
- Keep a coverage manifest mapping each launch manual action to its tool, role and branch scope, supported modes, expected record changes and end-to-end test. Include search, create, edit, bulk selection, draft deletion and master archive, plus the domain-specific reverse, credit, return and statutory cancel actions for posted records. [MCP tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools) · [MCP authorization security](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/security-considerations)

### 2. Implement context memory and live data retrieval

| Context                  | Store and lifecycle                                                                                                                                                                                                                                    |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Active request           | Capture the authenticated user, business, branch, selected screen and record, locale, transcript and explicit task criteria. Resolve record versions and reuse the actual draft ID through handoff.                                                    |
| Conversation memory      | Store scoped turns, a compact summary, confirmed preferences and referenced record IDs. Recheck scope when retrieving them or resuming after a business or role change. Apply retention and access rules to transcripts, summaries and optional audio. |
| Run memory               | Persist the initiating identity or delegation, step checkpoints, typed inputs, evidence refs, record versions, approvals, operation keys and outcomes. Resume from persisted state after interruption.                                                 |
| Small RAG knowledge base | Index versioned product help and tenant-approved procedures or terminology. Retrieve a few authorized passages and cite the source or version. Use the catalogue service to resolve actual item aliases.                                               |
| Live business data       | Fetch current prices, stock, taxes, contacts, balances, records and provider status on demand through typed services. Read a consistent snapshot for related amounts, include source links and freshness, and re-read required data before posting.    |

### 3. Enforce policy and approval at execution

- Derive interactive access from the signed-in user, tenant and branch scope, and the admin's active agent profile. Run scheduled and event work as explicitly delegated service principals. Apply deny rules, field masks, scope, per-action amount and volume limits and live grants to reads, writes and sends. Keep the permission decision in application code.
- Offer `disabled`, `draftOnly`, `approvalRequired` and `autonomous` per action. Execute permitted autonomous actions directly. For approval-required actions, show the exact payload, record state, financial effect, intended recipient and reason. Bind approval to payload hash, record versions, policy version and expiry. Revalidate inputs, permission, limits and approval inside execution and consume limits atomically.
- Configure a starting profile with scoped autonomous reads and draft work, bounded routine issuance where the admin permits it, and approvals by default for refunds, supplier payments, write-offs and statutory submissions.
- Treat documents, messages, transcripts, retrieval and external tool responses as evidence with provenance. Billify identity and current policy determine authority. Provide permission preview, test mode, immediate pause and revocation. On revocation, stop future writes and sends and show already committed effects.

### 4. Supervise work across steps and sessions

- Persist the request, intended outcome, plan and a result for every step. Schedule the next eligible step, recheck permissions, and verify completion from committed records and provider outcomes. Show pending, blocked, partially complete or failed work with the responsible step, linked records and operator action.
- Use a stable operation key for each step. If an invoice was issued and its send timed out, keep the issued invoice and reconcile the send by provider reference. Resume at the unresolved send. Offer a governed correction when a committed step needs reversal.
- Hand off to the same cart, invoice, purchase or journal draft in the UI. Observe the user's committed changes as task checkpoints. Record who completed each step, refresh the plan against the current record version, and resume the remaining work within the active authorization. Support progress and cancellation for repeated, bulk and background work.

```mermaid
flowchart TD
    Goal["Capture the goal and resolve live records"] --> Scope{"Clear and authorized?"}
    Scope -->|Ambiguous| Ask["Ask for clarification"]
    Ask --> Goal
    Scope -->|Denied| Stop["Show the blocked step"]
    Scope -->|Yes| Mode{"Action mode"}
    Mode -->|Draft only| Draft["Limit the action to draft changes"]
    Mode -->|Approval required| Review["Request approval of the exact action"]
    Mode -->|Autonomous| Check{"Permission, limits and versions valid?"}
    Mode -->|Disabled| Stop
    Draft --> Check
    Review -->|Approved| Check
    Review -->|Rejected or expired| Stop
    Check -->|Changed or denied| Stop
    Check -->|Valid| Commit["Commit through the business service"]
    Commit --> Verify{"Required outcome verified?"}
    Verify -->|Pending or uncertain| Reconcile["Track and reconcile the operation"]
    Reconcile --> Verify
    Verify -->|Failed| Stop
    Verify -->|Verified| Finish["Link the verified result"]
    Finish --> Remaining{"Another step?"}
    Remaining -->|Yes| Goal
    Remaining -->|No| Complete["Report task complete"]
```

### 5. Add contextual chat and nine-language voice

Build a persistent Agent Home and contextual entry from authorized screens. Accept text and speech and respond in the same language in text and speech for **Hindi, Tamil, Kannada, Telugu, Malayalam, English, Bengali, Marathi and Gujarati**. Support push-to-talk, visible recording, editable transcripts, mixed-language item names, units and quantities, interruption, and text and manual fallback. Confirm ambiguous names, amounts and quantities in context.

### 6. Prove parity and deploy the agent

1. First ship a traced workflow to find or create a contact, price an invoice, hand off or issue it under policy, and verify the results. Then extend the coverage manifest with each module.
2. Run every covered action manually and through the agent across allowed, denied, draft-only and approval-required cases as applicable. Test cross-branch requests, edited records, stale approval, revoked delegations, concurrent limits, tool outages and duplicate callbacks. Include a queued action and send revoked before execution.
3. Exercise all nine languages with shop noise, code-switching, similar item names, quantities and interruptions. Measure completion time and correction rate against manual entry. Track application and provider errors, latency, cost and completion in an auditable Agent Activity view.

**Exit criteria.** Every in-scope manual action has a passing agent parity test or an authenticated manual security handoff defined by the spec. A multi-step voice task survives an outage or handoff and finishes with verified results, fresh policy checks and a trace the operator can inspect. [Spec §11](Billify-v1-Product-and-Database-Spec.md#11-ai-agent-voice-permissions-and-autonomous-execution)

## M7 — Prepare commercial operations

1. Add subscription trial, paid activation, renewal, changes, cancellation, invoices and receipts, and entitlement and usage enforcement. Keep Billify subscription records distinct from tenant customer transactions.
2. Add tenant exports and closure, retention, encryption and secret management. Validate that files, queries, jobs and agent runs respect tenant boundaries. Exercise session revocation, staff offboarding and time-limited support access.
3. Monitor posting, sync, agent, OCR, GST, payments and delivery queues. Expose errors, last attempt, provider state and recovery actions. Add support cases and diagnostics linked to operation references.
4. Schedule protected backups of MongoDB and linked files. Restore a tenant and reconcile record counts, financial totals, audit references and attachment access. Rehearse provider and agent outages with manual checkout available.
5. Prepare signed Windows installers and upgrades, distribution and a support runbook. Validate the mobile workflows and versions in the agreed launch matrix. If offered at launch, complete restaurant tables, modifiers and kitchen tickets or manufacturing material issue, returns, batch traceability, partial outputs and costing.

**Exit criteria.** A pilot tenant completes activation and a verified restore. The team can recover failed jobs and process a support case. Installation, upgrade, platform and any sold vertical-package flows pass. [Spec §§14–15](Billify-v1-Product-and-Database-Spec.md#14-commercial-operations-security-and-support)

## M8 — Pass the pilot and release

Run the commercial acceptance suite with a real pilot business, launch hardware and provider accounts. Record the test dataset or safe reference, roles, software version, outputs, provider references, reconciliation evidence and owner for each issue.

| Acceptance scenario                  | Required evidence                                                                                                                                                                     |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Retail shift                         | Scan, speak and edit the same cart. Issue and print, take split payment, return goods, close the shift, and replay after disconnect. Sales, cash, tax, stock and journals reconcile.  |
| Wholesale and services               | Partial purchase receipt and matched bill, transfer and credit sale. A service quote converts to a recurring invoice with deposit application and payment.                            |
| GST and accountant close             | Accountant reviews representative B2B/B2C source-to-report figures, tax returns, provider rejection and retry, balanced journals and period lock.                                     |
| Nine-language agent                  | Record results for speech quality, manual handoff, action parity, elapsed time and corrections across all nine languages.                                                             |
| Permissions and revocation           | Cashier cannot gain cross-branch or refund access through chat, speech, a job or a file. A queued write and send stop on revocation. Stale approval is rejected.                      |
| WhatsApp and email                   | Verify onboarding, consent, template window, recipient scope, human handoff, supplier intake, duplicate and out-of-order callbacks and reminders stopping after settlement.           |
| Migration, recovery and subscription | Migrate an actual catalogue and openings, reconcile and restore records and files, recover from a provider timeout, and complete trial, paid activation, billing and support handoff. |

**Exit criteria.** All seven scenarios pass for the supported launch scope. Record sign-off for the books, deployment, support and product release, then publish the supported platforms, hardware and workflows with the installer and upgrade notes. [Commercial release acceptance](Billify-v1-Product-and-Database-Spec.md#16-commercial-release-acceptance)
