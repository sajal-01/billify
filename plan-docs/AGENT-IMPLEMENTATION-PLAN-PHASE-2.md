# Phase 2 — provider and approval: agent write path (A0–A2)

Status: **approved for implementation.** Implementation runs against this document; deltas are recorded in [implementation.md](../implementation.md) rather than here.

Companion docs: [phase-1 plan](AGENT-IMPLEMENTATION-PLAN.md) · [agentic AI roadmap](AGENT-ROADMAP.md) · [v1 roadmap](ROADMAP.md) · [spec §11](Billify-v1-Product-and-Database-Spec.md#11-ai-agent-voice-permissions-and-autonomous-execution) · [Wally](../docs/WALLY.md)

---

## 0. Where phase 1 left the checkout

Phase 1 shipped a working, deliberately read-only assistant. The exact delta, from [implementation.md](../implementation.md):

| Area | State at end of phase 1 |
| --- | --- |
| Chat, streaming, cancellation, history, archive | Working |
| Model probe, catalogue, resumable SHA-256 download, terms gate | Working |
| LiteRT-LM inference | Development bridge only; native bridges planned |
| `agent-core` hashing, run ids, error taxonomy | Working |
| Action registry, schema validation | **Missing** |
| Record versions, universal operation keys | **Missing** |
| Correctness pipeline | **Missing** |
| Tool calling, business writes | Deferred by design |

The deferral was correct: an agent write without the correctness pipeline would be the one thing the roadmap forbids. Phase 2 builds that pipeline.

## 1. Decisions fixed for this phase

| # | Decision | Consequence |
| --- | --- | --- |
| D1 | **Sales slice is the phase-2 vertical**: `sales.draft.create`, `sales.draft.update`, `sales.invoice.issue`, `sales.invoice.cancel`, plus three reads | The registry, versions and pipeline generalise, but the proof is one end-to-end path |
| D2 | **Writes are `approvalRequired` by default** in the seeded profile | Nothing autonomous ships in this phase |
| D3 | **Manual writes route through V0–V7 behind a flag**, flipped only after parity tests pass | Protects existing behaviour while proving the pipeline |
| D4 | **No HTTP client and no API keys this phase** | Cloud provider cards stay labelled preview; A7 remains a later, self-contained milestone |
| D5 | **`agent_eval` is not built yet**; fixtures live in `src-tauri/tests/fixtures/agent/` for a future harness | Avoids a second crate before there is a model to score |

## 2. Module layout

```
src-tauri/
  crates/agent-core/src/
    action.rs        # ActionKey, ActionDescriptor, ActionMode, schema refs
    envelope.rs      # ActionOutcome, RecordRef, Effect, CheckResult
    policy.rs        # pure policy evaluation, limits, approval binding input
    validate.rs      # jsonschema-backed input validation -> CheckResult
    operation.rs     # operation key normalisation, payload hash binding
  src/
    services/agent/
      registry.rs    # loads + validates agent_action_registry rows
      actions.rs     # action dispatch: V0-V7 -> existing services
      approvals.rs   # approval rows, atomic consumption
      profiles.rs    # active profile, mode resolution
    services/correctness/
      mod.rs         # pipeline stages, typed results, reason codes
      v0_schema.rs   # delegated to agent-core::validate
      v3_recompute.rs# billing-core recomputation
      v7_verify.rs   # scoped post-commit checks
    db/0014.sql      # action registry
    db/0015.sql      # versions + agent_operations
    db/0016.sql      # profiles, policy versions, approvals
  tests/fixtures/agent/  # happy path + one-field-wrong per action
src/features/wally/components/Confirmation.tsx
src/features/settings/components/AgentAccessSettings.tsx
```

Rule: `agent-core` stays pure (no I/O, no rusqlite, no tauri). Every stage that needs data takes it as an argument and returns a typed result. That is what makes V0–V7 testable without a database.

## 3. Action contract (P1)

### 3.1 Registry columns

```text
agent_action_registry(
  action_key TEXT PRIMARY KEY, module TEXT, entity_type TEXT, operation TEXT,
  schema_version INTEGER, input_schema TEXT, output_schema TEXT,
  required_permission TEXT, supported_modes TEXT,        -- JSON array
  writes TEXT,                                           -- JSON array of tables
  post_verify TEXT,                                      -- JSON array of action keys
  tests TEXT,                                            -- JSON array of test ids
  created_at TEXT
)
```

Seeded rows (P1b):

| Action key | Kind | Notes |
| --- | --- | --- |
| `sales.invoice.get` | read | Returns version + deep link |
| `sales.invoice.list` | read | Filters from `ListSalesInvoicesInput` |
| `sales.preview.calculate` | read | Pure; the model may price before proposing |
| `sales.draft.create` | write | Schema from `SalesInvoiceInput` minus server fields |
| `sales.draft.update` | write | Adds `expected_version` |
| `sales.invoice.issue` | write | Typed intent: `expected_version`, `operation_key` |
| `sales.invoice.cancel` | write | Typed intent: `expected_version`, `operation_key`, `reason` |

### 3.2 Schema source of truth

Schemas are **hand-authored** from the Rust input types and checked by a golden test (`registry_conformance`), not generated by reflection. Reason: Specta cannot express money precision, GSTIN, HSN, or `oneOf` enums, and a generated schema that silently drops those constraints would give false assurance. The golden test asserts:

1. Every registry row parses as JSON Schema and every fixture validates against it.
2. Every action has a happy-path fixture that passes and a mutated fixture that fails.
3. Every write schema requires `operation_key`; every update/issue/cancel schema requires `expected_version`.
4. No schema exposes a free-text "query", path, URL or credential field.

### 3.3 Envelope

```rust
pub struct ActionOutcome {
    pub status: OutcomeStatus,      // committed | draft | pendingApproval | rejected | abstained | failed
    pub record: Option<RecordRef>,  // id, type, version, number, deep_link
    pub effect: Option<Effect>,     // grand_total, stock_moved, journal_posted
    pub checks: Vec<CheckResult>,   // V0-V7 results
    pub operation_key: Option<String>,
    pub payload_hash: String,
    pub next_action: NextAction,
    pub message: String,
}
```

## 4. Versions and operation keys (P2)

- `0015.sql` adds `version INTEGER NOT NULL DEFAULT 1` to `sales_invoices`, `purchase_bills`, `payments`, `parties`, `items`, and `agent_operations`.
- Conditional writes use `UPDATE … WHERE id = ?1 AND version = ?2`; zero rows → `STALE_VERSION`.
- `agent_operations(operation_key PRIMARY KEY, action_key, payload_hash, result_json, created_at)`.
  Same key + same hash → stored result. Same key + different hash → `OPERATION_KEY_REUSED`.
- The manual sales editor sends `expected_version` and shows a conflict instead of overwriting.

## 5. Correctness pipeline (P3)

| Stage | Owner | Reused implementation |
| --- | --- | --- |
| V0 Schema | `agent-core::validate` | `jsonschema` 0.64 |
| V1 Resolve | `services/agent/actions.rs` | existing `sales.rs`, `parties.rs`, `catalog.rs` lookups |
| V2 Normalize | `services/agent/actions.rs` | GSTIN/PAN-first party identity |
| V3 Recompute | `services/correctness/v3_recompute.rs` | `billing_core::tax::calculate_invoice` (same path as `calc_invoice_preview`) |
| V4 Cross-check | `services/correctness/mod.rs` | compares a supplied total, when present |
| V5 Business rules | existing service guards | FY lock, negative stock, duplicate, series |
| V6 Policy | `agent-core::policy` + approval rows | mode, permission, amount limit, version, approval validity |
| V7 Commit + verify | `services/correctness/v7_verify.rs` | scoped journal/document checks |

Failure severity is `block | abstain | warn | pass`. V3 and V5 failures are `block`; V4 material disagreement is `abstain`. No stage returns a confidence score.

## 6. Policy and approvals (P4)

- `agent_profiles`, `agent_policy_versions`, `agent_approvals` in `0016.sql`.
- Default profile `owner-default`: reads `autonomous`, all writes `approvalRequired`.
- Approval binds `(payload_hash, target_versions, policy_version, expires_at)`; consumed atomically.
- Composer mode menu becomes persisted state; a write attempt opens **Confirmation** with exact inputs, record state, financial effect and reason.
- **Settings → AI Agent Access** shows the profile and modes.
- **Agent Activity** lists runs and steps with checks, hashes and record links.

## 7. Tool proposals (P5)

- `ChatRequest.tools` and `ChatResult.proposals`; `StubEngine` gains a scripted tool-call mode.
- Proposals are untrusted: registry lookup → V0 → V1–V7. The runtime never calls a service from a proposal directly.
- Native LiteRT-LM tool calling stays off (`tools = false`) until a native bridge exists. Recorded as a phase-3 TODO, not hidden.

## 8. Timeline

| Step | Work | Est. |
| --- | --- | --- |
| P0 | This document + docs index | 1 session |
| P1a | `agent-core` action/envelope/policy/validate/operation + tests | 1 session |
| P1b | `0014.sql`, registry seed, conformance tests | 1 session |
| P2a | `0015.sql`, version columns, conditional writes, operation keys | 1–2 sessions |
| P2b | Sales slice typed intent, deep links, editor conflict handling | 1 session |
| P3 | V0–V7 + scoped reconciliation + manual parity | 2 sessions |
| P4 | `0016.sql`, policy/approvals, Confirmation, Agent Access, Activity | 2 sessions |
| P5 | Tool-call contract + stub scripted tools + tests | 1 session |
| P6 | `implementation.md`, `docs/WALLY.md`, `docs/VALIDATION.md`, data model, architecture | 1 session |

Checkpoint A (after P2): versioned, idempotent writes with no policy. Checkpoint B (after P3): manual parity passes; agent path enabled.

## 9. Mapping to the roadmap

| Roadmap item | This phase | Delta |
| --- | --- | --- |
| A0 Action contract and trace | P1 + P4 trace | Done for the sales slice |
| A1 Versions and operation keys | P2 | Done |
| A2 Correctness pipeline | P3 | Done; manual path flag-gated until parity |
| A6 Runtime and approvals | P4 + P5 proposals | Partial: no planner loop, resume or supervisor |
| A4 Local engine bridge | P5 contract only | Native bridges remain phase 3 |
| A3, A5, A7, A8, A9 | — | Not started |

## 10. Test matrix

| Suite | Runs |
| --- | --- |
| `agent-core` unit + property tests | Every commit |
| Registry conformance (golden + mutated fixtures) | Every commit |
| Version conflict and operation-key replay | Every commit |
| V0–V7 positive/negative (wrong total blocked at V3) | Every commit |
| Manual-vs-agent parity on the sales slice | Every commit |
| Approval binding (payload, version, expiry, replay) | Every commit |
| Adversarial injection (text cannot change tool or amount) | Every commit |
| Confirmation dialog and mode persistence (vitest) | Every commit |

## 11. Risks

| Risk | Mitigation |
| --- | --- |
| Manual writes change behaviour | Flag-gated; parity compares record, journal and audit rows |
| Editors do not send a version | Optional until each editor is migrated; existing rows start at 1 |
| Registry drifts from commands | Conformance test fails on drift |
| Approval fatigue | Approval-required is the safe default and the phase is explicit about it |
| Hand-authored schemas drift from Rust types | Golden fixtures plus a field-parity test per schema |

## 12. Exit criteria

1. Registry has the seven seeded actions with schemas and test ids; conformance passes.
2. Every mutable aggregate is versioned; `STALE_VERSION` is returned on both paths.
3. Identical operation-key retry returns the stored result; different payload is rejected.
4. No sales write path reaches the database without V0–V7; a wrong total fails at V3, a duplicate at V5.
5. Approvals bind to payload hash, versions, policy version and expiry; mismatch, replay and expiry are rejected.
6. Confirmation shows inputs, record state, financial effect and reason; modes persist.
7. Manual-vs-agent parity passes for create, update, issue and cancel.
8. `cargo test --workspace`, `cargo clippy -- -D warnings`, `npm run typecheck`, `npm run lint`, `npm test`, `npm run build` are green and recorded in [Validation](../docs/VALIDATION.md).
