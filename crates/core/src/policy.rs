// SPDX-License-Identifier: AGPL-3.0-or-later
//! Workflow policy and structured outcomes. All enums serialize explicitly.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideEffect {
    ReadOnly,
    Ui,
    System,
    Destructive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionScope {
    None,
    ScreenRecording,
    Accessibility,
    Automation,
    Microphone,
    Keychain,
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    T0,
    T1,
    T2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    VerifiedSuccess,
    Partial,
    Failed,
    Cancelled,
    NeedsConfirmation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub check: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub target: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskOutcome {
    pub workflow_id: String,
    pub status: OutcomeStatus,
    pub tier: Tier,
    pub report: String,
    pub changes: Vec<Change>,
    pub evidence: Vec<Evidence>,
    pub duration_ms: u64,
    pub token_estimate: u32,
    pub retries: u32,
    pub fallbacks: u32,
}

impl TaskOutcome {
    pub fn is_success(&self) -> bool {
        self.status == OutcomeStatus::VerifiedSuccess
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub side_effect: SideEffect,
    pub permissions: Vec<PermissionScope>,
    pub timeout_ms: u64,
    pub max_retries: u8,
    pub idempotent: bool,
    /// Snapshot state before running and restore it when a step or verify fails.
    pub snapshot: bool,
    /// Allowed `uses` values. Empty means the workflow is invalid.
    pub tools: Vec<String>,
    /// Learned workflows with side effects above read-only must be confirmed.
    pub requires_confirmation: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            side_effect: SideEffect::ReadOnly,
            permissions: Vec::new(),
            timeout_ms: 10_000,
            max_retries: 1,
            idempotent: true,
            snapshot: false,
            tools: Vec::new(),
            requires_confirmation: false,
        }
    }
}
