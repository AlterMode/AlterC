// SPDX-License-Identifier: AGPL-3.0-or-later
//! Persistent task sessions and backward-compatible history migration.
//!
//! v1.0.3 history stored only `{at_epoch, prompt, summary, lines, elapsed_ms}`.
//! The same `HistoryFile.sessions` array now carries richer sessions too;
//! missing fields default so existing history.json files load unchanged.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::interaction::InteractionState;
use crate::policy::{OutcomeStatus, TaskOutcome};
use crate::watch::WatchSpec;

pub const HISTORY_LIMIT: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Idle,
    Listening,
    Planning,
    Acting,
    Waiting,
    NeedsInput,
    NeedsConfirmation,
    Paused,
    Done(OutcomeStatus),
    Failed,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::Idle
    }
}

impl SessionState {
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Done(_) | Self::Failed)
    }

    /// "Resume" is only valid for non-terminal sessions waiting for an event
    /// or user input in the same process; terminal sessions use "Run again"
    /// which creates a fresh session.
    pub fn can_resume(&self) -> bool {
        matches!(
            self,
            Self::Waiting | Self::NeedsInput | Self::NeedsConfirmation | Self::Paused
        )
    }

    pub fn can_teach(&self) -> bool {
        matches!(self, Self::Done(OutcomeStatus::VerifiedSuccess))
    }

    pub fn label(&self) -> String {
        match self {
            Self::Idle => "idle".to_owned(),
            Self::Listening => "listening".to_owned(),
            Self::Planning => "planning".to_owned(),
            Self::Acting => "acting".to_owned(),
            Self::Waiting => "waiting".to_owned(),
            Self::NeedsInput => "needs_input".to_owned(),
            Self::NeedsConfirmation => "needs_confirmation".to_owned(),
            Self::Paused => "paused".to_owned(),
            Self::Done(status) => format!("done:{status:?}").to_lowercase(),
            Self::Failed => "failed".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionTurn {
    pub at_epoch: u64,
    /// user, assistant, tool, event or system.
    pub role: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

impl Default for SessionTurn {
    fn default() -> Self {
        Self {
            at_epoch: 0,
            role: "event".to_owned(),
            text: String::new(),
            tool_name: None,
            ok: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskSession {
    pub id: String,
    pub title: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub state: SessionState,
    pub turns: Vec<SessionTurn>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<WatchSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<TaskOutcome>,
    /// Prompt used for Run again; kept even if turns are trimmed.
    pub prompt: String,
    /// Structured interaction runtime state (phase, control owner, wait set,
    /// action ledger, active-time accounting). Old history defaults to Idle.
    #[serde(default)]
    pub interaction: InteractionState,
}

impl Default for TaskSession {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            created_at: 0,
            updated_at: 0,
            state: SessionState::Idle,
            turns: Vec::new(),
            wait: None,
            skill_id: None,
            outcome: None,
            prompt: String::new(),
            interaction: InteractionState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IllegalTransition {
    pub from: SessionState,
    pub to: SessionState,
}

impl std::fmt::Display for IllegalTransition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "illegal session transition {:?} -> {:?}",
            self.from, self.to
        )
    }
}

impl std::error::Error for IllegalTransition {}

/// Allowed state-machine edges. `Waiting` deliberately cannot jump straight
/// back to `Acting`: a watcher trigger moves to `Listening` (hands-free) or
/// `Planning` (planner/skill continuation) first.
pub fn transition_allowed(from: &SessionState, to: &SessionState) -> bool {
    use SessionState::*;
    if to.is_terminal() {
        return !from.is_terminal();
    }
    match from {
        Idle => matches!(to, Listening | Planning | Waiting | NeedsInput),
        Listening => matches!(to, Planning | Waiting | NeedsInput | Idle),
        Planning => matches!(
            to,
            Acting | Waiting | NeedsInput | NeedsConfirmation | Paused
        ),
        Acting => matches!(
            to,
            Planning | Waiting | NeedsInput | NeedsConfirmation | Paused
        ),
        Waiting => matches!(
            to,
            Listening | Planning | NeedsInput | NeedsConfirmation | Paused
        ),
        NeedsInput => matches!(to, Listening | Planning | Idle | Paused),
        NeedsConfirmation => matches!(to, Planning | Acting | Idle | Paused),
        Paused => matches!(to, Planning | Listening | NeedsInput | Idle),
        Done(_) | Failed => false,
    }
}

impl TaskSession {
    pub fn new(
        id: impl Into<String>,
        prompt: impl Into<String>,
        skill_id: Option<String>,
        now: u64,
    ) -> Self {
        let prompt = prompt.into();
        let title = prompt.chars().take(80).collect();
        Self {
            id: id.into(),
            title,
            created_at: now,
            updated_at: now,
            state: SessionState::Idle,
            turns: Vec::new(),
            wait: None,
            skill_id,
            outcome: None,
            prompt,
            interaction: InteractionState::default(),
        }
    }

    pub fn transition(&mut self, to: SessionState, now: u64) -> Result<(), IllegalTransition> {
        if !transition_allowed(&self.state, &to) {
            return Err(IllegalTransition {
                from: self.state.clone(),
                to,
            });
        }
        self.state = to;
        self.updated_at = now;
        if !matches!(self.state, SessionState::Waiting) {
            self.wait = None;
        }
        Ok(())
    }

    pub fn add_turn(&mut self, turn: SessionTurn) {
        // Bound per-session evidence so a long-running watcher loop cannot
        // grow history without limit.
        if self.turns.len() >= 400 {
            self.turns.drain(0..50);
        }
        self.updated_at = self.updated_at.max(turn.at_epoch);
        self.turns.push(turn);
    }

    pub fn set_wait(&mut self, wait: Option<WatchSpec>) {
        self.wait = wait;
    }

    pub fn finish(&mut self, outcome: TaskOutcome, now: u64) -> Result<(), IllegalTransition> {
        let next = match outcome.status {
            OutcomeStatus::VerifiedSuccess | OutcomeStatus::Partial => {
                SessionState::Done(outcome.status)
            }
            OutcomeStatus::Cancelled => SessionState::Done(OutcomeStatus::Cancelled),
            OutcomeStatus::Failed => SessionState::Failed,
            OutcomeStatus::NeedsConfirmation => SessionState::NeedsConfirmation,
        };
        self.outcome = Some(outcome);
        self.transition(next, now)
    }

    /// Build a fresh Run again session with the same prompt/skill.
    pub fn run_again(&self, new_id: impl Into<String>, now: u64) -> Self {
        Self::new(new_id, self.prompt.clone(), self.skill_id.clone(), now)
    }

    /// Resume is only allowed on this same instance while active states ask
    /// for input or wait for an event.
    pub fn resume(&mut self, next: SessionState, now: u64) -> Result<(), IllegalTransition> {
        if !self.state.can_resume() {
            return Err(IllegalTransition {
                from: self.state.clone(),
                to: next,
            });
        }
        self.transition(next, now)
    }
}

/// Legacy+rich history record. Fields before `id` are the v1.0.3 schema, so
/// old Settings/History code reading them keeps working. New fields default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistorySession {
    pub at_epoch: u64,
    pub prompt: String,
    pub summary: String,
    pub lines: Vec<String>,
    /// Wall-clock duration of the whole request, when measured.
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<SessionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<SessionTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<WatchSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<TaskOutcome>,
    #[serde(default, skip_serializing_if = "InteractionState::is_default")]
    pub interaction: InteractionState,
}

impl Default for HistorySession {
    fn default() -> Self {
        Self {
            at_epoch: 0,
            prompt: String::new(),
            summary: String::new(),
            lines: Vec::new(),
            elapsed_ms: 0,
            id: String::new(),
            state: None,
            turns: Vec::new(),
            wait: None,
            skill_id: None,
            outcome: None,
            interaction: InteractionState::default(),
        }
    }
}

impl HistorySession {
    pub fn from_task(session: &TaskSession, summary: &str, lines: Vec<String>) -> Self {
        Self {
            at_epoch: session.updated_at,
            prompt: session.prompt.clone(),
            summary: summary.to_owned(),
            lines,
            elapsed_ms: session
                .outcome
                .as_ref()
                .map(|outcome| outcome.duration_ms)
                .unwrap_or(0),
            id: session.id.clone(),
            state: Some(session.state.clone()),
            turns: session.turns.clone(),
            wait: session.wait.clone(),
            skill_id: session.skill_id.clone(),
            outcome: session.outcome.clone(),
            interaction: session.interaction.clone(),
        }
    }

    /// Upgrade an old record (missing new fields) into a TaskSession. Legacy
    /// records have no turns; their summary becomes one assistant turn.
    pub fn to_task_session(&self, index: usize) -> TaskSession {
        let id = if self.id.trim().is_empty() {
            format!("legacy-{}-{index}", self.at_epoch)
        } else {
            self.id.clone()
        };
        let mut turns = self.turns.clone();
        if turns.is_empty() {
            if !self.prompt.is_empty() {
                turns.push(SessionTurn {
                    at_epoch: self.at_epoch,
                    role: "user".to_owned(),
                    text: self.prompt.clone(),
                    ..Default::default()
                });
            }
            if !self.summary.is_empty() {
                turns.push(SessionTurn {
                    at_epoch: self.at_epoch,
                    role: "assistant".to_owned(),
                    text: self.summary.clone(),
                    ..Default::default()
                });
            }
        }
        let state = self
            .state
            .clone()
            .unwrap_or(SessionState::Done(OutcomeStatus::Partial));
        TaskSession {
            id,
            title: self.prompt.chars().take(80).collect(),
            created_at: self.at_epoch,
            updated_at: self.at_epoch,
            state,
            turns,
            wait: self.wait.clone(),
            skill_id: self.skill_id.clone(),
            outcome: self.outcome.clone(),
            prompt: self.prompt.clone(),
            interaction: self.interaction.clone(),
        }
    }

    pub fn task(&self, index: usize) -> TaskSession {
        self.to_task_session(index)
    }

    /// Can Resume from Settings only for active waiting/input sessions.
    pub fn can_resume(&self) -> bool {
        self.state.as_ref().is_some_and(SessionState::can_resume)
    }

    /// Teach from history is enabled only for verified success sessions.
    pub fn can_teach(&self) -> bool {
        self.state.as_ref().is_some_and(SessionState::can_teach)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HistoryFile {
    pub sessions: Vec<HistorySession>,
}

impl HistoryFile {
    /// Return TaskSession views for every record (including legacy entries).
    pub fn task_sessions(&self) -> Vec<TaskSession> {
        self.sessions
            .iter()
            .enumerate()
            .map(|(index, session)| session.to_task_session(index))
            .collect()
    }

    /// Insert or replace a session by id, keeping the newest `HISTORY_LIMIT`.
    pub fn upsert_task(&mut self, session: &TaskSession, summary: &str, lines: Vec<String>) {
        let record = HistorySession::from_task(session, summary, lines);
        if !record.id.is_empty()
            && let Some(index) = self.sessions.iter().position(|item| item.id == record.id)
        {
            self.sessions[index] = record;
        } else {
            self.sessions.push(record);
        }
        if self.sessions.len() > HISTORY_LIMIT {
            let drop = self.sessions.len() - HISTORY_LIMIT;
            self.sessions.drain(0..drop);
        }
    }

    pub fn find_task(&self, id: &str) -> Option<TaskSession> {
        self.sessions
            .iter()
            .enumerate()
            .find(|(_, session)| session.id == id)
            .map(|(index, session)| session.to_task_session(index))
    }

    /// Group sessions by their state label; handy for tests and Settings.
    pub fn state_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for session in self.task_sessions() {
            *counts.entry(session.state.label()).or_insert(0) += 1;
        }
        counts
    }
}

/// Parse a legacy or new history.json. Invalid JSON returns an empty file
/// (the historical behavior), while valid v1.0.3 records upgrade with defaults.
pub fn parse_history(raw: &str) -> HistoryFile {
    serde_json::from_str::<HistoryFile>(raw).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{Evidence, Tier};

    fn outcome(status: OutcomeStatus) -> TaskOutcome {
        TaskOutcome {
            workflow_id: "test".to_owned(),
            status,
            tier: Tier::T2,
            report: "done".to_owned(),
            changes: Vec::new(),
            evidence: vec![Evidence {
                check: "verify".to_owned(),
                ok: status == OutcomeStatus::VerifiedSuccess,
                detail: "checked".to_owned(),
            }],
            duration_ms: 50,
            token_estimate: 0,
            retries: 0,
            fallbacks: 0,
        }
    }

    #[test]
    fn state_machine_allows_expected_edges_and_rejects_waiting_to_acting() {
        use SessionState::*;
        assert!(transition_allowed(&Idle, &Listening));
        assert!(transition_allowed(&Listening, &Planning));
        assert!(transition_allowed(&Planning, &Acting));
        assert!(transition_allowed(&Acting, &Waiting));
        assert!(transition_allowed(&Waiting, &Listening));
        assert!(!transition_allowed(&Waiting, &Acting));
        assert!(!transition_allowed(
            &Done(OutcomeStatus::VerifiedSuccess),
            &Planning
        ));
        assert!(transition_allowed(
            &Waiting,
            &Done(OutcomeStatus::Cancelled)
        ));
        assert!(transition_allowed(&Planning, &Failed));
        assert!(transition_allowed(&Waiting, &Failed));
        assert!(Waiting.can_resume());
        assert!(NeedsInput.can_resume());
        assert!(!Listening.can_resume());
        assert!(Done(OutcomeStatus::VerifiedSuccess).can_teach());
        assert!(!Done(OutcomeStatus::Partial).can_teach());
        assert!(!Failed.can_teach());
    }

    #[test]
    fn task_session_persists_turns_wait_and_outcome_through_transitions() {
        let mut session = TaskSession::new("s1", "play chess", Some("chess-play".to_owned()), 10);
        assert_eq!(session.state, SessionState::Idle);
        let spec = WatchSpec {
            condition: crate::watch::WatchCondition::Timer { ms: 200 },
            timeout_ms: 120_000,
            poll_ms: 200,
        };
        session.transition(SessionState::Listening, 11).unwrap();
        session.transition(SessionState::Planning, 12).unwrap();
        session.transition(SessionState::Waiting, 13).unwrap();
        session.set_wait(Some(spec.clone()));
        session.add_turn(SessionTurn {
            at_epoch: 13,
            role: "event".to_owned(),
            text: "waiting for my turn".to_owned(),
            ..Default::default()
        });
        assert_eq!(session.wait.as_ref(), Some(&spec));
        assert_eq!(session.state.label(), "waiting");

        let err = session.transition(SessionState::Acting, 14).unwrap_err();
        assert_eq!(err.from, SessionState::Waiting);
        // A watcher trigger goes Waiting -> Listening first.
        session.transition(SessionState::Listening, 14).unwrap();
        assert!(session.wait.is_none());
        session.transition(SessionState::Planning, 15).unwrap();
        session.transition(SessionState::Acting, 16).unwrap();
        session
            .finish(outcome(OutcomeStatus::VerifiedSuccess), 20)
            .unwrap();
        assert!(session.state.is_terminal());
        assert!(session.state.can_teach());
        let restored = HistorySession::from_task(&session, "done", vec!["line".to_owned()]);
        let back = restored.to_task_session(0);
        assert_eq!(back.id, "s1");
        assert_eq!(back.skill_id.as_deref(), Some("chess-play"));
        assert_eq!(back.turns.len(), 1);
        assert!(back.state.can_teach());
        let again = session.run_again("s2", 30);
        assert_eq!(again.prompt, "play chess");
        assert_eq!(again.state, SessionState::Idle);
        assert_eq!(again.skill_id.as_deref(), Some("chess-play"));
    }

    #[test]
    fn resume_only_works_for_waiting_or_needs_input_sessions() {
        let mut session = TaskSession::new("s1", "task", None, 1);
        session.transition(SessionState::Listening, 2).unwrap();
        assert!(session.resume(SessionState::Planning, 3).is_err());
        session.transition(SessionState::Waiting, 4).unwrap();
        session.resume(SessionState::Listening, 5).unwrap();
        assert_eq!(session.state, SessionState::Listening);
        session.transition(SessionState::NeedsInput, 6).unwrap();
        session.resume(SessionState::Planning, 7).unwrap();
        assert_eq!(session.state, SessionState::Planning);
        session
            .finish(outcome(OutcomeStatus::VerifiedSuccess), 8)
            .unwrap();
        assert!(session.resume(SessionState::Planning, 9).is_err());
    }

    #[test]
    fn legacy_v103_history_loads_and_upgrades_without_losing_fields() {
        let raw = r#"{
            "sessions": [
                {
                    "at_epoch": 1700000000,
                    "prompt": "open weather",
                    "summary": "Weather opened",
                    "lines": ["YOU: open weather", "TOOL app_launch ok"],
                    "elapsed_ms": 1234
                }
            ]
        }"#;
        let parsed = parse_history(raw);
        assert_eq!(parsed.sessions.len(), 1);
        assert_eq!(parsed.sessions[0].prompt, "open weather");
        assert_eq!(parsed.sessions[0].elapsed_ms, 1234);
        let task = parsed.task_sessions().remove(0);
        assert_eq!(task.id, "legacy-1700000000-0");
        assert_eq!(task.state, SessionState::Done(OutcomeStatus::Partial));
        assert_eq!(task.prompt, "open weather");
        assert_eq!(task.turns.len(), 2);
        assert_eq!(task.turns[1].text, "Weather opened");
        assert!(!parsed.sessions[0].can_resume());
        assert!(!parsed.sessions[0].can_teach());
        // Round-tripping preserves old human-readable summary/lines.
        let serialized = serde_json::to_string(&parsed).unwrap();
        let back: HistoryFile = serde_json::from_str(&serialized).unwrap();
        assert_eq!(back.sessions[0].summary, "Weather opened");
        assert_eq!(back.sessions[0].lines.len(), 2);
    }

    #[test]
    fn upsert_replaces_same_id_and_trims_to_limit() {
        let mut file = HistoryFile::default();
        for i in 0..(HISTORY_LIMIT + 5) {
            let mut session =
                TaskSession::new(format!("s{i}"), format!("task {i}"), None, i as u64);
            file.upsert_task(&session, "summary", vec![]);
            // Unrelated mutation to prove replacement is by id.
            let _ = &mut session;
        }
        assert_eq!(file.sessions.len(), HISTORY_LIMIT);
        assert!(file.find_task("s0").is_none());
        assert!(file.find_task(&format!("s{}", HISTORY_LIMIT + 4)).is_some());
        let mut session = TaskSession::new("new", "task new", None, 50);
        session.transition(SessionState::Waiting, 51).unwrap();
        file.upsert_task(&session, "waiting", vec!["wait".to_owned()]);
        file.upsert_task(&session, "waiting updated", vec!["wait".to_owned()]);
        assert_eq!(
            file.find_task("new").unwrap().wait,
            None,
            "turn/session projection does not invent a wait spec"
        );
        let record = file.sessions.iter().find(|s| s.id == "new").unwrap();
        assert_eq!(record.summary, "waiting updated");
        assert!(record.can_resume());
        assert_eq!(file.state_counts().get("waiting"), Some(&1));
    }

    #[test]
    fn paused_sessions_pause_resume_and_roundtrip() {
        let mut session = TaskSession::new("p1", "long task", None, 1);
        session.transition(SessionState::Planning, 2).unwrap();
        session.transition(SessionState::Paused, 3).unwrap();
        assert_eq!(session.state.label(), "paused");
        assert!(session.state.can_resume());
        session.resume(SessionState::Planning, 4).unwrap();
        assert_eq!(session.state, SessionState::Planning);
        session.transition(SessionState::Paused, 5).unwrap();
        let restored = HistorySession::from_task(&session, "paused", vec!["paused".to_owned()]);
        let back = restored.to_task_session(6);
        assert_eq!(back.state, SessionState::Paused);
        assert!(back.state.can_resume());
    }

    #[test]
    fn finish_needs_confirmation_maps_to_confirmation_state() {
        let mut session = TaskSession::new("s", "delete", None, 1);
        session.transition(SessionState::Planning, 2).unwrap();
        session
            .finish(outcome(OutcomeStatus::NeedsConfirmation), 3)
            .unwrap();
        assert_eq!(session.state, SessionState::NeedsConfirmation);
        assert!(session.state.can_resume());
    }
}
