// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Human approval gates (B11 USR-03).
//!
//! An approval rule is optional and disabled by default. When an owner enables
//! one, a non-owner who attempts the gated action gets an `APPROVAL_REQUIRED`
//! error identifying a pending request; an owner approves or rejects it, and
//! the user retries (the retry consumes the approved request). Owners are
//! never blocked by their own rules; every request and decision is audited.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use specta::Type;

pub const ACTIONS: [&str; 4] = [
    "discount_above_limit",
    "cancel_sales_invoice",
    "cancel_purchase_bill",
    "stock_adjustment",
];

/// True while an owner-approved request is being consumed by the retried
/// action, so the gate lets that one call through.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ApprovalRuleDto {
    pub action: String,
    pub enabled: bool,
    /// Maximum allowed invoice discount in rupee string for discount_above_limit.
    pub threshold: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ApprovalRequestDto {
    pub id: String,
    pub action: String,
    pub entity_id: String,
    pub summary: String,
    pub status: String,
    pub requested_by: String,
    pub requested_at: String,
    pub decided_by: Option<String>,
    pub decided_at: Option<String>,
    pub consumed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ApprovalOutcome {
    pub allowed: bool,
    pub approval_id: Option<String>,
    pub request: Option<ApprovalRequestDto>,
}

fn internal(op: &'static str) -> impl FnOnce(rusqlite::Error) -> AppError {
    move |_| AppError::internal(op)
}

/// The signed-in role for gating, read from the active actor cell via the
/// permissions helper. Services pass the auth store's role through
/// `set_current_role` at sign-in; tests default to owner so existing behaviour
/// is unchanged when no role is set.
static CURRENT_ROLE: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

fn role_cell() -> &'static std::sync::Mutex<Option<String>> {
    CURRENT_ROLE.get_or_init(|| std::sync::Mutex::new(None))
}

pub(crate) fn set_current_role(role: Option<String>) {
    if let Ok(mut guard) = role_cell().lock() {
        *guard = role;
    }
}

fn current_role_is_owner() -> bool {
    role_cell()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .is_none_or(|role| role == "owner")
}

/// The signed-in role, or `None` before sign-in (treated as owner in tests).
pub(crate) fn current_role_value() -> Option<String> {
    role_cell().lock().ok().and_then(|guard| guard.clone())
}

fn current_actor() -> String {
    crate::services::auth::current_actor().unwrap_or_else(|| "user".into())
}

/// Hashes a payload deterministically so an approval cannot be reused for a
/// different amount, party or document state.
pub fn payload_hash(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0x1f]);
    }
    format!("{:x}", hasher.finalize())
}

fn load_rule(conn: &Connection, action: &str) -> Result<ApprovalRuleDto, AppError> {
    conn.query_row(
        "SELECT action, enabled, threshold_paise, updated_by, updated_at
         FROM approval_rules WHERE action = ?1",
        [action],
        |row| {
            let threshold_paise: i64 = row.get(2)?;
            Ok(ApprovalRuleDto {
                action: row.get(0)?,
                enabled: row.get::<_, i64>(1)? != 0,
                threshold: billing_core::money_string(threshold_paise),
                updated_by: row.get(3)?,
                updated_at: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(internal("approval_rule_load"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Unknown approval rule.".into(),
        fields: None,
    })
}

pub fn get_rules(db: &Database) -> Result<Vec<ApprovalRuleDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT action, enabled, threshold_paise, updated_by, updated_at
             FROM approval_rules ORDER BY CASE action
               WHEN 'discount_above_limit' THEN 0 WHEN 'cancel_sales_invoice' THEN 1
               WHEN 'cancel_purchase_bill' THEN 2 ELSE 3 END",
        )
        .map_err(internal("approval_rules_prepare"))?;
    let rows = stmt
        .query_map([], |row| {
            let threshold_paise: i64 = row.get(2)?;
            Ok(ApprovalRuleDto {
                action: row.get(0)?,
                enabled: row.get::<_, i64>(1)? != 0,
                threshold: billing_core::money_string(threshold_paise),
                updated_by: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })
        .map_err(internal("approval_rules_query"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(internal("approval_rules_collect"))
}

pub fn set_rule(
    db: &Database,
    action: &str,
    enabled: bool,
    threshold: Option<String>,
) -> Result<ApprovalRuleDto, AppError> {
    let action = action.trim();
    if !ACTIONS.contains(&action) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Unknown approval rule.".into(),
            fields: None,
        });
    }
    let threshold_paise = match threshold
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(raw) => Some(billing_core::parse_money(raw).map_err(|_| AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Enter the approval threshold as a rupee amount (e.g. 5000.00).".into(),
            fields: None,
        })?),
        None => None,
    };
    if threshold_paise.is_some_and(|value| value < 0) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Approval threshold cannot be negative.".into(),
            fields: None,
        });
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let actor = current_actor();
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(internal("approval_rule_tx"))?;
    let before = load_rule(&tx, action)?;
    let before_threshold_paise = billing_core::parse_money(&before.threshold).unwrap_or(0);
    let new_threshold = threshold_paise.unwrap_or(before_threshold_paise);
    tx.execute(
        "UPDATE approval_rules SET enabled = ?1, threshold_paise = ?2, updated_by = ?3, updated_at = ?4
         WHERE action = ?5",
        params![i64::from(enabled), new_threshold, actor, now, action],
    )
    .map_err(internal("approval_rule_update"))?;
    let after = load_rule(&tx, action)?;
    record_audit(
        &tx,
        "approval_rules",
        action,
        "update",
        Some(&actor),
        Some(
            &serde_json::json!({ "enabled": before.enabled, "threshold": before.threshold })
                .to_string(),
        ),
        Some(
            &serde_json::json!({ "enabled": after.enabled, "threshold": after.threshold })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(internal("approval_rule_audit"))?;
    tx.commit().map_err(internal("approval_rule_commit"))?;
    Ok(after)
}

pub fn list_requests(
    db: &Database,
    status: Option<&str>,
) -> Result<Vec<ApprovalRequestDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let status = status.map(str::trim).filter(|s| !s.is_empty());
    let mut stmt = conn
        .prepare(
            "SELECT id, action, entity_id, summary, status, requested_by, requested_at,
                    decided_by, decided_at, consumed_at
             FROM approval_requests
             WHERE (?1 IS NULL OR status = ?1)
             ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, requested_at DESC
             LIMIT 200",
        )
        .map_err(internal("approval_list_prepare"))?;
    let rows = stmt
        .query_map([status], request_row)
        .map_err(internal("approval_list_query"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(internal("approval_list_collect"))
}

fn request_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRequestDto> {
    Ok(ApprovalRequestDto {
        id: row.get(0)?,
        action: row.get(1)?,
        entity_id: row.get(2)?,
        summary: row.get(3)?,
        status: row.get(4)?,
        requested_by: row.get(5)?,
        requested_at: row.get(6)?,
        decided_by: row.get(7)?,
        decided_at: row.get(8)?,
        consumed_at: row.get(9)?,
    })
}

fn load_request(conn: &Connection, id: &str) -> Result<ApprovalRequestDto, AppError> {
    conn.query_row(
        "SELECT id, action, entity_id, summary, status, requested_by, requested_at,
                decided_by, decided_at, consumed_at
         FROM approval_requests WHERE id = ?1",
        [id],
        request_row,
    )
    .optional()
    .map_err(internal("approval_request_load"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Approval request not found.".into(),
        fields: None,
    })
}

fn decide(db: &Database, id: &str, approve: bool) -> Result<ApprovalRequestDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let actor = current_actor();
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(internal("approval_decide_tx"))?;
    let before = load_request(&tx, id)?;
    if before.status != "pending" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only pending approval requests can be decided.".into(),
            fields: None,
        });
    }
    let status = if approve { "approved" } else { "rejected" };
    tx.execute(
        "UPDATE approval_requests
         SET status = ?1, decided_by = ?2, decided_at = ?3, updated_at = ?3
         WHERE id = ?4",
        params![status, actor, now, id],
    )
    .map_err(internal("approval_decide_update"))?;
    record_audit(
        &tx,
        "approval_requests",
        id,
        "update",
        Some(&actor),
        Some(&serde_json::json!({ "status": "pending" }).to_string()),
        Some(&serde_json::json!({ "status": status, "action": before.action, "entity_id": before.entity_id }).to_string()),
        &dev_id,
    )
    .map_err(internal("approval_decide_audit"))?;
    tx.commit().map_err(internal("approval_decide_commit"))?;
    load_request(&conn, id)
}

pub fn approve(db: &Database, id: &str) -> Result<ApprovalRequestDto, AppError> {
    decide(db, id, true)
}

pub fn reject(db: &Database, id: &str) -> Result<ApprovalRequestDto, AppError> {
    decide(db, id, false)
}

/// Outcome returned by a service that went through the gate.
#[derive(Debug)]
pub enum GateOutcome {
    /// No approval needed; proceed.
    Allowed,
    /// The action is gated and the caller may not proceed.
    Required(Box<ApprovalRequestDto>),
}

/// Checks whether `action` may run for `entity_id` with the given payload.
///
/// Creates (or reuses) a pending request when the rule applies. If an approved
/// request exists for the same action/entity/payload it is consumed and the
/// action is allowed. Owners always pass. When the rule is disabled nothing
/// is written.
fn rule_triggers(action: &str, rule: &ApprovalRuleDto, amount_paise: Option<i64>) -> bool {
    if !rule.enabled {
        return false;
    }
    if action == "discount_above_limit" {
        let threshold = billing_core::parse_money(&rule.threshold).unwrap_or(0);
        amount_paise.is_some_and(|amount| amount > threshold)
    } else {
        true
    }
}

pub fn check(
    tx: &Transaction<'_>,
    action: &str,
    entity_id: &str,
    hash: &str,
    summary: &str,
    amount_paise: Option<i64>,
) -> Result<GateOutcome, AppError> {
    let rule = load_rule(tx, action)?;
    if !rule_triggers(action, &rule, amount_paise) || current_role_is_owner() {
        return Ok(GateOutcome::Allowed);
    }
    // Consume a matching approved request, if any.
    let approved: Option<ApprovalRequestDto> = tx
        .query_row(
            "SELECT id, action, entity_id, summary, status, requested_by, requested_at,
                    decided_by, decided_at, consumed_at
             FROM approval_requests
             WHERE action = ?1 AND entity_id = ?2 AND payload_hash = ?3 AND status = 'approved'
             ORDER BY decided_at ASC LIMIT 1",
            params![action, entity_id, hash],
            request_row,
        )
        .optional()
        .map_err(internal("approval_lookup"))?;
    if let Some(existing) = approved {
        let now = chrono::Utc::now().to_rfc3339();
        let dev_id = device_id(tx)?;
        let actor = current_actor();
        tx.execute(
            "UPDATE approval_requests SET status = 'consumed', consumed_at = ?1, updated_at = ?1 WHERE id = ?2",
            params![now, existing.id],
        )
        .map_err(internal("approval_consume"))?;
        record_audit(
            tx,
            "approval_requests",
            &existing.id,
            "update",
            Some(&actor),
            Some(&serde_json::json!({ "status": "approved" }).to_string()),
            Some(&serde_json::json!({ "status": "consumed", "action": action, "entity_id": entity_id }).to_string()),
            &dev_id,
        )
        .map_err(internal("approval_consume_audit"))?;
        return Ok(GateOutcome::Allowed);
    }
    // Reuse a pending request for the same payload rather than duplicating rows.
    let pending: Option<ApprovalRequestDto> = tx
        .query_row(
            "SELECT id, action, entity_id, summary, status, requested_by, requested_at,
                    decided_by, decided_at, consumed_at
             FROM approval_requests
             WHERE action = ?1 AND entity_id = ?2 AND payload_hash = ?3 AND status = 'pending'
             ORDER BY requested_at DESC LIMIT 1",
            params![action, entity_id, hash],
            request_row,
        )
        .optional()
        .map_err(internal("approval_pending_lookup"))?;
    if let Some(pending) = pending {
        return Ok(GateOutcome::Required(Box::new(pending)));
    }
    let id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let dev_id = device_id(tx)?;
    let actor = current_actor();
    tx.execute(
        "INSERT INTO approval_requests (id, action, entity_id, payload_hash, summary, status,
                                        requested_by, requested_at, device_id, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7, ?8, ?7)",
        params![id, action, entity_id, hash, summary, actor, now, dev_id],
    )
    .map_err(internal("approval_insert"))?;
    record_audit(
        tx,
        "approval_requests",
        &id,
        "create",
        Some(&actor),
        None,
        Some(&serde_json::json!({ "action": action, "entity_id": entity_id, "summary": summary, "status": "pending" }).to_string()),
        &dev_id,
    )
    .map_err(internal("approval_insert_audit"))?;
    let request = load_request(tx, &id)?;
    Ok(GateOutcome::Required(Box::new(request)))
}

/// Converts a `Required` outcome into the error the UI surfaces.
pub fn approval_required_error(request: &ApprovalRequestDto) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("approval_id".into(), request.id.clone());
    fields.insert("action".into(), request.action.clone());
    AppError {
        code: "APPROVAL_REQUIRED".into(),
        message: format!(
            "This action needs owner approval. Request {} is waiting in Settings → Approvals.",
            request.id
        ),
        fields: Some(fields),
    }
}

/// Runs a transaction-scoped gate: returns `Err(APPROVAL_REQUIRED)` when the
/// action may not proceed, otherwise continues. The caller's transaction is
/// rolled back on `Err`, so the request creation must be committed before
/// returning the error. This helper instead commits the request in its own
/// immediate transaction before the service starts its write transaction.
#[allow(clippy::too_many_arguments)]
pub fn require_approval_or_trigger(
    db: &Database,
    action: &str,
    entity_id: &str,
    hash: &str,
    summary: &str,
    amount_paise: Option<i64>,
) -> Result<(), AppError> {
    let triggers = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let rule = load_rule(&conn, action)?;
        rule_triggers(action, &rule, amount_paise)
    };
    if !triggers || current_role_is_owner() {
        return Ok(());
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(internal("approval_gate_tx"))?;
    let outcome = check(&tx, action, entity_id, hash, summary, amount_paise)?;
    tx.commit().map_err(internal("approval_gate_commit"))?;
    match outcome {
        GateOutcome::Allowed => Ok(()),
        GateOutcome::Required(request) => Err(approval_required_error(&request)),
    }
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::auth::{lock_test_state, set_active_actor};

    fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    #[test]
    fn rules_default_disabled_and_owner_can_toggle_with_audit() {
        let _state = lock_test_state();
        let db = test_db();
        let rules = get_rules(&db).unwrap();
        assert_eq!(rules.len(), 4);
        assert!(rules.iter().all(|r| !r.enabled));
        set_current_role(Some("owner".into()));
        let updated = set_rule(&db, "discount_above_limit", true, Some("100.00".into())).unwrap();
        assert!(updated.enabled);
        assert_eq!(updated.threshold, "100.00");
        let conn = db.0.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'approval_rules' AND entity_id = 'discount_above_limit' AND action = 'update'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn non_owner_needs_approval_and_approved_request_is_consumed() {
        let _state = lock_test_state();
        let db = test_db();
        set_current_role(Some("owner".into()));
        set_rule(&db, "cancel_sales_invoice", true, None).unwrap();
        set_current_role(Some("cashier".into()));
        set_active_actor(Some("cashier1".into()));
        let first = require_approval_or_trigger(
            &db,
            "cancel_sales_invoice",
            "inv-1",
            "h1",
            "Cancel INV-1",
            None,
        )
        .unwrap_err();
        assert_eq!(first.code, "APPROVAL_REQUIRED");
        let approval_id = first.fields.unwrap().remove("approval_id").unwrap();
        // Repeating the same request reuses the pending row.
        let second = require_approval_or_trigger(
            &db,
            "cancel_sales_invoice",
            "inv-1",
            "h1",
            "Cancel INV-1",
            None,
        )
        .unwrap_err();
        assert_eq!(
            second.fields.unwrap().get("approval_id"),
            Some(&approval_id)
        );
        let pending = list_requests(&db, Some("pending")).unwrap();
        assert_eq!(pending.len(), 1);

        // Owner approves.
        set_current_role(Some("owner".into()));
        set_active_actor(Some("owner".into()));
        let approved = approve(&db, &approval_id).unwrap();
        assert_eq!(approved.status, "approved");

        // The cashier's retry consumes the approval and proceeds.
        set_current_role(Some("cashier".into()));
        set_active_actor(Some("cashier1".into()));
        require_approval_or_trigger(
            &db,
            "cancel_sales_invoice",
            "inv-1",
            "h1",
            "Cancel INV-1",
            None,
        )
        .unwrap();
        let after = list_requests(&db, None).unwrap();
        assert_eq!(after[0].status, "consumed");
        // A different payload cannot reuse that approval.
        let other = require_approval_or_trigger(
            &db,
            "cancel_sales_invoice",
            "inv-1",
            "h2",
            "Cancel INV-1",
            None,
        )
        .unwrap_err();
        assert_eq!(other.code, "APPROVAL_REQUIRED");
    }

    #[test]
    fn owner_is_never_blocked_and_disabled_rule_passes() {
        let _state = lock_test_state();
        let db = test_db();
        set_current_role(Some("owner".into()));
        require_approval_or_trigger(&db, "cancel_sales_invoice", "inv-1", "h1", "x", None).unwrap();
        set_current_role(Some("cashier".into()));
        // Rule still disabled.
        require_approval_or_trigger(&db, "cancel_sales_invoice", "inv-1", "h1", "x", None).unwrap();
        // Discount below the threshold does not trigger the rule.
        set_current_role(Some("owner".into()));
        set_rule(&db, "discount_above_limit", true, Some("100.00".into())).unwrap();
        set_current_role(Some("cashier".into()));
        require_approval_or_trigger(&db, "discount_above_limit", "inv-1", "h1", "x", Some(5_000))
            .unwrap();
        let err = require_approval_or_trigger(
            &db,
            "discount_above_limit",
            "inv-1",
            "h1",
            "x",
            Some(20_000),
        )
        .unwrap_err();
        assert_eq!(err.code, "APPROVAL_REQUIRED");
    }
}
