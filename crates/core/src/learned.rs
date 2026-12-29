//! Local learned-recipe compiler. Successful T2 traces can become a pending
//! learned workflow; nothing is enabled or uploaded without explicit user
//! confirmation in Settings → Recipes. Secrets are redacted first.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::policy::{Policy, SideEffect};
use crate::slot::normalize_text;
use crate::workflow::{LocalizedText, Predicate, RecipeSource, Step, Workflow};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceStep {
    pub uses: String,
    #[serde(default)]
    pub args: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuccessfulTrace {
    pub prompt: String,
    pub steps: Vec<TraceStep>,
    #[serde(default)]
    pub verify: Vec<Predicate>,
    #[serde(default)]
    pub summary: String,
}

fn is_secret_key(key: &str) -> bool {
    let k = key.to_lowercase();
    [
        "token",
        "key",
        "secret",
        "password",
        "passwd",
        "authorization",
        "cookie",
        "credential",
    ]
    .iter()
    .any(|needle| k.contains(needle))
}

pub fn redact_args(args: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    args.iter()
        .map(|(key, value)| {
            if is_secret_key(key) {
                (key.clone(), Value::String("[redacted]".to_owned()))
            } else {
                (key.clone(), value.clone())
            }
        })
        .collect()
}

fn slug(text: &str) -> String {
    let raw = normalize_text(text);
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "learned-task".to_owned()
    } else {
        trimmed.chars().take(40).collect()
    }
}

/// Compile a trace into a disabled, confirmation-gated learned workflow.
pub fn compile_learned(trace: &SuccessfulTrace, ordinal: usize) -> Result<Workflow, String> {
    let prompt = trace.prompt.trim();
    if prompt.is_empty() {
        return Err("cannot learn from an empty prompt".to_owned());
    }
    if trace.steps.is_empty() {
        return Err("cannot learn a workflow without successful tool steps".to_owned());
    }
    let mut steps = Vec::new();
    let mut tools = Vec::new();
    for (index, step) in trace.steps.iter().enumerate() {
        if step.uses.trim().is_empty()
            || step.uses.starts_with("shell.")
            || step.uses == "run_shell"
        {
            return Err(format!(
                "tool `{}` is not allowed in a learned workflow",
                step.uses
            ));
        }
        if !tools.contains(&step.uses) {
            tools.push(step.uses.clone());
        }
        steps.push(Step {
            id: format!("step-{}", index + 1),
            uses: step.uses.clone(),
            args: redact_args(&step.args),
            expect: Vec::new(),
            on_fail: Vec::new(),
            parallel: false,
        });
    }
    // Learned workflows need real verification; a trace without a verifier is
    // never promoted to an executable workflow.
    if trace.verify.is_empty() {
        return Err("cannot learn a workflow without a verifier predicate".to_owned());
    }
    let side_effect = if tools
        .iter()
        .any(|t| t.starts_with("native.set_") || t == "set_appearance")
    {
        SideEffect::System
    } else {
        SideEffect::Ui
    };
    let id = format!("learned-{}-{ordinal}", slug(prompt));
    let trigger = normalize_text(prompt);
    Ok(Workflow {
        schema: 1,
        id,
        source: RecipeSource::Learned,
        triggers: vec![trigger],
        params: BTreeMap::new(),
        preconditions: vec![Predicate::Always],
        steps,
        verify: trace.verify.clone(),
        policy: Policy {
            side_effect,
            permissions: Vec::new(),
            timeout_ms: 30_000,
            max_retries: 0,
            idempotent: false,
            snapshot: side_effect == SideEffect::System,
            tools,
            requires_confirmation: true,
        },
        report: LocalizedText {
            en: "Learned workflow completed and was verified.".to_owned(),
            fa: "گردش‌کار یادگرفته اجرا و بررسی شد.".to_owned(),
            ar: "تم تشغيل المسار المتعلَّم والتحقق منه.".to_owned(),
            zh: "已运行并验证学到的流程。".to_owned(),
        },
        source_url: None,
        verified_on: None,
        status: Some("pending-confirmation".to_owned()),
        enabled: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::Predicate;
    use serde_json::json;

    fn trace() -> SuccessfulTrace {
        SuccessfulTrace {
            prompt: "set appearance to dark".into(),
            steps: vec![TraceStep {
                uses: "native.set_appearance".into(),
                args: [
                    ("mode".to_owned(), json!("dark")),
                    ("api_token".to_owned(), json!("super-secret")),
                ]
                .into_iter()
                .collect(),
            }],
            verify: vec![Predicate::SettingEquals {
                key: "appearance".into(),
                value: "dark".into(),
            }],
            summary: "done".into(),
        }
    }

    #[test]
    fn compiles_pending_confirmation_workflow_and_redacts_secrets() {
        let wf = compile_learned(&trace(), 1).unwrap();
        wf.validate().unwrap();
        assert_eq!(wf.source, RecipeSource::Learned);
        assert!(!wf.enabled);
        assert!(wf.policy.requires_confirmation);
        assert!(wf.status.as_deref().unwrap().contains("pending"));
        assert_eq!(wf.steps[0].args["api_token"], json!("[redacted]"));
        assert_eq!(wf.steps[0].args["mode"], json!("dark"));
        assert_eq!(wf.triggers, vec!["set appearance to dark"]);
        let raw = serde_json::to_string(&wf).unwrap();
        assert!(!raw.contains("super-secret"));
        assert!(raw.contains("[redacted]"));
    }

    #[test]
    fn refuses_disallowed_or_unverifiable_traces() {
        let mut bad = trace();
        bad.steps[0].uses = "shell.rm".into();
        assert!(compile_learned(&bad, 2).is_err());
        let mut no_verify = trace();
        no_verify.verify.clear();
        assert!(compile_learned(&no_verify, 3).is_err());
        let mut empty = trace();
        empty.prompt = "  ".into();
        assert!(compile_learned(&empty, 4).is_err());
    }
}
