# Billify v1 product and database specification

**USP**  Billify gives Indian businesses an autonomous accountant that listens and responds in nine languages, takes real actions on live business records, and hands the same work back to a manual screen whenever the user wants. The business admin decides what the agent can do on its own.

**One-line description**  Run GST billing, checkout, stock, payments, and accounts by voice, chat, barcode, or regular screens in one app.

**Commercial scope**  India-first, with micro and small retailers as the initial market. The shared v1 modules also cover small wholesale, distribution, and service businesses. The document groups launch features by screen and places the proposed MongoDB collections beside the features they support. Section 15 identifies the additional screens and records required if restaurants or production manufacturers are sold a specialised package at launch.

## 1. Shared data and posting rules

- **Database choice.** This design uses MongoDB with schema validation and an environment that supports multi-document transactions. Operational collections belong to one `businessId` unless marked global. `branchId` and `gstRegistrationId` are explicit on business records when relevant. Resolve all references in business scope. A user can belong to several businesses with separate permissions and separate books.
- **Schema notation.** The blocks specify principal fields, references, and domain states. `Id` means a MongoDB ID. `Instant` means UTC date-time. Use `LocalDate` for invoice, tax, statement, and reporting dates, interpreted in the business timezone. `Money` contains `{ amount: Decimal128, currency: ISO4217 }`. Quantities, rates, and exchange rates use `Decimal128`. Field names ending in `Id` reference the appropriate collection. `{type, id}` identifies a polymorphic reference. The server supplies identifiers and audit metadata. Optional fields are shown with `?` when their absence matters to the workflow.
- **Shared document fields.** Each mutable tenant record has `_id`, `businessId`, `createdAt`, `updatedAt`, `createdByPrincipalId`, and `version`. Append-only records carry `_id`, `businessId`, `createdAt`, and an actor or originating operation identifier. Record `schemaVersion` wherever data migrations require it.
- **One transaction path.** Screens, imports, the scanner, scheduled workflows, and the agent call the same domain actions. Example actions include `sales.invoice.issue`, `payments.receipt.record`, and `inventory.transfer.post`. Each action validates inputs, scope, permissions, limits, record version, and business rules. Final amounts come from the pricing, tax, and accounting services.
- **Atomic posting.** When required, commit the document state, journal, stock movements, balance updates, audit record, and outgoing task in one MongoDB transaction. Call payment, GST, email, and WhatsApp providers through queued workers after commit. Update provider status only from a verified response, callback, or lookup. Reconcile uncertain provider outcomes before resending.
- **Record lifecycle.** Drafts support edit and deletion under assigned permissions. Active masters support archiving. Posted financial and stock records preserve history and use linked reversals, returns, credit/debit notes, or statutory cancellation workflows. Reopening a period follows the accountant permissions and records the reason.
- **Separate document, payment, and delivery states.** A sales invoice can progress from `draft` to `issued` and later to `reversed` or `cancelled` through the applicable action. Track an invoice's outstanding balance through open items and allocations, GST submission through `gstSubmissions`, and communication delivery through the channel records. An invoice may be issued, partly paid, and undelivered at the same time.
- **Retries and concurrency.** `operationKey` identifies a business action across retries. Use unique keys and compare-and-set state transitions. Validate stock, open balances, and approved payloads again at execution. Give each counter a synchronisation cursor and each provider event a deduplication key.

```text
principals [global] { kind: user|service, userId?, serviceKey?, status }
actionOperations { operationKey, actionKey, payloadHash, principalId, source, targetRefs[], status, resultRefs[], errorCode?, completedAt? }
outboxEvents { operationId, eventKey, eventType, aggregateRef, payloadRef, status, attempts, nextAttemptAt, leaseUntil? }
integrationEvents { connectionId, provider, eventKey, signatureVerifiedAt, receivedAt, occurredAt?, payloadRef, status }
auditEvents { principalId, delegatedByPrincipalId?, agentRunId?, operationId?, source, actionKey, entityRef, changedFieldNames[], beforeRef?, afterRef?, policyVersion?, reasonCode?, outcome }
```

**Indexes and constraints**  Unique `(businessId, operationKey)`, `(businessId, eventKey)` on `outboxEvents`, and `(provider, connectionId, eventKey)` on `integrationEvents`. Index worker queues by status and next attempt time. Index audit events by business, entity, and created time. Apply schema validation to required keys, enum fields, numeric types, and document shape. Enforce cross-document rules in the transaction service. [MongoDB transactions](https://www.mongodb.com/docs/manual/core/transactions/), [MongoDB unique indexes and validation](https://www.mongodb.com/docs/manual/tutorial/unique-indexes-schema-validation/)

## 2. Home, organisation, people, and settings

### Features and screens

- **Home and global search.** Show today's sales, collections, overdue balances, stock exceptions, approvals, and integration errors. Search products, parties, documents, and transactions within access scope. Provide mobile-friendly screens for field tasks and a keyboard-first desktop POS for the counter. Open the agent from any authorised screen.
- **Business setup and switcher.** Create a business, select financial year and timezone, add branches and warehouses, and switch firms without mixing their data.
- **GST and numbering settings.** Assign registrations and place-of-supply defaults to branches. Configure document series, print layouts, business logos, terms, and approval defaults.
- **Team and roles.** Invite users as owner, admin, cashier, sales, stock, bookkeeper, or accountant. Set permissions at action, branch, and resource scope. Support session revocation and MFA, including step-up authentication for sensitive admin changes.
- **Agent settings.** Configure autonomous execution, access limits, approval rules, and background work from **Settings → AI Agent**. Section 11 defines these controls.

### Database schema

```text
users [global] { authSubject, name, email, verifiedPhone?, locale, status }
businesses { legalName, tradeName, baseCurrency, timezone, fiscalYearStart, ownerPrincipalId, status }  # _id is businessId
branches { code, name, address, gstRegistrationId?, defaultWarehouseId?, status }
gstRegistrations { gstin, legalName, stateCode, registrationType, effectiveFrom, effectiveTo?, status }
memberships { principalId, roleIds[], branchScope, status, invitedAt, acceptedAt? }
roles { name, permissions[{actionKey, scope, constraints?}], status }
businessSettings { defaultLocale, documentDefaults, retentionPolicy, agentDefaultPolicyId?, invoiceRoundingRule }
documentSeries { branchId?, gstRegistrationId?, fiscalYear, docType, prefix, nextNumber, status }
documentTemplates { docType, format, locale, branding, fieldLayout, terms, templateVersion, status }
```

**Constraints**  Unique membership per business and principal, branch code per business, and numbering-series identity per business, applicable registration, branch, fiscal year, and document type. Allocate final numbers through the document service. Scope searches and dashboard queries before computing totals or facets.

## 3. Customers, suppliers, CRM, and service work

### Features and screens

- **Customers and Suppliers → List and detail.** Maintain contacts, billing and shipping addresses, tax identifiers, payment terms, credit limits, opening balance links, preferred language, and communication preferences. Import, merge, and archive duplicates while preserving linked history.
- **Party detail → Activity and statements.** Show quotes, invoices, bills, payments, credits, documents, and overdue items. Filter and export by date or branch. Start a WhatsApp conversation or email from the same record.
- **CRM → Enquiries and follow-ups.** Capture enquiries from staff, forms, email, and WhatsApp. Assign an owner, track stages and tasks, and convert a lead to a party or quote.
- **Services → Projects and time.** Track billable time, costs, or milestones. Prepare retainers, milestone invoices, and recurring bills from agreed terms. Tag spend and revenue for project profitability.

### Database schema

```text
parties { code, roles: [customer|supplier], displayName, legalName?, taxIds[], addresses[], defaultCurrency, paymentTermDays, creditLimit?, priceListId?, preferredLocale, status, mergedIntoPartyId? }
partyContacts { partyId, name, email?, phoneE164?, role?, preferredLocale?, isPrimary, status }
leads { partyId?, source, sourceRef?, name, contactSnapshot, stage, assignedPrincipalId, expectedValue?, nextFollowUpAt?, convertedQuoteId? }
tasks { title, entityRef, assignedPrincipalId, dueAt, status, completionNote? }
projects { partyId, code, name, billingMethod, costCentreId?, status, startsOn?, endsOn? }
projectMilestones { projectId, name, dueOn?, billableAmount, status, billedDocId? }
timeEntries { projectId, principalId, workDate, durationMinutes, billableRate?, status, billedDocId? }
```

**Constraints**  Unique customer/supplier code within a business. Index normalised names and contact identifiers for matching. Use a merge map to redirect new work to the retained party. Keep the historical identity snapshot on each issued document. Calculate opening balances from opening journals and open items.

## 4. Sales, quotes, invoices, returns, and document delivery

### Features and screens

- **Sales → Quotes and pro formas.** Create branded quotations and pro forma invoices, record acceptance and revisions, and convert accepted items to a sales order or invoice.
- **Sales → Orders and dispatch.** Track sales orders, partial fulfilment, delivery challans, and outstanding quantities. Issue the linked invoice against fulfilled or authorised quantities.
- **Sales → Invoices.** Support B2B, B2C, GST and non-GST billing, and bills of supply where appropriate. Include goods and services, discounts, freight, tax-inclusive pricing, rounding, notes, and multi-currency with exchange-rate snapshots.
- **Sales → Recurring invoices and retainers.** Schedule repeat drafts or issuance according to policy. Apply deposits and retainers to invoices while preserving available balances.
- **Sales → Returns and corrections.** Process full or partial returns, credit/debit notes, and the applicable cancellation or reversal. Link affected tax, stock, and refund records to the sale.
- **Invoice detail → Print, Share, and Activity.** Preview, duplicate, download, print, or share PDF, email, WhatsApp, or secure link. Show document revisions, payment balance, submission status, and delivery history. Scope recipient links to the intended document, with expiry or revocation.

### Database schema

```text
salesDocuments { docType: quote|proForma|salesOrder|challan|invoice|billOfSupply|creditNote|debitNote|salesReturn, number?, seriesId?, status, partyId?, partySnapshot, branchId, gstRegistrationId?, fiscalYear, issuedOn?, dueOn?, placeOfSupply?, currency, fxRate?, lines[SalesLine], taxBreakdown[], subTotal, discountTotal, taxTotal, rounding, grandTotal, sourceChannel, postingOperationId?, posSaleId?, templateVersion?, postedAt? }
SalesLine { lineId, itemId?, itemSnapshot, warehouseId?, quantity, unitId, baseQuantity, rate, discount, taxCodeSnapshot, batchAllocations[], serialIds[], lineTotal }
documentLinks { fromRef, toRef, relation: converts|fulfils|corrects|returns|reverses, lineAllocations[{fromLineId,toLineId,quantity?,amount?}] }
recurringRules { partyId, sourceDocId, schedule, nextRunAt, policyId?, generationMode, status }
shareLinks { entityRef, recipientContactId?, tokenHash, expiresAt, revokedAt?, createdByPrincipalId }
documentRenders { entityRef, entityVersion, templateVersion, format, locale, fileId }
```

**Constraints**  Unique issued number within the configured series and financial year. Document links limit cumulative fulfilment, billing, and return quantities. Lock the posted parties, items, pricing, and tax snapshots. Record collections in payments and allocations so balances reconcile independently of document delivery.

## 5. POS, counter hardware, and offline checkout

### Features and screens

- **Counter → Checkout.** Start a walk-in or named sale, scan or search items, accept voice input, park and resume carts, apply authorised discounts, and record split tenders.
- **Counter → Scan and print.** Support tested USB/Bluetooth barcode readers, mobile camera scanning, thermal receipts, cash drawers, and a supported weighing scale for sales by weight.
- **Counter → Shift and cash.** Record opening float, paid-in/paid-out, shift close, expected versus counted cash, and variances by cashier and counter.
- **Counter → Return or exchange.** Find the original sale, adjust inventory and tax through the sales return flow, and record the refund separately from the returned goods.
- **Counter → Offline and sync status.** Cache the approved catalogue, prices, tax rules, and hardware setup on enrolled devices. Persist eligible manual sales locally, print them with the correct transaction or draft identifiers, and reconcile sales on reconnect. Display pending receipts, retryable errors, and stock reconciliation exceptions. Mark any online payment or statutory action that still needs external confirmation.

### Database schema

```text
posCounters { branchId, code, name, warehouseId, defaults, status }
posDevices { counterId, deviceKey, devicePublicKey?, hardwareConfig, lastSeenAt, status }
posShifts { counterId, deviceId, cashierPrincipalId, openedAt, openingCash, expectedCash?, countedCash?, closedAt?, status }
cashMovements { shiftId, type: opening|paidIn|paidOut|closeAdjustment, amount, reason, operationId }
posSales { shiftId, deviceId, saleKey, status, draftLines[], invoiceId?, tenderIntentIds[], localCreatedAt?, syncedAt? }
offlineAllocations { deviceId, seriesId, allocationKey, reservedRange?, ruleSnapshotVersion, validThrough, status }
deviceSyncOperations { deviceId, clientOperationId, posSaleId?, localSequence, payloadHash, operationId?, status, conflictType?, resolutionRef? }
```

**Constraints**  Unique `(businessId, deviceId, saleKey)` and `(businessId, deviceId, clientOperationId)`. Allow one active shift per counter when configured. Reserve non-overlapping device number ranges only for workflows approved for offline finalisation. Use a locally unique draft ID for other cases. Resolve inventory and payment exceptions explicitly on sync, preserving the original sale and its history. Keep the multi-counter POS path independent of speech or model availability. [Vyapar POS hardware guide](https://vyaparapp.in/guides/how-to-do-pos-billing-with-vyapar), [myBillBook barcode workflow](https://mybillbook.in/s/features/barcode-generation-and-scanning/)

## 6. Catalogue, stock, and replenishment

### Features and screens

- **Items → Catalogue.** Manage goods, services, SKUs, categories, variants, photos, HSN/SAC, tax defaults, size and pack conversions, and item aliases for voice search. Map multiple valid barcodes to one item or pack unit.
- **Items → Price lists and schemes.** Maintain retail and trade prices, party price lists, minimum quantities, percentage or fixed discounts, and promotions such as buy-ten-get-one. Define precedence and dates for overlapping prices and offers.
- **Inventory → Stock by location.** Show on-hand, reserved, in-transit, and available stock. Keep a movement history with links to source sales, purchases, adjustments, and returns.
- **Inventory → Batches, expiry, and serials.** Track manufacturing and expiry dates, identify returned units, and look up warranty information. Show available quantity by batch.
- **Inventory → Transfers, counts, and adjustments.** Move stock between locations with separate dispatch and receipt where needed. Count physical stock, explain variances, and post authorised corrections for losses or damage.
- **Inventory → Reorder and valuation.** Configure reorder and target levels by location. Convert replenishment proposals to purchase orders. Report consistent stock cost, valuation, item margin, and ageing.

### Database schema

```text
items { sku, name, kind: goods|service, categoryId?, parentVariantItemId?, attributes, baseUnitId, taxCodeId?, saleRate, purchaseRate?, stockTracking, batchTracking, serialTracking, status }
itemCategories { name, parentCategoryId?, status }
units { code, name, precision, status }
itemUnits { itemId, unitId, numerator, denominator, isDefaultPurchase?, isDefaultSale? }
itemIdentifiers { itemId, unitId?, kind: barcode|alias, normalisedValue, locale?, status }
priceLists { name, currency, effectiveFrom, effectiveTo?, priority, status }
priceListEntries { priceListId, itemId, unitId, minQuantity, rate, effectiveFrom, effectiveTo? }
tradeSchemes { name, eligibleItems[], partyScope, minQuantity, benefit, priority, startsAt, endsAt, status }
warehouses { branchId, code, name, status }
stockBatches { itemId, batchCode, manufacturedOn?, expiresOn?, supplierPartyId? }
stockSerials { itemId, serial, warehouseId?, purchaseDocId?, warrantyEndsOn?, status }
stockMovements { itemId, warehouseId, batchId?, serialId?, quantityDelta, reservationDelta?, valuationDelta, movementType, valuationMethod, sourceRef, sourceLineId, postingOperationId, effectiveAt }
stockBalances { itemId, warehouseId, batchId?, onHand, reserved, inventoryValue, lastMovementId }
stockTransfers { fromWarehouseId, toWarehouseId, status, lines[], dispatchedAt?, receivedAt?, dispatchOperationId?, receiptOperationId? }
stockCounts { warehouseId, status, countedAt?, lines[{itemId,batchId?,expected,counted,reason?}], postingOperationId? }
stockAdjustments { warehouseId, status, reason, lines[{itemId,batchId?,quantityDelta,valuationDelta?}], sourceRef?, postingOperationId? }
reorderRules { itemId, warehouseId, minQuantity, targetQuantity, preferredSupplierPartyId?, status }
```

**Constraints**  Unique SKU and active scannable barcode identity per business. Allow shared spoken aliases and ask for clarification when several items match. Unique balance per item, location, and batch or no-batch key. Select weighted-average costing for v1 and publish the same valuation in finance and inventory. Rebuild balance projections from posted movements and reconcile against the inventory ledger. Index movements by item, location, and effective date. [BUSY distribution features](https://busy.in/accounting-software/fmcg/), [Refrens inventory](https://www.refrens.com/inventory-management-software)

## 7. Purchases, payables, and expenses

### Features and screens

- **Purchases → Orders.** Create and approve purchase orders from staff, the agent, or reorder proposals. Track ordered, received, billed, and outstanding quantities.
- **Purchases → Goods receipts.** Record partial and full receipts, batches and serials, shortages, and damaged items. Update available stock through the receipt posting.
- **Purchases → Bills and matching.** Record supplier bills, including non-stock services. Match against purchase orders and receipts, show discrepancies, and capitalise eligible landed costs according to configured rules.
- **Purchases → Returns and credits.** Return goods, record supplier credits, and link the financial and stock movements to the original procurement events.
- **Expenses → Claims, receipts, and recurring expenses.** Capture petty cash, travel, bills, and subscriptions. Categorise, attach proof, approve when policy requires it, and reimburse or record as payable.
- **Purchases and Expenses → Review queue.** Review manually uploaded, emailed, or WhatsApp-forwarded documents with OCR matches, duplicate checks, and an option to let an approved agent workflow post validated low-risk documents.

### Database schema

```text
purchaseDocuments { docType: purchaseOrder|goodsReceipt|supplierBill|purchaseReturn|supplierCredit, number?, supplierDocNumber?, partyId, partySnapshot, branchId, warehouseId?, gstRegistrationId?, orderDate?, billDate?, dueOn?, currency, fxRate?, status, lines[{lineId,itemId?,quantity,unitId?,baseQuantity?,rate,taxSnapshot,batchAllocations[],serialIds[],costAllocations[]}], totals, sourceIntakeId?, postingOperationId? }
purchaseMatches { billId, billLineId, purchaseOrderId?, orderLineId?, goodsReceiptId?, receiptLineId?, matchedQuantity?, matchedValue?, variance, resolution, approvedByPrincipalId? }
expenses { refNumber?, payeePartyId?, employeePrincipalId?, expenseAccountId, incurredOn, taxSnapshot?, grossAmount, branchId, projectId?, attachmentIds[], recurrenceRuleId?, status, postingOperationId? }
expenseRules { schedule, expenseDefaults, generationMode, nextRunAt, status }
```

**Constraints**  Flag duplicate supplier invoice identifiers across the scoped supplier, registration, and period. Bound cumulative receipt and billing matches to quantities, with an explicit resolution for discrepancies. One stock receipt per quantity. A matched supplier bill updates liability and any legitimate valuation difference, while stock already received stays counted once. A direct bill may post the receipt when that quantity has no prior receipt. Shared document links and intake IDs retain provenance. [Zoho Books purchase matching and approvals](https://www.zoho.com/in/books/accounting-software-features/)

## 8. Collections, supplier payments, refunds, and banking

### Features and screens

- **Payments → Receive money.** Accept or record cash, card, bank transfer, UPI, and gateway receipts. Support split tender, partial settlement, advances, credits, and allocation across multiple invoices.
- **Payments → Pay suppliers and reimburse staff.** Record outgoing payments, withholding, and settlement references. Where a payment provider supports initiation, show the amount, verified destination, provider outcome, and settlement trail.
- **Payments → Refunds.** Start a partial or full refund against a verified original payment. Track provider approval and reversal separately from the sales return or credit note.
- **Collections → Outstanding and reminders.** Show customer ageing, credit exposure, invoice histories, and follow-up schedules. Stop reminders when the invoice is settled, disputed, or the channel is no longer permitted.
- **Banking → Statements and matching.** Import CSV/OFX or a supported bank feed. Match one or many transactions, handle bank charges and gateway fees, and show reconciliation differences.

### Database schema

```text
moneyAccounts { branchId?, ledgerAccountId, kind: cash|bank|gatewayClearing, name, maskedReference?, currency, status }
paymentIntents { direction, partyId?, targetRef?, providerConnectionId?, requestedAmount, providerIntentId?, clientReference, state: created|pending|confirmed|failed|expired|unknown, expiresAt?, verifiedAt? }
payments { direction: inbound|outbound, kind: receipt|supplierPayment|refund|reimbursement|transfer, partyId?, amount, baseAmount, paidOn, moneyAccountId, method, providerConnectionId?, providerPaymentId?, paymentIntentId?, originalPaymentId?, postingOperationId?, status }
paymentAllocations { paymentId, targetRef, appliedAmount, baseAmount, appliedOn, reversalOfAllocationId?, status }
openItems { partyId, sourceRef, direction: receivable|payable, currency, originalAmount, openAmount, dueOn, status, disputeStatus? }
bankStatementImports { moneyAccountId, fileId?, providerCursor?, statementDateRange, status, importedCount }
bankTransactions { moneyAccountId, importId?, externalTransactionId?, fallbackFingerprint?, postedOn, amount, description, matchStatus }
bankMatches { bankTransactionId, targetRef, amount, status, confirmedByPrincipalId?, confirmedAt? }
reminderRules { partyScope, documentScope, channel, offsetFromDueDate, cadence?, quietHours?, messageTemplateRef, enabled }
reminderJobs { ruleId, openItemId, scheduledAt, occurrenceKey, status, outboundMessageId?, skippedReason? }
```

**Constraints**  Unique provider transaction ID per connection when present and unique reminder occurrence per business. Check allocations and refunds against remaining amounts as part of the write transaction. When an outcome is unknown, query the provider before retrying. Payment screenshots and customer messages can open a reconciliation task. Verified provider events or authorised accounting entries settle a balance.

## 9. GST, accounting, reports, and accountant workspace

### Features and screens

- **GST → Settings and validation.** Configure registration, HSN/SAC, supply treatment, tax rates and effective dates, place of supply, reverse charge, and TDS/TCS handling as applicable. Verify GSTIN where a connected service supports it.
- **GST → E-invoices and e-way bills.** Prepare, submit, check status, and cancel where permitted through an authorised integration. Display IRN, signed QR code, e-way bill number, submission response, validation errors, and any retry in progress.
- **GST → Returns and reconciliation.** Produce reviewable GSTR-1 and GSTR-3B working reports and filing exports. Match purchases against GSTR-2B, flag discrepancies for accountant review, and support IMS actions where integrated.
- **Accounting → Chart, journals, and ledgers.** Manage accounts, opening entries, vouchers, journals, cost centres, and period close. Post sales, purchases, receipts, write-offs, and stock adjustments to the same double-entry engine.
- **Reports → Finance and operations.** Provide profit and loss, balance sheet, trial balance, cash flow, ageing, stock, sales, tax and margin reports. Filter by date, registration, branch, warehouse, and project where relevant. Drill down to the source and export CSV/XLSX or PDF.
- **Accountant workspace → Close and review.** Share data scoped to the accountant role, view exception queues, post approved adjustments, export schedules, and close or reopen periods under policy.

### Database schema

```text
taxCodes { code, hsnSac?, treatment, components[{taxType,rate}], effectiveFrom, effectiveTo?, rulesetVersion, status }
gstinChecks { gstin, connectionId, checkState, matchedLegalName?, registrationStatus?, checkedAt, expiresAt? }
gstSubmissions { gstRegistrationId, targetRef, kind: eInvoice|eWayBill|return|imsAction, requestKey, status, externalReference?, irn?, eWayBillNumber?, signedQrFileId?, requestFileId?, responseFileId?, submittedAt?, acknowledgedAt?, cancelledAt?, errorCode? }
gstReturnRuns { gstRegistrationId, taxPeriod, returnType, revision, status, dataCutoffAt, workingFileId?, submissionId? }
gstPurchaseImports { gstRegistrationId, taxPeriod, source: gstr2b|ims, fileId, importedAt, status }
gstPurchaseMatches { importId, sourceRowKey, supplierGstin, reference, expectedTax, matchedBillId?, matchStatus, variance, reviewStatus, imsDecision?, actionSubmissionId? }
ledgerAccounts { code, name, accountType, parentId?, normalSide, currency?, status }
accountingPeriods { fiscalYear, startsOn, endsOn, status: open|locked, lockedAt?, lockedByPrincipalId? }
costCentres { code, name, parentId?, status }
journals { journalNo, effectiveOn, branchId?, periodId, sourceRef, eventType, postingOperationId, reversalOfJournalId?, lines[{accountId,partyId?,costCentreId?,projectId?,baseDebit,baseCredit,transactionMoney?,fxRate?}], status }
reportRuns { reportType, filters, scope, dataCutoffAt, requestedByPrincipalId, status, fileId?, expiresAt? }
```

**Constraints**  Each posted journal balances in base currency. Unique journal posting for the intended source event and operation. Use a linked reversal for corrections and a transactional period check for every posting. Scope GST references by registration and use unique request keys for external submissions. Report estimates from open or incomplete workflows as such, and maintain a drill-down to the posted records. [GSTN e-invoice overview](https://tutorial.gst.gov.in/downloads/news/e_invoice_overview.pdf), [Official e-way bill system](https://docs.ewaybillgst.gov.in/), [TallyPrime feature guide](https://help.tallysolutions.com/tallyprime-get-started/), [Zoho Books India GST and accounting](https://www.zoho.com/in/books/accounting-software-features/)

## 10. Documents, OCR, and third-party email

### Features and screens

- **Documents → Upload and preview.** Upload PDF, image, and supported spreadsheet files from desktop or mobile. Preview originals and link them to invoices, expenses, receipts, orders, or stock records.
- **Document Inbox → Extract and match.** Read supplier, invoice number, date, line items, amounts, tax, and units. Match the extracted data against parties, items, orders, and receipts. Highlight uncertainty, arithmetic discrepancies, and possible duplicates beside the original.
- **Document Inbox → Route or post.** Send the extracted document to Purchases or Expenses. Let staff correct it manually or let an authorised workflow post a validated entry. Store field provenance so a reviewer can see which source page or region supplied the value.
- **Settings → Email provider.** Connect a transactional sending provider and a business-specific inbound address or approved mailbox. Verify sender configuration, restrict inbound routes where desired, and keep credentials in a server-side secret store.
- **Email Inbox and document detail.** Receive attachments into the document inbox. Send invoices, quotes, purchase orders, receipts, statements, and reminders. Show message status, delivery, bounce, and replies or threading where supported.
- **Document and email history.** Track original file, extraction version, edits, send attempts, and source record links. Apply retention by file type and source.

### Database schema

```text
integrationConnections { provider, channel, scope, providerAccountId, credentialsRef, status, health, lastVerifiedAt? }
files { objectKey, contentHash, filename, detectedMimeType, sizeBytes, scanStatus, origin, sourceRef?, retentionClass, expiresAt?, status }
fileLinks { fileId, entityRef, relation, accessClass }
documentIntakes { fileId, channel: manual|email|whatsapp|import, sourceRef?, senderRef?, kind, status, candidatePartyId?, targetRef?, duplicateOfIntakeId?, postingOperationId? }
ocrExtractions { intakeId, attemptNo, processorVersion, extractedFields, extractedLines[], evidenceLocations[], confidenceByField, matchCandidates[], reviewState, correctedFields?, reviewedByPrincipalId? }
emailDomains { connectionId, senderDomain, status, verifiedAt? }
emailRoutes { connectionId, routeAddress, branchId?, senderPolicy, defaultDocType, enabled }
emailThreads { routeId?, relatedPartyId?, subject, assigneePrincipalId?, state }
emailMessages { connectionId, threadId?, direction, providerMessageId?, from, to[], subject, bodyRef?, attachmentIds[], entityRefs[], deliveryState, outboundJobId?, occurredAt }
outboundJobs { connectionId, channel, recipientRef, entityRef?, messageRef?, operationKey, scheduledAt, state, providerMessageId?, attemptCount, errorCode? }
```

**Constraints**  Store file bytes in private object storage and metadata in MongoDB. Scan inbound media and provide authorised, short-lived download links. Use file hashes to suggest duplicates and source identifiers to prevent repeat ingestion. Canonicalise provider events and deduplicate them before sending or receiving work. Treat message text, document content, and extracted fields as business data. Posting authority comes from the authenticated user or an active admin-approved rule.

## 11. AI Agent, voice, permissions, and autonomous execution

### Features and screens

- **Agent Home and contextual assistant.** Accept voice and typed commands in Hindi, Tamil, Kannada, Telugu, Malayalam, English, Bengali, Marathi, and Gujarati. Reply in the same language, in text and speech. Support mixed-language item names, local aliases, pack sizes, units, numeric confirmation, and editable transcripts.
- **Live business knowledge.** Read current records through scoped, typed queries at execution time. Answer with linked invoices, stock balances, or reports and an as-of timestamp. Combine transactional reads into a consistent snapshot when several values must agree. A saved chat or search index may help locate records, while live business services supply current values.
- **Autonomous CRUD across the product.** Give the agent discoverable read, create, update, and delete/archive tools for the same business entities that staff operate from screens. For issued invoices, posted journals, and submitted tax documents, expose the corresponding domain actions such as reverse, credit, cancel, or amend. Include bulk actions with explicit record selection and progress. See the action examples below.
- **Multi-step workflows and schedules.** Execute sequences that span modules, such as checking low stock, drafting purchase orders, and sending permitted supplier messages. Trigger workflows by schedules or business events. Store progress and resume from a completed step. Present any failed or still-pending step and the operator action needed.
- **Live document handoff.** Open the same invoice, cart, purchase, or journal draft on the manual screen. Continue from the updated version after a person edits it. Resolve changes explicitly if an executing agent step would overwrite someone else's edit.
- **Admin → AI Agent Access.** Configure named profiles for a branch, job, or role. Grant or deny individual actions and fields, choose customer/vendor scope, set amount and volume limits, and pick a mode for each action. Modes are `disabled`, `draftOnly`, `approvalRequired`, and `autonomous`. Include permission preview by user and profile, test mode, immediate pause, and revocation. Route admin security changes through the authenticated settings screen.
- **Approvals → Review and decide.** Show exact inputs, current record state, financial effect, recipient, and reason. Allow correction, approve, reject, or expire. An approval binds to the action payload, record versions, and policy version. Configured actions in autonomous mode execute directly when the rules pass.
- **Agent Activity → Inspect and recover.** Show the user or job that authorised the run, its steps, exact record changes, and outcome. Link to original evidence and any corrective transaction. Monitor processing errors, escalations, spend, and model or speech availability.
- **Voice privacy and availability.** Offer push-to-talk and visible audio state, tenant controls for audio and transcript retention, and text/manual fallback. Treat speech on shared counters as input from the signed-in session. Apply the same re-authentication rules that the manual action uses where required.

### Effective access and execution rules

1. **Interactive run.** The available action set is the intersection of the signed-in user's permissions, the agent profile, and tenant and branch scope. Apply field restrictions to reads and outputs as well as writes. A rule denial overrides a grant. Bind the initiating identity to the run.
2. **Background run.** The admin explicitly assigns a scoped service principal and policy to each scheduled or event-driven workflow. Revoking that delegation pauses further writes, approvals, and sends. An inbound customer or supplier message can trigger only the workflow grant associated with that route.
3. **Write path.** The model proposes a typed action. The server parses and validates input, resolves referenced records in scope, evaluates the current policy and action limits, checks freshness, and calls the same business service as the manual UI. Untrusted documents and messages provide evidence and fields for this process. Authorisation comes from the user or the configured workflow delegation.
4. **Recheck at commitment.** Check permission, policy version, limits, and record versions again at execution. Bind approval to the canonical payload hash. Consume spending or volume limits atomically where they apply to prevent concurrent workflows from exceeding a cap.
5. **Multi-step recovery.** Record each domain action with its own deterministic operation key and outcome. Some steps, such as customer delivery or a registered e-invoice, have external effects. Show partial completion and allow a domain correction where appropriate. Resume from the first unresolved step rather than replaying a successful one.

### Example action decisions

| Domain action | Screen | Suggested starting mode for the first admin policy |
|---|---|---|
| Read stock, invoices, dues, and financial reports | Home, Inventory, Sales, Accounting | Autonomous within data and field scope |
| Create or edit a draft quote, bill, or expense, or delete an unissued draft | Sales, Purchases, Expenses | Autonomous within scope |
| Create a minimal customer, add a unit alias, or archive an unused master | Parties, Items | Configure by action. Quoted prices and historical references retain their snapshots. |
| Issue a validated routine invoice and send the permitted receipt | POS, Invoice detail | Autonomous under amount, branch, and recipient rules set by the admin |
| Record a confirmed receipt or reconcile an exact bank match | Payments, Banking | Autonomous for supported evidence and configured limits |
| Post a supplier bill from an approved sender and matching receipt | Document Inbox, Purchases | Autonomous under duplicate, amount, match, and variance rules |
| Initiate a supplier payment, issue a refund, post a write-off, or submit a statutory document | Payments, Inventory, GST | Approval required by default. Admin can delegate permitted actions within provider and product controls. |
| Change agent grants or sensitive integration settings | Settings | Dedicated authenticated admin action |

### Database schema

```text
agentActionRegistry [global] { actionKey, module, entityType, operation, schemaVersion, inputSchemaRef, outputSchemaRef, requiredPermission, supportedModes[], dataClassification }
agentProfiles { name, status, policyId, allowedChannels[], assignedPrincipalIds[], defaultLocale, voiceConfig, backgroundEnabled }
agentPolicies { name, activeVersion, publishedByPrincipalId, publishedAt, status }
agentPolicyVersions { policyId, version, rules[{ruleId,actionKey,effect,mode,branchScope,entityScope,fieldMask,amountLimit?,volumeLimit?,constraints?,approverRoleIds?}], riskDefaults, createdByPrincipalId }
agentDelegations { profileId, servicePrincipalId, grantedByPrincipalId, scope, policyId, expiresAt?, revokedAt?, status }
agentUsageBuckets { policyId, ruleId, scopeKey, windowStart, attemptCount, executedAmount, currency? }
agentConversations { profileId, principalId, locale, currentEntityRef?, status, retentionUntil? }
agentTurns { conversationId, actor, inputMode, locale, textRef?, speechFileId?, confidence?, sourceRef?, relatedRecordRefs[], timestamp }
agentRuns { profileId, triggerType, triggerRef?, initiatingPrincipalId, delegationId?, policyVersion, status, startedAt, finishedAt?, resultRefs[], failureReason? }
agentRunSteps { runId, stepKey, actionKey, typedInputRef, payloadHash, operationKey, policyDecision, evidenceRefs[], targetVersions[], approvalId?, status, resultRefs[], errorCode? }
approvals { requestRef, actionKey, payloadHash, targetVersions[], policyVersion, requestedByPrincipalId, approverRoleIds[], expiresAt, state, decidedByPrincipalId?, decidedAt?, rationale? }
automationRules { profileId, delegationId, name, trigger, workflowSteps[], timezone, enabled, nextRunAt?, version }
automationJobs { ruleId, occurrenceKey, triggerRef?, runId?, scheduledAt, status, attempts, nextAttemptAt }
```

**Constraints**  Unique `(businessId, policyId, version)`, `(businessId, runId, stepKey)`, and `(businessId, ruleId, occurrenceKey)`. Use conditional updates for approval, step execution, and policy counters. Index approvals by business, state, and expiry. Keep original requests and model evidence under the same access and retention controls as the data they reference. A release coverage manifest should match every in-scope manual business action to the equivalent agent action, permission, and end-to-end test. [Refrens MCP action benchmark](https://www.refrens.com/en-in/refrens-mcp)

## 12. WhatsApp Business integration

**Product decision**  Use the WhatsApp Business Platform for business-number onboarding, document delivery, collections, customer support, and purchase intake. The full autonomous accountant lives inside Billify. WhatsApp workflows act on specific items such as sharing an invoice, checking the status of a verified customer's order, or routing a supplier's bill to the document inbox. Admins can delegate these tasks to the agent using the same action and channel policies as the manual screens.

### Features and screens

| Feature | Application area | Short description |
|---|---|---|
| Connect a business number | Settings → Integrations → WhatsApp | Use Meta Embedded Signup directly or through the selected provider. Associate the number and messaging account with the correct Billify business and branch routing. Show connection health, reconnect, and disconnect. |
| Business profile and routing | WhatsApp Settings | Set default staff queue, customer support details, branch routing, default locale, and business hours. |
| Customer and supplier consent | Party detail → Communications, POS, customer portal, inbox | Record the recipient, chosen message purpose, source, timestamp, and evidence of opt-in. Allow users to update preferences and apply opt-outs before scheduled sends run. |
| Template management | Settings → WhatsApp Templates | Submit or sync language variants, provider category, approval state, and parameter mapping. Validate placeholders and send tests to authorised test recipients. |
| Share documents manually or by agent | Invoice, Quote, Purchase Order, Receipt, Statement, Delivery, and Credit Note detail | Send the chosen PDF or secure link to the verified recipient. Include authorised invoice or payment context and show manual or agent origin in history. |
| Payment links and collections | Invoice detail, Outstanding, Collections | Send an invoice-specific UPI or gateway link, balance reminder, or payment receipt. Recheck the open amount, opt-in, dispute state, and quiet hours immediately before sending. |
| Order and delivery updates | Sales Orders, Dispatch | Send quote acceptance references, order confirmations, dispatch status, and delivery notes using approved message formats where required. |
| Shared inbox and staff handoff | WhatsApp → Inbox | Assign threads by business, branch, or team. Show unread messages and linked customers, invoices, and orders. Let staff take over from automation and respond from the same thread. |
| Customer self-service | WhatsApp Inbox and customer portal | Help a verified customer retrieve their own invoice or receipt, see their order status, ask for a payment link, or request a callback. Use an authenticated or recipient-scoped link for sensitive details. |
| Enquiry and order intake | WhatsApp Inbox, CRM, Sales Orders | Convert incoming customer requests into linked leads, quotes, or draft sales orders. Confirm customer and item matches before using an authorised rule to proceed. |
| Supplier bill intake | WhatsApp Inbox, Documents, Purchases | Accept PDF or image bills from approved routes, create the document intake, and run OCR and purchase matching. Apply the business's review or autonomous posting policy. |
| Voice notes for specific workflows | WhatsApp Inbox and Document Inbox | Transcribe supported voice notes in the configured languages to route enquiries, capture order details, or prepare a task. Preserve the original audio under the configured retention rules. |
| Event-driven sends | Automation Rules | Trigger receipts on verified payment, reminders on due dates, purchase orders on approved replenishment, and dispatch updates on state change. Link each send to its source event. |
| Delivery and failure handling | WhatsApp Inbox, record activity, Integrations Health | Record queued, accepted, sent, delivered, read where available, failed, and unknown outcomes. Show bounce or template errors. Retry transient failures and reconcile ambiguous sends before deciding to resend. |
| Consent-aware fallback | Collections, document detail | Use separately authorised email delivery when WhatsApp is unavailable or the WhatsApp route is disallowed. Show the reason and channel so staff can correct the contact or template. |

### WhatsApp sending and identity rules

- **Session and templates.** Use the latest eligible inbound customer message to calculate the 24-hour service window. Outside it, require an approved template of the correct provider category and language. Re-evaluate eligibility at send time, including template approval, consent, opt-out, and account status.
- **Identity.** Resolve incoming events by the connected phone number ID and the provider's business-scoped contact ID when present. Keep a normalised phone reference where available. Verify that the sender is entitled to the linked party records before sharing documents or financial details. Staff instructions in WhatsApp are channel-specific workflows whose authorisation comes from a verified Billify identity and active delegation.
- **Automation boundary.** Configure a direct route to a human for automated conversations. Keep customer and vendor assistance within the merchant's business workflow. Use WhatsApp content for the authorised workflows and keep it out of shared model training pipelines. Confirm the proposed channel functionality and processing arrangements with the selected provider before enabling it for commercial accounts.
- **Webhook and send lifecycle.** Verify webhook signatures, map events to their connection, persist deduplicated events, and process asynchronously. Track inbound and provider status timestamps separately. Apply delivery transitions by provider event and ordering rules so delayed callbacks cannot roll back a delivered state. Stop or reroute queued sends on disconnect or opt-out according to the channel policy.

Meta documents the 24-hour window, consent, human escalation, templates, onboarding, and webhook payloads. Its business solution terms also govern when AI functionality may be offered through the channel and how channel data can be used. [WhatsApp messaging policy](https://business.whatsapp.com/policy), [WhatsApp Business Solution Terms](https://www.whatsapp.com/legal/business-solution-terms/), [Embedded Signup](https://developers.facebook.com/documentation/business-messaging/whatsapp/embedded-signup/overview), [WhatsApp webhooks](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/overview), [Meta template reference](https://developers.facebook.com/docs/graph-api/reference/whats-app-business-account/message_templates/)

### Database schema

```text
whatsappAccounts { connectionId, metaBusinessPortfolioId?, messagingAccountId, metaWhatsappAccountId?, phoneNumberId, displayNumber?, displayName?, providerMode, onboardingStatus, lastHealthCheckAt?, defaultQueueId?, branchId?, webhookState, defaultLocale }
whatsappIdentities { accountId, providerScopedContactId?, phoneE164?, partyContactId?, identityState, verifiedAt?, verifiedByPrincipalId? }
channelConsentEvents { channel, identityRef, purpose, event: optIn|optOut, source, sourceRef?, evidenceFileId?, occurredAt, recordedByPrincipalId }
channelPreferences { channel, identityRef, purpose, state, effectiveAt, lastConsentEventId, locale?, preferredDelivery? }
whatsappTemplates { accountId, providerTemplateId?, name, locale, category, providerStatus, components[], parameterSchema, templateRevision, lastSyncedAt }
inboxQueues { channel, name, branchId?, eligibleRoleIds[], defaultAssigneePrincipalId?, status }
whatsappThreads { accountId, identityId, queueId?, partyId?, assignedPrincipalId?, state, lastInboundAt?, serviceWindowEndsAt?, lastMessageAt?, handoffState, sourceRefs[] }
whatsappMessages { accountId, threadId, direction, providerMessageId?, outboundJobId?, templateId?, templateRevision?, type, renderedBodyRef?, fileIds[], entityRefs[], replyToMessageId?, state, eventAt, optInEventId?, sendDecisionRef?, errorCode? }
whatsappDeliveryEvents { accountId, messageId?, providerMessageId, eventKey, state, providerEventAt, receivedAt, errorCode? }
messageSendDecisions { outboundJobId, identityRef, purpose, policyVersion, templateId?, templateRevision?, evaluatedAt, windowEndsAt?, consentEventId?, result, reasonCode? }
```

**Constraints**  `accountId` in these collections references the local `whatsappAccounts` record. Map each active `phoneNumberId` to one tenant connection. Uniquely index provider message IDs and provider contact IDs in account scope when present. Use a cautiously resolved phone alias when provider identifiers are unavailable. Keep consent events append-only and project the current preference per channel, identity, and purpose. Deduplicate delivery callbacks by provider event identity. Allow an incoming file to create one document intake and an approved document to post once. Use the shared `outboundJobs`, `integrationEvents`, `documentIntakes`, `files`, and `actionOperations` instead of duplicating financial records inside the inbox.

## 13. Import, export, integrations, and customer access

### Features and screens

- **Setup → Migration.** Import items, barcodes, customers, suppliers, opening stock and value, ledger balances, and outstanding invoices and bills. Start with CSV/Excel and tested export mappings from competitor tools. Preview field mappings and totals, isolate invalid rows, and reconcile imports against the previous system before switching over.
- **Import History → Corrections and replay.** Group imported records by batch and expose row provenance and failures. Retry failed rows idempotently. Roll back unposted rows directly and correct posted amounts through accountable reversals.
- **Settings → Integrations and credentials.** Configure provider-backed payments, GST, email, WhatsApp, and object storage from a health dashboard. Show last successful sync, current scopes, connection owner, and queued or failed operations. Rotate or revoke credentials without losing transaction history.
- **Developer Settings → Business API and events.** Expose scoped actions and webhooks to partner systems. Use authentication, rate limits, idempotency keys, and retry status. Treat external sales or payment events as sources to reconcile under the same business rules.
- **Customer portal.** Let the recipient open their own quotations, accept or decline, retrieve invoices and receipts, view current balances, and pay through a scoped link or verified account.
- **Data Exports → Accountant or business archive.** Export records by scope and date, including source trace for accountants. Make exports available through expiring permissions and log access.

### Database schema

```text
importJobs { fileId, sourceSystem, importType, mappingVersion, fieldMap, branchId?, status, counts, validationSummary, postingDate?, startedAt?, finishedAt? }
importRows { importJobId, rowNumber, sourceKey?, inputRef, normalisedDataRef?, validationErrors[], operationKey?, state, resultingRefs[] }
externalIdMappings { integrationConnectionId?, sourceSystem, externalEntityType, externalId, localRef, sourceVersion? }
apiCredentials { principalId, label, secretHash, scopes[], scopeRules, lastUsedAt?, expiresAt?, revokedAt? }
eventSubscriptions { connectionId, eventTypes[], endpoint, signingKeyRef, scope, active }
eventDeliveries { subscriptionId, outboxEventId, attemptCount, nextAttemptAt, status, lastHttpStatus?, lastErrorCode? }
portalIdentities { partyContactId, partyId, authSubject?, verifiedAt?, state }
portalEvents { portalIdentityId?, shareLinkId?, entityRef, action, occurredAt, outcome }
exportJobs { type, entityScope, filters, requestedByPrincipalId, fileId?, expiresAt, status, snapshotAt? }
```

**Constraints**  Persist migration row numbers and stable source IDs. Deduplicate external IDs within the source connection and entity type. Version and test import definitions by source format. Bind portal actions to a verified identity or document-scoped link with permitted actions. Recheck the recipient and data scope before exporting or downloading.

## 14. Commercial operations, security, and support

### Features and screens

- **Account → Plans and subscription.** Support trial, paid activation, renewals, cancellation, plan changes, subscription invoices and receipts, and clear usage limits for branches, users, or voice if the plan applies them. Keep Billify's subscription billing distinct from each tenant's own customer billing.
- **Settings → Privacy, security, and access history.** Manage MFA, sessions, staff offboarding, audit, access exports, data retention, and business download or closure. Encrypt stored data and credentials and isolate tenant resources.
- **Operations → Health and exceptions.** Monitor sales posting, voice, OCR, payment, GST, messaging, and sync queues. Show pending work, error class, last attempt, and recovery actions. Keep manual entry and an operational checkout lane available during agent outages.
- **Support → Cases and diagnostics.** Give customers assisted migration, hardware setup, and a way to share an operation reference. Support access should be scoped, time-limited, and visible in the audit log.
- **Operations → Backup and restore.** Schedule backups and verify restores for database records and linked object storage. Keep a recovery trail and run tenant and book-integrity checks after restore.

### Database schema

```text
planDefinitions [global] { planCode, version, entitlements, billingInterval, status }
subscriptions { planCode, planVersion, providerSubscriptionId?, periodStartsAt, periodEndsAt, status, activatedAt?, cancelsAt? }
subscriptionEvents { subscriptionId, providerEventId?, eventType, effectiveAt, outcome }
subscriptionDocuments { subscriptionId, providerInvoiceId?, kind, total, fileId?, status }
entitlementUsage { featureKey, periodKey, usedCount, limit? }
securitySessions { principalId, sessionRefHash, issuedAt, lastSeenAt, expiresAt, revokedAt?, assuranceLevel }
retentionJobs { policyVersion, dataClass, scope, scheduledAt, status, heldReferenceCount?, processedCount }
supportCases { requesterPrincipalId, subject, operationRefs[], severity, assignedToPrincipalId?, status }
supportAccessGrants { caseId, supportPrincipalId, approvedByPrincipalId, actionScope, reason, expiresAt, revokedAt?, status }
operationalIncidents { subsystem, startedAt, status, affectedRefs[], errorClass, resolution?, resolvedAt? }
backupRuns { backupRef, scope, startedAt, completedAt?, status }
restoreChecks { backupRunId, scope, startedAt, completedAt?, verifiedCounts, verificationReportRef?, status }
```

**Constraints**  Apply tenant isolation in database queries, object access, caches, reports, job workers, and agent tools. Keep provider credentials out of logs and use secret references in integration records. Link recovery actions to the original operational reference. Test access revocation for interactive and scheduled actions, restores, and pending provider operations before commercial release.

## 15. Specialised screens for additional launch markets

Implement these modules if Billify will sell the corresponding specialised workflows at launch. Restaurants can already use ordinary billing and stock through the shared modules. Manufacturers can use purchasing, inventory, GST billing, and accounts through the shared modules.

### Restaurant package

- **Floor and tables.** Open orders by table, move or merge tables, handle dine-in and takeaway, and split bills and tenders.
- **Menu and modifiers.** Configure menus, availability, add-ons, and modifier pricing. Link recipe ingredients to items where required for inventory.
- **Kitchen display and tickets.** Send items by station, revise orders, track preparation, and keep a record of voided items. Link final order lines to the POS invoice.

```text
restaurantTables { branchId, tableCode, seats, area, status }
menuItems { itemId, menuSection, modifierGroupIds[], available, recipeId? }
modifierGroups { name, minSelections, maxSelections, options[{label,priceDelta,itemId?}] }
recipes { menuItemId, yieldQuantity, ingredients[{itemId,quantity,unitId}], version, status }
restaurantOrders { branchId, tableId?, serviceType, status, lines[], splitGroups[], posSaleIds[] }
kitchenTickets { restaurantOrderId, station, lines[], status, sentAt?, readyAt?, eventHistory[] }
```

**Constraints**  Allocate split bill quantities and payments only once. Reissue updated kitchen tickets with clear revision or cancellation references. Post recipe stock movements once per configured consumption event.

### Manufacturing package

- **Bills of materials.** Version component quantities, units, expected yield, and scrap allowances for each finished SKU.
- **Work orders and material issue.** Plan quantities, reserve components, issue inputs to work in progress, and record returns or scrap.
- **Finished-goods receipt and costing.** Receive partial or full output, trace input and output batches, and reconcile consumption, yield, and production cost.

```text
billsOfMaterials { outputItemId, version, yieldQuantity, outputUnitId, materials[{itemId,quantity,unitId,scrapRate?}], status }
workOrders { bomId, bomVersion, branchId, plannedQuantity, warehouseId, scheduledOn, status, batchRefs[] }
productionEvents { workOrderId, kind: issue|return|scrap|output, lines[{itemId,batchId?,quantity,unitId}], operationId, postedAt }
productionCostRuns { workOrderId, consumedMaterialCost, allocatedOverhead, finishedGoodsCost, variance, journalIds[], status }
```

**Constraints**  Freeze the chosen BOM version per order. Link input and output batches and post production stock and accounting through the shared services.

## 16. Commercial release acceptance

1. **Retail shift.** On supported devices, scan, speak, edit the same cart, issue and print a bill, collect a split payment, process a return, and close the shift. Replay after a connection drop and verify cash, stock, and journals reconcile with no duplicate sales.
2. **Wholesale and services.** Run a purchase order with partial goods receipt and supplier bill, a warehouse transfer, and a credit sale. Separately run a service quote, recurring invoice, deposit application, and collection.
3. **GST and accountant close.** Test the configured B2B/B2C cases, tax reports, reconciliation, e-invoice and e-way bill rejection and retry, balanced journals, and period lock. Have an accountant validate the representative source-to-report records.
4. **Nine-language agent.** Exercise speech input, same-language output, code-switching, shop noise, product names, quantities, and interruption. For every launch action, test manual execution, autonomous execution when granted, denial, and approval when configured. Compare task completion time and corrections against manual entry.
5. **Permissions and revocation.** Confirm a cashier cannot gain refund or cross-branch access through speech, chat, a scheduled job, or an uploaded document. Revoke an agent grant during a queued operation and verify pending writes and sends stop. Verify approval expires when its data or authorisation changes.
6. **WhatsApp and email.** Test onboarding, template approval state and expiry of the service window, opt-out while work is queued, recipient verification, human handoff, supplier attachments, and duplicate and out-of-order webhooks. Verify a paid invoice stops future reminders and the inbox shows only verified delivery state.
7. **Migration, recovery, and subscription.** Migrate an actual catalogue and opening balances, reconcile totals, restore a backup, and recover from a provider timeout. Complete trial, paid activation, subscription document issuance, and support handoff with a real pilot business.
