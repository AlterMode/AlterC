// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optional local decision-helper contract. 2.1.0 ships only the abstaining
//! `NoJudge` implementation: no judge weights or runtime are embedded. A real
//! backend may only be added after the benchmark in `docs/JUDGE_BENCHMARK.md`
//! passes the documented precision/latency/coverage thresholds.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JudgeMode {
    /// Never consult a local judge.
    #[default]
    Off,
    /// Ask a judge for logging/agreement only; never affects execution.
    Shadow,
    /// May answer only allow-listed, non-mutating decision classes.
    Enabled,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JudgeConfig {
    pub mode: JudgeMode,
    /// Optional backend id (empty while only NoJudge exists).
    pub backend: String,
    /// Explicit opt-in download record; no download is started in 2.1.0.
    pub model_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionQuestion {
    /// "Was the goal achieved with the evidence in this state card?"
    Done,
    /// "Did the state change in the intended direction?"
    Progress,
    /// "What should happen next?"
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JudgeInput {
    /// Compact state card only; never a raw AX tree or secrets.
    pub state_card: String,
    pub question: DecisionQuestion,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DecisionAnswer {
    Done { done: bool },
    Progress { choice: ProgressChoice },
    Next { choice: NextChoice },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressChoice {
    Progress,
    NoChange,
    Regressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextChoice {
    ContinuePlan,
    Observe,
    EscalatePlanner,
    AskUser,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JudgeReply {
    pub answer: DecisionAnswer,
    /// 0..=1; low confidence must abstain/fall back to the planner.
    pub confidence: f32,
}

/// A judge never executes tools and never approves destructive/irreversible
/// actions; it only answers a fixed enum question about a short state card.
pub trait DecisionJudge: Send + Sync {
    fn name(&self) -> &'static str;
    fn judge(&self, input: &JudgeInput) -> Result<Option<JudgeReply>, String>;
}

/// Default implementation: abstains for every question. Callers fall back to
/// the planner; no session ever fails because of a missing judge.
pub struct NoJudge;

impl DecisionJudge for NoJudge {
    fn name(&self) -> &'static str {
        "no-judge"
    }

    fn judge(&self, _input: &JudgeInput) -> Result<Option<JudgeReply>, String> {
        Ok(None)
    }
}

/// Shadow logging can record what a judge would say without changing a run.
/// With NoJudge the answer is always None (abstention).
pub fn shadow_note(judge: &dyn DecisionJudge, input: &JudgeInput) -> Option<String> {
    match judge.judge(input) {
        Ok(Some(reply)) => Some(format!(
            "judge={} question={:?} answer={:?} confidence={:.2} mode=shadow",
            judge.name(),
            input.question,
            reply.answer,
            reply.confidence
        )),
        Ok(None) => None,
        Err(err) => {
            eprintln!("local judge unavailable (ignored): {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_off_and_no_judge_abstains() {
        let cfg = JudgeConfig::default();
        assert_eq!(cfg.mode, JudgeMode::Off);
        assert!(cfg.backend.is_empty());
        let judge = NoJudge;
        let input = JudgeInput {
            state_card: "app=Notes title=Notes focused=Save changed=1".to_owned(),
            question: DecisionQuestion::Done,
        };
        assert_eq!(judge.judge(&input), Ok(None));
        assert_eq!(shadow_note(&judge, &input), None);
        let json = serde_json::to_string(&cfg).unwrap();
        let back: JudgeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.mode, JudgeMode::Off);
        // Old config without judge keeps Off.
        assert_eq!(JudgeConfig::default().mode, JudgeMode::Off);
    }
}
