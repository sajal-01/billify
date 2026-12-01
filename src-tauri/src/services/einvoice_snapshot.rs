// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::{AppError, audit::record_audit};
use billing_core::gstin::extract_state_code;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

pub(crate) struct ExportParty {
    pub(crate) gstin: String,
    pub(crate) name: String,
    pub(crate) address1: String,
    pub(crate) address2: Option<String>,
    pub(crate) city: String,
    pub(crate) state: String,
    pub(crate) pin: u32,
}

pub(crate) struct ExportParties {
    pub(crate) seller: ExportParty,
    pub(crate) buyer: ExportParty,
    pub(crate) separate_shipping: bool,
}

pub(super) fn capture(
    tx: &Transaction<'_>,
    invoice_id: &str,
    business_id: &str,
    device_id: &str,
    now: &str,
) -> Result<(), AppError> {
    let id = uuid::Uuid::now_v7().to_string();
    let inserted = tx
        .execute(
            "INSERT INTO einvoice_address_snapshots (
                id, invoice_id, business_id, seller_name,
                seller_address_line1, seller_address_line2, seller_city, seller_state_code, seller_pincode,
                billing_address_line1, billing_address_line2, billing_city, billing_state_code, billing_pincode,
                shipping_address_line1, shipping_address_line2, shipping_city, shipping_state_code, shipping_pincode,
                device_id, created_at, updated_at
             )
             SELECT ?1, i.id, i.business_id, b.legal_name,
                    b.address_line1, b.address_line2, b.city, b.state_code, b.pincode,
                    p.billing_address_line1, p.billing_address_line2, p.billing_city, p.billing_state_code, p.billing_pincode,
                    p.shipping_address_line1, p.shipping_address_line2, p.shipping_city, p.shipping_state_code, p.shipping_pincode,
                    ?4, ?5, ?5
             FROM sales_invoices i
             JOIN business_profile b ON b.id = i.business_id
             JOIN parties p ON p.id = i.party_id
             WHERE i.id = ?2 AND i.business_id = ?3",
            params![id, invoice_id, business_id, device_id, now],
        )
        .map_err(|_| AppError::internal("capture_einvoice_snapshot"))?;
    if inserted != 1 {
        return Err(AppError::internal("capture_einvoice_snapshot_scope"));
    }
    record_audit(
        tx,
        "einvoice_address_snapshots",
        &id,
        "create",
        Some(device_id),
        None,
        Some(
            &serde_json::json!({ "invoice_id": invoice_id, "business_id": business_id })
                .to_string(),
        ),
        device_id,
    )
    .map_err(|_| AppError::internal("audit_einvoice_snapshot"))
}

#[derive(PartialEq)]
struct Address {
    line1: Option<String>,
    line2: Option<String>,
    city: Option<String>,
    state: Option<String>,
    pin: Option<String>,
}

fn nonblank(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

impl Address {
    fn read(row: &Row<'_>, offset: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            line1: nonblank(row.get(offset)?),
            line2: nonblank(row.get(offset + 1)?),
            city: nonblank(row.get(offset + 2)?),
            state: nonblank(row.get(offset + 3)?),
            pin: nonblank(row.get(offset + 4)?),
        })
    }

    fn is_present(&self) -> bool {
        self.line1.is_some()
            || self.line2.is_some()
            || self.city.is_some()
            || self.state.is_some()
            || self.pin.is_some()
    }

    fn into_party(self, gstin: Option<String>, name: String) -> Option<ExportParty> {
        let gstin = gstin?;
        let state = self.state?;
        if name.trim().is_empty() || extract_state_code(&gstin).ok()? != state.as_str() {
            return None;
        }
        let pin = self.pin?;
        if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) || pin.starts_with('0') {
            return None;
        }
        Some(ExportParty {
            gstin,
            name,
            address1: self.line1?,
            address2: self.line2,
            city: self.city?,
            state,
            pin: pin.parse().ok()?,
        })
    }
}

pub(crate) fn load(
    conn: &Connection,
    business_id: &str,
    invoice_id: &str,
) -> Result<ExportParties, AppError> {
    let (seller, buyer, separate_shipping) = conn
        .query_row(
            "SELECT i.supplier_gstin, s.seller_name,
                    i.party_gstin_snapshot, i.party_name_snapshot,
                    s.seller_address_line1, s.seller_address_line2, s.seller_city, s.seller_state_code, s.seller_pincode,
                    s.billing_address_line1, s.billing_address_line2, s.billing_city, s.billing_state_code, s.billing_pincode,
                    s.shipping_address_line1, s.shipping_address_line2, s.shipping_city, s.shipping_state_code, s.shipping_pincode
             FROM einvoice_address_snapshots s JOIN sales_invoices i
               ON i.id = s.invoice_id AND i.business_id = s.business_id AND i.issued_at = s.created_at
             WHERE s.business_id = ?1 AND s.invoice_id = ?2 AND i.status = 'issued'
               AND i.doc_type = 'sales_invoice' AND i.supplier_registration_type = 'regular'
               AND i.buyer_type = 'registered' AND i.document_kind = 'tax_invoice'",
            params![business_id, invoice_id],
            |r| {
                let seller = Address::read(r, 4)?;
                let buyer = Address::read(r, 9)?;
                let shipping = Address::read(r, 14)?;
                // Partial shipping data is not evidence of identical addresses.
                let separate_shipping = shipping.is_present() && shipping != buyer;
                Ok((
                    seller.into_party(r.get(0)?, r.get(1)?),
                    buyer.into_party(r.get(2)?, r.get(3)?),
                    separate_shipping,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_einvoice_snapshot"))?
        .ok_or_else(|| AppError {
            code: "EINVOICE_SNAPSHOT_MISSING".into(),
            message: "No issuance-time address snapshot is available for this invoice.".into(),
            fields: None,
        })?;

    let invalid = |party| AppError {
        code: "EINVOICE_SNAPSHOT_INVALID".into(),
        message: format!(
            "The issued invoice has missing or invalid {party} registration or address details."
        ),
        fields: None,
    };
    Ok(ExportParties {
        seller: seller.ok_or_else(|| invalid("seller"))?,
        buyer: buyer.ok_or_else(|| invalid("buyer"))?,
        separate_shipping,
    })
}
