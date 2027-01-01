// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adaptive planner budget, no-progress detection and repair limits.
//!
//! The old fixed 18-step / one-repair cap stopped useful GUI tasks early and
//! could not tell a task that was making progress from one looping on the same
//! screen. This module is pure and clock-injected so every rule is testable
//! without an LLM, network or real desktop.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BudgetConfig {
    /// Planner round-trips allowed before the first soft pause.
    pub base_steps: u16,
    /// Extra planner rounds granted after measurable progress or explicit Continue.
    pub extension_steps: u16,
    /// Maximum automatic extensions triggered by progress.
    pub max_extensions: u8,
    /// Absolute runaway guard; never extended.
    pub hard_steps: u16,
    /// Soft wall-clock budget in milliseconds.
    pub soft_time_ms: u64,
    /// Extra time per extension (progress or explicit Continue).
    pub extension_time_ms: u64,
    /// Absolute wall-clock guard.
    pub hard_time_ms: u64,
    /// Optional total-token guard across planner calls (0 = disabled).
    pub max_total_tokens: u64,
    /// Consecutive unchanged state rounds that trigger a pause.
    pub no_progress_rounds: u8,
    /// Total repair attempts per task.
    pub max_repairs: u8,
    /// Repair attempts per error class.
    pub max_repairs_per_class: u8,
    /// If true a soft budget pauses first and asks the user to Continue; it
    /// never silently spends beyond the soft limit without an explicit click.
    pub auto_continue: bool,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            base_steps: 14,
            extension_steps: 4,
            max_extensions: 4,
            hard_steps: 40,
            soft_time_ms: 90_000,
            extension_time_ms: 60_000,
            hard_time_ms: 600_000,
            max_total_tokens: 0,
            no_progress_rounds: 2,
            max_repairs: 5,
            max_repairs_per_class: 2,
            auto_continue: false,
        }
    }
}

impl BudgetConfig {
    pub fn normalized(&self) -> Self {
        let mut c = self.clone();
        c.base_steps = c.base_steps.clamp(1, 100);
        c.extension_steps = c.extension_steps.clamp(1, 20);
        c.max_extensions = c.max_extensions.min(20);
        c.hard_steps = c
            .hard_steps
            .max(c.base_steps.saturating_add(c.extension_steps));
        c.soft_time_ms = c.soft_time_ms.clamp(1_000, 3_600_000);
        c.extension_time_ms = c.extension_time_ms.clamp(1_000, 1_800_000);
        c.hard_time_ms = c
            .hard_time_ms
            .max(c.soft_time_ms.saturating_add(c.extension_time_ms));
        c.no_progress_rounds = c.no_progress_rounds.min(20);
        c.max_repairs = c.max_repairs.min(50);
        c.max_repairs_per_class = c.max_repairs_per_class.min(c.max_repairs.max(1));
        c
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    SoftStepBudget,
    SoftTimeBudget,
    NoProgress,
    RepairLimit,
}

impl PauseReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::SoftStepBudget => "soft_step_budget",
            Self::SoftTimeBudget => "soft_time_budget",
            Self::NoProgress => "no_progress",
            Self::RepairLimit => "repair_limit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BudgetVerdict {
    Allow,
    Extended(&'static str),
    Pause { reason: PauseReason, detail: String },
    HardStop { detail: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    StaleSnapshot,
    ElementMissing,
    AxFailure,
    Disabled,
    SecureField,
    Permission,
    AppNotFound,
    Timeout,
    Cancelled,
    Network,
    Other,
}

impl ErrorClass {
    pub fn classify(error: &str) -> Self {
        let lower = error.to_lowercase();
        if lower.contains("cancelled") || lower.contains("canceled") {
            return Self::Cancelled;
        }
        if lower.contains("stale snapshot") || lower.contains("expected snapshot") {
            return Self::StaleSnapshot;
        }
        if lower.contains("secure field") || lower.contains("securefield") {
            return Self::SecureField;
        }
        if lower.contains("permission")
            || lower.contains("not authorized")
            || lower.contains("accessibility") && lower.contains("denied")
        {
            return Self::Permission;
        }
        if lower.contains("disabled") {
            return Self::Disabled;
        }
        if lower.contains("axerror -25200")
            || lower.contains("axpress failed")
            || lower.contains("axerror")
            || lower.contains("action failed")
        {
            return Self::AxFailure;
        }
        if lower.contains("element not found")
            || lower.contains("no locator matched")
            || lower.contains("menu item not found")
        {
            return Self::ElementMissing;
        }
        if lower.contains("timed out") || lower.contains("timeout") {
            return Self::Timeout;
        }
        if lower.contains("network error")
            || lower.contains("error sending request")
            || lower.contains("http 408")
            || lower.contains("http 429")
            || lower.contains("http 5")
        {
            return Self::Network;
        }
        if lower.contains("app or window")
            || lower.contains("app not found")
            || lower.contains("not running")
        {
            return Self::AppNotFound;
        }
        Self::Other
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageTotals {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub planner_calls: u32,
    #[serde(default)]
    pub ttft_ms_total: u64,
    #[serde(default)]
    pub elapsed_ms_total: u64,
}

impl UsageTotals {
    pub fn record(
        &mut self,
        prompt: Option<u64>,
        completion: Option<u64>,
        total: Option<u64>,
        reasoning: Option<u64>,
        cached: Option<u64>,
        ttft_ms: Option<u64>,
        elapsed_ms: Option<u64>,
    ) {
        self.planner_calls = self.planner_calls.saturating_add(1);
        self.prompt_tokens = self.prompt_tokens.saturating_add(prompt.unwrap_or(0));
        self.completion_tokens = self
            .completion_tokens
            .saturating_add(completion.unwrap_or(0));
        self.total_tokens =
            self.total_tokens
                .saturating_add(total.unwrap_or_else(|| {
                    prompt.unwrap_or(0).saturating_add(completion.unwrap_or(0))
                }));
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(reasoning.unwrap_or(0));
        self.cached_tokens = self.cached_tokens.saturating_add(cached.unwrap_or(0));
        self.ttft_ms_total = self.ttft_ms_total.saturating_add(ttft_ms.unwrap_or(0));
        self.elapsed_ms_total = self
            .elapsed_ms_total
            .saturating_add(elapsed_ms.unwrap_or(0));
    }

    pub fn summary_line(&self) -> String {
        format!(
            "USAGE calls={} prompt_tokens={} completion_tokens={} total_tokens={} reasoning_tokens={} cached_tokens={} ttft_ms={} elapsed_ms={}",
            self.planner_calls,
            self.prompt_tokens,
            self.completion_tokens,
            self.total_tokens,
            self.reasoning_tokens,
            self.cached_tokens,
            self.ttft_ms_total,
            self.elapsed_ms_total
        )
    }
}

pub struct BudgetManager {
    config: BudgetConfig,
    started_ms: u64,
    planner_steps: u16,
    extensions_granted: u8,
    manual_continues: u16,
    last_fingerprint: Option<u64>,
    no_progress_rounds: u8,
    progress_since_extension: bool,
    repairs_total: u8,
    repairs_by_class: BTreeMap<ErrorClass, u8>,
    usage: UsageTotals,
    last_pause: Option<PauseReason>,
}

impl BudgetManager {
    pub fn new(config: BudgetConfig, started_ms: u64) -> Self {
        Self {
            config: config.normalized(),
            started_ms,
            planner_steps: 0,
            extensions_granted: 0,
            manual_continues: 0,
            last_fingerprint: None,
            no_progress_rounds: 0,
            progress_since_extension: false,
            repairs_total: 0,
            repairs_by_class: BTreeMap::new(),
            usage: UsageTotals::default(),
            last_pause: None,
        }
    }

    pub fn config(&self) -> &BudgetConfig {
        &self.config
    }

    pub fn planner_steps(&self) -> u16 {
        self.planner_steps
    }

    pub fn extensions_granted(&self) -> u8 {
        self.extensions_granted
    }

    pub fn manual_continues(&self) -> u16 {
        self.manual_continues
    }

    pub fn usage(&self) -> &UsageTotals {
        &self.usage
    }

    pub fn last_pause(&self) -> Option<PauseReason> {
        self.last_pause
    }

    pub fn soft_step_limit(&self) -> u16 {
        let extra_auto = u16::from(self.extensions_granted) * self.config.extension_steps;
        let extra_manual = self
            .manual_continues
            .saturating_mul(self.config.extension_steps);
        self.config
            .base_steps
            .saturating_add(extra_auto)
            .saturating_add(extra_manual)
    }

    pub fn soft_time_limit(&self) -> u64 {
        self.config
            .soft_time_ms
            .saturating_add(
                u64::from(self.extensions_granted).saturating_mul(self.config.extension_time_ms),
            )
            .saturating_add(
                u64::from(self.manual_continues).saturating_mul(self.config.extension_time_ms),
            )
    }

    fn elapsed(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.started_ms)
    }

    /// Call before each planner round-trip. May auto-extend on real progress,
    /// or return a soft pause / hard stop.
    pub fn before_planner_round(&mut self, now_ms: u64) -> BudgetVerdict {
        let elapsed = self.elapsed(now_ms);
        if self.planner_steps >= self.config.hard_steps {
            return BudgetVerdict::HardStop {
                detail: format!(
                    "hard step cap reached ({}/{})",
                    self.planner_steps, self.config.hard_steps
                ),
            };
        }
        if elapsed >= self.config.hard_time_ms {
            return BudgetVerdict::HardStop {
                detail: format!(
                    "hard time cap reached ({:.1}s/{:.1}s)",
                    elapsed as f64 / 1000.0,
                    self.config.hard_time_ms as f64 / 1000.0
                ),
            };
        }
        if self.config.max_total_tokens > 0
            && self.usage.total_tokens >= self.config.max_total_tokens
        {
            return BudgetVerdict::HardStop {
                detail: format!(
                    "token cap reached ({}/{} tokens)",
                    self.usage.total_tokens, self.config.max_total_tokens
                ),
            };
        }
        if self.config.no_progress_rounds > 0
            && self.no_progress_rounds >= self.config.no_progress_rounds
        {
            self.last_pause = Some(PauseReason::NoProgress);
            return BudgetVerdict::Pause {
                reason: PauseReason::NoProgress,
                detail: format!(
                    "no observable state change for {} consecutive round(s)",
                    self.no_progress_rounds
                ),
            };
        }
        let over_steps = self.planner_steps >= self.soft_step_limit();
        let over_time = elapsed >= self.soft_time_limit();
        if over_steps || over_time {
            let can_auto = (self.progress_since_extension || self.config.auto_continue)
                && self.extensions_granted < self.config.max_extensions;
            if can_auto {
                self.extensions_granted = self.extensions_granted.saturating_add(1);
                self.progress_since_extension = false;
                self.no_progress_rounds = 0;
                return BudgetVerdict::Extended(if over_steps {
                    "progress extended step budget"
                } else {
                    "progress extended time budget"
                });
            }
            let reason = if over_steps {
                PauseReason::SoftStepBudget
            } else {
                PauseReason::SoftTimeBudget
            };
            self.last_pause = Some(reason);
            return BudgetVerdict::Pause {
                reason,
                detail: if over_steps {
                    format!(
                        "soft step budget reached ({}/{} planner steps)",
                        self.planner_steps,
                        self.soft_step_limit()
                    )
                } else {
                    format!(
                        "soft time budget reached ({:.1}s/{:.1}s)",
                        elapsed as f64 / 1000.0,
                        self.soft_time_limit() as f64 / 1000.0
                    )
                },
            };
        }
        BudgetVerdict::Allow
    }

    /// Count the planner round-trip that is about to start.
    pub fn record_planner_round(&mut self) {
        self.planner_steps = self.planner_steps.saturating_add(1);
    }

    /// Feed the state fingerprint observed after a round's tools. Returns true
    /// when observable state changed.
    pub fn note_state_fingerprint(&mut self, fingerprint: u64) -> bool {
        let changed = match self.last_fingerprint {
            None => true,
            Some(previous) => previous != fingerprint,
        };
        self.last_fingerprint = Some(fingerprint);
        if changed {
            self.no_progress_rounds = 0;
            self.progress_since_extension = true;
        } else {
            self.no_progress_rounds = self.no_progress_rounds.saturating_add(1);
        }
        changed
    }

    /// Explicit user Continue after a pause. Grants one extension (still
    /// bounded by the hard limits) and clears the no-progress pause counter.
    pub fn continue_after_pause(&mut self, _now_ms: u64) -> BudgetVerdict {
        self.manual_continues = self.manual_continues.saturating_add(1);
        self.no_progress_rounds = 0;
        self.progress_since_extension = false;
        self.last_pause = None;
        BudgetVerdict::Extended("user requested Continue")
    }

    pub fn record_usage(
        &mut self,
        prompt: Option<u64>,
        completion: Option<u64>,
        total: Option<u64>,
        reasoning: Option<u64>,
        cached: Option<u64>,
        ttft_ms: Option<u64>,
        elapsed_ms: Option<u64>,
    ) {
        self.usage.record(
            prompt, completion, total, reasoning, cached, ttft_ms, elapsed_ms,
        );
    }

    /// Ask whether a repair hint may be given for this error class. Does not
    /// consume the budget; call [`BudgetManager::record_repair`] when used.
    pub fn repair_allowed(&self, class: ErrorClass) -> bool {
        if class == ErrorClass::Cancelled {
            return false;
        }
        let used_total = self.repairs_total;
        let used_class = self.repairs_by_class.get(&class).copied().unwrap_or(0);
        used_total < self.config.max_repairs && used_class < self.config.max_repairs_per_class
    }

    pub fn record_repair(&mut self, class: ErrorClass) {
        self.repairs_total = self.repairs_total.saturating_add(1);
        let entry = self.repairs_by_class.entry(class).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    pub fn repairs_total(&self) -> u8 {
        self.repairs_total
    }

    pub fn repairs_for(&self, class: ErrorClass) -> u8 {
        self.repairs_by_class.get(&class).copied().unwrap_or(0)
    }

    pub fn repair_summary(&self) -> String {
        let classes: Vec<String> = self
            .repairs_by_class
            .iter()
            .map(|(class, count)| format!("{class:?}={count}"))
            .collect();
        format!(
            "repairs {}/{} ({})",
            self.repairs_total,
            self.config.max_repairs,
            if classes.is_empty() {
                "none".to_owned()
            } else {
                classes.join(", ")
            }
        )
    }

    pub fn state_card(&self, now_ms: u64) -> String {
        format!(
            "budget steps={}/{} hard={} elapsed_ms={} soft_ms={} extensions={} manual_continues={} no_progress={} repairs={}",
            self.planner_steps,
            self.soft_step_limit(),
            self.config.hard_steps,
            self.elapsed(now_ms),
            self.soft_time_limit(),
            self.extensions_granted,
            self.manual_continues,
            self.no_progress_rounds,
            self.repair_summary()
        )
    }
}

/// FNV-1a helper used to fingerprint state cards and tool results.
pub fn stable_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> BudgetConfig {
        BudgetConfig {
            base_steps: 3,
            extension_steps: 2,
            max_extensions: 2,
            hard_steps: 8,
            soft_time_ms: 1000,
            extension_time_ms: 500,
            hard_time_ms: 3000,
            max_total_tokens: 1000,
            no_progress_rounds: 2,
            max_repairs: 3,
            max_repairs_per_class: 2,
            auto_continue: false,
        }
    }

    #[test]
    fn defaults_are_bounded_and_compatible() {
        let c = BudgetConfig::default();
        let n = c.normalized();
        assert!(n.base_steps >= 12 && n.base_steps <= 16);
        assert!(n.hard_steps <= 40);
        assert!(!n.auto_continue);
        assert_eq!(n.no_progress_rounds, 2);
        assert_eq!(n.max_repairs, 5);
        assert_eq!(n.max_repairs_per_class, 2);
        assert!(n.hard_steps > n.base_steps);
    }

    #[test]
    fn soft_budget_pauses_then_progress_extends_and_hard_cap_stops() {
        let mut b = BudgetManager::new(cfg(), 0);
        for i in 0..3 {
            assert_eq!(b.before_planner_round(i), BudgetVerdict::Allow);
            b.record_planner_round();
        }
        // No progress yet: soft pause instead of silently spending more.
        assert!(matches!(
            b.before_planner_round(3),
            BudgetVerdict::Pause {
                reason: PauseReason::SoftStepBudget,
                ..
            }
        ));
        assert_eq!(b.last_pause(), Some(PauseReason::SoftStepBudget));
        // Progress observed extends once.
        assert!(b.note_state_fingerprint(1));
        assert!(matches!(
            b.before_planner_round(4),
            BudgetVerdict::Extended(_)
        ));
        assert_eq!(b.extensions_granted(), 1);
        assert_eq!(b.soft_step_limit(), 5);
        for i in 0..2 {
            assert_eq!(b.before_planner_round(5 + i), BudgetVerdict::Allow);
            b.record_planner_round();
        }
        assert!(matches!(
            b.before_planner_round(7),
            BudgetVerdict::Pause {
                reason: PauseReason::SoftStepBudget,
                ..
            }
        ));
        // User Continue gives one more extension.
        assert!(matches!(
            b.continue_after_pause(8),
            BudgetVerdict::Extended(_)
        ));
        assert_eq!(b.manual_continues(), 1);
        assert_eq!(b.soft_step_limit(), 7);
        assert_eq!(b.before_planner_round(9), BudgetVerdict::Allow);
        b.record_planner_round();
        assert_eq!(b.planner_steps(), 6);
        assert_eq!(b.before_planner_round(10), BudgetVerdict::Allow);
        b.record_planner_round();
        // hard_steps 8 blocks even with manual extension.
        b.continue_after_pause(11);
        b.record_planner_round();
        assert!(matches!(
            b.before_planner_round(12),
            BudgetVerdict::HardStop { .. }
        ));
    }

    #[test]
    fn time_budget_and_auto_continue_policy() {
        let mut c = cfg();
        c.auto_continue = true;
        let mut b = BudgetManager::new(c, 30);
        b.record_planner_round();
        assert_eq!(b.before_planner_round(999), BudgetVerdict::Allow);
        assert!(matches!(
            b.before_planner_round(1030),
            BudgetVerdict::Extended(_)
        ));
        assert_eq!(b.extensions_granted(), 1);
        assert_eq!(b.before_planner_round(1530), BudgetVerdict::Allow);
        assert!(matches!(
            b.before_planner_round(2030),
            BudgetVerdict::Extended(_)
        ));
        assert_eq!(b.extensions_granted(), 2);
        assert!(matches!(
            b.before_planner_round(3030),
            BudgetVerdict::HardStop { .. }
        ));
        let mut b = BudgetManager::new(cfg(), 0);
        b.record_planner_round();
        assert!(matches!(
            b.before_planner_round(1000),
            BudgetVerdict::Pause {
                reason: PauseReason::SoftTimeBudget,
                ..
            }
        ));
        let mut b = BudgetManager::new(cfg(), 0);
        assert!(matches!(
            b.before_planner_round(3000),
            BudgetVerdict::HardStop { .. }
        ));
    }

    #[test]
    fn no_progress_detects_repeated_fingerprint_and_resets_on_change() {
        let mut c = cfg();
        c.base_steps = 20;
        let mut b = BudgetManager::new(c, 0);
        assert!(b.note_state_fingerprint(10));
        assert!(!b.note_state_fingerprint(10));
        assert_eq!(b.before_planner_round(1), BudgetVerdict::Allow);
        assert!(!b.note_state_fingerprint(10));
        let verdict = b.before_planner_round(2);
        assert!(matches!(
            verdict,
            BudgetVerdict::Pause {
                reason: PauseReason::NoProgress,
                ..
            }
        ));
        assert!(b.note_state_fingerprint(11));
        b.continue_after_pause(3);
        assert_eq!(b.before_planner_round(4), BudgetVerdict::Allow);
        let card = b.state_card(5);
        assert!(card.contains("steps=0/"));
        assert!(card.contains("no_progress=0"));
    }

    #[test]
    fn repair_limits_are_per_class_and_total_and_cancelled_never_repairs() {
        let mut c = cfg();
        c.max_repairs = 4;
        let mut b = BudgetManager::new(c, 0);
        assert!(!b.repair_allowed(ErrorClass::Cancelled));
        assert!(b.repair_allowed(ErrorClass::StaleSnapshot));
        b.record_repair(ErrorClass::StaleSnapshot);
        assert!(b.repair_allowed(ErrorClass::StaleSnapshot));
        b.record_repair(ErrorClass::StaleSnapshot);
        assert!(!b.repair_allowed(ErrorClass::StaleSnapshot));
        assert!(b.repair_allowed(ErrorClass::AxFailure));
        b.record_repair(ErrorClass::AxFailure);
        assert!(b.repair_allowed(ErrorClass::AxFailure));
        assert_eq!(b.repairs_total(), 3);
        b.record_repair(ErrorClass::AxFailure);
        assert_eq!(b.repairs_total(), 4);
        assert!(!b.repair_allowed(ErrorClass::ElementMissing));
        assert!(b.repair_summary().contains("StaleSnapshot=2"));
    }

    #[test]
    fn error_classifier_covers_ax_failure_stale_permission_and_network() {
        assert_eq!(
            ErrorClass::classify("AXError -25200: AXPress failed"),
            ErrorClass::AxFailure
        );
        assert_eq!(
            ErrorClass::classify("stale snapshot: expected snapshot 1, current snapshot 2"),
            ErrorClass::StaleSnapshot
        );
        assert_eq!(
            ErrorClass::classify("Permission preflight failed for observe"),
            ErrorClass::Permission
        );
        assert_eq!(
            ErrorClass::classify("element not found in the current snapshot"),
            ErrorClass::ElementMissing
        );
        assert_eq!(
            ErrorClass::classify("Provider returned HTTP 503"),
            ErrorClass::Network
        );
        assert_eq!(
            ErrorClass::classify("cancelled by user"),
            ErrorClass::Cancelled
        );
        assert_eq!(
            ErrorClass::classify("timed out waiting"),
            ErrorClass::Timeout
        );
    }

    #[test]
    fn token_cap_and_usage_totals_are_tracked() {
        let mut b = BudgetManager::new(cfg(), 0);
        b.record_usage(
            Some(100),
            Some(50),
            Some(150),
            Some(20),
            Some(40),
            Some(12),
            Some(300),
        );
        assert_eq!(b.usage().total_tokens, 150);
        assert_eq!(b.usage().reasoning_tokens, 20);
        assert_eq!(b.usage().cached_tokens, 40);
        assert!(b.usage().summary_line().contains("cached_tokens=40"));
        b.record_usage(Some(500), Some(500), None, None, None, None, None);
        assert_eq!(b.usage().total_tokens, 1150);
        assert!(matches!(
            b.before_planner_round(1),
            BudgetVerdict::HardStop { .. }
        ));
    }
}
