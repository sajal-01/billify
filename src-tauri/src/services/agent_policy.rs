// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Agent mode and policy profiles (AGENT-MEGA Stage 5/6).
//!
//! The mode is stored per conversation in SQLite and read by Rust at execution
//! time. The frontend never sends the mode as a trusted parameter. Every
//! decision runs through the pure `agent_core::decide_agent_action` function;
//! this module only gathers the inputs (mode, pins, limits, role, pause).

use crate::{
    db::Database,
    services::{
        AppError,
        agent_manifest::{CoverageClass, coverage_for, coverage_for_action},
        approvals::{current_role_value, payload_hash},
        audit::record_audit,
        permissions::{parse_role, permission_for, role_allows},
    },
};
use agent_core::{
    ActionClass, ActionPins, AgentMode, ModeDecision, PolicyLimits, decide_agent_action,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::OnceLock;

/// A fresh id per process start, used to make Full access fall back to Ask on
/// restart unless the owner opted to persist it.
fn process_session() -> &'static str {
    static SESSION: OnceLock<String> = OnceLock::new();
    SESSION.get_or_init(agent_core::new_id)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |row| row.get(0),
    )
    .map_err(|_| AppError::internal("agent_policy_device"))
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentPolicySettings {
    pub default_mode: AgentMode,
    pub full_access_persists: bool,
    pub paused: bool,
    pub daily_volume_limit: u32,
    pub policy_version: u32,
    pub updated_by: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetAgentPolicyInput {
    pub default_mode: String,
    pub full_access_persists: bool,
    pub paused: bool,
    pub daily_volume_limit: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentActionPinDto {
    pub action_key: String,
    pub class: ActionClass,
    pub always_ask: bool,
    pub disabled: bool,
    pub amount_limit: Option<String>,
    pub daily_limit: Option<u32>,
    pub updated_by: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetAgentActionPinInput {
    pub action_key: String,
    pub always_ask: bool,
    pub disabled: bool,
    pub amount_limit: Option<String>,
    pub daily_limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConversationMode {
    pub conversation_id: String,
    /// The stored value.
    pub stored_mode: AgentMode,
    /// The effective value (Full access may have fallen back to Ask).
    pub mode: AgentMode,
    pub full_access_persists: bool,
}

// ---------------------------------------------------------------------------
// Policy settings
// ---------------------------------------------------------------------------

fn read_settings(conn: &Connection) -> Result<AgentPolicySettings, AppError> {
    let row = conn
        .query_row(
            "SELECT default_mode, full_access_persists, paused, daily_volume_limit,
                    policy_version, updated_by, updated_at
             FROM agent_policy_settings WHERE singleton = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("agent_policy_read"))?;
    Ok(AgentPolicySettings {
        default_mode: AgentMode::parse(&row.0).unwrap_or(AgentMode::Ask),
        full_access_persists: row.1 != 0,
        paused: row.2 != 0,
        daily_volume_limit: u32::try_from(row.3).unwrap_or(0),
        policy_version: u32::try_from(row.4).unwrap_or(1),
        updated_by: row.5,
        updated_at: row.6,
    })
}

pub fn get_settings(db: &Database) -> Result<AgentPolicySettings, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    read_settings(&conn)
}

/// Read settings on an already-locked connection.
pub fn get_settings_from_conn(conn: &Connection) -> Result<AgentPolicySettings, AppError> {
    read_settings(conn)
}

/// Update the business policy. User-only: the command layer rejects the agent.
pub fn set_settings(
    db: &Database,
    input: SetAgentPolicyInput,
    actor: Option<&str>,
) -> Result<AgentPolicySettings, AppError> {
    let default_mode = AgentMode::parse(&input.default_mode).ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "Choose a valid agent mode: ask, approve or full.".into(),
        fields: None,
    })?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let actor = actor.unwrap_or("user").to_string();
    let before = read_settings(&conn)?;
    let now = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_policy_tx"))?;
    tx.execute(
        "UPDATE agent_policy_settings
         SET default_mode = ?1, full_access_persists = ?2, paused = ?3,
             daily_volume_limit = ?4, policy_version = policy_version + 1,
             updated_by = ?5, updated_at = ?6
         WHERE singleton = 1",
        params![
            default_mode.as_str(),
            i64::from(input.full_access_persists),
            i64::from(input.paused),
            i64::from(input.daily_volume_limit),
            actor,
            now,
        ],
    )
    .map_err(|_| AppError::internal("agent_policy_write"))?;
    let after = read_settings(&tx)?;
    record_audit(
        &tx,
        "agent_policy_settings",
        "singleton",
        "update",
        Some(&actor),
        Some(
            &serde_json::json!({
                "default_mode": before.default_mode.as_str(),
                "full_access_persists": before.full_access_persists,
                "paused": before.paused,
                "daily_volume_limit": before.daily_volume_limit,
                "policy_version": before.policy_version,
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "default_mode": after.default_mode.as_str(),
                "full_access_persists": after.full_access_persists,
                "paused": after.paused,
                "daily_volume_limit": after.daily_volume_limit,
                "policy_version": after.policy_version,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_policy_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_policy_commit"))?;
    Ok(after)
}

// ---------------------------------------------------------------------------
// Per-action pins
// ---------------------------------------------------------------------------

pub fn list_pins(db: &Database) -> Result<Vec<AgentActionPinDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT p.action_key, p.always_ask, p.disabled, p.amount_limit,
                    p.daily_limit, p.updated_by, p.updated_at
             FROM agent_action_pins p
             ORDER BY p.action_key",
        )
        .map_err(|_| AppError::internal("agent_pins_list"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)? != 0,
                row.get::<_, i64>(2)? != 0,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(|_| AppError::internal("agent_pins_list"))?;
    let mut out = Vec::new();
    for row in rows {
        let (action_key, always_ask, disabled, amount_limit, daily_limit, updated_by, updated_at) =
            row.map_err(|_| AppError::internal("agent_pins_list"))?;
        let class = class_for_action_key(&action_key);
        out.push(AgentActionPinDto {
            action_key,
            class,
            always_ask,
            disabled,
            amount_limit,
            daily_limit: daily_limit.and_then(|value| u32::try_from(value).ok()),
            updated_by,
            updated_at,
        });
    }
    Ok(out)
}

/// Set or clear one action's pin. User-only.
pub fn set_pin(
    db: &Database,
    input: SetAgentActionPinInput,
    actor: Option<&str>,
) -> Result<AgentActionPinDto, AppError> {
    let key = input.action_key.trim();
    if key.is_empty() {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "An action key is required.".into(),
            fields: None,
        });
    }
    // Only known registry actions may be pinned; an unknown key is a mistake.
    let known = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_action_registry WHERE action_key = ?1)",
            [key],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| AppError::internal("agent_pins_lookup"))?
    };
    if !known {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Unknown action key.".into(),
            fields: None,
        });
    }
    if let Some(limit) = input.amount_limit.as_deref() {
        billing_core::parse_money(limit.trim()).map_err(|_| AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Enter the amount limit as a rupee amount (e.g. 5000.00).".into(),
            fields: None,
        })?;
    }
    let actor = actor.unwrap_or("user").to_string();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let now = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_pin_tx"))?;
    let before = load_pin(&tx, key)?;
    if input.always_ask
        || input.disabled
        || input.amount_limit.is_some()
        || input.daily_limit.is_some()
    {
        tx.execute(
            "INSERT INTO agent_action_pins
                (action_key, always_ask, disabled, amount_limit, daily_limit, updated_by, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(action_key) DO UPDATE SET
                always_ask = excluded.always_ask,
                disabled = excluded.disabled,
                amount_limit = excluded.amount_limit,
                daily_limit = excluded.daily_limit,
                updated_by = excluded.updated_by,
                updated_at = excluded.updated_at",
            params![
                key,
                i64::from(input.always_ask),
                i64::from(input.disabled),
                input.amount_limit,
                input.daily_limit.map(i64::from),
                actor,
                now,
            ],
        )
        .map_err(|_| AppError::internal("agent_pin_write"))?;
    } else {
        tx.execute("DELETE FROM agent_action_pins WHERE action_key = ?1", [key])
            .map_err(|_| AppError::internal("agent_pin_delete"))?;
    }
    tx.execute(
        "UPDATE agent_policy_settings SET policy_version = policy_version + 1,
         updated_by = ?1, updated_at = ?2 WHERE singleton = 1",
        params![actor, now],
    )
    .map_err(|_| AppError::internal("agent_pin_policy_version"))?;
    record_audit(
        &tx,
        "agent_action_pins",
        key,
        "update",
        Some(&actor),
        before
            .as_ref()
            .map(|pin| {
                serde_json::json!({
                    "always_ask": pin.always_ask,
                    "disabled": pin.disabled,
                    "amount_limit": pin.amount_limit,
                    "daily_limit": pin.daily_limit,
                })
                .to_string()
            })
            .as_deref(),
        Some(
            &serde_json::json!({
                "always_ask": input.always_ask,
                "disabled": input.disabled,
                "amount_limit": input.amount_limit,
                "daily_limit": input.daily_limit,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_pin_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_pin_commit"))?;
    Ok(AgentActionPinDto {
        action_key: key.to_string(),
        class: class_for_action_key(key),
        always_ask: input.always_ask,
        disabled: input.disabled,
        amount_limit: input.amount_limit,
        daily_limit: input.daily_limit,
        updated_by: Some(actor),
        updated_at: Some(now),
    })
}

fn load_pin(conn: &Connection, key: &str) -> Result<Option<AgentActionPinDto>, AppError> {
    conn.query_row(
        "SELECT always_ask, disabled, amount_limit, daily_limit, updated_by, updated_at
         FROM agent_action_pins WHERE action_key = ?1",
        [key],
        |row| {
            Ok(AgentActionPinDto {
                action_key: key.to_string(),
                class: class_for_action_key(key),
                always_ask: row.get::<_, i64>(0)? != 0,
                disabled: row.get::<_, i64>(1)? != 0,
                amount_limit: row.get(2)?,
                daily_limit: row
                    .get::<_, Option<i64>>(3)?
                    .and_then(|value| u32::try_from(value).ok()),
                updated_by: row.get(4)?,
                updated_at: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("agent_pin_load"))
}

// ---------------------------------------------------------------------------
// Conversation mode
// ---------------------------------------------------------------------------

fn read_conversation_mode(
    conn: &Connection,
    conversation_id: &str,
    settings: &AgentPolicySettings,
) -> Result<ConversationMode, AppError> {
    let (stored, session): (String, Option<String>) = conn
        .query_row(
            "SELECT agent_mode, agent_mode_session FROM wally_conversations WHERE id = ?1",
            [conversation_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("agent_mode_read"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "That conversation no longer exists.".into(),
            fields: None,
        })?;
    let stored_mode = AgentMode::parse(&stored).unwrap_or(AgentMode::Ask);
    let mode = if stored_mode == AgentMode::FullAccess
        && !settings.full_access_persists
        && session.as_deref() != Some(process_session())
    {
        AgentMode::Ask
    } else {
        stored_mode
    };
    Ok(ConversationMode {
        conversation_id: conversation_id.to_string(),
        stored_mode,
        mode,
        full_access_persists: settings.full_access_persists,
    })
}

pub fn get_conversation_mode(
    db: &Database,
    conversation_id: &str,
) -> Result<ConversationMode, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let settings = read_settings(&conn)?;
    read_conversation_mode(&conn, conversation_id, &settings)
}

/// Change one conversation's mode. This is a user-only command: the agent and
/// any record text cannot change it. Tightening takes effect immediately
/// because every step reads the mode at execution time.
pub fn set_conversation_mode(
    db: &Database,
    conversation_id: &str,
    mode: &str,
    actor: Option<&str>,
) -> Result<ConversationMode, AppError> {
    let parsed = AgentMode::parse(mode).ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "Choose a valid agent mode: ask, approve or full.".into(),
        fields: None,
    })?;
    let actor = actor.unwrap_or("user").to_string();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let settings = read_settings(&conn)?;
    let before = read_conversation_mode(&conn, conversation_id, &settings)?;
    let now = now();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("agent_mode_tx"))?;
    tx.execute(
        "UPDATE wally_conversations
         SET agent_mode = ?1, agent_mode_set_at = ?2, agent_mode_session = ?3
         WHERE id = ?4",
        params![parsed.as_str(), now, process_session(), conversation_id],
    )
    .map_err(|_| AppError::internal("agent_mode_write"))?;
    record_audit(
        &tx,
        "wally_conversations",
        conversation_id,
        "update",
        Some(&actor),
        Some(&serde_json::json!({ "agent_mode": before.stored_mode.as_str() }).to_string()),
        Some(&serde_json::json!({ "agent_mode": parsed.as_str() }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_mode_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("agent_mode_commit"))?;
    Ok(ConversationMode {
        conversation_id: conversation_id.to_string(),
        stored_mode: parsed,
        mode: parsed,
        full_access_persists: settings.full_access_persists,
    })
}

/// The business default used when a new conversation is created.
pub fn default_mode(conn: &Connection) -> AgentMode {
    read_settings(conn)
        .map(|settings| settings.default_mode)
        .unwrap_or(AgentMode::Ask)
}

// ---------------------------------------------------------------------------
// Classification and evaluation
// ---------------------------------------------------------------------------

/// Map an action key to its class from the coverage manifest. Unknown keys are
/// blocked, never defaulted open.
pub fn class_for_action_key(action_key: &str) -> ActionClass {
    // Defence in depth: these families are always blocked.
    let lower = action_key.to_ascii_lowercase();
    for forbidden in [
        "delete",
        "restore",
        "backup",
        "export_all",
        "user.",
        "users.",
        "role",
        "permission",
        "licence",
        "license",
        "policy",
        "agent.mode",
    ] {
        if lower.contains(forbidden) {
            return ActionClass::Blocked;
        }
    }
    match coverage_for_action(action_key).map(|row| row.class) {
        Some(CoverageClass::Read) => ActionClass::Read,
        Some(CoverageClass::Draft) => ActionClass::DraftLowRisk,
        Some(CoverageClass::Write) => ActionClass::SensitiveWrite,
        Some(CoverageClass::UserOnly) => ActionClass::Blocked,
        None => ActionClass::Blocked,
    }
}

/// Class for a registered command name.
pub fn class_for_command(command: &str) -> ActionClass {
    match coverage_for(command).map(|row| row.class) {
        Some(CoverageClass::Read) => ActionClass::Read,
        Some(CoverageClass::Draft) => ActionClass::DraftLowRisk,
        Some(CoverageClass::Write) => ActionClass::SensitiveWrite,
        Some(CoverageClass::UserOnly) | None => ActionClass::Blocked,
    }
}

fn calls_today(conn: &Connection, action_key: &str) -> u32 {
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    conn.query_row(
        "SELECT COUNT(*) FROM agent_operations
         WHERE action_key = ?1 AND substr(created_at, 1, 10) = ?2",
        params![action_key, today],
        |row| row.get::<_, i64>(0),
    )
    .ok()
    .and_then(|value| u32::try_from(value).ok())
    .unwrap_or(0)
}

/// Role check for an action key. Owners always pass; other roles are checked
/// against the command's declared permission from the coverage manifest.
pub fn role_allows_action(action_key: &str) -> bool {
    let Some(command) = coverage_for_action(action_key).map(|row| row.command) else {
        // Internal actions that are not a Tauri command fall back to the
        // signed-in role: owners and accountants may read/draft; writes need
        // the permission declared on the registry later.
        return current_role_is_owner_or_none();
    };
    let Some(permission) = permission_for(command) else {
        return false;
    };
    match current_role_value() {
        None => true,
        Some(raw) => parse_role(&raw).is_some_and(|role| role_allows(role, permission)),
    }
}

fn current_role_is_owner_or_none() -> bool {
    current_role_value().is_none_or(|role| role == "owner")
}

/// Evaluate one action against the mode, pins, limits, role and pause switch.
///
/// `conversation_id` is `None` for actions that do not belong to a chat turn
/// (for example an approval re-validation), in which case the business default
/// mode applies.
pub fn authorize(
    db: &Database,
    conversation_id: Option<&str>,
    action_key: &str,
    amount: Option<&str>,
) -> Result<ModeDecision, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    authorize_conn(&conn, conversation_id, action_key, amount)
}

fn authorize_conn(
    conn: &Connection,
    conversation_id: Option<&str>,
    action_key: &str,
    amount: Option<&str>,
) -> Result<ModeDecision, AppError> {
    let settings = read_settings(conn)?;
    let mode = match conversation_id {
        Some(id) => read_conversation_mode(conn, id, &settings)?.mode,
        None => settings.default_mode,
    };
    let pins = load_pin(conn, action_key)?.map(|pin| ActionPins {
        always_ask: pin.always_ask,
        disabled: pin.disabled,
        amount_limit: pin.amount_limit,
        daily_limit: pin.daily_limit,
    });
    let limits = PolicyLimits {
        daily_volume_limit: Some(settings.daily_volume_limit),
        calls_today: calls_today(conn, action_key),
        amount,
    };
    let class = class_for_action_key(action_key);
    Ok(decide_agent_action(
        class,
        mode,
        pins.as_ref(),
        Some(&limits),
        role_allows_action(action_key),
        settings.paused,
    ))
}

/// User-only mode/policy changes must never be callable by the agent.
pub fn require_user_for_policy(caller: Option<&str>) -> Result<(), AppError> {
    if caller.map(str::trim) == Some("agent") {
        return Err(AppError {
            code: "FORBIDDEN_CALLER".into(),
            message: "Only the user can change the agent mode or policy.".into(),
            fields: None,
        });
    }
    Ok(())
}

/// Hash helper used by approvals and runs so the payload binding is identical.
pub fn action_payload_hash(payload: &serde_json::Value) -> String {
    payload_hash(&[&agent_core::canonical_json(payload)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    fn conversation(db: &Database) -> String {
        crate::services::agent::create_conversation(db).unwrap().id
    }

    #[test]
    fn defaults_are_ask_and_unpaused_with_a_daily_limit() {
        let db = test_db();
        let settings = get_settings(&db).unwrap();
        assert_eq!(settings.default_mode, AgentMode::Ask);
        assert!(!settings.full_access_persists);
        assert!(!settings.paused);
        assert!(settings.daily_volume_limit > 0);
    }

    #[test]
    fn mode_is_stored_per_conversation_and_agent_cannot_change_it() {
        let db = test_db();
        let id = conversation(&db);
        assert_eq!(
            get_conversation_mode(&db, &id).unwrap().mode,
            AgentMode::Ask
        );
        let err = require_user_for_policy(Some("agent")).unwrap_err();
        assert_eq!(err.code, "FORBIDDEN_CALLER");
        let updated = set_conversation_mode(&db, &id, "approve", Some("owner")).unwrap();
        assert_eq!(updated.mode, AgentMode::ApproveForMe);
        assert_eq!(
            get_conversation_mode(&db, &id).unwrap().mode,
            AgentMode::ApproveForMe
        );
    }

    #[test]
    fn full_access_falls_back_to_ask_after_restart_unless_persisted() {
        let db = test_db();
        let id = conversation(&db);
        set_conversation_mode(&db, &id, "full", Some("owner")).unwrap();
        assert_eq!(
            get_conversation_mode(&db, &id).unwrap().mode,
            AgentMode::FullAccess
        );
        // Simulate a restart by clearing the session marker.
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE wally_conversations SET agent_mode_session = 'old-process' WHERE id = ?1",
                [&id],
            )
            .unwrap();
        }
        assert_eq!(
            get_conversation_mode(&db, &id).unwrap().mode,
            AgentMode::Ask
        );
        // Persisting the setting keeps it across restart.
        set_settings(
            &db,
            SetAgentPolicyInput {
                default_mode: "ask".into(),
                full_access_persists: true,
                paused: false,
                daily_volume_limit: 100,
            },
            Some("owner"),
        )
        .unwrap();
        assert_eq!(
            get_conversation_mode(&db, &id).unwrap().mode,
            AgentMode::FullAccess
        );
    }

    #[test]
    fn mode_table_decisions_match_for_every_class() {
        let db = test_db();
        let id = conversation(&db);
        // Read runs in Ask.
        assert_eq!(
            authorize(&db, Some(&id), "parties.list", None).unwrap(),
            ModeDecision::Run
        );
        // Draft asks in Ask.
        assert_eq!(
            authorize(&db, Some(&id), "parties.create", None).unwrap(),
            ModeDecision::Approve
        );
        // Sensitive write asks in Ask.
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Approve
        );
        // Blocked stays blocked.
        assert_eq!(
            authorize(&db, Some(&id), "restore_backup", None).unwrap(),
            ModeDecision::Block
        );
        // Approve for me runs drafts, still asks for sensitive writes.
        set_conversation_mode(&db, &id, "approve", Some("owner")).unwrap();
        assert_eq!(
            authorize(&db, Some(&id), "parties.create", None).unwrap(),
            ModeDecision::Run
        );
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Approve
        );
        // Full access runs sensitive writes but never blocked ones.
        set_conversation_mode(&db, &id, "full", Some("owner")).unwrap();
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Run
        );
        assert_eq!(
            authorize(&db, Some(&id), "restore_backup", None).unwrap(),
            ModeDecision::Block
        );
    }

    #[test]
    fn pause_blocks_writes_immediately_and_full_access_respects_pins_and_limits() {
        let db = test_db();
        let id = conversation(&db);
        set_conversation_mode(&db, &id, "full", Some("owner")).unwrap();
        set_pin(
            &db,
            SetAgentActionPinInput {
                action_key: "sales.invoice.issue".into(),
                always_ask: true,
                disabled: false,
                amount_limit: Some("1000.00".into()),
                daily_limit: None,
            },
            Some("owner"),
        )
        .unwrap();
        // Always-ask pin wins over Full access.
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Approve
        );
        // Amount over the limit asks.
        set_pin(
            &db,
            SetAgentActionPinInput {
                action_key: "sales.invoice.cancel".into(),
                always_ask: false,
                disabled: false,
                amount_limit: Some("1000.00".into()),
                daily_limit: None,
            },
            Some("owner"),
        )
        .unwrap();
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.cancel", Some("1000.01")).unwrap(),
            ModeDecision::Approve
        );
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.cancel", Some("1000.00")).unwrap(),
            ModeDecision::Run
        );
        // Pause blocks writes but not reads.
        set_settings(
            &db,
            SetAgentPolicyInput {
                default_mode: "ask".into(),
                full_access_persists: true,
                paused: true,
                daily_volume_limit: 100,
            },
            Some("owner"),
        )
        .unwrap();
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Block
        );
        assert_eq!(
            authorize(&db, Some(&id), "parties.list", None).unwrap(),
            ModeDecision::Run
        );
    }

    #[test]
    fn disabled_pin_and_role_restrictions_narrow_full_access() {
        let db = test_db();
        let id = conversation(&db);
        set_conversation_mode(&db, &id, "full", Some("owner")).unwrap();
        set_pin(
            &db,
            SetAgentActionPinInput {
                action_key: "parties.create".into(),
                always_ask: false,
                disabled: true,
                amount_limit: None,
                daily_limit: None,
            },
            Some("owner"),
        )
        .unwrap();
        assert_eq!(
            authorize(&db, Some(&id), "parties.create", None).unwrap(),
            ModeDecision::Block
        );
    }

    #[test]
    fn role_restriction_narrows_the_agent_even_in_full_access() {
        let _guard = crate::services::auth::lock_test_state();
        let db = test_db();
        let id = conversation(&db);
        set_conversation_mode(&db, &id, "full", Some("owner")).unwrap();
        crate::services::approvals::set_current_role(Some("stock_keeper".into()));
        // stock_keeper lacks SalesIssue and PartiesWrite.
        assert_eq!(
            authorize(&db, Some(&id), "sales.invoice.issue", Some("100.00")).unwrap(),
            ModeDecision::Block
        );
        assert_eq!(
            authorize(&db, Some(&id), "parties.create", None).unwrap(),
            ModeDecision::Block
        );
        // stock_keeper has InventoryWrite.
        assert_eq!(
            authorize(&db, Some(&id), "inventory.adjust", None).unwrap(),
            ModeDecision::Run
        );
        crate::services::approvals::set_current_role(Some("owner".into()));
    }

    #[test]
    fn unknown_action_keys_are_blocked() {
        assert_eq!(class_for_action_key("nope.nope"), ActionClass::Blocked);
        assert_eq!(class_for_action_key("restore_backup"), ActionClass::Blocked);
        assert_eq!(
            class_for_action_key("sales.invoice.issue"),
            ActionClass::SensitiveWrite
        );
    }
}
