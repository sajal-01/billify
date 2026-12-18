// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Agent mode policy (AGENT-MEGA "Agent mode" table and Stage 5.0).
//!
//! One pure function decides whether an action runs, needs an approval, or is
//! blocked. It takes the action class, the conversation's mode, the owner's
//! per-action pins, the limits, the signed-in role and the pause switch, and
//! returns the strictest decision. No I/O, no database, no model.

use serde::{Deserialize, Serialize};
use specta::Type;

/// The three levels of the composer's permission dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    /// Review every write before it runs.
    Ask,
    /// Non-sensitive writes run automatically; sensitive writes show a card.
    ApproveForMe,
    /// Every non-blocked action runs without confirmation.
    FullAccess,
}

impl AgentMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::ApproveForMe => "approve",
            Self::FullAccess => "full",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "ask" => Some(Self::Ask),
            "approve" => Some(Self::ApproveForMe),
            "full" => Some(Self::FullAccess),
            _ => None,
        }
    }

    pub const fn default_mode() -> Self {
        Self::Ask
    }
}

/// The four action classes from the AGENT-MEGA table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ActionClass {
    /// No state change. Always runs (unless explicitly disabled by the owner).
    Read,
    /// Create or edit drafts, parties and items, convert to draft, mark reminded.
    DraftLowRisk,
    /// Issue, cancel, receipts, payments, refunds, reversals, stock adjustments
    /// and transfers, production start/complete, GST and e-way export files.
    SensitiveWrite,
    /// Delete, restore, backup, data export, users, roles, permissions,
    /// licences, changing the mode or policy. Blocked in every mode.
    Blocked,
}

impl ActionClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::DraftLowRisk => "draft_low_risk",
            Self::SensitiveWrite => "sensitive_write",
            Self::Blocked => "blocked",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "read" => Some(Self::Read),
            "draft" | "draft_low_risk" => Some(Self::DraftLowRisk),
            "write" | "sensitive_write" | "commit" => Some(Self::SensitiveWrite),
            "user_only" | "blocked" => Some(Self::Blocked),
            _ => None,
        }
    }
}

/// The decision returned by [`decide_agent_action`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModeDecision {
    /// Execute immediately.
    Run,
    /// Create an approval card bound to the exact payload and version.
    Approve,
    /// Refuse; only the user can do this.
    Block,
}

impl ModeDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Approve => "approve",
            Self::Block => "block",
        }
    }

    /// Strictest of two decisions (Block > Approve > Run).
    pub const fn strictest(self, other: Self) -> Self {
        match (self, other) {
            (Self::Block, _) | (_, Self::Block) => Self::Block,
            (Self::Approve, _) | (_, Self::Approve) => Self::Approve,
            _ => Self::Run,
        }
    }
}

/// The owner's per-action settings. They can only make things stricter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ActionPins {
    /// Pin the action to "always ask", whatever the mode.
    pub always_ask: bool,
    /// Disable the action for the agent entirely.
    pub disabled: bool,
    /// Maximum amount for one call, as an ungrouped decimal string.
    pub amount_limit: Option<String>,
    /// Maximum number of calls per day for this action.
    pub daily_limit: Option<u32>,
}

/// Volume and amount context for one evaluation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyLimits<'a> {
    /// Business-wide daily volume cap applied in Full access.
    pub daily_volume_limit: Option<u32>,
    /// Calls already recorded today for this action.
    pub calls_today: u32,
    /// Amount from the payload, as an ungrouped decimal string.
    pub amount: Option<&'a str>,
}

/// The effective decision: the strictest of the mode table, pins, limits, role
/// and pause switch.
pub fn decide_agent_action(
    action_class: ActionClass,
    mode: AgentMode,
    pins: Option<&ActionPins>,
    limits: Option<&PolicyLimits<'_>>,
    role_allows: bool,
    paused: bool,
) -> ModeDecision {
    // 1. The blocked class is blocked in every mode, including Full access.
    if action_class == ActionClass::Blocked {
        return ModeDecision::Block;
    }
    // 2. The agent never exceeds the signed-in user's role.
    if !role_allows {
        return ModeDecision::Block;
    }
    // 3. An owner-disabled action is blocked for every class.
    if pins.is_some_and(|pins| pins.disabled) {
        return ModeDecision::Block;
    }
    // 4. The pause switch stops all agent writes immediately; reads still run.
    if paused && action_class != ActionClass::Read {
        return ModeDecision::Block;
    }
    // 5. Reads never change state.
    if action_class == ActionClass::Read {
        return ModeDecision::Run;
    }

    // 6. Daily volume limits (pin limit always, business cap in Full access).
    if let Some(limits) = limits {
        let pin_limit = pins.and_then(|pins| pins.daily_limit);
        let business_limit = (mode == AgentMode::FullAccess)
            .then_some(limits.daily_volume_limit)
            .flatten();
        for cap in [pin_limit, business_limit].into_iter().flatten() {
            if limits.calls_today >= cap {
                return ModeDecision::Block;
            }
        }
    }

    // 7. The mode table.
    let mut decision = match action_class {
        ActionClass::Read | ActionClass::Blocked => ModeDecision::Run,
        ActionClass::DraftLowRisk => match mode {
            AgentMode::Ask => ModeDecision::Approve,
            AgentMode::ApproveForMe | AgentMode::FullAccess => ModeDecision::Run,
        },
        ActionClass::SensitiveWrite => match mode {
            AgentMode::Ask | AgentMode::ApproveForMe => ModeDecision::Approve,
            AgentMode::FullAccess => ModeDecision::Run,
        },
    };

    // 8. An owner's "always ask" pin is stricter than any mode.
    if pins.is_some_and(|pins| pins.always_ask) {
        decision = decision.strictest(ModeDecision::Approve);
    }

    // 9. Amount limits: above the ceiling (or an unreadable amount) asks.
    if let Some(limit) = pins.and_then(|pins| pins.amount_limit.as_deref())
        && let Some(limits) = limits
        && let Some(amount) = limits.amount
    {
        let breached = match (Decimal::parse(amount), Decimal::parse(limit)) {
            (Some(amount), Some(limit)) => amount > limit,
            _ => true,
        };
        if breached {
            decision = decision.strictest(ModeDecision::Approve);
        }
    }

    decision
}

/// Exact decimal comparison, matching the existing policy module.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decimal {
    negative: bool,
    whole: String,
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

    fn decide(class: ActionClass, mode: AgentMode) -> ModeDecision {
        decide_agent_action(class, mode, None, None, true, false)
    }

    #[test]
    fn mode_table_matches_the_specification() {
        for mode in [
            AgentMode::Ask,
            AgentMode::ApproveForMe,
            AgentMode::FullAccess,
        ] {
            assert_eq!(decide(ActionClass::Read, mode), ModeDecision::Run);
        }
        assert_eq!(
            decide(ActionClass::DraftLowRisk, AgentMode::Ask),
            ModeDecision::Approve
        );
        assert_eq!(
            decide(ActionClass::DraftLowRisk, AgentMode::ApproveForMe),
            ModeDecision::Run
        );
        assert_eq!(
            decide(ActionClass::DraftLowRisk, AgentMode::FullAccess),
            ModeDecision::Run
        );
        assert_eq!(
            decide(ActionClass::SensitiveWrite, AgentMode::Ask),
            ModeDecision::Approve
        );
        assert_eq!(
            decide(ActionClass::SensitiveWrite, AgentMode::ApproveForMe),
            ModeDecision::Approve
        );
        assert_eq!(
            decide(ActionClass::SensitiveWrite, AgentMode::FullAccess),
            ModeDecision::Run
        );
    }

    #[test]
    fn blocked_is_blocked_in_every_mode() {
        for mode in [
            AgentMode::Ask,
            AgentMode::ApproveForMe,
            AgentMode::FullAccess,
        ] {
            assert_eq!(decide(ActionClass::Blocked, mode), ModeDecision::Block);
        }
    }

    #[test]
    fn role_and_pause_can_only_narrow() {
        assert_eq!(
            decide_agent_action(
                ActionClass::Read,
                AgentMode::FullAccess,
                None,
                None,
                false,
                false
            ),
            ModeDecision::Block
        );
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::FullAccess,
                None,
                None,
                true,
                true
            ),
            ModeDecision::Block
        );
        // Reads still run while paused.
        assert_eq!(
            decide_agent_action(ActionClass::Read, AgentMode::Ask, None, None, true, true),
            ModeDecision::Run
        );
    }

    #[test]
    fn pins_make_things_stricter_even_in_full_access() {
        let disabled = ActionPins {
            disabled: true,
            ..ActionPins::default()
        };
        assert_eq!(
            decide_agent_action(
                ActionClass::DraftLowRisk,
                AgentMode::FullAccess,
                Some(&disabled),
                None,
                true,
                false
            ),
            ModeDecision::Block
        );
        let always_ask = ActionPins {
            always_ask: true,
            ..ActionPins::default()
        };
        assert_eq!(
            decide_agent_action(
                ActionClass::DraftLowRisk,
                AgentMode::FullAccess,
                Some(&always_ask),
                None,
                true,
                false
            ),
            ModeDecision::Approve
        );
    }

    #[test]
    fn amount_limits_are_exact_and_unreadable_amounts_ask() {
        let pins = ActionPins {
            amount_limit: Some("1000.00".into()),
            ..ActionPins::default()
        };
        let limits = |amount| PolicyLimits {
            amount: Some(amount),
            ..PolicyLimits::default()
        };
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::FullAccess,
                Some(&pins),
                Some(&limits("1000.00")),
                true,
                false
            ),
            ModeDecision::Run
        );
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::FullAccess,
                Some(&pins),
                Some(&limits("1000.01")),
                true,
                false
            ),
            ModeDecision::Approve
        );
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::FullAccess,
                Some(&pins),
                Some(&limits("not-a-number")),
                true,
                false
            ),
            ModeDecision::Approve
        );
    }

    #[test]
    fn daily_volume_limit_blocks_full_access_and_pins_apply_in_every_mode() {
        let limits = PolicyLimits {
            daily_volume_limit: Some(3),
            calls_today: 3,
            amount: None,
        };
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::FullAccess,
                None,
                Some(&limits),
                true,
                false
            ),
            ModeDecision::Block
        );
        // The business cap is for Full access; an explicit pin applies always.
        assert_eq!(
            decide_agent_action(
                ActionClass::SensitiveWrite,
                AgentMode::ApproveForMe,
                None,
                Some(&limits),
                true,
                false
            ),
            ModeDecision::Approve
        );
        let pins = ActionPins {
            daily_limit: Some(1),
            ..ActionPins::default()
        };
        let limits = PolicyLimits {
            daily_volume_limit: None,
            calls_today: 1,
            amount: None,
        };
        assert_eq!(
            decide_agent_action(
                ActionClass::DraftLowRisk,
                AgentMode::ApproveForMe,
                Some(&pins),
                Some(&limits),
                true,
                false
            ),
            ModeDecision::Block
        );
    }

    #[test]
    fn modes_and_classes_round_trip() {
        for mode in [
            AgentMode::Ask,
            AgentMode::ApproveForMe,
            AgentMode::FullAccess,
        ] {
            assert_eq!(AgentMode::parse(mode.as_str()), Some(mode));
        }
        for class in [
            ActionClass::Read,
            ActionClass::DraftLowRisk,
            ActionClass::SensitiveWrite,
            ActionClass::Blocked,
        ] {
            assert_eq!(ActionClass::parse(class.as_str()), Some(class));
        }
        assert_eq!(AgentMode::parse("tampered"), None);
        assert_eq!(ActionClass::parse("tampered"), None);
    }
}
