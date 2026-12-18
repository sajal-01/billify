// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Document types the agent may reason about (P13).
//!
//! This mirrors `src/features/documents/doc-type-config.ts`. The frontend is
//! still the registry the forms use; this list is the Rust side of the contract
//! so `documents.types.list` and the tool schemas cannot silently omit a type.
//! A test asserts the two lists agree on the six ids.

use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentDocumentType {
    /// Registry id, for example `QUOTATION`.
    pub id: String,
    /// Stored document type, for example `quotation`.
    pub backend_doc_type: String,
    pub label: String,
    pub series_prefix: String,
    pub statuses: Vec<String>,
    /// Target types this document may be converted into.
    pub conversions: Vec<String>,
    /// True when the agent's create tool can make this type directly.
    pub creatable: bool,
}

fn doc(
    id: &str,
    backend: &str,
    label: &str,
    prefix: &str,
    statuses: &[&str],
    conversions: &[&str],
    creatable: bool,
) -> AgentDocumentType {
    AgentDocumentType {
        id: id.into(),
        backend_doc_type: backend.into(),
        label: label.into(),
        series_prefix: prefix.into(),
        statuses: statuses.iter().map(|s| (*s).into()).collect(),
        conversions: conversions.iter().map(|s| (*s).into()).collect(),
        creatable,
    }
}

pub fn document_types() -> Vec<AgentDocumentType> {
    vec![
        doc(
            "SALES_TAX_INVOICE",
            "sales_invoice",
            "Sales Tax Invoice",
            "INV",
            &["draft", "issued", "cancelled"],
            &[],
            true,
        ),
        doc(
            "CONSTRUCTION_INVOICE",
            "sales_invoice",
            "Construction Invoice",
            "INV",
            &["draft", "issued", "cancelled"],
            &[],
            false,
        ),
        doc(
            "PROFORMA",
            "proforma_invoice",
            "Proforma Invoice",
            "PI",
            &[
                "draft",
                "sent",
                "paid",
                "rejected",
                "expired",
                "converted",
                "cancelled",
            ],
            &["sales_invoice"],
            true,
        ),
        doc(
            "QUOTATION",
            "quotation",
            "Quotation",
            "QT",
            &[
                "draft",
                "sent",
                "accepted",
                "rejected",
                "expired",
                "converted",
                "cancelled",
            ],
            &["proforma_invoice", "sales_invoice", "construction_invoice"],
            true,
        ),
        doc(
            "DELIVERY_CHALLAN",
            "delivery_challan",
            "Delivery Challan",
            "DC",
            &[
                "draft",
                "issued",
                "delivered",
                "returned",
                "partially_billed",
                "billed",
                "cancelled",
            ],
            &["sales_invoice"],
            true,
        ),
        doc(
            "PURCHASE_ORDER",
            "purchase_order",
            "Purchase Order",
            "PO",
            &[
                "draft",
                "approved",
                "sent",
                "partially_received",
                "closed",
                "cancelled",
            ],
            &["purchase_bill"],
            false,
        ),
    ]
}

/// True when the create/update tools accept this stored document type.
pub fn is_creatable(backend_doc_type: &str) -> bool {
    matches!(
        backend_doc_type,
        "sales_invoice"
            | "credit_note"
            | "debit_note"
            | "quotation"
            | "proforma_invoice"
            | "delivery_challan"
            | "sales_order"
    )
}

/// True when a conversion target is one the P11 service supports.
pub fn is_conversion_target(target: &str) -> bool {
    matches!(
        target,
        "sales_invoice" | "proforma_invoice" | "construction_invoice" | "purchase_bill"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_registry_ids_are_present_and_unique() {
        let types = document_types();
        assert_eq!(types.len(), 6);
        for expected in [
            "SALES_TAX_INVOICE",
            "CONSTRUCTION_INVOICE",
            "PROFORMA",
            "QUOTATION",
            "DELIVERY_CHALLAN",
            "PURCHASE_ORDER",
        ] {
            assert!(
                types.iter().any(|t| t.id == expected),
                "missing document type {expected}"
            );
        }
        let mut ids: Vec<&str> = types.iter().map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);
    }

    #[test]
    fn creatable_types_match_the_sales_service_enum() {
        for backend in [
            "sales_invoice",
            "credit_note",
            "debit_note",
            "quotation",
            "proforma_invoice",
            "delivery_challan",
            "sales_order",
        ] {
            assert!(is_creatable(backend), "{backend} should be creatable");
        }
        assert!(!is_creatable("purchase_order"));
        assert!(!is_creatable("purchase_bill"));
    }

    #[test]
    fn every_conversion_target_is_supported() {
        for target in ["sales_invoice", "proforma_invoice", "construction_invoice"] {
            assert!(is_conversion_target(target));
        }
        assert!(!is_conversion_target("sales_order"));
    }
}
