// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! App-controlled PDF export service.
//!
//! Writes validated `%PDF-` bytes produced by the frontend `pdfmake` renderer to a
//! selected destination or, where native save dialogs are unavailable, to the app's
//! exports directory. Paths are supplied only by the native dialog.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

const MAX_PDF_BYTES: usize = 15 * 1024 * 1024; // 15 MiB

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ExportSalesInvoicePdfInput {
    pub invoice_id: String,
    /// `"a4"` | `"a5"` | `"thermal80"`
    pub template: String,
    /// `"original"` | `"duplicate"` | `"triplicate"` | `"multi"`
    pub copy_label: String,
    pub pdf_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ExportPurchasePdfInput {
    pub bill_id: String,
    /// `"a4"` | `"a5"` | `"thermal80"`
    pub template: String,
    /// `"original"` | `"duplicate"` | `"triplicate"` | `"multi"`
    pub copy_label: String,
    pub pdf_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ExportPartyLedgerPdfInput {
    pub party_id: String,
    pub pdf_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ExportedPdfResult {
    pub file_name: String,
    pub relative_path: String,
    pub export_path: String,
    pub size_bytes: u32,
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch == '/' || ch == '\\' || ch == ' ' {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

fn validate_pdf_payload(pdf_bytes: &[u8]) -> Result<(), AppError> {
    if pdf_bytes.len() < 8 || pdf_bytes.len() > MAX_PDF_BYTES {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "PDF payload size is invalid.".into(),
            fields: None,
        });
    }
    if !pdf_bytes.starts_with(b"%PDF-") {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Payload is not a valid PDF document.".into(),
            fields: None,
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_and_audit_pdf(
    conn: &mut rusqlite::Connection,
    data_dir: &Path,
    entity: &str,
    entity_id: &str,
    file_name: String,
    audit_meta: serde_json::Value,
    pdf_bytes: &[u8],
    selected_path: Option<&Path>,
) -> Result<ExportedPdfResult, AppError> {
    let dev_id: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;

    let target_path = if let Some(path) = selected_path {
        path.to_path_buf()
    } else {
        let exports_dir = data_dir.join("exports");
        std::fs::create_dir_all(&exports_dir)
            .map_err(|_| AppError::internal("pdf_export_mkdir"))?;
        exports_dir.join(&file_name)
    };
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or(file_name);
    let relative_path = target_path
        .strip_prefix(data_dir)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file_name.clone());
    std::fs::write(&target_path, pdf_bytes).map_err(|_| AppError::internal("pdf_export_write"))?;

    let mut audit_meta = audit_meta;
    if let serde_json::Value::Object(fields) = &mut audit_meta {
        fields.insert("file_name".into(), file_name.clone().into());
    }

    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("pdf_export_tx"))?;
    record_audit(
        &tx,
        entity,
        entity_id,
        "update",
        Some(&dev_id),
        None,
        Some(&audit_meta.to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("pdf_export_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("pdf_export_commit"))?;

    Ok(ExportedPdfResult {
        file_name,
        relative_path,
        export_path: target_path.to_string_lossy().into_owned(),
        size_bytes: u32::try_from(pdf_bytes.len()).unwrap_or(u32::MAX),
    })
}

pub fn export_sales_invoice_pdf(
    db: &Database,
    data_dir: &Path,
    input: ExportSalesInvoicePdfInput,
    selected_path: Option<&Path>,
) -> Result<ExportedPdfResult, AppError> {
    if !matches!(input.template.as_str(), "a4" | "a5" | "thermal80") {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Unsupported PDF template.".into(),
            fields: None,
        });
    }
    if !matches!(
        input.copy_label.as_str(),
        "original" | "duplicate" | "triplicate" | "multi"
    ) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Unsupported invoice copy label.".into(),
            fields: None,
        });
    }
    validate_pdf_payload(&input.pdf_bytes)?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT business_id, doc_number FROM sales_invoices WHERE id = ?1",
            params![input.invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("pdf_export_lookup"))?;

    let (_business_id, doc_number) = row.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Sales invoice not found.".into(),
        fields: None,
    })?;

    let base_name = match doc_number {
        Some(num) if !num.trim().is_empty() => sanitize_slug(&num),
        _ => format!(
            "DRAFT-{}",
            sanitize_slug(&input.invoice_id.chars().take(8).collect::<String>())
        ),
    };
    let file_name = format!("{base_name}-{}-{}.pdf", input.template, input.copy_label);
    let audit_meta = serde_json::json!({
        "event": "export_pdf",
        "template": input.template,
        "copy_label": input.copy_label,
        "file_name": file_name,
    });
    write_and_audit_pdf(
        &mut conn,
        data_dir,
        "sales_invoices",
        &input.invoice_id,
        file_name,
        audit_meta,
        &input.pdf_bytes,
        selected_path,
    )
}

pub fn export_purchase_pdf(
    db: &Database,
    data_dir: &Path,
    input: ExportPurchasePdfInput,
    selected_path: Option<&Path>,
) -> Result<ExportedPdfResult, AppError> {
    if !matches!(input.template.as_str(), "a4" | "a5" | "thermal80") {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Unsupported PDF template.".into(),
            fields: None,
        });
    }
    if !matches!(
        input.copy_label.as_str(),
        "original" | "duplicate" | "triplicate" | "multi"
    ) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Unsupported document copy label.".into(),
            fields: None,
        });
    }
    validate_pdf_payload(&input.pdf_bytes)?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT business_id, doc_number FROM purchase_bills WHERE id = ?1",
            params![input.bill_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("pdf_export_purchase_lookup"))?;

    let (_business_id, doc_number) = row.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Purchase document not found.".into(),
        fields: None,
    })?;

    let base_name = match doc_number {
        Some(num) if !num.trim().is_empty() => sanitize_slug(&num),
        _ => format!(
            "DRAFT-PO-{}",
            sanitize_slug(&input.bill_id.chars().take(8).collect::<String>())
        ),
    };
    let file_name = format!("{base_name}-{}-{}.pdf", input.template, input.copy_label);
    let audit_meta = serde_json::json!({
        "event": "export_purchase_pdf",
        "template": input.template,
        "copy_label": input.copy_label,
        "file_name": file_name,
    });
    write_and_audit_pdf(
        &mut conn,
        data_dir,
        "purchase_bills",
        &input.bill_id,
        file_name,
        audit_meta,
        &input.pdf_bytes,
        selected_path,
    )
}

pub fn export_party_ledger_pdf(
    db: &Database,
    data_dir: &Path,
    input: ExportPartyLedgerPdfInput,
) -> Result<ExportedPdfResult, AppError> {
    validate_pdf_payload(&input.pdf_bytes)?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let party_name: String = conn
        .query_row(
            "SELECT name FROM parties WHERE id = ?1",
            params![input.party_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("ledger_pdf_party_lookup"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Party not found.".into(),
            fields: None,
        })?;

    let file_name = format!("LEDGER-{}.pdf", sanitize_slug(&party_name));
    let audit_meta = serde_json::json!({
        "event": "export_ledger_pdf",
        "file_name": file_name,
    });
    write_and_audit_pdf(
        &mut conn,
        data_dir,
        "parties",
        &input.party_id,
        file_name,
        audit_meta,
        &input.pdf_bytes,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        gst_preview::PreviewDiscount,
        parties::{PartyInput, create_party},
        sales::{
            SalesInvoiceInput, SalesInvoiceLineInput, create_sales_draft, issue_sales_invoice,
        },
        setup::{CompleteSetupInput, complete_setup},
    };
    use billing_core::gstin::compute_gstin_checksum;
    use tempfile::tempdir;

    fn valid_gstin(state: &str, pan: &str) -> String {
        let prefix = format!("{state}{pan}1Z");
        let cs = compute_gstin_checksum(&prefix).unwrap();
        format!("{prefix}{cs}")
    }

    #[test]
    fn exports_validated_pdf_to_app_exports_folder() {
        let dir = tempdir().unwrap();
        let database = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        let biz_pan = "AAPFU0939F";
        complete_setup(
            &database,
            CompleteSetupInput {
                legal_name: "Tectune Enterprises".into(),
                trade_name: None,
                registration_type: "regular".into(),
                gstin: Some(valid_gstin("27", biz_pan)),
                pan: Some(biz_pan.into()),
                address_line1: Some("Pune".into()),
                address_line2: None,
                city: Some("Pune".into()),
                state_code: "27".into(),
                pincode: Some("411001".into()),
                phone: None,
                email: None,
                bank_name: None,
                bank_account_no: None,
                bank_ifsc: None,
                bank_branch: None,
                bank_upi_id: Some("tectune@hdfcbank".into()),
                invoice_terms: None,
                invoice_footer: None,
                fy_label: "2026-27".into(),
                fy_start_date: "2026-04-01".into(),
                fy_end_date: "2027-03-31".into(),
                sales_invoice_prefix: "INV".into(),
                credit_note_prefix: "CN".into(),
                debit_note_prefix: "DN".into(),
                quotation_prefix: "QT".into(),
                purchase_invoice_prefix: "PINV".into(),
                receipt_prefix: "RCPT".into(),
                payment_prefix: "PAY".into(),
            },
        )
        .unwrap();

        let status = crate::services::setup::get_setup_status(&database).unwrap();
        let fy_id = status.financial_year_id.unwrap();
        let party = create_party(
            &database,
            PartyInput {
                is_prospect: None,
                name: "Apex Traders".into(),
                party_type: "customer".into(),
                gstin: Some(valid_gstin("27", "BGLPS1234A")),
                pan: Some("BGLPS1234A".into()),
                billing_address_line1: Some("Mumbai".into()),
                billing_address_line2: None,
                billing_city: Some("Mumbai".into()),
                billing_state_code: Some("27".into()),
                billing_pincode: Some("400001".into()),
                shipping_address_line1: None,
                shipping_address_line2: None,
                shipping_city: None,
                shipping_state_code: None,
                shipping_pincode: None,
                phone: None,
                email: None,
                credit_days: 0,
                credit_limit: "0.00".into(),
                opening_balance: "0.00".into(),
                opening_balance_type: "dr".into(),
                price_list_id: None,
                msme_type: None,
                udyam_number: None,
            },
        )
        .unwrap()
        .party;

        let hsn = crate::services::catalog::search_hsn_sac(&database, Some("8471".into()), None)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let rates = crate::services::catalog::list_tax_rates(&database).unwrap();
        let item = crate::services::catalog::create_item(
            &database,
            crate::services::catalog::ItemInput {
                name: "Router X".into(),
                sku: Some("RTR-1".into()),
                hsn_sac_id: Some(hsn.id),
                unit_code: "NOS".into(),
                tax_rate_id: Some(rates[0].id.clone()),
                sale_price: "200.00".into(),
                purchase_price: "150.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level: 1,
                tax_inclusive: false,
                category: None,
                brand: None,
                mrp: None,
                mrp_inclusive: None,
                alternate_units: None,
                barcodes: None,
                parent_item_id: None,
                variant_attributes: None,
            },
        )
        .unwrap();

        let draft = create_sales_draft(
            &database,
            SalesInvoiceInput {
                doc_type: "sales_invoice".into(),
                linked_invoice_id: None,
                note_reason: None,
                series_id: None,
                doc_date: "2026-06-01".into(),
                due_date: None,
                financial_year_id: fy_id,
                warehouse_id: None,
                party_id: party.id,
                buyer_type: Some("registered".into()),
                supply_type: None,
                place_of_supply_state_code: Some("27".into()),
                place_of_supply_reason: None,
                customer_po_no: None,
                customer_po_date: None,
                challan_ref: None,
                payment_mode: None,
                declaration_text: None,
                jurisdiction_text: None,
                cheque_note: None,
                received_now: None,
                transport: None,
                is_reverse_charge: false,
                round_off_enabled: true,
                notes: None,
                idempotency_key: None,
                client_expected_grand_total: None,
                salesman_id: None,
                cost_centre_id: None,
                lines: vec![SalesInvoiceLineInput {
                    is_optional: None,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: None,
                    item_id: item.id,
                    quantity: "1.000".into(),
                    unit_code: None,
                    unit_price: None,
                    discount: PreviewDiscount::None,
                    tax_inclusive: None,
                    treatment: Some("taxable".into()),
                    scheme_discount_steps: None,
                }],
            },
        )
        .unwrap();
        let issued = issue_sales_invoice(&database, draft.id).unwrap();
        assert!(!issued.amount_in_words.is_empty());
        assert_eq!(issued.hsn_summary.len(), 1);

        let bad_payload = export_sales_invoice_pdf(
            &database,
            dir.path(),
            ExportSalesInvoicePdfInput {
                invoice_id: issued.id.clone(),
                template: "a4".into(),
                copy_label: "original".into(),
                pdf_bytes: b"NOT_A_PDF".to_vec(),
            },
            None,
        )
        .unwrap_err();
        assert_eq!(bad_payload.code, "VALIDATION_ERROR");

        let exported = export_sales_invoice_pdf(
            &database,
            dir.path(),
            ExportSalesInvoicePdfInput {
                invoice_id: issued.id.clone(),
                template: "a4".into(),
                copy_label: "original".into(),
                pdf_bytes: b"%PDF-1.3\n%mock\n%%EOF".to_vec(),
            },
            None,
        )
        .unwrap();

        assert!(exported.file_name.ends_with("-a4-original.pdf"));
        assert!(
            dir.path()
                .join("exports")
                .join(&exported.file_name)
                .exists()
        );

        let multi = export_sales_invoice_pdf(
            &database,
            dir.path(),
            ExportSalesInvoicePdfInput {
                invoice_id: issued.id.clone(),
                template: "a4".into(),
                copy_label: "multi".into(),
                pdf_bytes: b"%PDF-1.3\n%mock\n%%EOF".to_vec(),
            },
            None,
        )
        .unwrap();
        assert!(multi.file_name.ends_with("-a4-multi.pdf"));

        let picked_path = dir.path().join("picked/invoice.pdf");
        std::fs::create_dir_all(picked_path.parent().unwrap()).unwrap();
        let picked = export_sales_invoice_pdf(
            &database,
            dir.path(),
            ExportSalesInvoicePdfInput {
                invoice_id: issued.id,
                template: "a4".into(),
                copy_label: "original".into(),
                pdf_bytes: b"%PDF-1.3\n%mock\n%%EOF".to_vec(),
            },
            Some(&picked_path),
        )
        .unwrap();
        assert_eq!(
            picked.export_path,
            picked_path.to_string_lossy().into_owned()
        );
        assert_eq!(picked.file_name, "invoice.pdf");
        assert!(picked_path.exists());
    }
}
