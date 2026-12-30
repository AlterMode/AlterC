// SPDX-License-Identifier: AGPL-3.0-or-later
//! File-backed workflow registry and the deterministic T0 matcher.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::slot::normalize_text;
use crate::workflow::{RecipeSource, Workflow};

const DOCS_PACK_JSON: &str = include_str!("../docs_pack.json");

pub const BUILTIN_WORKFLOW_JSON: &[&str] = &[
    include_str!("../workflows/open-appearance-settings.json"),
    include_str!("../workflows/open-privacy-settings.json"),
    include_str!("../workflows/open-microphone-settings.json"),
    include_str!("../workflows/open-accessibility-settings.json"),
    include_str!("../workflows/open-network-settings.json"),
    include_str!("../workflows/open-sound-settings.json"),
    include_str!("../workflows/open-keyboard-settings.json"),
    include_str!("../workflows/open-display-settings.json"),
    include_str!("../workflows/set-appearance-dark.json"),
    include_str!("../workflows/set-appearance-light.json"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum T0Match {
    None,
    One { workflow: Workflow, score: f32 },
    Ambiguous { candidates: Vec<String> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkflowRegistry {
    pub workflows: Vec<Workflow>,
}

impl WorkflowRegistry {
    pub fn builtin() -> Self {
        let mut workflows = Vec::new();
        for raw in BUILTIN_WORKFLOW_JSON {
            match serde_json::from_str::<Workflow>(raw) {
                Ok(workflow) => workflows.push(workflow),
                Err(err) => eprintln!("built-in workflow failed to parse: {err}"),
            }
        }
        if let Ok(docs) = serde_json::from_str::<Vec<Workflow>>(DOCS_PACK_JSON) {
            for wf in docs {
                if wf.validate().is_ok() {
                    workflows.push(wf);
                }
            }
        }
        Self { workflows }
    }

    /// Load user/learned/docs workflows from one directory, merging over
    /// built-ins by id. Broken files are reported, never silently run.
    pub fn load_dir(dir: &Path) -> Result<(Self, Vec<String>), String> {
        let mut registry = Self::builtin();
        let mut errors = Vec::new();
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok((registry, errors));
            }
            Err(err) => return Err(format!("read {}: {err}", dir.display())),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|raw| serde_json::from_str::<Workflow>(&raw).map_err(|e| e.to_string()))
            {
                Ok(wf) => match wf.validate() {
                    Ok(()) => {
                        registry.workflows.retain(|existing| existing.id != wf.id);
                        registry.workflows.push(wf);
                    }
                    Err(errs) => errors.push(format!("{}: {}", path.display(), errs.join("; "))),
                },
                Err(err) => errors.push(format!("{}: {err}", path.display())),
            }
        }
        Ok((registry, errors))
    }

    pub fn find(&self, id: &str) -> Option<&Workflow> {
        self.workflows
            .iter()
            .find(|w| w.id.eq_ignore_ascii_case(id.trim()))
    }

    pub fn insert(&mut self, workflow: Workflow) {
        self.workflows.retain(|existing| existing.id != workflow.id);
        self.workflows.push(workflow);
    }

    pub fn enabled(&self) -> impl Iterator<Item = &Workflow> {
        self.workflows.iter().filter(|w| w.enabled)
    }

    /// Deterministic T0 match: normalized exact trigger hits first, then token
    /// Jaccard for one-word typos/extras. Near-ties are never auto-run.
    pub fn match_t0(&self, input: &str) -> T0Match {
        let query = normalize_text(input);
        if query.is_empty() {
            return T0Match::None;
        }
        let q_tokens: BTreeSet<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
        let mut scored: Vec<(f32, &Workflow)> = Vec::new();
        for workflow in self.enabled() {
            let mut best = 0.0f32;
            for trigger in &workflow.triggers {
                let norm = normalize_text(trigger);
                if norm.is_empty() {
                    continue;
                }
                if query == norm {
                    best = 1.0;
                    break;
                }
                let t_tokens: BTreeSet<&str> = norm.split(' ').filter(|t| !t.is_empty()).collect();
                let union = q_tokens.union(&t_tokens).count();
                let inter = q_tokens.intersection(&t_tokens).count();
                let jaccard = if union == 0 {
                    0.0
                } else {
                    inter as f32 / union as f32
                };
                // Short triggers need a near-exact phrase; longer ones tolerate
                // one extra/missing word.
                let min_len = q_tokens.len().min(t_tokens.len());
                if jaccard >= 0.72 && (min_len >= 2 || jaccard == 1.0) {
                    let score = 0.55 + 0.4 * jaccard;
                    if score > best {
                        best = score;
                    }
                }
            }
            if best > 0.0 {
                scored.push((best, workflow));
            }
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let Some((top_score, top_wf)) = scored.first().copied() else {
            return T0Match::None;
        };
        if top_score < 0.8 {
            return T0Match::None;
        }
        let near: Vec<String> = scored
            .iter()
            .filter(|(score, wf)| *score >= top_score - 0.08 && wf.id != top_wf.id)
            .map(|(_, wf)| wf.id.clone())
            .collect();
        if !near.is_empty() && top_score < 0.95 {
            let mut candidates = vec![top_wf.id.clone()];
            candidates.extend(near);
            return T0Match::Ambiguous { candidates };
        }
        if !near.is_empty() && top_score >= 0.95 {
            // Exact trigger for two workflows is a registry conflict; do not
            // guess which side effect is intended.
            let mut candidates = vec![top_wf.id.clone()];
            candidates.extend(near);
            return T0Match::Ambiguous { candidates };
        }
        T0Match::One {
            workflow: top_wf.clone(),
            score: top_score,
        }
    }

    /// Resolve an explicit LLM IR/slot response against the registry.
    /// Rejects unknown/disabled workflows, unknown or invalid slots, and
    /// confirmation-gated workflows.
    pub fn resolve_ir(
        &self,
        ir: &crate::intent::WorkflowIrResponse,
    ) -> Result<(Workflow, std::collections::BTreeMap<String, String>), String> {
        let workflow = self
            .find(&ir.workflow)
            .or_else(|| {
                self.workflows.iter().find(|w| {
                    w.enabled
                        && w.triggers
                            .iter()
                            .any(|t| normalize_text(t) == normalize_text(&ir.workflow))
                })
            })
            .ok_or_else(|| format!("no registered workflow matches `{}`", ir.workflow))?;
        if !workflow.enabled {
            return Err(format!("workflow `{}` is disabled", workflow.id));
        }
        if workflow.policy.requires_confirmation {
            return Err(format!(
                "workflow `{}` requires explicit confirmation in Settings → Recipes",
                workflow.id
            ));
        }
        workflow.validate().map_err(|errors| errors.join("; "))?;
        let supplied = ir.slot_strings();
        let mut unknown: Vec<&String> = supplied
            .keys()
            .filter(|key| !workflow.params.contains_key(*key))
            .collect();
        unknown.sort();
        if !unknown.is_empty() {
            let expected: Vec<&str> = workflow.params.keys().map(String::as_str).collect();
            return Err(format!(
                "unknown slot(s) {:?} for workflow `{}`; expected {:?}",
                unknown, workflow.id, expected
            ));
        }
        let params = workflow.resolve_params(&supplied)?;
        Ok((workflow.clone(), params))
    }

    pub fn save_dir(&self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        for workflow in self
            .workflows
            .iter()
            .filter(|w| w.source != RecipeSource::Builtin)
        {
            let path = dir.join(format!("{}.json", workflow.id));
            let tmp = path.with_extension("json.tmp");
            let raw = serde_json::to_string_pretty(workflow).map_err(|e| e.to_string())?;
            fs::write(&tmp, raw).map_err(|e| e.to_string())?;
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_workflow_is_valid_and_enabled() {
        let registry = WorkflowRegistry::builtin();
        let builtins = registry
            .workflows
            .iter()
            .filter(|wf| wf.source == RecipeSource::Builtin)
            .count();
        let docs = registry
            .workflows
            .iter()
            .filter(|wf| wf.source == RecipeSource::DocsPack)
            .count();
        assert_eq!(builtins, BUILTIN_WORKFLOW_JSON.len());
        assert!(builtins >= 10);
        assert!(docs >= 100, "docs pack has {docs} valid workflows");
        for wf in &registry.workflows {
            assert_eq!(wf.validate(), Ok(()), "{}", wf.id);
            assert!(wf.enabled);
            assert!(wf.report.fa.contains(' ') || !wf.report.fa.is_empty());
        }
    }

    #[test]
    fn matches_exact_and_persian_arabic_variants() {
        let r = WorkflowRegistry::builtin();
        let T0Match::One { workflow, score } = r.match_t0("  Dark   Mode ") else {
            panic!("expected dark")
        };
        assert_eq!(workflow.id, "set-appearance-dark");
        assert_eq!(score, 1.0);
        let T0Match::One { workflow, .. } = r.match_t0("دارك مود؟") else {
            panic!("expected Arabic yeh variant")
        };
        assert_eq!(workflow.id, "set-appearance-dark");
        let T0Match::One { workflow, .. } = r.match_t0("Open Appearance Settings!") else {
            panic!("settings")
        };
        assert_eq!(workflow.id, "open-appearance-settings");
    }

    #[test]
    fn fuzzy_allows_one_extra_word_and_rejects_unrelated() {
        let r = WorkflowRegistry::builtin();
        let T0Match::One { workflow, .. } = r.match_t0("open appearance settings please") else {
            panic!("expected fuzzy match")
        };
        assert_eq!(workflow.id, "open-appearance-settings");
        assert_eq!(
            r.match_t0("open digikala and find adidas shoes"),
            T0Match::None
        );
        assert_eq!(r.match_t0("write an email to my manager"), T0Match::None);
    }

    #[test]
    fn ambiguous_trigger_is_confirmation_not_execution() {
        let mut r = WorkflowRegistry::builtin();
        let mut copy = r.workflows[0].clone();
        copy.id = "open-appearance-settings-copy".to_owned();
        copy.source = RecipeSource::User;
        r.insert(copy);
        match r.match_t0("open appearance settings") {
            T0Match::Ambiguous { candidates } => assert!(candidates.len() >= 2),
            other => panic!("expected ambiguity, got {other:?}"),
        }
    }

    #[test]
    fn learned_compile_save_reload_confirm_path() {
        use crate::learned::{SuccessfulTrace, TraceStep, compile_learned};
        let dir = std::env::temp_dir().join(format!("alterc-learned-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trace = SuccessfulTrace {
            prompt: "dark appearance".into(),
            steps: vec![TraceStep {
                uses: "native.set_appearance".into(),
                args: [("mode".to_owned(), serde_json::json!("dark"))]
                    .into_iter()
                    .collect(),
            }],
            verify: vec![crate::Predicate::SettingEquals {
                key: "appearance".into(),
                value: "dark".into(),
            }],
            summary: "done".into(),
        };
        let wf = compile_learned(&trace, 7).unwrap();
        let mut registry = WorkflowRegistry {
            workflows: vec![wf],
        };
        registry.save_dir(&dir).unwrap();
        let file = dir.join("learned-dark-appearance-7.json");
        assert!(file.is_file());
        let (mut loaded, errors) = WorkflowRegistry::load_dir(&dir).unwrap();
        assert!(errors.is_empty());
        let item = loaded.find("learned-dark-appearance-7").unwrap();
        assert!(!item.enabled && item.policy.requires_confirmation);
        let mut confirmed = item.clone();
        confirmed.policy.requires_confirmation = false;
        confirmed.enabled = true;
        confirmed.status = Some("confirmed".into());
        confirmed.validate().unwrap();
        loaded.insert(confirmed);
        loaded.save_dir(&dir).unwrap();
        let (reloaded, _) = WorkflowRegistry::load_dir(&dir).unwrap();
        let item = reloaded.find("learned-dark-appearance-7").unwrap();
        assert!(item.enabled && !item.policy.requires_confirmation);
        assert_eq!(item.status.as_deref(), Some("confirmed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_ir_slot_fill_resolves_and_rejects_unknown_slots() {
        use crate::intent::{SlotValue, WorkflowIrResponse};
        let registry = WorkflowRegistry::builtin();
        let mut ir = WorkflowIrResponse {
            workflow: "open-appearance-settings".into(),
            slots: Default::default(),
            confidence: 0.95,
        };
        let (wf, params) = registry.resolve_ir(&ir).unwrap();
        assert_eq!(wf.id, "open-appearance-settings");
        assert!(params.is_empty());
        // Trigger phrase also resolves.
        ir.workflow = "open appearance settings".into();
        assert_eq!(
            registry.resolve_ir(&ir).unwrap().0.id,
            "open-appearance-settings"
        );
        // Unknown slot is rejected instead of silently ignored.
        ir.workflow = "open-appearance-settings".into();
        ir.slots
            .insert("pane".into(), SlotValue::Text("appearance".into()));
        let err = registry.resolve_ir(&ir).unwrap_err();
        assert!(err.contains("unknown slot"), "{err}");
        // Unknown workflow is rejected.
        ir.slots.clear();
        ir.workflow = "no-such-workflow".into();
        assert!(registry.resolve_ir(&ir).is_err());
    }

    #[test]
    fn docs_pack_ui_task_triggers_match_unambiguously() {
        use crate::policy::SideEffect;
        use crate::workflow::RecipeSource;
        let registry = WorkflowRegistry::builtin();
        let ui: Vec<_> = registry
            .workflows
            .iter()
            .filter(|wf| {
                wf.source == RecipeSource::DocsPack && wf.policy.side_effect == SideEffect::Ui
            })
            .collect();
        assert!(
            ui.len() >= 8,
            "expected at least 8 Docs Pack UI tasks, got {}",
            ui.len()
        );
        for wf in ui {
            for trigger in &wf.triggers {
                match registry.match_t0(trigger) {
                    T0Match::One { workflow, .. } => {
                        assert_eq!(
                            workflow.id, wf.id,
                            "trigger `{trigger}` matched {}",
                            workflow.id
                        )
                    }
                    other => panic!("trigger `{trigger}` for {} matched {other:?}", wf.id),
                }
            }
        }
    }
}
