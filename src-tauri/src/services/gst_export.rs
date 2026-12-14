// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

#[cfg(test)]
mod tests;

use std::io::Write;
#[cfg(desktop)]
use std::path::Path;

use chrono::{FixedOffset, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use specta::Type;
use uuid::Uuid;

use super::{AppError, audit::record_audit, einvoice_snapshot, sales::query_invoice_by_id};
use crate::{db::Database, integrations::einvoice};

#[derive(Deserialize, Type)]
pub struct GstPortalExportInput {
    pub invoice_id: String,
    pub business_id: String,
    pub financial_year_id: String,
    pub transport: Option<einvoice::eway::RoadTransportInput>,
}

pub(crate) struct PreparedExport {
    input: GstPortalExportInput,
    bytes: Vec<u8>,
    prepared_on: NaiveDate,
}

impl PreparedExport {
    pub(crate) fn file_name(&self) -> &'static str {
        if self.input.transport.is_some() {
            "nic-ewaybill.json"
        } else {
            "nic-einvoice.json"
        }
    }
}

fn india_today() -> NaiveDate {
    let india = FixedOffset::east_opt(19_800).expect("valid IST offset");
    Utc::now().with_timezone(&india).date_naive()
}

fn check_issued(conn: &Connection, input: &GstPortalExportInput) -> Result<(), AppError> {
    let is_issued: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sales_invoices
          WHERE id = ?1 AND business_id = ?2 AND financial_year_id = ?3 AND status = 'issued'
            AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note'))",
            params![input.invoice_id, input.business_id, input.financial_year_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gst_export_invoice_scope"))?;
    if is_issued {
        return Ok(());
    }

    // DLC-08: a delivery challan is only a candidate when it is an issued
    // supply-with-invoice-to-follow challan. The current NIC builder emits
    // invoice document/sub-supply codes, so challan export stays disabled until
    // the verified NIC challan codes are added; never guess them.
    let challan: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT status, doc_type, challan_purpose FROM sales_invoices
             WHERE id = ?1 AND business_id = ?2 AND financial_year_id = ?3
               AND doc_type = 'delivery_challan'",
            params![input.invoice_id, input.business_id, input.financial_year_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("gst_export_challan_scope"))?;
    if let Some((status, _doc_type, purpose)) = challan {
        if status != "issued" {
            return Err(AppError {
                code: "GST_EXPORT_VALIDATION".into(),
                message: "Issue the delivery challan before exporting an e-way bill.".into(),
                fields: None,
            });
        }
        if purpose.as_deref() != Some("supply_invoice_to_follow") {
            return Err(AppError {
                code: "GST_EXPORT_UNSUPPORTED".into(),
                message: "E-way bill export is not available for this challan purpose yet.".into(),
                fields: None,
            });
        }
        return Err(AppError {
            code: "GST_EXPORT_UNSUPPORTED".into(),
            message: "E-way bill export from a delivery challan is not available yet.".into(),
            fields: None,
        });
    }

    Err(AppError {
        code: "GST_EXPORT_VALIDATION".into(),
        message:
            "An issued sales invoice was not found in the selected business and financial year."
                .into(),
        fields: None,
    })
}

pub(crate) fn prepare(
    db: &Database,
    input: GstPortalExportInput,
) -> Result<PreparedExport, AppError> {
    prepare_on(db, input, india_today())
}

fn prepare_on(
    db: &Database,
    input: GstPortalExportInput,
    today: NaiveDate,
) -> Result<PreparedExport, AppError> {
    if [
        &input.invoice_id,
        &input.business_id,
        &input.financial_year_id,
    ]
    .into_iter()
    .any(|id| id.len() != 36 || Uuid::parse_str(id).is_err())
    {
        return Err(AppError {
            code: "GST_EXPORT_VALIDATION".into(),
            message: "Select an issued invoice within a valid business and financial year.".into(),
            fields: None,
        });
    }
    let (invoice, parties) = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        check_issued(&conn, &input)?;
        (
            query_invoice_by_id(&conn, &input.invoice_id)?,
            einvoice_snapshot::load(&conn, &input.business_id, &input.invoice_id)?,
        )
    };
    let payload = if let Some(transport) = &input.transport {
        einvoice::eway::build(&invoice, &parties, transport, today)?
    } else {
        einvoice::build(&invoice, &parties, today)?
    };
    let bytes = serde_json::to_vec_pretty(&payload)
        .map_err(|_| AppError::internal("gst_export_serialize"))?;
    if input.transport.is_none() && bytes.len() > 2_000_000 {
        return Err(AppError {
            code: "GST_EXPORT_VALIDATION".into(),
            message: "The JSON exceeds the NIC IRP bulk upload limit.".into(),
            fields: None,
        });
    }
    Ok(PreparedExport {
        input,
        bytes,
        prepared_on: today,
    })
}

pub(crate) fn save(
    db: &Database,
    export: PreparedExport,
    write: impl FnOnce(&[u8]) -> Result<(), AppError>,
) -> Result<(), AppError> {
    save_on(db, export, india_today(), write)
}

fn save_on(
    db: &Database,
    export: PreparedExport,
    today: NaiveDate,
    write: impl FnOnce(&[u8]) -> Result<(), AppError>,
) -> Result<(), AppError> {
    if today != export.prepared_on {
        return Err(AppError {
            code: "GST_EXPORT_VALIDATION".into(),
            message: "The portal date changed while saving. Prepare the export again.".into(),
            fields: None,
        });
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("gst_export_audit_begin"))?;
    // Do not hold the DB lock while waiting for the native picker. Recheck cancellation before writing.
    check_issued(&tx, &export.input)?;
    let device_id: String = tx
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gst_export_device"))?;
    let meta = if export.input.transport.is_some() {
        r#"{"event":"export_eway_bulk_json"}"#
    } else {
        r#"{"event":"export_irp_bulk_json"}"#
    };
    record_audit(
        &tx,
        "sales_invoices",
        &export.input.invoice_id,
        "update",
        Some(&device_id),
        None,
        Some(meta),
        &device_id,
    )
    .map_err(|_| AppError::internal("gst_export_audit"))?;
    write(&export.bytes)?;
    tx.commit()
        .map_err(|_| AppError::internal("gst_export_audit_commit"))
}

pub(crate) fn write_json(mut out: impl Write, bytes: &[u8]) -> Result<(), AppError> {
    out.write_all(bytes)
        .and_then(|()| out.flush())
        .map_err(|_| AppError::internal("gst_export_write"))
}

#[cfg(desktop)]
pub(crate) fn write_json_to_path(target: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let parent = target
        .parent()
        .filter(|dir| dir.is_dir())
        .ok_or_else(|| AppError::internal("gst_export_target"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| AppError::internal("gst_export_temp"))?;
    write_json(temporary.as_file_mut(), bytes)?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|_| AppError::internal("gst_export_sync"))?;
    temporary
        .persist(target)
        .map_err(|_| AppError::internal("gst_export_publish"))?;
    Ok(())
}
