// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure policy evaluation (AGENT-ROADMAP §3 and §4).
//!
//! Policy decides *whether* an action may run, never *how* it is computed. The
//! inputs are plain values so the function is testable with no database, no
//! model and no Tauri. Anything ambiguous resolves to the stricter answer:
//! an unparseable amount requires approval, and a missing mode is `Disabled`.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::action::{ActionDescriptor, ActionKind, ActionMode, ApprovalThreshold};

/// The permission decision, before any business rule runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecision {
    /// Run the action now.
    Allow,
    /// Write a draft but do not commit.
    DraftOnly,
    /// Stop and ask a person to approve the exact payload.
    RequireApproval,
    /// Refuse. A denial always wins over a grant.
    Deny,
}

impl PolicyDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::DraftOnly => "draft_only",
            Self::RequireApproval => "require_approval",
            Self::Deny => "deny",
        }
    }
}

/// One profile rule, already resolved for the action being evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PolicyRule {
    pub action_key: String,
    pub mode: ActionMode,
    /// Maximum amount for this action, as an ungrouped decimal string.
    /// `None` means the rule sets no amount ceiling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount_limit: Option<String>,
    /// Maximum number of calls allowed in the current window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_limit: Option<u32>,
    /// Set when an administrator has explicitly denied this action.
    pub denied: bool,
}

/// Everything the decision depends on, gathered by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyInput<'a> {
    pub descriptor: &'a ActionDescriptor,
    /// Resolved rule, when the profile mentions this action.
    pub rule: Option<&'a PolicyRule>,
    /// The signed-in user may perform this action at all.
    pub permitted: bool,
    /// A matching, unused approval exists for this exact payload and version.
    pub approval_present: bool,
    /// Amount from the payload, when the action has one.
    pub amount: Option<&'a str>,
    /// Calls already made in the current window.
    pub calls_in_window: u32,
}

/// Evaluate policy. Ordering is deliberate:
///
/// 1. An explicit denial or missing permission refuses.
/// 2. An action the profile has no mode for is denied, not defaulted open.
/// 3. A volume limit already at its cap refuses.
/// 4. Reads are never drafted, so `DraftOnly` reads as `Allow`.
/// 5. A threshold or amount-limit breach requires approval, even when the mode
///    is autonomous. An unparseable amount is treated as a breach.
pub fn evaluate(input: &PolicyInput<'_>) -> PolicyDecision {
    let descriptor = input.descriptor;

    if !input.permitted {
        return PolicyDecision::Deny;
    }
    if let Some(rule) = input.rule
        && rule.denied
    {
        return PolicyDecision::Deny;
    }

    let requested = input.rule.map_or(ActionMode::Disabled, |rule| rule.mode);
    let mode = descriptor.clamp_mode(requested);
    if mode == ActionMode::Disabled {
        return PolicyDecision::Deny;
    }

    if let Some(limit) = input.rule.and_then(|rule| rule.volume_limit)
        && input.calls_in_window >= limit
    {
        return PolicyDecision::Deny;
    }

    // A read never writes, so drafting cannot constrain it.
    if descriptor.kind == ActionKind::Read {
        return PolicyDecision::Allow;
    }

    // An amount above the action threshold or the rule's ceiling always needs
    // approval, even under an autonomous profile.
    if amount_requires_approval(input) {
        return if input.approval_present {
            PolicyDecision::Allow
        } else {
            PolicyDecision::RequireApproval
        };
    }

    match mode {
        ActionMode::Autonomous => PolicyDecision::Allow,
        ActionMode::ApprovalRequired => {
            if input.approval_present {
                PolicyDecision::Allow
            } else {
                PolicyDecision::RequireApproval
            }
        }
        ActionMode::DraftOnly => {
            if descriptor.kind == ActionKind::Commit {
                PolicyDecision::DraftOnly
            } else {
                PolicyDecision::Allow
            }
        }
        ActionMode::Disabled => PolicyDecision::Deny,
    }
}

/// True when the amount is at or above the action threshold, above the rule's
/// amount limit, or cannot be compared at all.
fn amount_requires_approval(input: &PolicyInput<'_>) -> bool {
    let Some(amount) = input.amount else {
        return false;
    };
    let Some(parsed) = Decimal::parse(amount) else {
        // An unreadable amount is a reason to ask a person, not to proceed.
        return true;
    };

    if let Some(ApprovalThreshold { value, .. }) = &input.descriptor.approval_above
        && let Some(threshold) = Decimal::parse(value)
        && parsed >= threshold
    {
        return true;
    }

    if let Some(limit) = input.rule.and_then(|rule| rule.amount_limit.as_deref())
        && let Some(limit) = Decimal::parse(limit)
        && parsed > limit
    {
        return true;
    }

    false
}

/// Exact, arbitrary-precision decimal comparison.
///
/// Deliberately not `f64`: a threshold check on money must not depend on
/// binary floating point, and it must not overflow on a large amount.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decimal {
    negative: bool,
    /// Integer digits with leading zeros removed; `0` for zero.
    whole: String,
    /// Fraction digits with trailing zeros removed; empty for whole amounts.
    fraction: String,
}

impl Decimal {
    fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        let (negative, unsigned) = match input.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, input),
        };
        if unsigned.is_empty() || unsigned.starts_with('+') {
            return None;
        }
        let mut parts = unsigned.split('.');
        let whole = parts.next()?;
        let fraction = parts.next().unwrap_or("");
        if parts.next().is_some()
            || whole.is_empty()
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fraction.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let whole = whole.trim_start_matches('0');
        let fraction = fraction.trim_end_matches('0');
        let zero = whole.is_empty() && fraction.is_empty();
        Some(Self {
            // `-0` is zero, not a negative number.
            negative: negative && !zero,
            whole: if whole.is_empty() {
                "0".into()
            } else {
                whole.into()
            },
            fraction: fraction.into(),
        })
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.negative, other.negative) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let magnitude = self
            .whole
            .len()
            .cmp(&other.whole.len())
            .then_with(|| self.whole.cmp(&other.whole))
            .then_with(|| {
                let width = self.fraction.len().max(other.fraction.len());
                let left = format!("{:0<width$}", self.fraction);
                let right = format!("{:0<width$}", other.fraction);
                left.cmp(&right)
            });
        if self.negative {
            magnitude.reverse()
        } else {
            magnitude
        }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionMode, ApprovalThreshold, keys};

    fn commit_action(approval_above: Option<(&str, &str)>) -> ActionDescriptor {
        ActionDescriptor {
            action_key: keys::SALES_INVOICE_ISSUE.into(),
            module: "sales".into(),
            entity_type: "sales_invoice".into(),
            operation: "issue".into(),
            kind: ActionKind::Commit,
            schema_version: 1,
            input_schema: "{}".into(),
            output_schema: "{}".into(),
            required_permission: "sales.invoice.issue".into(),
            supported_modes: vec![
                ActionMode::Disabled,
                ActionMode::DraftOnly,
                ActionMode::ApprovalRequired,
                ActionMode::Autonomous,
            ],
            writes: vec!["sales_invoices".into()],
            post_verify: vec![],
            tests: vec![],
            approval_above: approval_above.map(|(field, value)| ApprovalThreshold {
                field: field.into(),
                value: value.into(),
            }),
        }
    }

    fn rule(mode: ActionMode) -> PolicyRule {
        PolicyRule {
            action_key: keys::SALES_INVOICE_ISSUE.into(),
            mode,
            amount_limit: None,
            volume_limit: None,
            denied: false,
        }
    }

    fn evaluate_with<'a>(
        descriptor: &'a ActionDescriptor,
        rule: Option<&'a PolicyRule>,
        permitted: bool,
        approval_present: bool,
        amount: Option<&'a str>,
    ) -> PolicyDecision {
        evaluate(&PolicyInput {
            descriptor,
            rule,
            permitted,
            approval_present,
            amount,
            calls_in_window: 0,
        })
    }

    #[test]
    fn missing_permission_denies_regardless_of_mode() {
        let action = commit_action(None);
        let rule = rule(ActionMode::Autonomous);
        assert_eq!(
            evaluate_with(&action, Some(&rule), false, true, None),
            PolicyDecision::Deny
        );
    }

    #[test]
    fn an_explicit_rule_denial_wins_over_permission() {
        let action = commit_action(None);
        let mut rule = rule(ActionMode::Autonomous);
        rule.denied = true;
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::Deny
        );
    }

    #[test]
    fn no_rule_means_disabled_not_open() {
        let action = commit_action(None);
        assert_eq!(
            evaluate_with(&action, None, true, false, None),
            PolicyDecision::Deny
        );
    }

    #[test]
    fn approval_required_asks_once_then_allows() {
        let action = commit_action(None);
        let rule = rule(ActionMode::ApprovalRequired);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::RequireApproval
        );
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, true, None),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn autonomous_allows_without_an_approval() {
        let action = commit_action(None);
        let rule = rule(ActionMode::Autonomous);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, Some("10.00")),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn draft_only_turns_a_commit_into_a_draft() {
        let action = commit_action(None);
        let rule = rule(ActionMode::DraftOnly);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::DraftOnly
        );
    }

    #[test]
    fn draft_only_still_allows_a_draft_only_action() {
        let mut action = commit_action(None);
        action.kind = ActionKind::Draft;
        let rule = rule(ActionMode::DraftOnly);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn a_threshold_breach_requires_approval_even_when_autonomous() {
        let action = commit_action(Some(("grand_total", "50000.00")));
        let rule = rule(ActionMode::Autonomous);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, Some("49999.99")),
            PolicyDecision::Allow
        );
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, Some("50000.00")),
            PolicyDecision::RequireApproval
        );
        // An existing approval satisfies the threshold.
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, true, Some("75000.00")),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn an_ungrouped_amount_is_compared_exactly() {
        let action = commit_action(Some(("grand_total", "50000.00")));
        let rule = rule(ActionMode::Autonomous);
        for (amount, expected) in [
            ("50000", PolicyDecision::RequireApproval),
            ("50000.000", PolicyDecision::RequireApproval),
            ("050000.00", PolicyDecision::RequireApproval),
            ("49999.999", PolicyDecision::Allow),
            ("-50000.00", PolicyDecision::Allow),
        ] {
            assert_eq!(
                evaluate_with(&action, Some(&rule), true, false, Some(amount)),
                expected,
                "{amount}"
            );
        }
    }

    #[test]
    fn an_unreadable_amount_requires_approval() {
        let action = commit_action(Some(("grand_total", "100.00")));
        let rule = rule(ActionMode::Autonomous);
        for amount in ["", "1,000.00", "₹100", "1.2.3", "abc"] {
            assert_eq!(
                evaluate_with(&action, Some(&rule), true, false, Some(amount)),
                PolicyDecision::RequireApproval,
                "{amount}"
            );
        }
    }

    #[test]
    fn a_rule_amount_limit_requires_approval_above_it() {
        let action = commit_action(None);
        let mut rule = rule(ActionMode::Autonomous);
        rule.amount_limit = Some("1000.00".into());
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, Some("1000.00")),
            PolicyDecision::Allow
        );
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, Some("1000.01")),
            PolicyDecision::RequireApproval
        );
    }

    #[test]
    fn an_exhausted_volume_limit_denies() {
        let action = commit_action(None);
        let mut rule = rule(ActionMode::Autonomous);
        rule.volume_limit = Some(2);
        let input = PolicyInput {
            descriptor: &action,
            rule: Some(&rule),
            permitted: true,
            approval_present: false,
            amount: None,
            calls_in_window: 2,
        };
        assert_eq!(evaluate(&input), PolicyDecision::Deny);
        let input = PolicyInput {
            calls_in_window: 1,
            ..input
        };
        assert_eq!(evaluate(&input), PolicyDecision::Allow);
    }

    #[test]
    fn a_read_is_never_reduced_to_a_draft() {
        let mut action = commit_action(None);
        action.kind = ActionKind::Read;
        let rule = rule(ActionMode::DraftOnly);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn an_unsupported_mode_cannot_widen_access() {
        // The action only allows drafting; asking for autonomous must yield a
        // draft, never a commit.
        let mut action = commit_action(None);
        action.supported_modes = vec![ActionMode::Disabled, ActionMode::DraftOnly];
        let rule = rule(ActionMode::Autonomous);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::DraftOnly
        );
    }

    #[test]
    fn a_draft_action_asked_for_autonomous_stays_a_draft() {
        // Clamping is monotone: an autonomous request on a draft-only action
        // becomes a draft, not a commit and not a denial.
        let mut action = commit_action(None);
        action.kind = ActionKind::Draft;
        action.supported_modes = vec![ActionMode::Disabled, ActionMode::DraftOnly];
        let rule = rule(ActionMode::Autonomous);
        assert_eq!(
            evaluate_with(&action, Some(&rule), true, false, None),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn decimal_ordering_is_exact_across_signs_and_scales() {
        let order = [
            "-2.50", "-1", "-0.01", "0", "0.005", "0.01", "1", "2.50", "10", "100",
        ];
        for pair in order.windows(2) {
            let left = Decimal::parse(pair[0]).unwrap();
            let right = Decimal::parse(pair[1]).unwrap();
            assert!(left < right, "{} should sort before {}", pair[0], pair[1]);
        }
        assert_eq!(Decimal::parse("1.0").unwrap(), Decimal::parse("1").unwrap());
        assert_eq!(
            Decimal::parse("1.50").unwrap(),
            Decimal::parse("1.5").unwrap()
        );
        assert_eq!(
            Decimal::parse("-0.0").unwrap(),
            Decimal::parse("0").unwrap()
        );
    }
}
