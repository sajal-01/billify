// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! G01: offline GSTIN validation exposed to the UI. All checks run locally in
//! Rust: format, state-code table (unknown codes flagged), PAN pattern in
//! characters 3–12, 13th entity number, 14th character (warning only) and the
//! checksum. The state, place-of-supply state code, PAN and entity type (from
//! the PAN's 4th letter) are derived for party auto-fill.

use billing_core::gstin::{GstinInspection, inspect_gstin};
use serde::Serialize;
use specta::Type;

pub const GSTIN_STALE_AFTER_DAYS: u32 = 90;

#[derive(Debug, Clone, Serialize, Type)]
pub struct GstinIssueDto {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GstinValidationDto {
    pub input: String,
    pub normalised: String,
    pub valid: bool,
    pub format_valid: bool,
    pub checksum_valid: bool,
    pub state_code: Option<String>,
    pub state_name: Option<String>,
    pub state_code_known: bool,
    /// The GSTIN state code is used as the default place of supply code.
    pub place_of_supply_state_code: Option<String>,
    pub pan: Option<String>,
    pub pan_valid: bool,
    pub entity_type_code: Option<String>,
    pub entity_type: Option<String>,
    pub char14: Option<String>,
    pub errors: Vec<GstinIssueDto>,
    pub warnings: Vec<GstinIssueDto>,
    /// Number of days after which a verification is flagged stale.
    pub stale_after_days: u32,
}

impl From<GstinInspection> for GstinValidationDto {
    fn from(v: GstinInspection) -> Self {
        Self {
            input: v.input,
            normalised: v.normalised,
            valid: v.valid,
            format_valid: v.format_valid,
            checksum_valid: v.checksum_valid,
            state_code: v.state_code,
            state_name: v.state_name,
            state_code_known: v.state_code_known,
            place_of_supply_state_code: v.place_of_supply_state_code,
            pan: v.pan,
            pan_valid: v.pan_valid,
            entity_type_code: v.entity_type_code.map(|c| c.to_string()),
            entity_type: v.entity_type.map(str::to_owned),
            char14: v.char14.map(|c| c.to_string()),
            errors: v
                .errors
                .into_iter()
                .map(|e| GstinIssueDto {
                    code: e.code.to_owned(),
                    message: e.message,
                })
                .collect(),
            warnings: v
                .warnings
                .into_iter()
                .map(|e| GstinIssueDto {
                    code: e.code.to_owned(),
                    message: e.message,
                })
                .collect(),
            stale_after_days: GSTIN_STALE_AFTER_DAYS,
        }
    }
}

pub fn validate_gstin_offline(gstin: String) -> GstinValidationDto {
    inspect_gstin(&gstin).into()
}
