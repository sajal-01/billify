// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Multi-step agent runs (AGENT-MEGA Stage 7).
//!
//! A run has a goal, a plan, ordered steps with typed inputs, checkpoints and a
//! stable operation key per step. Runs survive an app restart in SQLite. Every
//! step re-reads the conversation mode at execution time, so tightening the
//! mode affects queued steps. Step and round counts are capped so a run can
//! never loop forever.

use crate::{
    db::Database,
    services::{
        AppError,
        agent_approvals::request_approval,
        agent_execution::{ExecutionContext, execute_action},
        agent_policy::{self, authorize},
    },
};
use agent_core::{ActionOutcome, ModeDecision, RecordRef};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

/// Hard caps for one run.
pub const MAX_RUN_STEPS: usize = 12;
pub const MAX_STEP_ROUNDS: u32 = 3;

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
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
pub struct AgentRunStepDto {
    pub id: String,
    pub seq: u32,
    pub action_key: String,
    pub title: String,
    pub input_json: String,
    pub operation_key: String,
    pub status: String,
    pub approval_id: Option<String>,
    pub result_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentRunDto {
    pub id: String,
    pub conversation_id: String,
    pub goal: String,
    pub status: String,
    pub mode: String,
    pub steps: Vec<AgentRunStepDto>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PlanStepInput {
    pub action_key: String,
    pub title: String,
    /// Step arguments as a JSON object string.
    pub input_json: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateRunInput {
    pub conversation_id: String,
    pub goal: String,
    pub steps: Vec<PlanStepInput>,
}

fn load_run(conn: &Connection, run_id: &str) -> Result<AgentRunDto, AppError> {
    let row = conn
        .query_row(
            "SELECT id, conversation_id, goal, status, mode, created_at, updated_at
             FROM agent_runs WHERE id = ?1",
            [run_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("agent_run_load"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "That run no longer exists.".into(),
            fields: None,
        })?;
    let mut stmt = conn
        .prepare(
            "SELECT id, seq, action_key, title, input_json, operation_key, status,
                    approval_id, result_json
             FROM agent_run_steps WHERE run_id = ?1 ORDER BY seq ASC",
        )
        .map_err(|_| AppError::internal("agent_run_steps"))?;
    let rows = stmt
        .query_map([run_id], |row| {
            Ok(AgentRunStepDto {
                id: row.get(0)?,
                seq: row.get::<_, i64>(1)?.try_into().unwrap_or(0),
                action_key: row.get(2)?,
                title: row.get(3)?,
                input_json: row.get(4)?,
                operation_key: row.get(5)?,
                status: row.get(6)?,
                approval_id: row.get(7)?,
                result_json: row.get(8)?,
            })
        })
        .map_err(|_| AppError::internal("agent_run_steps"))?;
    let mut steps = Vec::new();
    for row in rows {
        steps.push(row.map_err(|_| AppError::internal("agent_run_steps"))?);
    }
    Ok(AgentRunDto {
        id: row.0,
        conversation_id: row.1,
        goal: row.2,
        status: row.3,
        mode: row.4,
        steps,
        created_at: row.5,
        updated_at: row.6,
    })
}

pub fn get_run(db: &Database, run_id: &str) -> Result<AgentRunDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    load_run(&conn, run_id)
}

pub fn list_runs(
    db: &Database,
    conversation_id: Option<&str>,
) -> Result<Vec<AgentRunDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT id FROM agent_runs
             WHERE (?1 IS NULL OR conversation_id = ?1)
             ORDER BY updated_at DESC LIMIT 50",
        )
        .map_err(|_| AppError::internal("agent_run_list"))?;
    let ids: Vec<String> = stmt
        .query_map([conversation_id], |row| row.get(0))
        .map_err(|_| AppError::internal("agent_run_list"))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| AppError::internal("agent_run_list"))?;
    let mut runs = Vec::new();
    for id in ids {
        runs.push(load_run(&conn, &id)?);
    }
    Ok(runs)
}

/// Create a run with a bounded plan. Each step gets a stable operation key so
/// a retry after restart never posts twice.
pub fn create_run(db: &Database, input: CreateRunInput) -> Result<AgentRunDto, AppError> {
    let goal = input.goal.trim();
    if goal.is_empty() {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "A run needs a goal.".into(),
            fields: None,
        });
    }
    if input.steps.is_empty() {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "A run needs at least one step.".into(),
            fields: None,
        });
    }
    if input.steps.len() > MAX_RUN_STEPS {
        return Err(AppError {
            code: "TOO_MANY_STEPS".into(),
            message: format!("A run may have at most {MAX_RUN_STEPS} steps."),
            fields: None,
        });
    }
    for step in &input.steps {
        let _: Value = serde_json::from_str(&step.input_json).map_err(|_| AppError {
            code: "INVALID_INPUT".into(),
            message: "Each step input must be valid JSON.".into(),
            fields: None,
        })?;
        if step.action_key.trim().is_empty() || step.title.trim().is_empty() {
            return Err(AppError {
                code: "INVALID_INPUT".into(),
                message: "Each step needs an action and a title.".into(),
                fields: None,
            });
        }
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mode = agent_policy::default_mode(&conn);
    let dev_id = device_id(&conn);
    let run_id = agent_core::new_id();
    let created = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_run_tx"))?;
    let plan_json = serde_json::to_string(
        &input
            .steps
            .iter()
            .map(|step| serde_json::json!({ "action_key": step.action_key, "title": step.title }))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".into());
    tx.execute(
        "INSERT INTO agent_runs (id, conversation_id, goal, plan_json, status, mode, created_at, updated_at, device_id)
         VALUES (?1, ?2, ?3, ?4, 'planned', ?5, ?6, ?6, ?7)",
        params![run_id, input.conversation_id, goal, plan_json, mode.as_str(), created, dev_id],
    )
    .map_err(|_| AppError::internal("agent_run_insert"))?;
    for (index, step) in input.steps.iter().enumerate() {
        let step_id = agent_core::new_id();
        let operation_key = format!("run-{run_id}-step-{index}");
        // Inject the stable operation key into the step payload if absent.
        let mut payload: Value = serde_json::from_str(&step.input_json).unwrap_or(Value::Null);
        if let Value::Object(map) = &mut payload {
            map.entry("operation_key".to_string())
                .or_insert_with(|| Value::String(operation_key.clone()));
        }
        let input_json = payload.to_string();
        tx.execute(
            "INSERT INTO agent_run_steps (id, run_id, seq, action_key, title, input_json,
                operation_key, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?8)",
            params![
                step_id,
                run_id,
                index as i64,
                step.action_key.trim(),
                step.title.trim(),
                input_json,
                operation_key,
                created,
            ],
        )
        .map_err(|_| AppError::internal("agent_run_step_insert"))?;
    }
    tx.commit()
        .map_err(|_| AppError::internal("agent_run_commit"))?;
    load_run(&conn, &run_id)
}

/// Cancel a run. Pending steps are cancelled immediately; an already-executed
/// step is not undone silently.
pub fn cancel_run(
    db: &Database,
    run_id: &str,
    actor: Option<&str>,
) -> Result<AgentRunDto, AppError> {
    let actor = actor.unwrap_or("user");
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn);
    let now = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_run_tx"))?;
    let run = load_run(&tx, run_id)?;
    if matches!(run.status.as_str(), "completed" | "cancelled") {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "That run is already finished.".into(),
            fields: None,
        });
    }
    tx.execute(
        "UPDATE agent_runs SET status = 'cancelled', updated_at = ?1 WHERE id = ?2",
        params![now, run_id],
    )
    .map_err(|_| AppError::internal("agent_run_cancel"))?;
    tx.execute(
        "UPDATE agent_run_steps SET status = 'cancelled', updated_at = ?1
         WHERE run_id = ?2 AND status IN ('pending', 'awaiting_approval')",
        params![now, run_id],
    )
    .map_err(|_| AppError::internal("agent_run_cancel_steps"))?;
    crate::services::audit::record_audit(
        &tx,
        "agent_runs",
        run_id,
        "update",
        Some(actor),
        Some(&serde_json::json!({ "status": run.status }).to_string()),
        Some(&serde_json::json!({ "status": "cancelled" }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_run_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_run_commit"))?;
    load_run(&conn, run_id)
}

/// Resume a run: clear a cancelled run back to planned for its pending steps
/// (completed steps stay completed) and refresh draft versions.
pub fn resume_run(db: &Database, run_id: &str) -> Result<AgentRunDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let run = load_run(&conn, run_id)?;
    if run.status == "completed" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "That run is already complete.".into(),
            fields: None,
        });
    }
    let now = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_run_tx"))?;
    tx.execute(
        "UPDATE agent_run_steps SET status = 'pending', updated_at = ?1
         WHERE run_id = ?2 AND status = 'cancelled'",
        params![now, run_id],
    )
    .map_err(|_| AppError::internal("agent_run_resume_steps"))?;
    tx.execute(
        "UPDATE agent_runs SET status = 'running', updated_at = ?1 WHERE id = ?2",
        params![now, run_id],
    )
    .map_err(|_| AppError::internal("agent_run_resume"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_run_commit"))?;
    refresh_versions(&conn, run_id)?;
    load_run(&conn, run_id)
}

/// If the user edited a draft by hand, refresh pending steps to the current
/// record version so the run continues from the real state.
pub fn refresh_versions(conn: &Connection, run_id: &str) -> Result<(), AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, action_key, input_json FROM agent_run_steps
             WHERE run_id = ?1 AND status = 'pending'",
        )
        .map_err(|_| AppError::internal("agent_run_steps"))?;
    let rows = stmt
        .query_map([run_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|_| AppError::internal("agent_run_steps"))?;
    let mut updates = Vec::new();
    for row in rows {
        let (id, action_key, input_json) =
            row.map_err(|_| AppError::internal("agent_run_steps"))?;
        let Ok(mut payload) = serde_json::from_str::<Value>(&input_json) else {
            continue;
        };
        let table = match action_key.as_str() {
            "sales.invoice.issue" | "sales.invoice.cancel" => {
                Some(("sales_invoices", "invoice_id"))
            }
            "purchases.bill.post" | "purchases.bill.cancel" => Some(("purchase_bills", "bill_id")),
            _ => None,
        };
        let Some((table, id_field)) = table else {
            continue;
        };
        let Some(record_id) = payload.get(id_field).and_then(Value::as_str) else {
            continue;
        };
        let sql = format!("SELECT version FROM {table} WHERE id = ?1");
        if let Ok(version) = conn.query_row(&sql, [record_id], |row| row.get::<_, i64>(0))
            && let Value::Object(map) = &mut payload
        {
            map.insert("expected_version".into(), Value::from(version));
            updates.push((id, payload.to_string()));
        }
    }
    for (id, input_json) in updates {
        conn.execute(
            "UPDATE agent_run_steps SET input_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![input_json, now(), id],
        )
        .map_err(|_| AppError::internal("agent_run_step_refresh"))?;
    }
    Ok(())
}

/// Run the next pending step.
///
/// The conversation mode is re-read inside `authorize`, so tightening the mode
/// takes effect immediately. `Approve` creates an approval card and parks the
/// step; `Run` executes and records the verified outcome.
pub fn run_next_step(
    db: &Database,
    run_id: &str,
    session_id: &str,
) -> Result<(AgentRunDto, Option<ActionOutcome>), AppError> {
    let run = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        refresh_versions(&conn, run_id)?;
        load_run(&conn, run_id)?
    };
    if run.status == "cancelled" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "This run was cancelled.".into(),
            fields: None,
        });
    }
    let Some(step) = run
        .steps
        .iter()
        .find(|step| step.status == "pending")
        .cloned()
    else {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.execute(
            "UPDATE agent_runs SET status = 'completed', updated_at = ?1 WHERE id = ?2",
            params![now(), run_id],
        )
        .map_err(|_| AppError::internal("agent_run_complete"))?;
        return Ok((load_run(&conn, run_id)?, None));
    };
    let payload: Value = serde_json::from_str(&step.input_json).map_err(|_| AppError {
        code: "INVALID_INPUT".into(),
        message: "The step payload is not valid JSON.".into(),
        fields: None,
    })?;
    let amount = payload
        .get("amount")
        .and_then(Value::as_str)
        .map(str::to_string);
    let decision = authorize(
        db,
        Some(&run.conversation_id),
        &step.action_key,
        amount.as_deref(),
    )?;
    let mode = agent_policy::get_conversation_mode(db, &run.conversation_id)
        .map(|mode| mode.mode.as_str().to_string())
        .unwrap_or_else(|_| "ask".into());

    match decision {
        ModeDecision::Block => {
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            conn.execute(
                "UPDATE agent_run_steps SET status = 'failed', result_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![
                    serde_json::json!({ "error": "Blocked by agent policy" }).to_string(),
                    now(),
                    step.id
                ],
            )
            .map_err(|_| AppError::internal("agent_run_step_fail"))?;
            conn.execute(
                "UPDATE agent_runs SET status = 'failed', updated_at = ?1 WHERE id = ?2",
                params![now(), run_id],
            )
            .map_err(|_| AppError::internal("agent_run_fail"))?;
            Ok((load_run(&conn, run_id)?, None))
        }
        ModeDecision::Approve => {
            let record_id = payload
                .get("invoice_id")
                .or_else(|| payload.get("bill_id"))
                .or_else(|| payload.get("id"))
                .or_else(|| payload.get("payment_id"))
                .and_then(Value::as_str)
                .unwrap_or(&step.id)
                .to_string();
            let record = RecordRef {
                record_type: "record".into(),
                id: record_id,
                version: payload
                    .get("expected_version")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1),
                number: None,
                deep_link: "/wally".into(),
            };
            let approval = request_approval(
                db,
                &step.action_key,
                &payload,
                &format!("Step {}: {}", step.seq + 1, step.title),
                Some(&record),
                Some(&run.conversation_id),
                session_id,
                &mode,
            )?;
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            conn.execute(
                "UPDATE agent_run_steps SET status = 'awaiting_approval', approval_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![approval.id, now(), step.id],
            )
            .map_err(|_| AppError::internal("agent_run_step_wait"))?;
            conn.execute(
                "UPDATE agent_runs SET status = 'awaiting_approval', updated_at = ?1 WHERE id = ?2",
                params![now(), run_id],
            )
            .map_err(|_| AppError::internal("agent_run_wait"))?;
            Ok((load_run(&conn, run_id)?, None))
        }
        ModeDecision::Run => {
            let context = ExecutionContext {
                session_id,
                mode: &mode,
            };
            let result = execute_action(db, &step.action_key, &payload, &context);
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            match result {
                Ok(outcome) => {
                    conn.execute(
                        "UPDATE agent_run_steps SET status = 'completed', result_json = ?1, updated_at = ?2 WHERE id = ?3",
                        params![
                            serde_json::to_string(&outcome).unwrap_or_default(),
                            now(),
                            step.id
                        ],
                    )
                    .map_err(|_| AppError::internal("agent_run_step_complete"))?;
                    let remaining: i64 = conn
                        .query_row(
                            "SELECT COUNT(*) FROM agent_run_steps WHERE run_id = ?1 AND status = 'pending'",
                            [run_id],
                            |row| row.get(0),
                        )
                        .unwrap_or(0);
                    conn.execute(
                        "UPDATE agent_runs SET status = ?1, updated_at = ?2 WHERE id = ?3",
                        params![
                            if remaining > 0 {
                                "running"
                            } else {
                                "completed"
                            },
                            now(),
                            run_id
                        ],
                    )
                    .map_err(|_| AppError::internal("agent_run_update"))?;
                    Ok((load_run(&conn, run_id)?, Some(outcome)))
                }
                Err(error) => {
                    conn.execute(
                        "UPDATE agent_run_steps SET status = 'failed', result_json = ?1, updated_at = ?2 WHERE id = ?3",
                        params![
                            serde_json::json!({ "error": error.message }).to_string(),
                            now(),
                            step.id
                        ],
                    )
                    .map_err(|_| AppError::internal("agent_run_step_fail"))?;
                    conn.execute(
                        "UPDATE agent_runs SET status = 'failed', updated_at = ?1 WHERE id = ?2",
                        params![now(), run_id],
                    )
                    .map_err(|_| AppError::internal("agent_run_fail"))?;
                    Ok((load_run(&conn, run_id)?, None))
                }
            }
        }
    }
}

/// After an approval created by a run step is executed, mark the step complete
/// and continue the run when possible.
pub fn complete_step_for_approval(
    db: &Database,
    approval_id: &str,
    outcome: &ActionOutcome,
) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let run_id: Option<String> = conn
        .query_row(
            "SELECT run_id FROM agent_run_steps WHERE approval_id = ?1",
            [approval_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("agent_run_step_lookup"))?;
    let Some(run_id) = run_id else {
        return Ok(());
    };
    conn.execute(
        "UPDATE agent_run_steps SET status = 'completed', result_json = ?1, updated_at = ?2
         WHERE approval_id = ?3",
        params![
            serde_json::to_string(outcome).unwrap_or_default(),
            now(),
            approval_id
        ],
    )
    .map_err(|_| AppError::internal("agent_run_step_complete"))?;
    let remaining: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM agent_run_steps WHERE run_id = ?1 AND status = 'pending'",
            [&run_id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    conn.execute(
        "UPDATE agent_runs SET status = ?1, updated_at = ?2 WHERE id = ?3",
        params![
            if remaining > 0 {
                "running"
            } else {
                "completed"
            },
            now(),
            run_id
        ],
    )
    .map_err(|_| AppError::internal("agent_run_update"))?;
    Ok(())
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
    fn a_run_survives_reload_and_caps_steps() {
        let db = test_db();
        let conversation = crate::services::agent::create_conversation(&db).unwrap();
        let run = create_run(
            &db,
            CreateRunInput {
                conversation_id: conversation.id.clone(),
                goal: "Invoice and receipt".into(),
                steps: vec![
                    PlanStepInput {
                        action_key: "sales.draft.create".into(),
                        title: "Draft invoice".into(),
                        input_json: "{}".into(),
                    },
                    PlanStepInput {
                        action_key: "payments.record".into(),
                        title: "Record payment".into(),
                        input_json: "{}".into(),
                    },
                ],
            },
        )
        .unwrap();
        assert_eq!(run.steps.len(), 2);
        assert!(run.steps[0].operation_key.contains("step-0"));
        assert!(run.steps[0].input_json.contains("operation_key"));
        // Reload from SQLite.
        let loaded = get_run(&db, &run.id).unwrap();
        assert_eq!(loaded.goal, "Invoice and receipt");
        assert_eq!(list_runs(&db, Some(&conversation.id)).unwrap().len(), 1);

        let too_many = CreateRunInput {
            conversation_id: conversation.id.clone(),
            goal: "Too long".into(),
            steps: (0..=MAX_RUN_STEPS)
                .map(|index| PlanStepInput {
                    action_key: "sales.draft.create".into(),
                    title: format!("Step {index}"),
                    input_json: "{}".into(),
                })
                .collect(),
        };
        assert_eq!(
            create_run(&db, too_many).unwrap_err().code,
            "TOO_MANY_STEPS"
        );
    }

    #[test]
    fn cancelling_a_run_marks_pending_steps_cancelled_and_resume_restores_them() {
        let db = test_db();
        let conversation = crate::services::agent::create_conversation(&db).unwrap();
        let run = create_run(
            &db,
            CreateRunInput {
                conversation_id: conversation.id.clone(),
                goal: "Multi step".into(),
                steps: vec![PlanStepInput {
                    action_key: "sales.draft.create".into(),
                    title: "Draft".into(),
                    input_json: "{}".into(),
                }],
            },
        )
        .unwrap();
        let cancelled = cancel_run(&db, &run.id, Some("owner")).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert_eq!(cancelled.steps[0].status, "cancelled");
        let resumed = resume_run(&db, &run.id).unwrap();
        assert_eq!(resumed.status, "running");
        assert_eq!(resumed.steps[0].status, "pending");
    }
}
