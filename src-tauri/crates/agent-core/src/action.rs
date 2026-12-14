// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Action contract vocabulary (AGENT-ROADMAP §4.1).
//!
//! One descriptor per action the agent may see. The registry in SQLite is the
//! runtime source of truth; these types are what the Rust services and the
//! frontend exchange, and they deliberately carry no authority. A descriptor
//! says what an action *is*; policy and the correctness pipeline decide
//! whether it *runs*.

use serde::{Deserialize, Serialize};
use specta::Type;

/// How an action behaves when it is executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Reads business state. Never writes.
    Read,
    /// Creates or updates a draft. Never issues or posts.
    Draft,
    /// Commits or reverses a posted record.
    Commit,
}

impl ActionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Draft => "draft",
            Self::Commit => "commit",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read" => Some(Self::Read),
            "draft" => Some(Self::Draft),
            "commit" => Some(Self::Commit),
            _ => None,
        }
    }
}

/// The four modes from spec §11. `Disabled` is a real decision, not an absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ActionMode {
    Disabled,
    DraftOnly,
    ApprovalRequired,
    Autonomous,
}

impl ActionMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::DraftOnly => "draft_only",
            Self::ApprovalRequired => "approval_required",
            Self::Autonomous => "autonomous",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "disabled" => Some(Self::Disabled),
            "draft_only" => Some(Self::DraftOnly),
            "approval_required" => Some(Self::ApprovalRequired),
            "autonomous" => Some(Self::Autonomous),
            _ => None,
        }
    }

    /// Ordered from most to least permissive. Used to intersect a profile with
    /// the modes an action supports.
    pub const fn rank(self) -> u8 {
        match self {
            Self::Disabled => 0,
            Self::DraftOnly => 1,
            Self::ApprovalRequired => 2,
            Self::Autonomous => 3,
        }
    }

    /// The stricter of two modes. A rule denial always wins over a grant.
    pub const fn stricter(self, other: Self) -> Self {
        if self.rank() <= other.rank() {
            self
        } else {
            other
        }
    }
}

/// A curated row describing one callable action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ActionDescriptor {
    /// Dotted key, for example `sales.invoice.issue`.
    pub action_key: String,
    pub module: String,
    pub entity_type: String,
    pub operation: String,
    pub kind: ActionKind,
    /// Bumped whenever the input or output schema changes. Invalidates old approvals.
    pub schema_version: u32,
    pub input_schema: String,
    pub output_schema: String,
    pub required_permission: String,
    pub supported_modes: Vec<ActionMode>,
    /// Tables the action may write. Empty for reads.
    pub writes: Vec<String>,
    /// Action keys run after commit to verify the outcome.
    pub post_verify: Vec<String>,
    /// Parity test identifiers from the coverage manifest.
    pub tests: Vec<String>,
    /// Money above this amount always requires approval, regardless of mode.
    pub approval_above: Option<ApprovalThreshold>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ApprovalThreshold {
    /// Field in the input payload carrying the amount, for example `grand_total`.
    pub field: String,
    /// Ungrouped decimal string, compared as an exact decimal.
    pub value: String,
}

impl ActionDescriptor {
    /// True when this action never touches business records.
    pub fn is_read(&self) -> bool {
        self.kind == ActionKind::Read
    }

    /// True when the action commits or reverses a posted record.
    pub fn is_commit(&self) -> bool {
        self.kind == ActionKind::Commit
    }

    pub fn supports(&self, mode: ActionMode) -> bool {
        self.supported_modes.contains(&mode)
    }

    /// The effective mode: the requested mode reduced to the most permissive
    /// mode the action actually supports.
    ///
    /// Clamping only ever narrows access. Asking for `Autonomous` on an action
    /// that supports drafting yields `DraftOnly`, never a commit; asking for a
    /// commit on an action that supports nothing yields `Disabled`.
    pub fn clamp_mode(&self, requested: ActionMode) -> ActionMode {
        if self.supports(requested) {
            return requested;
        }
        self.supported_modes
            .iter()
            .copied()
            .filter(|mode| mode.rank() <= requested.rank())
            .max_by_key(|mode| mode.rank())
            .unwrap_or(ActionMode::Disabled)
    }
}

/// Stable identifiers for the sales slice seeded in migration `0014`.
///
/// Keeping them as constants means the service layer and the registry test can
/// never disagree on spelling.
pub mod keys {
    pub const SALES_INVOICE_GET: &str = "sales.invoice.get";
    pub const SALES_INVOICE_LIST: &str = "sales.invoice.list";
    pub const SALES_PREVIEW_CALCULATE: &str = "sales.preview.calculate";
    pub const SALES_DRAFT_CREATE: &str = "sales.draft.create";
    pub const SALES_DRAFT_UPDATE: &str = "sales.draft.update";
    pub const SALES_DRAFT_VALIDATE: &str = "sales.draft.validate";
    pub const DOCUMENTS_TYPES_LIST: &str = "documents.types.list";
    pub const DOCUMENTS_SCHEMA_GET: &str = "documents.schema.get";
    pub const DOCUMENTS_CONVERT: &str = "documents.convert";
    pub const DOCUMENTS_ISSUE_REQUEST: &str = "documents.issue.request";
    pub const SALES_INVOICE_ISSUE: &str = "sales.invoice.issue";
    pub const SALES_INVOICE_CANCEL: &str = "sales.invoice.cancel";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(modes: Vec<ActionMode>) -> ActionDescriptor {
        ActionDescriptor {
            action_key: keys::SALES_INVOICE_ISSUE.into(),
            module: "sales".into(),
            entity_type: "sales_invoice".into(),
            operation: "issue".into(),
            kind: ActionKind::Commit,
            schema_version: 1,
            input_schema: "{\"type\":\"object\"}".into(),
            output_schema: "{\"type\":\"object\"}".into(),
            required_permission: "sales.invoice.issue".into(),
            supported_modes: modes,
            writes: vec!["sales_invoices".into()],
            post_verify: vec![keys::SALES_INVOICE_GET.into()],
            tests: vec!["parity/sales.invoice.issue.allowed".into()],
            approval_above: None,
        }
    }

    #[test]
    fn stricter_mode_wins() {
        assert_eq!(
            ActionMode::Autonomous.stricter(ActionMode::ApprovalRequired),
            ActionMode::ApprovalRequired
        );
        assert_eq!(
            ActionMode::Disabled.stricter(ActionMode::Autonomous),
            ActionMode::Disabled
        );
        assert_eq!(
            ActionMode::DraftOnly.stricter(ActionMode::DraftOnly),
            ActionMode::DraftOnly
        );
    }

    #[test]
    fn an_unsupported_grant_narrows_but_never_widens() {
        // The action only supports drafted work; asking for autonomous yields a
        // draft, never a commit, and asking for a mode it lacks yields Disabled.
        let action = descriptor(vec![ActionMode::Disabled, ActionMode::DraftOnly]);
        assert_eq!(
            action.clamp_mode(ActionMode::Autonomous),
            ActionMode::DraftOnly
        );
        assert_eq!(
            action.clamp_mode(ActionMode::DraftOnly),
            ActionMode::DraftOnly
        );
        assert_eq!(
            action.clamp_mode(ActionMode::Disabled),
            ActionMode::Disabled
        );

        let commit_only = descriptor(vec![ActionMode::Disabled, ActionMode::Autonomous]);
        assert_eq!(
            commit_only.clamp_mode(ActionMode::DraftOnly),
            ActionMode::Disabled
        );
    }

    #[test]
    fn an_action_with_no_modes_is_disabled() {
        let action = descriptor(vec![]);
        assert_eq!(
            action.clamp_mode(ActionMode::Autonomous),
            ActionMode::Disabled
        );
        assert!(!action.supports(ActionMode::Autonomous));
    }

    #[test]
    fn kinds_and_modes_round_trip_through_their_string_form() {
        for kind in [ActionKind::Read, ActionKind::Draft, ActionKind::Commit] {
            assert_eq!(ActionKind::parse(kind.as_str()), Some(kind));
        }
        for mode in [
            ActionMode::Disabled,
            ActionMode::DraftOnly,
            ActionMode::ApprovalRequired,
            ActionMode::Autonomous,
        ] {
            assert_eq!(ActionMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(ActionMode::parse("anything_else"), None);
    }

    #[test]
    fn read_and_commit_kinds_are_distinguished() {
        assert!(descriptor(vec![ActionMode::Autonomous]).is_commit());
        let mut read = descriptor(vec![ActionMode::Autonomous]);
        read.kind = ActionKind::Read;
        assert!(read.is_read());
        assert!(!read.is_commit());
    }
}
