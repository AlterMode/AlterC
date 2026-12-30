// SPDX-License-Identifier: AGPL-3.0-or-later
//! Local learned-recipe compiler. Successful T2 traces can become a pending
//! learned workflow; nothing is enabled or uploaded without explicit user
//! confirmation in Settings → Recipes. Secrets are redacted first.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::policy::{Policy, SideEffect};
use crate::slot::normalize_text;
use crate::workflow::{FailAction, LocalizedText, Predicate, RecipeSource, Step, Workflow};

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

/// Normalize a successful T2 planner trace into deterministic workflow tool
/// names and derive real verifier predicates from the tools that ran.
/// Observation-only tools are dropped; traces with action tools the
/// deterministic Mac backend cannot execute, or without any verifiable final
/// state, return `None` so they are never stored as runnable recipes.
pub fn normalize_t2_trace(steps: &[TraceStep]) -> Option<(Vec<TraceStep>, Vec<Predicate>)> {
    let mut normalized: Vec<TraceStep> = Vec::new();
    let mut verify: Vec<Predicate> = Vec::new();
    let push_verify = |verify: &mut Vec<Predicate>, predicate: Predicate| {
        if !verify.contains(&predicate) {
            verify.push(predicate);
        }
    };
    // Generic postcondition for UI action steps: the target app is frontmost
    // at the end. Only the last frontmost app is kept (multiple apps conflict).
    let push_frontmost = |verify: &mut Vec<Predicate>, app: &str| {
        verify.retain(|predicate| {
            !matches!(
                predicate,
                Predicate::AppFrontmost { .. } | Predicate::DefaultBrowserFrontmost
            )
        });
        verify.push(Predicate::AppFrontmost {
            app: app.to_owned(),
        });
    };
    for step in steps {
        let text_arg = |key: &str| {
            step.args
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        };
        match step.uses.as_str() {
            // Observation-only planner tools are not needed in a deterministic
            // recipe; the workflow verifier checks the resulting state instead.
            "scan_window" | "ax_windows" | "list_recipes" => {}
            "set_appearance" | "native.set_appearance" => {
                let mode = text_arg("mode")?.to_lowercase();
                if mode != "dark" && mode != "light" {
                    return None;
                }
                normalized.push(TraceStep {
                    uses: "native.set_appearance".to_owned(),
                    args: BTreeMap::from([("mode".to_owned(), Value::String(mode.clone()))]),
                });
                verify.retain(|predicate| {
                    !matches!(predicate, Predicate::SettingEquals { key, .. } if key == "appearance")
                });
                push_verify(
                    &mut verify,
                    Predicate::SettingEquals {
                        key: "appearance".to_owned(),
                        value: mode,
                    },
                );
            }
            "open_settings" | "native.open_settings" => {
                let pane = text_arg("pane")
                    .unwrap_or_else(|| "appearance".to_owned())
                    .to_lowercase();
                normalized.push(TraceStep {
                    uses: "native.open_settings".to_owned(),
                    args: BTreeMap::from([("pane".to_owned(), Value::String(pane))]),
                });
                push_verify(
                    &mut verify,
                    Predicate::AppRunning {
                        bundle_id: "com.apple.systempreferences".to_owned(),
                    },
                );
            }
            "click_text" | "native.click_text" => {
                let target = text_arg("text")?;
                let app = text_arg("app")?;
                let mut args = BTreeMap::new();
                args.insert("app".to_owned(), Value::String(app.clone()));
                args.insert("text".to_owned(), Value::String(target));
                if step.args.get("exact").and_then(Value::as_bool) == Some(true) {
                    args.insert("exact".to_owned(), Value::Bool(true));
                }
                normalized.push(TraceStep {
                    uses: "native.click_text".to_owned(),
                    args,
                });
                push_frontmost(&mut verify, &app);
            }
            "wait_text" | "native.wait_text" => {
                let expected = text_arg("text")?;
                let app = text_arg("app")?;
                let mut args = BTreeMap::new();
                args.insert("app".to_owned(), Value::String(app.clone()));
                args.insert("text".to_owned(), Value::String(expected.clone()));
                if let Some(timeout) = step.args.get("timeout").and_then(Value::as_f64) {
                    args.insert("timeout".to_owned(), serde_json::json!(timeout));
                }
                normalized.push(TraceStep {
                    uses: "native.wait_text".to_owned(),
                    args,
                });
                push_verify(
                    &mut verify,
                    Predicate::TextPresent {
                        text: expected,
                        app: Some(app),
                    },
                );
            }
            "type_text" | "native.type_text" => {
                let text = text_arg("text")?;
                let app = text_arg("app")?;
                let mut args = BTreeMap::new();
                args.insert("app".to_owned(), Value::String(app.clone()));
                args.insert("text".to_owned(), Value::String(text));
                if step.args.get("unicode").and_then(Value::as_bool) == Some(true) {
                    args.insert("unicode".to_owned(), Value::Bool(true));
                }
                normalized.push(TraceStep {
                    uses: "native.type_text".to_owned(),
                    args,
                });
                push_frontmost(&mut verify, &app);
            }
            "press_key" | "native.press_key" => {
                let key = text_arg("key")?;
                let app = text_arg("app")?;
                let mut args = BTreeMap::new();
                args.insert("app".to_owned(), Value::String(app.clone()));
                args.insert("key".to_owned(), Value::String(key));
                normalized.push(TraceStep {
                    uses: "native.press_key".to_owned(),
                    args,
                });
                push_frontmost(&mut verify, &app);
            }
            "open_url" | "native.open_url" => {
                let url = text_arg("url")?;
                if url.starts_with("x-apple.systempreferences:") {
                    normalized.push(TraceStep {
                        uses: "native.open_url".to_owned(),
                        args: BTreeMap::from([("url".to_owned(), Value::String(url))]),
                    });
                    push_verify(
                        &mut verify,
                        Predicate::AppRunning {
                            bundle_id: "com.apple.systempreferences".to_owned(),
                        },
                    );
                } else {
                    let target = crate::normalize_open_target(&url)?;
                    normalized.push(TraceStep {
                        uses: "native.open_url".to_owned(),
                        args: BTreeMap::from([("url".to_owned(), Value::String(target))]),
                    });
                    // Opening a URL hands focus to the default browser.
                    verify.retain(|predicate| {
                        !matches!(
                            predicate,
                            Predicate::AppFrontmost { .. } | Predicate::DefaultBrowserFrontmost
                        )
                    });
                    push_verify(&mut verify, Predicate::DefaultBrowserFrontmost);
                }
            }
            "app_launch" | "native.app_launch" => {
                let path = text_arg("path")?;
                let path_ref = std::path::Path::new(&path);
                if path_ref
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("app"))
                    != Some(true)
                {
                    return None;
                }
                let app = path_ref
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::trim)
                    .filter(|stem| !stem.is_empty())?
                    .to_owned();
                normalized.push(TraceStep {
                    uses: "native.open_app".to_owned(),
                    args: BTreeMap::from([("app".to_owned(), Value::String(app.clone()))]),
                });
                normalized.push(TraceStep {
                    uses: "native.wait_frontmost".to_owned(),
                    args: BTreeMap::from([
                        ("app".to_owned(), Value::String(app.clone())),
                        ("timeout_ms".to_owned(), serde_json::json!(4000)),
                    ]),
                });
                push_frontmost(&mut verify, &app);
            }
            "open_app" | "native.open_app" => {
                let app = text_arg("app")?;
                normalized.push(TraceStep {
                    uses: "native.open_app".to_owned(),
                    args: BTreeMap::from([("app".to_owned(), Value::String(app.clone()))]),
                });
                normalized.push(TraceStep {
                    uses: "native.wait_frontmost".to_owned(),
                    args: BTreeMap::from([
                        ("app".to_owned(), Value::String(app.clone())),
                        ("timeout_ms".to_owned(), serde_json::json!(4000)),
                    ]),
                });
                push_frontmost(&mut verify, &app);
            }
            // Unknown planner tools have no deterministic Mac workflow backend
            // and skip the trace instead of saving a broken recipe.
            _ => return None,
        }
    }
    if normalized.is_empty() || verify.is_empty() {
        return None;
    }
    Some((normalized, verify))
}

/// Export a user/learned workflow as pretty JSON with secret-like arguments
/// redacted. Built-in and Docs Pack workflows are not exportable.
pub fn export_workflow_json(workflow: &Workflow) -> Result<String, String> {
    if !matches!(workflow.source, RecipeSource::User | RecipeSource::Learned) {
        return Err("only user or learned workflows can be exported".to_owned());
    }
    workflow.validate().map_err(|errors| errors.join("; "))?;
    let mut copy = workflow.clone();
    for step in &mut copy.steps {
        step.args = redact_args(&step.args);
        for action in &mut step.on_fail {
            if let FailAction::Fallback { args, .. } = action {
                *args = redact_args(args);
            }
        }
    }
    serde_json::to_string_pretty(&copy).map_err(|err| err.to_string())
}

/// Import a workflow JSON document. Imported recipes are always disabled,
/// converted to `Learned`, and gated behind explicit confirmation in
/// Settings → Recipes; built-in/Docs Pack sources and unverifiable workflows
/// are rejected.
pub fn import_workflow_json(raw: &str) -> Result<Workflow, String> {
    let mut workflow: Workflow =
        serde_json::from_str(raw).map_err(|err| format!("invalid workflow JSON: {err}"))?;
    if matches!(
        workflow.source,
        RecipeSource::Builtin | RecipeSource::DocsPack
    ) {
        return Err("built-in and Docs Pack workflows cannot be imported".to_owned());
    }
    workflow.source = RecipeSource::Learned;
    workflow.enabled = false;
    workflow.policy.requires_confirmation = true;
    workflow.status = Some("pending-confirmation".to_owned());
    workflow.verified_on = None;
    workflow.validate().map_err(|errors| errors.join("; "))?;
    Ok(workflow)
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

    #[test]
    fn normalizes_non_appearance_t2_traces_and_derives_verifiers() {
        use serde_json::json;
        let trace = SuccessfulTrace {
            prompt: "open battery pane".into(),
            steps: vec![
                TraceStep {
                    uses: "scan_window".into(),
                    args: BTreeMap::from([("app".into(), json!("System Settings"))]),
                },
                TraceStep {
                    uses: "open_settings".into(),
                    args: BTreeMap::from([("pane".into(), json!("appearance"))]),
                },
                TraceStep {
                    uses: "click_text".into(),
                    args: BTreeMap::from([
                        ("app".into(), json!("System Settings")),
                        ("text".into(), json!("Battery")),
                        ("exact".into(), json!(true)),
                    ]),
                },
                TraceStep {
                    uses: "wait_text".into(),
                    args: BTreeMap::from([
                        ("app".into(), json!("System Settings")),
                        ("text".into(), json!("Low Power Mode")),
                        ("timeout".into(), json!(4)),
                    ]),
                },
            ],
            verify: Vec::new(),
            summary: "done".into(),
        };
        let (steps, verify) = normalize_t2_trace(&trace.steps).unwrap();
        let names: Vec<&str> = steps.iter().map(|step| step.uses.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "native.open_settings",
                "native.click_text",
                "native.wait_text"
            ]
        );
        assert_eq!(steps[1].args.get("exact"), Some(&json!(true)));
        assert!(verify.contains(&Predicate::AppRunning {
            bundle_id: "com.apple.systempreferences".into()
        }));
        assert!(verify.contains(&Predicate::TextPresent {
            text: "Low Power Mode".into(),
            app: Some("System Settings".into())
        }));
        let compiled = compile_learned(
            &SuccessfulTrace {
                steps,
                verify,
                ..trace.clone()
            },
            9,
        )
        .unwrap();
        compiled.validate().unwrap();
        assert_eq!(compiled.source, RecipeSource::Learned);
        assert!(!compiled.enabled && compiled.policy.requires_confirmation);
        assert!(
            compiled
                .policy
                .tools
                .contains(&"native.click_text".to_owned())
        );
        assert_eq!(compiled.policy.side_effect, SideEffect::Ui);
    }

    #[test]
    fn normalize_t2_trace_handles_appearance_and_rejects_unrunnable_traces() {
        use serde_json::json;
        // Two appearance changes: only the final mode is verified.
        let steps = vec![
            TraceStep {
                uses: "set_appearance".into(),
                args: BTreeMap::from([("mode".into(), json!("light"))]),
            },
            TraceStep {
                uses: "set_appearance".into(),
                args: BTreeMap::from([("mode".into(), json!("dark"))]),
            },
        ];
        let (normalized, verify) = normalize_t2_trace(&steps).unwrap();
        assert_eq!(normalized.len(), 2);
        assert_eq!(normalized[0].uses, "native.set_appearance");
        let appearance: Vec<&Predicate> = verify
            .iter()
            .filter(|p| matches!(p, Predicate::SettingEquals { key, .. } if key == "appearance"))
            .collect();
        assert_eq!(appearance.len(), 1);
        assert!(matches!(appearance[0], Predicate::SettingEquals { value, .. } if value == "dark"));
        // Action tools outside the deterministic backend skip the trace.
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "type_text".into(),
                args: BTreeMap::from([("text".into(), json!("hello"))])
            }])
            .is_none()
        );
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "scan_window".into(),
                args: BTreeMap::new()
            }])
            .is_none()
        );
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "set_appearance".into(),
                args: BTreeMap::from([("mode".into(), json!("blue"))])
            }])
            .is_none()
        );
    }

    #[test]
    fn export_redacts_secrets_and_import_forces_pending_learned() {
        let mut wf = compile_learned(&trace(), 5).unwrap();
        wf.steps[0]
            .args
            .insert("mode".into(), serde_json::json!("dark"));
        wf.status = Some("confirmed".into());
        wf.enabled = true;
        wf.policy.requires_confirmation = false;
        let exported = export_workflow_json(&wf).unwrap();
        assert!(!exported.contains("super-secret"));
        assert!(exported.contains("[redacted]"));
        let imported = import_workflow_json(&exported).unwrap();
        assert_eq!(imported.source, RecipeSource::Learned);
        assert!(!imported.enabled);
        assert!(imported.policy.requires_confirmation);
        assert_eq!(imported.status.as_deref(), Some("pending-confirmation"));
        imported.validate().unwrap();
        // Built-in / Docs Pack sources cannot be imported, and invalid IR fails.
        let mut builtin = wf.clone();
        builtin.source = RecipeSource::Builtin;
        let raw = serde_json::to_string(&builtin).unwrap();
        assert!(import_workflow_json(&raw).is_err());
        let mut docs = wf.clone();
        docs.source = RecipeSource::DocsPack;
        docs.status = Some("verified".into());
        docs.verified_on = Some("2026-12-30".into());
        assert!(import_workflow_json(&serde_json::to_string(&docs).unwrap()).is_err());
        assert!(import_workflow_json("{not json").is_err());
        let mut bad = wf.clone();
        bad.steps.clear();
        assert!(import_workflow_json(&serde_json::to_string(&bad).unwrap()).is_err());
    }

    #[test]
    fn generic_verifiers_for_click_only_type_and_press_traces() {
        use serde_json::json;
        // click-only trace: generic AppFrontmost verifier, no wait_text needed.
        let click = vec![TraceStep {
            uses: "click_text".into(),
            args: BTreeMap::from([
                ("app".into(), json!("System Settings")),
                ("text".into(), json!("Battery")),
                ("exact".into(), json!(true)),
            ]),
        }];
        let (steps, verify) = normalize_t2_trace(&click).unwrap();
        assert_eq!(steps[0].uses, "native.click_text");
        assert!(verify.contains(&Predicate::AppFrontmost {
            app: "System Settings".into()
        }));
        let compiled = compile_learned(
            &SuccessfulTrace {
                prompt: "click battery".into(),
                steps,
                verify,
                summary: "done".into(),
            },
            21,
        )
        .unwrap();
        compiled.validate().unwrap();
        assert_eq!(compiled.policy.side_effect, SideEffect::Ui);
        // type_text trace: native.type_text + target app frontmost verifier.
        let typing = vec![TraceStep {
            uses: "type_text".into(),
            args: BTreeMap::from([
                ("app".into(), json!("TextEdit")),
                ("text".into(), json!("Hello")),
            ]),
        }];
        let (steps, verify) = normalize_t2_trace(&typing).unwrap();
        assert_eq!(steps[0].uses, "native.type_text");
        assert_eq!(steps[0].args.get("text"), Some(&json!("Hello")));
        assert!(verify.contains(&Predicate::AppFrontmost {
            app: "TextEdit".into()
        }));
        // press_key trace: native.press_key + target app frontmost verifier.
        let pressing = vec![TraceStep {
            uses: "press_key".into(),
            args: BTreeMap::from([
                ("app".into(), json!("TextEdit")),
                ("key".into(), json!("cmd+s")),
            ]),
        }];
        let (steps, verify) = normalize_t2_trace(&pressing).unwrap();
        assert_eq!(steps[0].uses, "native.press_key");
        assert!(verify.contains(&Predicate::AppFrontmost {
            app: "TextEdit".into()
        }));
        // Only the last action app is kept when actions target multiple apps.
        let both = vec![
            TraceStep {
                uses: "click_text".into(),
                args: BTreeMap::from([
                    ("app".into(), json!("System Settings")),
                    ("text".into(), json!("Search")),
                ]),
            },
            TraceStep {
                uses: "type_text".into(),
                args: BTreeMap::from([
                    ("app".into(), json!("TextEdit")),
                    ("text".into(), json!("Hello")),
                ]),
            },
        ];
        let (_, verify) = normalize_t2_trace(&both).unwrap();
        let frontmost: Vec<_> = verify
            .iter()
            .filter(|p| matches!(p, Predicate::AppFrontmost { .. }))
            .collect();
        assert_eq!(frontmost.len(), 1);
        assert!(matches!(frontmost[0], Predicate::AppFrontmost { app } if app == "TextEdit"));
        // Without an app a trace cannot be replayed deterministically and is skipped.
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "type_text".into(),
                args: BTreeMap::from([("text".into(), json!("Hello"))]),
            }])
            .is_none()
        );
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "click_text".into(),
                args: BTreeMap::from([("text".into(), json!("OK"))]),
            }])
            .is_none()
        );
    }

    #[test]
    fn generic_verifiers_for_open_url_and_app_launch_traces() {
        use serde_json::json;
        // https URL: native.open_url + default browser frontmost verifier.
        let urls = vec![TraceStep {
            uses: "open_url".into(),
            args: BTreeMap::from([("url".into(), json!("https://example.com/docs"))]),
        }];
        let (steps, verify) = normalize_t2_trace(&urls).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].uses, "native.open_url");
        assert_eq!(
            steps[0].args.get("url"),
            Some(&json!("https://example.com/docs"))
        );
        assert_eq!(verify, vec![Predicate::DefaultBrowserFrontmost]);
        let compiled = compile_learned(
            &SuccessfulTrace {
                prompt: "open docs".into(),
                steps,
                verify,
                summary: "done".into(),
            },
            31,
        )
        .unwrap();
        compiled.validate().unwrap();
        // A bare domain is normalized to https; invalid URLs skip.
        let (steps, _) = normalize_t2_trace(&[TraceStep {
            uses: "open_url".into(),
            args: BTreeMap::from([("url".into(), json!("example.com"))]),
        }])
        .unwrap();
        assert_eq!(
            steps[0].args.get("url"),
            Some(&json!("https://example.com"))
        );
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "open_url".into(),
                args: BTreeMap::from([("url".into(), json!("file:///etc/passwd"))]),
            }])
            .is_none()
        );
        // x-apple settings URL verifies that System Settings is running.
        let (steps, verify) = normalize_t2_trace(&[TraceStep {
            uses: "open_url".into(),
            args: BTreeMap::from([(
                "url".into(),
                json!("x-apple.systempreferences:com.apple.preference.security?Privacy"),
            )]),
        }])
        .unwrap();
        assert_eq!(steps[0].uses, "native.open_url");
        assert!(verify.contains(&Predicate::AppRunning {
            bundle_id: "com.apple.systempreferences".into()
        }));
        // app_launch with a .app path maps to open_app + wait_frontmost + AppFrontmost.
        let launch = vec![TraceStep {
            uses: "app_launch".into(),
            args: BTreeMap::from([("path".into(), json!("/System/Applications/Calculator.app"))]),
        }];
        let (steps, verify) = normalize_t2_trace(&launch).unwrap();
        let uses: Vec<&str> = steps.iter().map(|step| step.uses.as_str()).collect();
        assert_eq!(uses, vec!["native.open_app", "native.wait_frontmost"]);
        assert_eq!(steps[0].args.get("app"), Some(&json!("Calculator")));
        assert_eq!(
            verify,
            vec![Predicate::AppFrontmost {
                app: "Calculator".into()
            }]
        );
        // Non-.app paths do not compile.
        assert!(
            normalize_t2_trace(&[TraceStep {
                uses: "app_launch".into(),
                args: BTreeMap::from([("path".into(), json!("/usr/bin/true"))]),
            }])
            .is_none()
        );
        // Sequence app_launch -> open_url ends focused in the browser.
        let mut sequence = launch.clone();
        sequence.push(TraceStep {
            uses: "open_url".into(),
            args: BTreeMap::from([("url".into(), json!("https://example.com"))]),
        });
        let (_, verify) = normalize_t2_trace(&sequence).unwrap();
        assert!(verify.contains(&Predicate::DefaultBrowserFrontmost));
        assert!(
            !verify
                .iter()
                .any(|p| matches!(p, Predicate::AppFrontmost { .. }))
        );
        // Sequence open_url -> app_launch ends focused in the launched app.
        let mut reverse = vec![TraceStep {
            uses: "open_url".into(),
            args: BTreeMap::from([("url".into(), json!("https://example.com"))]),
        }];
        reverse.push(launch[0].clone());
        let (_, verify) = normalize_t2_trace(&reverse).unwrap();
        assert!(verify.contains(&Predicate::AppFrontmost {
            app: "Calculator".into()
        }));
        assert!(!verify.contains(&Predicate::DefaultBrowserFrontmost));
    }
}
