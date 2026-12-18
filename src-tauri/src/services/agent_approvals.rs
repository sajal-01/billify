// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Agent approvals (AGENT-MEGA Stage 5).
//!
//! An approval binds one exact payload hash, record id and version, policy
//! version, requesting session and an expiry (default 15 minutes). Approving is
//! a user action: the agent cannot call the decide path. Execution re-validates
//! permission, mode, pins, pause, payload hash, record version, expiry and
//! consumption inside Rust, then runs the business change and verifies it from
//! the committed records.

use crate::{
    db::Database,
    services::{
        AppError,
        agent_execution::{ExecutionContext, execute_action},
        agent_policy,
        audit::record_audit,
    },
};
use agent_core::{ActionOutcome, ModeDecision, RecordRef, payload_hash};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use specta::Type;

/// Default approval lifetime.
pub const APPROVAL_TTL_MINUTES: i64 = 15;

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

fn now_string() -> String {
    now().to_rfc3339()
}

fn device_id(conn: &Connection) -> String {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |row| row.get(0),
    )
    .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentApprovalDto {
    pub id: String,
    pub action_key: String,
    pub action_class: String,
    pub payload_hash: String,
    pub payload_json: String,
    pub effect_text: String,
    pub record_type: Option<String>,
    pub record_id: Option<String>,
    pub record_version: Option<u32>,
    pub record_current_version: Option<u32>,
    /// True when the record changed after the approval was proposed.
    pub stale: bool,
    pub policy_version: u32,
    pub state: String,
    pub mode: Option<String>,
    pub conversation_id: Option<String>,
    pub session_id: Option<String>,
    pub requested_at: String,
    pub decided_at: Option<String>,
    pub expires_at: String,
    pub consumed_by: Option<String>,
    pub rationale: Option<String>,
    pub result_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ApprovalDecisionResult {
    pub approval: AgentApprovalDto,
    pub outcome: Option<ActionOutcome>,
}

fn row_to_dto(row: &rusqlite::Row<'_>) -> rusqlite::Result<AgentApprovalDto> {
    Ok(AgentApprovalDto {
        id: row.get(0)?,
        action_key: row.get(1)?,
        payload_hash: row.get(2)?,
        record_type: row.get(3)?,
        record_id: row.get(4)?,
        record_version: row
            .get::<_, Option<i64>>(5)?
            .and_then(|v| u32::try_from(v).ok()),
        effect_text: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
        action_class: row.get(7)?,
        policy_version: row.get::<_, i64>(8)? as u32,
        state: row.get(9)?,
        mode: row.get(10)?,
        conversation_id: row.get(11)?,
        session_id: row.get(12)?,
        requested_at: row.get(13)?,
        decided_at: row.get(14)?,
        expires_at: row.get(15)?,
        consumed_by: row.get(16)?,
        rationale: row.get(17)?,
        result_json: row.get(18)?,
        payload_json: row
            .get::<_, Option<String>>(19)?
            .unwrap_or_else(|| "{}".into()),
        record_current_version: None,
        stale: false,
    })
}

const SELECT: &str = "SELECT id, action_key, payload_hash, record_type, record_id,
        record_version, effect_text, action_class, policy_version, state, mode,
        conversation_id, session_id, requested_at, decided_at, expires_at,
        consumed_by, rationale, result_json, payload_json
     FROM agent_approvals";

fn current_version(conn: &Connection, record_type: &str, record_id: &str) -> Option<u32> {
    let table = match record_type {
        "sales_invoice"
        | "quotation"
        | "proforma_invoice"
        | "delivery_challan"
        | "sales_order"
        | "credit_note"
        | "debit_note"
        | "construction_invoice" => "sales_invoices",
        "purchase_bill" | "purchase_order" | "purchase_return" => "purchase_bills",
        "payment" => "payments",
        "party" => "parties",
        "item" => "items",
        _ => return None,
    };
    let sql = format!("SELECT version FROM {table} WHERE id = ?1");
    conn.query_row(&sql, [record_id], |row| row.get::<_, i64>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|value| u32::try_from(value).ok())
}

fn decorate(conn: &Connection, mut dto: AgentApprovalDto) -> AgentApprovalDto {
    if let (Some(record_type), Some(record_id)) = (&dto.record_type, &dto.record_id) {
        let current = current_version(conn, record_type, record_id);
        dto.record_current_version = current;
        dto.stale = matches!((dto.record_version, current), (Some(proposed), Some(current)) if proposed != current);
    }
    dto
}

fn load(conn: &Connection, id: &str) -> Result<AgentApprovalDto, AppError> {
    let dto = conn
        .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_to_dto)
        .optional()
        .map_err(|_| AppError::internal("agent_approval_load"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "That approval no longer exists.".into(),
            fields: None,
        })?;
    Ok(decorate(conn, dto))
}

/// Expire pending approvals past their deadline. Called on list and decide.
fn expire_due(conn: &Connection) -> Result<(), AppError> {
    conn.execute(
        "UPDATE agent_approvals SET state = 'expired', rationale = COALESCE(rationale, 'Expired')
         WHERE state = 'pending' AND expires_at < ?1",
        [now_string()],
    )
    .map_err(|_| AppError::internal("agent_approval_expire"))?;
    Ok(())
}

/// Request an approval bound to the exact payload and record version.
///
/// Reuses an existing pending approval for the same action, payload and
/// conversation so a repeated tool call does not spam cards.
#[allow(clippy::too_many_arguments)]
pub fn request_approval(
    db: &Database,
    action_key: &str,
    payload: &Value,
    effect_text: &str,
    record: Option<&RecordRef>,
    conversation_id: Option<&str>,
    session_id: &str,
    mode: &str,
) -> Result<AgentApprovalDto, AppError> {
    let hash = payload_hash(payload);
    let policy_version: u32 = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        agent_policy::get_settings_from_conn(&conn)
            .map(|settings| settings.policy_version)
            .unwrap_or(1)
    };
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    expire_due(&conn)?;
    // Reuse a pending row with the same binding.
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM agent_approvals
             WHERE action_key = ?1 AND payload_hash = ?2 AND state = 'pending'
               AND COALESCE(conversation_id, '') = COALESCE(?3, '')
             ORDER BY requested_at DESC LIMIT 1",
            params![action_key, hash, conversation_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("agent_approval_lookup"))?;
    if let Some(id) = existing {
        return load(&conn, &id);
    }

    let id = uuid::Uuid::now_v7().to_string();
    let requested_at = now();
    let expires_at = (requested_at + chrono::Duration::minutes(APPROVAL_TTL_MINUTES)).to_rfc3339();
    let requested_at = requested_at.to_rfc3339();
    let record_type = record.map(|r| r.record_type.clone());
    let record_id = record.map(|r| r.id.clone());
    let record_version = record.map(|r| r.version);
    let target_versions = serde_json::json!({
        record_id.clone().unwrap_or_else(|| "payload".into()):
            record_version.unwrap_or(1)
    })
    .to_string();
    let payload_json =
        serde_json::to_string(payload).map_err(|_| AppError::internal("agent_approval_payload"))?;
    let class = agent_policy::class_for_action_key(action_key).as_str();
    let dev_id = device_id(&conn);
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_approval_tx"))?;
    tx.execute(
        "INSERT INTO agent_approvals (
            id, action_key, payload_hash, target_versions, policy_version, state,
            requested_at, expires_at, rationale, action_class, payload_json, effect_text,
            record_type, record_id, record_version, conversation_id, session_id, mode
         ) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            id,
            action_key,
            hash,
            target_versions,
            i64::from(policy_version),
            requested_at,
            expires_at,
            effect_text,
            class,
            payload_json,
            effect_text,
            record_type,
            record_id,
            record_version.map(i64::from),
            conversation_id,
            session_id,
            mode,
        ],
    )
    .map_err(|_| AppError::internal("agent_approval_insert"))?;
    record_audit(
        &tx,
        "agent_approvals",
        &id,
        "create",
        Some(&format!("agent:{session_id}")),
        None,
        Some(
            &serde_json::json!({
                "action_key": action_key,
                "mode": mode,
                "state": "pending",
                "payload_hash": hash,
                "effect": effect_text,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_approval_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_approval_commit"))?;
    load(&conn, &id)
}

/// List approvals, newest first, optionally filtered by state or conversation.
pub fn list_approvals(
    db: &Database,
    state: Option<&str>,
    conversation_id: Option<&str>,
) -> Result<Vec<AgentApprovalDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    expire_due(&conn)?;
    let state = state.map(str::trim).filter(|value| !value.is_empty());
    let mut stmt = conn
        .prepare(&format!(
            "{SELECT}
             WHERE (?1 IS NULL OR state = ?1)
               AND (?2 IS NULL OR conversation_id = ?2)
             ORDER BY CASE state WHEN 'pending' THEN 0 ELSE 1 END, requested_at DESC
             LIMIT 200"
        ))
        .map_err(|_| AppError::internal("agent_approval_list"))?;
    let rows = stmt
        .query_map(params![state, conversation_id], row_to_dto)
        .map_err(|_| AppError::internal("agent_approval_list"))?;
    let mut out = Vec::new();
    for row in rows {
        let dto = row.map_err(|_| AppError::internal("agent_approval_list"))?;
        out.push(decorate(&conn, dto));
    }
    Ok(out)
}

/// The user rejects an approval. Agent callers are refused by the command.
pub fn reject(db: &Database, id: &str, actor: Option<&str>) -> Result<AgentApprovalDto, AppError> {
    let actor = actor.unwrap_or("user").to_string();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    expire_due(&conn)?;
    let dev_id = device_id(&conn);
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_approval_tx"))?;
    let before = load(&tx, id)?;
    if before.state != "pending" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only pending approvals can be rejected.".into(),
            fields: None,
        });
    }
    let decided_at = now_string();
    tx.execute(
        "UPDATE agent_approvals SET state = 'rejected', decided_at = ?1 WHERE id = ?2",
        params![decided_at, id],
    )
    .map_err(|_| AppError::internal("agent_approval_reject"))?;
    record_audit(
        &tx,
        "agent_approvals",
        id,
        "update",
        Some(&actor),
        Some(&serde_json::json!({ "state": "pending" }).to_string()),
        Some(
            &serde_json::json!({ "state": "rejected", "action_key": before.action_key })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_approval_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_approval_commit"))?;
    load(&conn, id)
}

/// The user approves an approval and Rust executes the bound action.
pub fn approve_and_execute(
    db: &Database,
    id: &str,
    actor: Option<&str>,
) -> Result<ApprovalDecisionResult, AppError> {
    let actor = actor.unwrap_or("user").to_string();
    let payload_json: String;
    let session_id: String;
    let mode: String;
    let action_key: String;
    let record_type: Option<String>;
    let record_id: Option<String>;
    let record_version: Option<u32>;
    let stored_hash: String;
    let payload_value: Value;
    let conversation_id: Option<String>;
    {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        expire_due(&conn)?;
        let current = load(&conn, id)?;
        // An identical retry after consumption returns the original result.
        if current.state == "consumed" {
            if let Some(result_json) = &current.result_json {
                let outcome: ActionOutcome = serde_json::from_str(result_json)
                    .map_err(|_| AppError::internal("agent_approval_result"))?;
                return Ok(ApprovalDecisionResult {
                    approval: current,
                    outcome: Some(outcome),
                });
            }
            return Err(AppError {
                code: "ALREADY_CONSUMED".into(),
                message: "That approval was already used.".into(),
                fields: None,
            });
        }
        if current.state == "expired" {
            return Err(AppError {
                code: "APPROVAL_EXPIRED".into(),
                message: "That approval has expired. Ask the assistant to propose it again.".into(),
                fields: None,
            });
        }
        if current.state != "pending" && current.state != "approved" {
            return Err(AppError {
                code: "CONFLICT".into(),
                message: "Only pending approvals can be approved.".into(),
                fields: None,
            });
        }
        if current.expires_at.as_str() < now_string().as_str() {
            return Err(AppError {
                code: "APPROVAL_EXPIRED".into(),
                message: "That approval has expired. Ask the assistant to propose it again.".into(),
                fields: None,
            });
        }
        if current.stale {
            let _ = conn.execute(
                "UPDATE agent_approvals SET state = 'expired', rationale = 'Record changed since proposed' WHERE id = ?1",
                [id],
            );
            return Err(AppError {
                code: "STALE_APPROVAL".into(),
                message: "The record changed after this action was proposed. Review it again."
                    .into(),
                fields: None,
            });
        }
        action_key = current.action_key.clone();
        payload_json = current.payload_json.clone();
        session_id = current
            .session_id
            .clone()
            .unwrap_or_else(|| "approval".into());
        mode = current.mode.clone().unwrap_or_else(|| "ask".into());
        record_type = current.record_type.clone();
        record_id = current.record_id.clone();
        record_version = current.record_version;
        stored_hash = current.payload_hash.clone();
        conversation_id = current.conversation_id.clone();
        payload_value = serde_json::from_str(&payload_json)
            .map_err(|_| AppError::internal("agent_approval_payload"))?;
    }

    // Re-validate the payload hash and the policy at execution time.
    if payload_hash(&payload_value) != stored_hash {
        return Err(AppError {
            code: "PAYLOAD_MISMATCH".into(),
            message: "The approval payload no longer matches what was approved.".into(),
            fields: None,
        });
    }
    let amount = crate::services::agent_tools::amount_for_action(db, &action_key, &payload_value);
    let decision = agent_policy::authorize(
        db,
        conversation_id.as_deref(),
        &action_key,
        amount.as_deref(),
    )?;
    if decision == ModeDecision::Block {
        return Err(AppError {
            code: "POLICY_BLOCKED".into(),
            message: "The agent policy now blocks this action.".into(),
            fields: None,
        });
    }
    // Re-check the record version.
    if let (Some(record_type), Some(record_id)) = (&record_type, &record_id) {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        if let Some(current) = current_version(&conn, record_type, record_id)
            && record_version.is_some_and(|proposed| proposed != current)
        {
            let _ = conn.execute(
                "UPDATE agent_approvals SET state = 'expired', rationale = 'Record changed since proposed' WHERE id = ?1",
                [id],
            );
            return Err(AppError {
                code: "STALE_APPROVAL".into(),
                message: "The record changed after this action was proposed. Review it again."
                    .into(),
                fields: None,
            });
        }
    }

    let operation_key = payload_value
        .get("operation_key")
        .and_then(Value::as_str)
        .unwrap_or("approval")
        .to_string();
    let decided_at = now_string();
    let dev_id = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        device_id(&conn)
    };
    // Consume atomically before running the business change.
    {
        let mut conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| AppError::internal("agent_approval_tx"))?;
        let updated = tx
            .execute(
                "UPDATE agent_approvals
                 SET state = 'consumed', decided_at = COALESCE(decided_at, ?1),
                     consumed_by = ?2
                 WHERE id = ?3 AND consumed_by IS NULL AND state IN ('pending', 'approved')",
                params![decided_at, operation_key, id],
            )
            .map_err(|_| AppError::internal("agent_approval_consume"))?;
        if updated != 1 {
            return Err(AppError {
                code: "ALREADY_CONSUMED".into(),
                message: "That approval was already used.".into(),
                fields: None,
            });
        }
        record_audit(
            &tx,
            "agent_approvals",
            id,
            "update",
            Some(&actor),
            Some(&serde_json::json!({ "state": "pending" }).to_string()),
            Some(
                &serde_json::json!({
                    "state": "consumed",
                    "action_key": action_key,
                    "operation_key": operation_key,
                    "mode": mode,
                })
                .to_string(),
            ),
            &dev_id,
        )
        .map_err(|_| AppError::internal("agent_approval_audit"))?;
        tx.commit()
            .map_err(|_| AppError::internal("agent_approval_commit"))?;
    }

    let context = ExecutionContext {
        session_id: &session_id,
        mode: &mode,
    };
    match execute_action(db, &action_key, &payload_value, &context) {
        Ok(outcome) => {
            let result_json = serde_json::to_string(&outcome).unwrap_or_default();
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            conn.execute(
                "UPDATE agent_approvals SET result_json = ?1 WHERE id = ?2",
                params![result_json, id],
            )
            .map_err(|_| AppError::internal("agent_approval_result_store"))?;
            let approval = load(&conn, id)?;
            Ok(ApprovalDecisionResult {
                approval,
                outcome: Some(outcome),
            })
        }
        Err(error) => {
            // The business change did not commit; release the approval so the
            // user can retry once the cause is fixed.
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            let _ = conn.execute(
                "UPDATE agent_approvals SET state = 'approved', consumed_by = NULL WHERE id = ?1",
                [id],
            );
            Err(error)
        }
    }
}

/// The execution record for an approval, if it already ran.
pub fn outcome_for(db: &Database, id: &str) -> Result<Option<ActionOutcome>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dto = load(&conn, id)?;
    match dto.result_json {
        Some(json) => serde_json::from_str(&json)
            .map(Some)
            .map_err(|_| AppError::internal("agent_approval_result")),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    #[test]
    fn approval_binds_payload_hash_and_expires() {
        let db = test_db();
        let payload = serde_json::json!({ "invoice_id": "inv-1", "operation_key": "op-1" });
        let record = RecordRef {
            record_type: "sales_invoice".into(),
            id: "inv-1".into(),
            version: 1,
            number: None,
            deep_link: "/sales/inv-1".into(),
        };
        let approval = request_approval(
            &db,
            "sales.invoice.issue",
            &payload,
            "Issue INV-1",
            Some(&record),
            Some("conv-1"),
            "session-1",
            "ask",
        )
        .unwrap();
        assert_eq!(approval.state, "pending");
        assert_eq!(approval.payload_hash, payload_hash(&payload));
        assert_eq!(approval.record_id.as_deref(), Some("inv-1"));
        assert_eq!(approval.record_version, Some(1));
        // Repeating the same request reuses the pending card.
        let again = request_approval(
            &db,
            "sales.invoice.issue",
            &payload,
            "Issue INV-1",
            Some(&record),
            Some("conv-1"),
            "session-1",
            "ask",
        )
        .unwrap();
        assert_eq!(again.id, approval.id);
        assert_eq!(
            list_approvals(&db, Some("pending"), Some("conv-1"))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn rejecting_a_pending_approval_marks_it_rejected() {
        let db = test_db();
        let approval = request_approval(
            &db,
            "sales.invoice.cancel",
            &serde_json::json!({ "invoice_id": "inv-1", "operation_key": "op-2" }),
            "Cancel INV-1",
            None,
            None,
            "session-1",
            "ask",
        )
        .unwrap();
        let rejected = reject(&db, &approval.id, Some("owner")).unwrap();
        assert_eq!(rejected.state, "rejected");
        let err = approve_and_execute(&db, &approval.id, Some("owner")).unwrap_err();
        assert_eq!(err.code, "CONFLICT");
    }

    #[test]
    fn expired_approvals_are_refused() {
        let db = test_db();
        let approval = request_approval(
            &db,
            "sales.invoice.cancel",
            &serde_json::json!({ "invoice_id": "inv-1", "operation_key": "op-3" }),
            "Cancel INV-1",
            None,
            None,
            "session-1",
            "ask",
        )
        .unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE agent_approvals SET expires_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
                [&approval.id],
            )
            .unwrap();
        }
        let err = approve_and_execute(&db, &approval.id, Some("owner")).unwrap_err();
        assert_eq!(err.code, "APPROVAL_EXPIRED");
    }
}
