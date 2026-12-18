// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Bank reconciliation and post-dated cheques (B10).
//!
//! Task 1: bank accounts mapped to ledger accounts. Later tasks add statement
//! import, matching, drafts, reconciliation statements and the PDC register.
//!
//! Money is integer paise; all arithmetic and validation is in Rust.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{money_string, parse_money};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

pub(crate) fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

pub(crate) fn opt_trimmed(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_owned())
        }
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BankAccountDto {
    pub id: String,
    pub name: String,
    pub bank_name: Option<String>,
    pub account_number: Option<String>,
    pub ledger_account_id: String,
    pub ledger_account_name: String,
    pub ledger_account_code: String,
    pub opening_balance: String,
    pub is_default: bool,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateBankAccountInput {
    pub name: String,
    pub bank_name: Option<String>,
    pub account_number: Option<String>,
    pub ledger_account_id: String,
    pub opening_balance: Option<String>,
    pub is_default: Option<bool>,
}

const BANK_ACCOUNT_SELECT: &str = "SELECT b.id, b.name, b.bank_name, b.account_number,
        b.ledger_account_id, a.name, a.code, b.opening_balance_paise,
        b.is_default, b.is_active, b.created_at, b.updated_at
     FROM bank_accounts b JOIN accounts a ON a.id = b.ledger_account_id";

fn map_bank_account(r: &rusqlite::Row<'_>) -> rusqlite::Result<BankAccountDto> {
    Ok(BankAccountDto {
        id: r.get(0)?,
        name: r.get(1)?,
        bank_name: r.get(2)?,
        account_number: r.get(3)?,
        ledger_account_id: r.get(4)?,
        ledger_account_name: r.get(5)?,
        ledger_account_code: r.get(6)?,
        opening_balance: money_string(r.get::<_, i64>(7)?),
        is_default: r.get::<_, i64>(8)? != 0,
        is_active: r.get::<_, i64>(9)? != 0,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

pub fn list_bank_accounts(
    db: &Database,
    active_only: bool,
) -> Result<Vec<BankAccountDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!(
        "{BANK_ACCOUNT_SELECT} {} ORDER BY b.is_default DESC, b.name COLLATE NOCASE",
        if active_only {
            "WHERE b.is_active = 1"
        } else {
            ""
        }
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_bank_accounts_prepare"))?;
    let rows = stmt
        .query_map([], map_bank_account)
        .map_err(|_| AppError::internal("list_bank_accounts_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_bank_accounts_collect"))?;
    Ok(rows)
}

fn query_bank_account(conn: &Connection, id: &str) -> Result<BankAccountDto, AppError> {
    conn.query_row(
        &format!("{BANK_ACCOUNT_SELECT} WHERE b.id = ?1"),
        [id],
        map_bank_account,
    )
    .optional()
    .map_err(|_| AppError::internal("query_bank_account"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Bank account not found.".into(),
        fields: None,
    })
}

/// Creates a bank account mapped to an active asset ledger account.
pub fn create_bank_account(
    db: &Database,
    input: CreateBankAccountInput,
) -> Result<BankAccountDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err(
            "name",
            "Enter a bank account name (1–120 characters).",
        ));
    }
    let ledger_id = input.ledger_account_id.trim().to_owned();
    if ledger_id.is_empty() {
        return Err(field_err("ledger_account_id", "Select a ledger account."));
    }
    let opening_paise = match input.opening_balance.as_deref().map(str::trim) {
        None | Some("") => 0,
        Some(raw) => parse_money(raw)
            .map_err(|_| field_err("opening_balance", "Enter a valid opening balance."))?,
    };

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_bank_account_tx"))?;

    let ledger: Option<(String, bool)> = tx
        .query_row(
            "SELECT type, is_active FROM accounts WHERE id = ?1",
            [&ledger_id],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)),
        )
        .optional()
        .map_err(|_| AppError::internal("bank_ledger_lookup"))?;
    match ledger {
        None => {
            return Err(field_err(
                "ledger_account_id",
                "Ledger account does not exist.",
            ));
        }
        Some((_, false)) => {
            return Err(field_err(
                "ledger_account_id",
                "Choose an active ledger account.",
            ));
        }
        Some((t, true)) if t != "asset" => {
            return Err(field_err(
                "ledger_account_id",
                "A bank ledger account must be an asset account.",
            ));
        }
        _ => {}
    }

    let name_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bank_accounts WHERE lower(trim(name)) = lower(trim(?1)))",
            [&name],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("bank_name_dup"))?;
    if name_exists {
        return Err(field_err(
            "name",
            "A bank account with this name already exists.",
        ));
    }

    let want_default = input.is_default.unwrap_or(false);
    if want_default {
        tx.execute(
            "UPDATE bank_accounts SET is_default = 0, updated_at = ?1 WHERE is_default = 1",
            [&now],
        )
        .map_err(|_| AppError::internal("bank_default_reset"))?;
    }

    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO bank_accounts (
            id, name, bank_name, account_number, ledger_account_id,
            opening_balance_paise, is_default, is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        params![
            id,
            name,
            opt_trimmed(input.bank_name),
            opt_trimmed(input.account_number),
            ledger_id,
            opening_paise,
            i64::from(want_default),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("insert_bank_account"))?;

    record_audit(
        &tx,
        "bank_accounts",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "name": name,
                "ledger_account_id": ledger_id,
                "opening_balance_paise": opening_paise,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_bank_account"))?;
    tx.commit()
        .map_err(|_| AppError::internal("create_bank_account_commit"))?;
    query_bank_account(&conn, &id)
}

pub fn set_bank_account_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<BankAccountDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("bank_active_tx"))?;
    let existing = query_bank_account(&tx, &id)?;
    if !is_active && existing.is_default {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Set another bank account as default before deactivating this one.".into(),
            fields: None,
        });
    }
    tx.execute(
        "UPDATE bank_accounts SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("bank_active_update"))?;
    record_audit(
        &tx,
        "bank_accounts",
        &id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_bank_active"))?;
    tx.commit()
        .map_err(|_| AppError::internal("bank_active_commit"))?;
    query_bank_account(&conn, &id)
}

/// Resolves the ledger account a payment should post to (B10).
///
/// Cash always posts to `acct-1000`. Any other mode: if `bank_account_name`
/// matches an active bank account by name (case-insensitive), use its mapped
/// ledger account; otherwise return `None` so the caller keeps the historical
/// `acct-1010` fallback. Reads only; safe inside a posting transaction.
pub(crate) fn resolve_payment_ledger_account(
    conn: &Connection,
    mode: &str,
    bank_account_name: Option<&str>,
) -> Result<Option<String>, AppError> {
    if mode.trim() == "cash" {
        return Ok(None);
    }
    let Some(name) = bank_account_name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    conn.query_row(
        "SELECT b.ledger_account_id
         FROM bank_accounts b
         JOIN accounts a ON a.id = b.ledger_account_id
         WHERE b.is_active = 1 AND a.is_active = 1
           AND lower(trim(b.name)) = lower(trim(?1))
         LIMIT 1",
        [name],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(|_| AppError::internal("resolve_payment_ledger"))
}

/// Resolves the business's default charge account, validated to exist.
/// Preference: explicit business setting, else an account named "Bank Charges"
/// (case-insensitive), else Operating Expenses (`acct-5200`).
pub(crate) fn resolve_charge_account(conn: &Connection) -> Result<String, AppError> {
    let configured: Option<String> = conn
        .query_row(
            "SELECT bank_charge_account_id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("charge_acct_setting"))?
        .flatten();
    if let Some(id) = configured {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM accounts WHERE id = ?1 AND is_active = 1)",
                [&id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("charge_acct_check"))?;
        if ok {
            return Ok(id);
        }
    }
    let named: Option<String> = conn
        .query_row(
            "SELECT id FROM accounts WHERE is_active = 1 AND lower(trim(name)) = 'bank charges' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("charge_acct_named"))?;
    if let Some(id) = named {
        return Ok(id);
    }
    Ok(billing_core::accounting::system_accounts::OPERATING_EXPENSE.to_owned())
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetBankChargeAccountInput {
    /// Ledger account id, or `null` to clear back to the default.
    pub account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BankChargeAccountSettingDto {
    /// The effective account used for bank-charge drafts.
    pub account_id: String,
    pub account_name: String,
    /// The explicitly configured account, or `None` when using the default.
    pub configured_account_id: Option<String>,
}

pub fn get_bank_charge_account_setting(
    db: &Database,
) -> Result<BankChargeAccountSettingDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let configured: Option<String> = conn
        .query_row(
            "SELECT bank_charge_account_id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("charge_acct_setting"))?
        .flatten();
    let effective = resolve_charge_account(&conn)?;
    let (account_name,): (String,) = conn
        .query_row(
            "SELECT name FROM accounts WHERE id = ?1",
            [&effective],
            |r| Ok((r.get(0)?,)),
        )
        .map_err(|_| AppError::internal("charge_acct_name"))?;
    Ok(BankChargeAccountSettingDto {
        account_id: effective,
        account_name,
        configured_account_id: configured,
    })
}

pub fn set_bank_charge_account_setting(
    db: &Database,
    input: SetBankChargeAccountInput,
) -> Result<BankChargeAccountSettingDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("charge_acct_tx"))?;
    let biz: Option<String> = tx
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("charge_acct_biz"))?;
    let biz = biz.ok_or_else(|| field_err("business", "Complete business setup first."))?;
    let account_id = opt_trimmed(input.account_id);
    if let Some(ref id) = account_id {
        let ok: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM accounts WHERE id = ?1 AND is_active = 1)",
                [id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("charge_acct_exists"))?;
        if !ok {
            return Err(field_err("account_id", "Choose an active ledger account."));
        }
    }
    tx.execute(
        "UPDATE business_profile SET bank_charge_account_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![account_id, now, biz],
    )
    .map_err(|_| AppError::internal("charge_acct_update"))?;
    record_audit(
        &tx,
        "business_profile",
        &biz,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "bank_charge_account_id": account_id }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_charge_acct"))?;
    tx.commit()
        .map_err(|_| AppError::internal("charge_acct_commit"))?;
    drop(conn);
    get_bank_charge_account_setting(db)
}
