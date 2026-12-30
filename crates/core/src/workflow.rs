// SPDX-License-Identifier: AGPL-3.0-or-later
//! Workflow IR: a deterministic, serializable contract between input/resolution
//! and execution. Steps and predicates are enums, never free-form strings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::policy::{Policy, SideEffect};
use crate::slot::normalize_text;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeSource {
    Builtin,
    User,
    Learned,
    DocsPack,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamKind {
    String,
    Number,
    Bool,
    Enum { values: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamSpec {
    #[serde(flatten)]
    pub kind: ParamKind,
    pub from: Option<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedText {
    pub en: String,
    pub fa: String,
    pub ar: String,
    pub zh: String,
}

impl LocalizedText {
    pub fn get(&self, lang: &str) -> &str {
        match lang {
            "fa" => &self.fa,
            "ar" => &self.ar,
            "zh" => &self.zh,
            _ => &self.en,
        }
    }
}

/// Explicit, serializable verifier/precondition predicates. No free strings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "predicate", rename_all = "snake_case")]
pub enum Predicate {
    AppExists {
        bundle_id: String,
    },
    AppRunning {
        bundle_id: String,
    },
    AppFrontmost {
        app: String,
    },
    WindowTitleContains {
        text: String,
        #[serde(default)]
        app: Option<String>,
    },
    TextPresent {
        text: String,
        #[serde(default)]
        app: Option<String>,
    },
    SettingEquals {
        key: String,
        value: String,
    },
    DefaultBrowserFrontmost,
    FileExists {
        path: String,
    },
    ShortcutResult {
        name: String,
        value: String,
    },
    ToolInstalled {
        name: String,
    },
    Always,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepFailureKind {
    Retry,
    Relocalize,
    Escalate,
    Abort,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FailAction {
    Retry {
        max: u8,
    },
    Relocalize,
    Fallback {
        uses: String,
        args: BTreeMap<String, Value>,
    },
    Escalate,
    Abort,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub uses: String,
    #[serde(default)]
    pub args: BTreeMap<String, Value>,
    #[serde(default)]
    pub expect: Vec<Predicate>,
    #[serde(default)]
    pub on_fail: Vec<FailAction>,
    /// Read-only steps marked parallel can run in one batch when consecutive.
    #[serde(default)]
    pub parallel: bool,
}

impl Step {
    pub fn with_arg(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.args.insert(key.to_owned(), value.into());
        self
    }

    pub fn expect(mut self, predicate: Predicate) -> Self {
        self.expect.push(predicate);
        self
    }

    pub fn on_fail(mut self, action: FailAction) -> Self {
        self.on_fail.push(action);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    pub schema: u32,
    pub id: String,
    pub source: RecipeSource,
    pub triggers: Vec<String>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamSpec>,
    #[serde(default)]
    pub preconditions: Vec<Predicate>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub verify: Vec<Predicate>,
    pub policy: Policy,
    pub report: LocalizedText,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub verified_on: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub enabled: bool,
}

impl Workflow {
    /// Validate structural rules; returns all problems instead of just the first.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.schema != SCHEMA_VERSION {
            errors.push(format!(
                "unsupported schema {} (expected {SCHEMA_VERSION})",
                self.schema
            ));
        }
        if self.id.trim().is_empty() {
            errors.push("id is empty".to_owned());
        }
        if normalize_text(&self.id).contains(' ') {
            errors.push("id must not contain spaces".to_owned());
        }
        if self.triggers.is_empty() {
            errors.push("triggers is empty".to_owned());
        }
        if self.steps.is_empty() {
            errors.push("steps is empty".to_owned());
        }
        if self.verify.is_empty() {
            errors.push("verify is empty (no unverified success)".to_owned());
        }
        if self.policy.tools.is_empty() {
            errors.push("policy.tools allow-list is empty".to_owned());
        }
        if self.policy.timeout_ms < 100 || self.policy.timeout_ms > 120_000 {
            errors.push("policy.timeout_ms out of range (100..120000)".to_owned());
        }
        if self.policy.max_retries > 5 {
            errors.push("policy.max_retries too large (>5)".to_owned());
        }
        if self.policy.side_effect == SideEffect::Destructive && !self.policy.requires_confirmation
        {
            errors.push("destructive workflow must require confirmation".to_owned());
        }
        // Curated Docs Pack tasks only become runnable without a per-run
        // confirmation when they are marked verified with a verification date.
        let verified_docs_pack = self.source == RecipeSource::DocsPack
            && self.status.as_deref() == Some("verified")
            && self.verified_on.is_some();
        if matches!(self.source, RecipeSource::Learned | RecipeSource::DocsPack)
            && self.policy.side_effect != SideEffect::ReadOnly
            && !self.policy.requires_confirmation
            && self.status.as_deref() != Some("confirmed")
            && !verified_docs_pack
        {
            errors.push(
                "learned/docs_pack workflow with side effects must require confirmation".to_owned(),
            );
        }
        let mut ids = std::collections::BTreeSet::new();
        for step in &self.steps {
            if step.id.trim().is_empty() || !ids.insert(step.id.clone()) {
                errors.push(format!("duplicate or empty step id `{}`", step.id));
            }
            if step.uses.trim().is_empty() {
                errors.push(format!("step `{}` has empty uses", step.id));
            }
            if !self.policy.tools.iter().any(|tool| tool == &step.uses) {
                errors.push(format!(
                    "step `{}` uses `{}` not in policy.tools",
                    step.id, step.uses
                ));
            }
            for action in &step.on_fail {
                if let FailAction::Fallback { uses, .. } = action {
                    if !self.policy.tools.iter().any(|tool| tool == uses) {
                        errors.push(format!(
                            "fallback `{uses}` in step `{}` not in policy.tools",
                            step.id
                        ));
                    }
                }
            }
        }
        for spec in self.params.values() {
            if let ParamKind::Enum { values } = &spec.kind {
                if values.is_empty() {
                    errors.push("enum param has no values".to_owned());
                }
            }
        }
        if !self.enabled && self.source != RecipeSource::Builtin {
            // Disabled user workflows are valid; they are just not runnable.
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Edit triggers with validation; nothing is mutated when invalid.
    pub fn replace_triggers(&mut self, triggers: Vec<String>) -> Result<(), Vec<String>> {
        let cleaned: Vec<String> = triggers
            .into_iter()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        if cleaned.is_empty() {
            return Err(vec!["triggers is empty".to_owned()]);
        }
        let old = std::mem::replace(&mut self.triggers, cleaned);
        match self.validate() {
            Ok(()) => Ok(()),
            Err(errors) => {
                self.triggers = old;
                Err(errors)
            }
        }
    }

    /// Edit parameters with validation; rollback when invalid.
    pub fn replace_params(
        &mut self,
        params: BTreeMap<String, ParamSpec>,
    ) -> Result<(), Vec<String>> {
        let old = std::mem::replace(&mut self.params, params);
        match self.validate() {
            Ok(()) => Ok(()),
            Err(errors) => {
                self.params = old;
                Err(errors)
            }
        }
    }

    /// Copy authorized for one explicit run from the dock confirmation panel.
    /// Clears `requires_confirmation` on the copy only; registry/disk are not
    /// modified, so the next prompt still asks unless confirmed in Settings.
    pub fn authorize_once(&self) -> Self {
        let mut copy = self.clone();
        copy.policy.requires_confirmation = false;
        // One-run confirmation marks the in-memory copy as confirmed so IR
        // validation accepts a learned recipe with side effects; registry/disk
        // are untouched and the next prompt asks again.
        copy.status = Some("confirmed".to_owned());
        copy
    }

    pub fn allows(&self, uses: &str) -> bool {
        self.policy.tools.iter().any(|tool| tool == uses)
    }

    /// Resolve parameters from a request. Missing optional params use defaults
    /// (only string defaults exist in v1); missing required ones are errors.
    pub fn resolve_params(
        &self,
        supplied: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut resolved = BTreeMap::new();
        for (name, spec) in &self.params {
            let value = supplied.get(name).cloned();
            let Some(value) = value else {
                if spec.required {
                    return Err(format!("missing parameter `{name}`"));
                }
                continue;
            };
            match &spec.kind {
                ParamKind::Enum { values }
                    if !values.iter().any(|v| v.eq_ignore_ascii_case(&value)) =>
                {
                    return Err(format!("parameter `{name}` must be one of {values:?}"));
                }
                ParamKind::Number if value.parse::<f64>().is_err() => {
                    return Err(format!("parameter `{name}` must be a number"));
                }
                _ => {}
            }
            resolved.insert(name.clone(), value);
        }
        Ok(resolved)
    }
}

pub fn render_template(template: &str, params: &BTreeMap<String, String>) -> String {
    let mut out = template.to_owned();
    for (key, value) in params {
        out = out.replace(&format!("{{{{params.{key}}}}}"), value);
    }
    out
}

pub fn render_args(
    args: &BTreeMap<String, Value>,
    params: &BTreeMap<String, String>,
) -> BTreeMap<String, Value> {
    args.iter()
        .map(|(key, value)| {
            let rendered = match value {
                Value::String(text) => Value::String(render_template(text, params)),
                other => other.clone(),
            };
            (key.clone(), rendered)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::SideEffect;

    fn base() -> Workflow {
        serde_json::from_str(r#"{
          "schema": 1, "id": "set-dark", "source": "builtin", "enabled": true,
          "triggers": ["dark mode"],
          "params": {"mode": {"type": "enum", "values": ["dark"], "from": "slot", "required": true}},
          "steps": [{"id": "apply", "uses": "native.set_appearance", "args": {"mode": "{{params.mode}}"},
                     "expect": [{"predicate": "setting_equals", "key": "appearance", "value": "dark"}]}],
          "verify": [{"predicate": "setting_equals", "key": "appearance", "value": "dark"}],
          "policy": {"side_effect": "system", "tools": ["native.set_appearance"]},
          "report": {"en": "Dark on", "fa": "تیره", "ar": "داكن", "zh": "深色"}
        }"#).expect("workflow parses")
    }

    #[test]
    fn parses_ir_with_enum_predicate_and_params() {
        let wf = base();
        wf.validate().unwrap();
        assert!(wf.allows("native.set_appearance"));
        let mut supplied = BTreeMap::new();
        supplied.insert("mode".to_owned(), "dark".to_owned());
        let params = wf.resolve_params(&supplied).unwrap();
        assert_eq!(
            render_template(&wf.steps[0].args["mode"].as_str().unwrap(), &params),
            "dark"
        );
        assert_eq!(wf.report.get("fa"), "تیره");
    }

    #[test]
    fn rejects_invalid_workflows() {
        let mut wf = base();
        wf.verify.clear();
        wf.steps[0].uses = "shell.rm".to_owned();
        wf.policy.side_effect = SideEffect::Destructive;
        let errors = wf.validate().unwrap_err();
        assert!(errors.iter().any(|e| e.contains("verify")));
        assert!(errors.iter().any(|e| e.contains("policy.tools")));
        assert!(errors.iter().any(|e| e.contains("confirmation")));
    }

    #[test]
    fn rejects_bad_param_values() {
        let wf = base();
        let mut supplied = BTreeMap::new();
        supplied.insert("mode".to_owned(), "light".to_owned());
        assert!(wf.resolve_params(&supplied).is_err());
        assert!(wf.resolve_params(&BTreeMap::new()).is_err());
    }

    #[test]
    fn render_args_replaces_placeholders_only() {
        let mut args = BTreeMap::new();
        args.insert(
            "mode".to_owned(),
            Value::String("{{params.mode}}".to_owned()),
        );
        args.insert("n".to_owned(), Value::Number(2.into()));
        let mut params = BTreeMap::new();
        params.insert("mode".to_owned(), "dark".to_owned());
        let rendered = render_args(&args, &params);
        assert_eq!(rendered["mode"], "dark");
        assert_eq!(rendered["n"], 2);
    }

    #[test]
    fn edit_triggers_and_params_validate_and_roll_back() {
        let mut wf = base();
        wf.replace_triggers(vec!["  dark appearance  ".into(), " ".into()])
            .unwrap();
        assert_eq!(wf.triggers, vec!["dark appearance"]);
        let before = wf.triggers.clone();
        assert!(wf.replace_triggers(vec![" ".into()]).is_err());
        assert_eq!(wf.triggers, before);
        let mut params = wf.params.clone();
        params.get_mut("mode").unwrap().required = false;
        wf.replace_params(params).unwrap();
        let bad = BTreeMap::from([(
            "mode".to_owned(),
            ParamSpec {
                kind: ParamKind::Enum { values: vec![] },
                from: None,
                required: false,
            },
        )]);
        assert!(wf.replace_params(bad).is_err());
        assert!(wf.params.contains_key("mode"));
        assert!(!wf.params["mode"].required);
    }

    #[test]
    fn docs_pack_ui_task_needs_verified_status_to_skip_confirmation() {
        let mut wf = base();
        wf.source = RecipeSource::DocsPack;
        wf.policy.side_effect = SideEffect::Ui;
        wf.status = Some("draft".into());
        wf.verified_on = None;
        let errors = wf.validate().unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.contains("must require confirmation")),
            "{errors:?}"
        );
        wf.status = Some("verified".into());
        wf.verified_on = Some("2026-12-30".into());
        wf.validate().unwrap();
        // Learned recipes are never exempted by verified docs fields.
        wf.source = RecipeSource::Learned;
        assert!(wf.validate().is_err());
    }

    #[test]
    fn authorize_once_clears_confirmation_only_on_the_copy() {
        let mut pending = base();
        pending.policy.requires_confirmation = true;
        pending.status = Some("pending-confirmation".into());
        let authorized = pending.authorize_once();
        assert!(pending.policy.requires_confirmation);
        assert!(!authorized.policy.requires_confirmation);
        assert_eq!(authorized.id, pending.id);
        assert_eq!(pending.status.as_deref(), Some("pending-confirmation"));
        assert_eq!(authorized.status.as_deref(), Some("confirmed"));
        // The one-run copy passes validation even for a Learned UI recipe.
        pending.source = RecipeSource::Learned;
        pending.policy.side_effect = SideEffect::Ui;
        let authorized = pending.authorize_once();
        authorized.validate().unwrap();
    }
}
