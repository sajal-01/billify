// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! What the agent, the UI and the eval harness all read after an action.
//!
//! One shape for every outcome, so a rejected draft, a pending approval and a
//! committed invoice are described the same way. `RecordRef.version` is the only
//! supported concurrency token; `deep_link` always points at the same draft a
//! person would open.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Terminal state of one action call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    /// The record was committed in one transaction.
    Committed,
    /// A draft was written; nothing is issued or posted.
    Draft,
    /// The action passed every check but needs a human approval first.
    PendingApproval,
    /// A check blocked the action.
    Rejected,
    /// The action needs human input; it is not an error.
    Abstained,
    /// An unexpected failure, with a safe message.
    Failed,
}

impl OutcomeStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Committed => "committed",
            Self::Draft => "draft",
            Self::PendingApproval => "pending_approval",
            Self::Rejected => "rejected",
            Self::Abstained => "abstained",
            Self::Failed => "failed",
        }
    }

    /// True when a business record changed as a result of this call.
    pub const fn wrote(self) -> bool {
        matches!(self, Self::Committed | Self::Draft)
    }
}

/// What the caller should do next. The UI maps this to a single control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NextAction {
    None,
    RequestApproval,
    ResolveInUi,
    AskUser,
}

/// Severity of one correctness check (AGENT-ROADMAP §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CheckSeverity {
    /// The action may not proceed.
    Block,
    /// The action should be left to a person.
    Abstain,
    /// The action proceeds; the note is recorded.
    Warn,
    Pass,
}

impl CheckSeverity {
    /// The worst severity wins when several checks run.
    pub const fn rank(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Warn => 1,
            Self::Abstain => 2,
            Self::Block => 3,
        }
    }

    pub const fn worst(self, other: Self) -> Self {
        if self.rank() >= other.rank() {
            self
        } else {
            other
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Abstain => "abstain",
            Self::Warn => "warn",
            Self::Pass => "pass",
        }
    }
}

/// One row from a correctness stage. The UI, the run trace and the future eval
/// harness all read the same consultation of the pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CheckResult {
    /// Stable machine code, for example `ARITHMETIC_TOTAL_MISMATCH`.
    pub code: String,
    pub severity: CheckSeverity,
    /// Field name when the check is about one value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Expected value, as text, when useful. Never a secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    /// Reference to supporting evidence, when there is any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_ref: Option<String>,
    /// Shown to the user; safe, localisable text.
    pub message: String,
}

impl CheckResult {
    pub fn pass(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: CheckSeverity::Pass,
            field: None,
            expected: None,
            actual: None,
            evidence_ref: None,
            message: message.into(),
        }
    }

    pub fn block(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: CheckSeverity::Block,
            field: None,
            expected: None,
            actual: None,
            evidence_ref: None,
            message: message.into(),
        }
    }

    pub fn abstain(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: CheckSeverity::Abstain,
            field: None,
            expected: None,
            actual: None,
            evidence_ref: None,
            message: message.into(),
        }
    }

    pub fn warn(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: CheckSeverity::Warn,
            field: None,
            expected: None,
            actual: None,
            evidence_ref: None,
            message: message.into(),
        }
    }
}

/// An existing or newly written business record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RecordRef {
    /// `sales_invoice`, `payment`, `party`, …
    pub record_type: String,
    pub id: String,
    /// Optimistic-concurrency token. Echoed on every write.
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// Route a person would open, for example `/sales/abc`.
    pub deep_link: String,
}

/// Money and posting effects of an action, for the approval dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Effect {
    /// Ungrouped decimal string, for example `11800.00`.
    pub grand_total: String,
    pub stock_moved: bool,
    pub journal_posted: bool,
}

/// The single envelope returned for every action call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ActionOutcome {
    pub status: OutcomeStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    pub checks: Vec<CheckResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_key: Option<String>,
    pub payload_hash: String,
    pub next_action: NextAction,
    pub message: String,
}

impl ActionOutcome {
    /// Reduce a set of check results to the strictest severity present.
    pub fn worst_severity(checks: &[CheckResult]) -> CheckSeverity {
        checks
            .iter()
            .map(|check| check.severity)
            .fold(CheckSeverity::Pass, CheckSeverity::worst)
    }

    pub fn has_blocking_check(&self) -> bool {
        Self::worst_severity(&self.checks) == CheckSeverity::Block
    }

    pub fn has_abstaining_check(&self) -> bool {
        Self::worst_severity(&self.checks) == CheckSeverity::Abstain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worst_severity_is_block_abstain_warn_pass() {
        let checks = vec![
            CheckResult::pass("A", "ok"),
            CheckResult::warn("B", "noted"),
            CheckResult::abstain("C", "ask"),
        ];
        assert_eq!(
            ActionOutcome::worst_severity(&checks),
            CheckSeverity::Abstain
        );
        let checks = vec![
            CheckResult::abstain("C", "ask"),
            CheckResult::block("D", "stop"),
        ];
        assert_eq!(ActionOutcome::worst_severity(&checks), CheckSeverity::Block);
        assert_eq!(ActionOutcome::worst_severity(&[]), CheckSeverity::Pass);
    }

    #[test]
    fn an_outcome_reports_blocking_and_abstaining_checks() {
        let mut outcome = ActionOutcome {
            status: OutcomeStatus::Rejected,
            record: None,
            effect: None,
            checks: vec![CheckResult::block("ARITHMETIC", "totals differ")],
            operation_key: None,
            payload_hash: "sha256:00".into(),
            next_action: NextAction::ResolveInUi,
            message: "Rejected".into(),
        };
        assert!(outcome.has_blocking_check());
        assert!(!outcome.has_abstaining_check());
        outcome.checks = vec![CheckResult::abstain("AMBIGUOUS", "which party?")];
        assert!(!outcome.has_blocking_check());
        assert!(outcome.has_abstaining_check());
    }

    #[test]
    fn only_committed_and_draft_outcomes_report_a_write() {
        assert!(OutcomeStatus::Committed.wrote());
        assert!(OutcomeStatus::Draft.wrote());
        assert!(!OutcomeStatus::PendingApproval.wrote());
        assert!(!OutcomeStatus::Rejected.wrote());
        assert!(!OutcomeStatus::Failed.wrote());
    }

    #[test]
    fn outcome_round_trips_through_json_without_null_filler() {
        let outcome = ActionOutcome {
            status: OutcomeStatus::PendingApproval,
            record: Some(RecordRef {
                record_type: "sales_invoice".into(),
                id: "inv-1".into(),
                version: 3,
                number: None,
                deep_link: "/sales/inv-1".into(),
            }),
            effect: Some(Effect {
                grand_total: "11800.00".into(),
                stock_moved: true,
                journal_posted: true,
            }),
            checks: vec![CheckResult::pass("V0", "schema ok")],
            operation_key: Some("op-1".into()),
            payload_hash: "sha256:abc".into(),
            next_action: NextAction::RequestApproval,
            message: "Needs approval".into(),
        };
        let json = serde_json::to_value(&outcome).unwrap();
        assert_eq!(json["status"], "pending_approval");
        assert_eq!(json["next_action"], "request_approval");
        // Optional fields are omitted rather than serialised as null.
        assert!(json["record"].get("number").is_none());
        let back: ActionOutcome = serde_json::from_value(json).unwrap();
        assert_eq!(back, outcome);
    }

    #[test]
    fn the_worst_severity_helper_is_associative_and_ordered() {
        use CheckSeverity::*;
        assert_eq!(Pass.worst(Warn), Warn);
        assert_eq!(Warn.worst(Abstain), Abstain);
        assert_eq!(Abstain.worst(Block), Block);
        assert_eq!(Block.worst(Pass), Block);
    }
}
