// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Offline NIC bulk file formats. Nothing in this path submits to a portal.

pub(crate) mod eway;
mod irp;
pub mod provider;
mod rcm;

pub(crate) use irp::build;
pub(crate) use rcm::build as build_rcm;

use chrono::NaiveDate;
use serde_json::{Number, Value};

use crate::services::AppError;

fn invalid(message: &'static str) -> AppError {
    AppError {
        code: "GST_EXPORT_VALIDATION".into(),
        message: message.into(),
        fields: None,
    }
}

fn number(value: &str) -> Result<Value, AppError> {
    // serde_json's arbitrary_precision feature preserves decimal tokens without f64.
    value
        .parse::<Number>()
        .map(Value::Number)
        .map_err(|_| invalid("An invoice value is not a valid decimal."))
}

fn portal_date(date: &str) -> Result<NaiveDate, AppError> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| invalid("The invoice date is not valid."))
}
