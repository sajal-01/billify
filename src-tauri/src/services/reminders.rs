// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Payment reminders and due-bill notifications (B09).
//!
//! Everything here is a read of the existing open-invoice ageing plus a small
//! per-party settings table. Nothing sends a message: the user shares a
//! reminder from the sharing dialog and marks the party reminded afterwards.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit, payments::load_open_invoices_internal},
};
use billing_core::parse_money;
use rusqlite::{Connection, OptionalExtension, params};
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

fn validate_iso_date(value: &str) -> Result<(), AppError> {
    let bytes = value.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit());
    if !shape_ok || chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err() {
        return Err(field_err("as_of_date", "Enter date in YYYY-MM-DD format."));
    }
    Ok(())
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PaymentRemindersInput {
    /// The date overdue days are measured from (usually today).
    pub as_of_date: String,
    /// Include parties that have opted out (the reminders page shows them
    /// greyed so the user can opt them back in). Defaults to false.
    pub include_opted_out: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentReminderDto {
    pub invoice_id: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub due_date: Option<String>,
    pub effective_due_date: String,
    pub party_id: String,
    pub party_name: String,
    pub party_phone: Option<String>,
    pub party_email: Option<String>,
    /// Outstanding as a decimal rupee string.
    pub outstanding_amount: String,
    pub days_past_due: i32,
    /// `0_30` | `31_60` | `61_90` | `90_plus`
    pub ageing_bucket: String,
    pub opt_out: bool,
    pub last_reminded_on: Option<String>,
}

/// Lists overdue, unpaid sales invoices with age buckets, phone/email and the
/// party's reminder settings. A bill drops off as soon as it is settled,
/// because the source ageing excludes invoices with nothing outstanding.
pub fn list_payment_reminders(
    db: &Database,
    input: PaymentRemindersInput,
) -> Result<Vec<PaymentReminderDto>, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    validate_iso_date(&as_of)?;
    let include_opted_out = input.include_opted_out.unwrap_or(false);
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let (open_invoices, _) = load_open_invoices_internal(&conn, &as_of, None, None)?;
    let mut out = Vec::new();
    for invoice in open_invoices {
        // Only overdue bills: due strictly before the as-of date.
        if invoice.days_past_due <= 0 {
            continue;
        }
        // The shared walk-in identity is excluded from reminders.
        let is_walkin: bool = conn
            .query_row(
                "SELECT is_walkin FROM parties WHERE id = ?1",
                [&invoice.party_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("reminder_walkin_lookup"))?
            .unwrap_or(false);
        if is_walkin {
            continue;
        }
        let (party_phone, party_email): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT phone, email FROM parties WHERE id = ?1",
                [&invoice.party_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("reminder_party_lookup"))?
            .unwrap_or((None, None));
        let settings: Option<(i64, Option<String>)> = conn
            .query_row(
                "SELECT opt_out, last_reminded_on FROM party_reminder_settings
                 WHERE party_id = ?1",
                [&invoice.party_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("reminder_settings_lookup"))?;
        let (opt_out, last_reminded_on) = match settings {
            Some((flag, last)) => (flag != 0, last),
            None => (false, None),
        };
        if opt_out && !include_opted_out {
            continue;
        }
        out.push(PaymentReminderDto {
            invoice_id: invoice.id,
            doc_number: invoice.doc_number,
            doc_date: invoice.doc_date,
            due_date: invoice.due_date,
            effective_due_date: invoice.effective_due_date,
            party_id: invoice.party_id,
            party_name: invoice.party_name,
            party_phone,
            party_email,
            outstanding_amount: invoice.outstanding_amount,
            days_past_due: invoice.days_past_due,
            ageing_bucket: invoice.ageing_bucket,
            opt_out,
            last_reminded_on,
        });
    }
    // Oldest debt first.
    out.sort_by(|a, b| {
        b.days_past_due
            .cmp(&a.days_past_due)
            .then_with(|| a.party_name.cmp(&b.party_name))
    });
    Ok(out)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetReminderOptOutInput {
    pub party_id: String,
    pub opt_out: bool,
}

/// Records a party's reminder opt-out. Explicit user action; audit-logged.
pub fn set_party_reminder_opt_out(
    db: &Database,
    input: SetReminderOptOutInput,
) -> Result<PartyReminderSettingsDto, AppError> {
    let party_id = input.party_id.trim().to_owned();
    if party_id.is_empty() {
        return Err(field_err("party_id", "Select a party."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("reminder_optout_tx"))?;

    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1 AND is_walkin = 0)",
            [&party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("reminder_party_exists"))?;
    if !exists {
        return Err(field_err("party_id", "Party not found."));
    }

    tx.execute(
        "INSERT INTO party_reminder_settings
            (party_id, opt_out, last_reminded_on, device_id, created_at, updated_at)
         VALUES (?1, ?2, NULL, ?3, ?4, ?4)
         ON CONFLICT(party_id) DO UPDATE SET
            opt_out = excluded.opt_out, updated_at = excluded.updated_at",
        params![party_id, i64::from(input.opt_out), dev_id, now],
    )
    .map_err(|_| AppError::internal("reminder_optout_upsert"))?;

    record_audit(
        &tx,
        "party_reminder_settings",
        &party_id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "opt_out": input.opt_out }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_reminder_optout"))?;
    tx.commit()
        .map_err(|_| AppError::internal("reminder_optout_commit"))?;

    query_settings(&conn, &party_id)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct MarkRemindedInput {
    pub party_id: String,
    /// The day the user shared the reminder (YYYY-MM-DD).
    pub reminded_on: String,
}

/// Records that the user says they shared a reminder. Billify never infers
/// that a message was sent; only this explicit user action sets the date.
pub fn mark_party_reminded(
    db: &Database,
    input: MarkRemindedInput,
) -> Result<PartyReminderSettingsDto, AppError> {
    let party_id = input.party_id.trim().to_owned();
    if party_id.is_empty() {
        return Err(field_err("party_id", "Select a party."));
    }
    let reminded_on = input.reminded_on.trim().to_owned();
    validate_iso_date(&reminded_on)
        .map_err(|_| field_err("reminded_on", "Enter date in YYYY-MM-DD format."))?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("reminder_mark_tx"))?;

    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1 AND is_walkin = 0)",
            [&party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("reminder_party_exists"))?;
    if !exists {
        return Err(field_err("party_id", "Party not found."));
    }

    tx.execute(
        "INSERT INTO party_reminder_settings
            (party_id, opt_out, last_reminded_on, device_id, created_at, updated_at)
         VALUES (?1, 0, ?2, ?3, ?4, ?4)
         ON CONFLICT(party_id) DO UPDATE SET
            last_reminded_on = excluded.last_reminded_on,
            updated_at = excluded.updated_at",
        params![party_id, reminded_on, dev_id, now],
    )
    .map_err(|_| AppError::internal("reminder_mark_upsert"))?;

    record_audit(
        &tx,
        "party_reminder_settings",
        &party_id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "last_reminded_on": reminded_on }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_reminder_mark"))?;
    tx.commit()
        .map_err(|_| AppError::internal("reminder_mark_commit"))?;

    query_settings(&conn, &party_id)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyReminderSettingsDto {
    pub party_id: String,
    pub opt_out: bool,
    pub last_reminded_on: Option<String>,
}

pub fn get_party_reminder_settings(
    db: &Database,
    party_id: String,
) -> Result<PartyReminderSettingsDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_settings(&conn, party_id.trim())
}

fn query_settings(conn: &Connection, party_id: &str) -> Result<PartyReminderSettingsDto, AppError> {
    let row: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT opt_out, last_reminded_on FROM party_reminder_settings
             WHERE party_id = ?1",
            [party_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("reminder_settings_query"))?;
    let (opt_out, last_reminded_on) = match row {
        Some((flag, last)) => (flag != 0, last),
        None => (false, None),
    };
    Ok(PartyReminderSettingsDto {
        party_id: party_id.to_owned(),
        opt_out,
        last_reminded_on,
    })
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct DueBillNotificationsInput {
    pub as_of_date: String,
    /// Override the business's due-soon window; otherwise `business_profile`.
    pub within_days: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DueBillNotificationDto {
    pub invoice_id: String,
    pub doc_number: Option<String>,
    pub party_id: String,
    pub party_name: String,
    pub due_date: String,
    /// 0 means due today; negative means overdue.
    pub days_until_due: i32,
    pub outstanding_amount: String,
    pub overdue: bool,
}

/// Computes bills falling due (today or within the window), plus overdue
/// bills, for the in-app notification shown when the app opens. Excludes the
/// walk-in identity and settled bills. Read-only.
pub fn get_due_bill_notifications(
    db: &Database,
    input: DueBillNotificationsInput,
) -> Result<Vec<DueBillNotificationDto>, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    validate_iso_date(&as_of)?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let window_days = match input.within_days {
        Some(value) => value.clamp(1, 90) as i64,
        None => {
            let configured: Option<i64> = conn
                .query_row(
                    "SELECT due_soon_days FROM business_profile WHERE is_active = 1 LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| AppError::internal("due_soon_setting"))?;
            configured.unwrap_or(7).clamp(1, 90)
        }
    };

    let (open_invoices, _) = load_open_invoices_internal(&conn, &as_of, None, None)?;
    // `load_open_invoices_internal` only returns bills dated on or before the
    // as-of date, which is right for ageing; a bill issued today is included.
    let mut out = Vec::new();
    for invoice in open_invoices {
        let is_walkin: bool = conn
            .query_row(
                "SELECT is_walkin FROM parties WHERE id = ?1",
                [&invoice.party_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("due_walkin_lookup"))?
            .unwrap_or(false);
        if is_walkin {
            continue;
        }
        // days_past_due is positive when overdue, 0 on the due date, negative
        // before it.
        let days_until_due = -i64::from(invoice.days_past_due);
        let overdue = invoice.days_past_due > 0;
        let due_soon = days_until_due >= 0 && days_until_due <= window_days;
        if !overdue && !due_soon {
            continue;
        }
        let outstanding_paise = parse_money(&invoice.outstanding_amount)
            .map_err(|_| AppError::internal("due_outstanding_parse"))?;
        if outstanding_paise <= 0 {
            continue;
        }
        out.push(DueBillNotificationDto {
            invoice_id: invoice.id,
            doc_number: invoice.doc_number,
            party_id: invoice.party_id,
            party_name: invoice.party_name,
            due_date: invoice.effective_due_date,
            days_until_due: i32::try_from(days_until_due).unwrap_or(i32::MIN),
            outstanding_amount: invoice.outstanding_amount,
            overdue,
        });
    }
    out.sort_by(|a, b| {
        b.days_until_due
            .cmp(&a.days_until_due)
            .then_with(|| a.party_name.cmp(&b.party_name))
    });
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DueSoonSettingDto {
    pub due_soon_days: u32,
}

pub fn get_due_soon_setting(db: &Database) -> Result<DueSoonSettingDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let configured: Option<i64> = conn
        .query_row(
            "SELECT due_soon_days FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("due_soon_setting_read"))?;
    Ok(DueSoonSettingDto {
        due_soon_days: u32::try_from(configured.unwrap_or(7).clamp(1, 90)).unwrap_or(7),
    })
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetDueSoonSettingInput {
    pub due_soon_days: u32,
}

/// Saves the business-level due-soon window (1 to 90 days, default 7).
pub fn set_due_soon_setting(
    db: &Database,
    input: SetDueSoonSettingInput,
) -> Result<DueSoonSettingDto, AppError> {
    if !(1..=90).contains(&input.due_soon_days) {
        return Err(field_err(
            "due_soon_days",
            "Enter a whole number of days from 1 to 90.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("due_soon_tx"))?;
    let biz: Option<String> = tx
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("due_soon_biz"))?;
    let biz = biz.ok_or_else(|| field_err("business", "Complete business setup first."))?;
    tx.execute(
        "UPDATE business_profile SET due_soon_days = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(input.due_soon_days), now, biz],
    )
    .map_err(|_| AppError::internal("due_soon_update"))?;
    record_audit(
        &tx,
        "business_profile",
        &biz,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "due_soon_days": input.due_soon_days }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_due_soon"))?;
    tx.commit()
        .map_err(|_| AppError::internal("due_soon_commit"))?;
    Ok(DueSoonSettingDto {
        due_soon_days: input.due_soon_days,
    })
}
