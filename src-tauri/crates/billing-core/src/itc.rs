// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Input Tax Credit (ITC) eligibility & aggregation for purchases under CGST Act.
//!
//! Tracks line-level credit classification per CBIC GSTR-3B Table 4 rules:
//! - `eligible`: Claimable ITC (Table 4(A) net credit)
//! - `ineligible`: Non-creditable (e.g. unregistered/composition supplier, non-GST, Sec 16(4) -> Table 4(D))
//! - `blocked_17_5`: Blocked credits under CGST Act Section 17(5) -> reversed in Table 4(B)(1)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItcEligibility {
    Eligible,
    Ineligible,
    Blocked17_5,
}

impl ItcEligibility {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "eligible" => Some(Self::Eligible),
            "ineligible" => Some(Self::Ineligible),
            "blocked_17_5" | "blocked-17(5)" => Some(Self::Blocked17_5),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::Ineligible => "ineligible",
            Self::Blocked17_5 => "blocked_17_5",
        }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ItcError {
    #[error("Tax amounts must be non-negative")]
    NegativeTax,
    #[error("Blocked Section 17(5) or ineligible ITC lines require a reason")]
    MissingReason,
    #[error("Integer paise overflow during ITC aggregation")]
    Overflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItcLineInput {
    pub eligibility: ItcEligibility,
    pub reason: Option<String>,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub cess_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItcSummary {
    pub eligible_cgst_paise: i64,
    pub eligible_sgst_paise: i64,
    pub eligible_igst_paise: i64,
    pub eligible_cess_paise: i64,
    pub eligible_total_paise: i64,
    pub ineligible_total_paise: i64,
    pub blocked_17_5_total_paise: i64,
    pub total_tax_paise: i64,
}

/// Aggregates component-wise Input Tax Credit across purchase bill or purchase return lines.
pub fn aggregate_purchase_itc(lines: &[ItcLineInput]) -> Result<ItcSummary, ItcError> {
    let mut out = ItcSummary::default();

    for line in lines {
        if line.cgst_paise < 0 || line.sgst_paise < 0 || line.igst_paise < 0 || line.cess_paise < 0
        {
            return Err(ItcError::NegativeTax);
        }

        let line_tax = line
            .cgst_paise
            .checked_add(line.sgst_paise)
            .and_then(|v| v.checked_add(line.igst_paise))
            .and_then(|v| v.checked_add(line.cess_paise))
            .ok_or(ItcError::Overflow)?;

        if line_tax > 0 && line.eligibility != ItcEligibility::Eligible {
            let has_reason = line.reason.as_deref().is_some_and(|r| !r.trim().is_empty());
            if !has_reason {
                return Err(ItcError::MissingReason);
            }
        }

        out.total_tax_paise = out
            .total_tax_paise
            .checked_add(line_tax)
            .ok_or(ItcError::Overflow)?;

        match line.eligibility {
            ItcEligibility::Eligible => {
                out.eligible_cgst_paise = out
                    .eligible_cgst_paise
                    .checked_add(line.cgst_paise)
                    .ok_or(ItcError::Overflow)?;
                out.eligible_sgst_paise = out
                    .eligible_sgst_paise
                    .checked_add(line.sgst_paise)
                    .ok_or(ItcError::Overflow)?;
                out.eligible_igst_paise = out
                    .eligible_igst_paise
                    .checked_add(line.igst_paise)
                    .ok_or(ItcError::Overflow)?;
                out.eligible_cess_paise = out
                    .eligible_cess_paise
                    .checked_add(line.cess_paise)
                    .ok_or(ItcError::Overflow)?;
                out.eligible_total_paise = out
                    .eligible_total_paise
                    .checked_add(line_tax)
                    .ok_or(ItcError::Overflow)?;
            }
            ItcEligibility::Ineligible => {
                out.ineligible_total_paise = out
                    .ineligible_total_paise
                    .checked_add(line_tax)
                    .ok_or(ItcError::Overflow)?;
            }
            ItcEligibility::Blocked17_5 => {
                out.blocked_17_5_total_paise = out
                    .blocked_17_5_total_paise
                    .checked_add(line_tax)
                    .ok_or(ItcError::Overflow)?;
            }
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn aggregates_eligible_ineligible_and_blocked_17_5_itc() {
        let summary = aggregate_purchase_itc(&[
            ItcLineInput {
                eligibility: ItcEligibility::Eligible,
                reason: None,
                cgst_paise: 900,
                sgst_paise: 900,
                igst_paise: 0,
                cess_paise: 0,
            },
            ItcLineInput {
                eligibility: ItcEligibility::Blocked17_5,
                reason: Some("Staff catering".into()),
                cgst_paise: 250,
                sgst_paise: 250,
                igst_paise: 0,
                cess_paise: 0,
            },
            ItcLineInput {
                eligibility: ItcEligibility::Ineligible,
                reason: Some("Time barred u/s 16(4)".into()),
                cgst_paise: 0,
                sgst_paise: 0,
                igst_paise: 1200,
                cess_paise: 100,
            },
        ])
        .unwrap();

        assert_eq!(summary.eligible_cgst_paise, 900);
        assert_eq!(summary.eligible_sgst_paise, 900);
        assert_eq!(summary.eligible_total_paise, 1_800);
        assert_eq!(summary.blocked_17_5_total_paise, 500);
        assert_eq!(summary.ineligible_total_paise, 1_300);
        assert_eq!(summary.total_tax_paise, 3_600);
        assert_eq!(
            summary.eligible_total_paise
                + summary.ineligible_total_paise
                + summary.blocked_17_5_total_paise,
            summary.total_tax_paise
        );

        let missing = aggregate_purchase_itc(&[ItcLineInput {
            eligibility: ItcEligibility::Blocked17_5,
            reason: None,
            cgst_paise: 100,
            sgst_paise: 100,
            igst_paise: 0,
            cess_paise: 0,
        }]);
        assert_eq!(missing, Err(ItcError::MissingReason));
    }

    proptest! {
        #[test]
        fn itc_buckets_always_partition_total_tax(
            rows in prop::collection::vec((0u8..3, 0i64..1_000_000, 0i64..1_000_000, 0i64..1_000_000, 0i64..100_000), 0..10)
        ) {
            let input: Vec<ItcLineInput> = rows
                .into_iter()
                .map(|(k, c, s, i, cs)| ItcLineInput {
                    eligibility: match k {
                        0 => ItcEligibility::Eligible,
                        1 => ItcEligibility::Ineligible,
                        _ => ItcEligibility::Blocked17_5,
                    },
                    reason: Some("Policy note".into()),
                    cgst_paise: c,
                    sgst_paise: s,
                    igst_paise: i,
                    cess_paise: cs,
                })
                .collect();
            let res = aggregate_purchase_itc(&input).unwrap();
            prop_assert_eq!(
                res.eligible_total_paise + res.ineligible_total_paise + res.blocked_17_5_total_paise,
                res.total_tax_paise
            );
            prop_assert_eq!(
                res.eligible_cgst_paise + res.eligible_sgst_paise + res.eligible_igst_paise + res.eligible_cess_paise,
                res.eligible_total_paise
            );
        }
    }
}
