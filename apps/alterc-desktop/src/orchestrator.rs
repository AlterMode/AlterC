//! Local-first orchestration: every prompt is checked against T0 workflows
//! before the optional provider is considered. T0 never reads Keychain and
//! never calls the network.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use alterc_core::{
    Command, LocalizedText, ParamSpec, Policy, Predicate, RecipeSource, RunEvent, SideEffect, Step,
    T0Match, TaskOutcome, Workflow, WorkflowRegistry, normalize_text, parse_command, run_workflow,
};

use crate::config_store;
use crate::native::MacBackend;

#[derive(Clone, Debug)]
pub enum LocalRoute {
    Legacy(Command),
    Workflow {
        workflow: Box<Workflow>,
        params: BTreeMap<String, String>,
        tier: alterc_core::Tier,
    },
    NeedsConfirmation {
        candidates: Vec<String>,
    },
    None,
}

pub fn recipes_dir() -> PathBuf {
    config_store::data_dir().join("recipes")
}

fn registry() -> WorkflowRegistry {
    load_registry().0
}

/// Registry merged with the user recipes directory, plus non-fatal load errors
/// for Settings → Recipes.
pub fn load_registry() -> (WorkflowRegistry, Vec<String>) {
    let mut registry = WorkflowRegistry::builtin();
    let mut errors = Vec::new();
    if let Ok((merged, load_errors)) = WorkflowRegistry::load_dir(&recipes_dir()) {
        registry = merged;
        errors = load_errors;
    }
    (registry, errors)
}

pub fn save_registry(registry: &WorkflowRegistry) -> Result<(), String> {
    registry.save_dir(&recipes_dir())
}

/// Installed macOS applications by display name (`Foo.app` -> `Foo`).
pub fn installed_apps() -> Vec<String> {
    let mut names = BTreeSet::new();
    let roots = [
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Applications"))
            .unwrap_or_else(|| PathBuf::from("/Applications")),
    ];
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("app") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        names.insert(stem.to_owned());
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

fn open_app_workflow(app: &str) -> Workflow {
    let id_slug: String = normalize_text(app)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let verify = Predicate::AppFrontmost {
        app: app.to_owned(),
    };
    let report = LocalizedText {
        en: format!("{app} opened and brought to the front (verified)."),
        fa: format!("{app} باز شد و به جلو آمد (بررسی شد)."),
        ar: format!("تم فتح {app} وإحضاره إلى الأمام (تم التحقق)."),
        zh: format!("已打开 {app} 并置于前台（已验证）。"),
    };
    Workflow {
        schema: 1,
        id: format!("open-app-{id_slug}"),
        source: RecipeSource::Builtin,
        triggers: vec![format!("open {app}")],
        params: BTreeMap::<String, ParamSpec>::new(),
        preconditions: vec![Predicate::Always],
        steps: vec![Step {
            id: "open".to_owned(),
            uses: "native.open_app".to_owned(),
            args: [("app".to_owned(), serde_json::Value::String(app.to_owned()))]
                .into_iter()
                .collect(),
            expect: vec![verify.clone()],
            on_fail: vec![],
            parallel: false,
        }],
        verify: vec![verify],
        policy: Policy {
            side_effect: SideEffect::Ui,
            permissions: vec![],
            timeout_ms: 8000,
            max_retries: 0,
            idempotent: true,
            snapshot: false,
            tools: vec!["native.open_app".to_owned()],
            requires_confirmation: false,
        },
        report,
        source_url: None,
        verified_on: None,
        status: None,
        enabled: true,
    }
}

fn match_open_app(input: &str) -> Option<Workflow> {
    let query = normalize_text(input);
    let prefixes = [
        "open ",
        "launch ",
        "start ",
        "باز کن ",
        "باز کردن ",
        "اجرا کن ",
        "افتح ",
        "فتح ",
        "打开 ",
        "打开应用 ",
    ];
    let rest = prefixes
        .iter()
        .find_map(|prefix| query.strip_prefix(prefix))?;
    let rest = rest
        .strip_prefix("app ")
        .or_else(|| rest.strip_prefix("application "))
        .or_else(|| rest.strip_prefix("the "))
        .unwrap_or(rest)
        .trim();
    if rest.is_empty() || rest.contains('/') || rest.contains(':') {
        return None;
    }
    let matches: Vec<String> = installed_apps()
        .into_iter()
        .filter(|app| normalize_text(app) == rest)
        .collect();
    if matches.len() == 1 {
        Some(open_app_workflow(&matches[0]))
    } else {
        None
    }
}

/// Resolve a prompt locally. `provider_ready` only decides whether a T0
/// ambiguity escalates to T2 (None) or asks for confirmation locally.
pub fn route_local(input: &str, provider_ready: bool) -> LocalRoute {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return LocalRoute::None;
    }
    if let Some(workflow) = match_open_app(trimmed) {
        if workflow.validate().is_ok() {
            return LocalRoute::Workflow {
                workflow: Box::new(workflow),
                params: BTreeMap::new(),
                tier: alterc_core::Tier::T0,
            };
        }
    }
    let registry = registry();
    match registry.match_t0(trimmed) {
        T0Match::One { workflow, .. } => {
            if let Err(errors) = workflow.validate() {
                eprintln!(
                    "workflow `{}` is invalid: {}",
                    workflow.id,
                    errors.join("; ")
                );
                return LocalRoute::None;
            }
            // Built-in v1 workflows have no slots yet; required params would
            // need a slot-filler before execution.
            if workflow.params.values().any(|spec| spec.required) {
                if provider_ready {
                    return LocalRoute::None;
                }
                return LocalRoute::NeedsConfirmation {
                    candidates: vec![workflow.id.clone()],
                };
            }
            return LocalRoute::Workflow {
                workflow: Box::new(workflow),
                params: BTreeMap::new(),
                tier: alterc_core::Tier::T0,
            };
        }
        T0Match::Ambiguous { candidates } => {
            if provider_ready {
                // Escalate ambiguous intent to the existing BYOK planner.
                return LocalRoute::None;
            }
            return LocalRoute::NeedsConfirmation { candidates };
        }
        T0Match::None => {}
    }
    let parsed = parse_command(trimmed);
    match parsed {
        Command::Help
        | Command::About
        | Command::Recipe { .. }
        | Command::Open { .. }
        | Command::Scan { .. }
        | Command::Mode { .. } => return LocalRoute::Legacy(parsed),
        Command::Unknown(_) => {}
    }
    // T1: optional static router, loaded lazily only after explicit Install.
    // No model (or a broken model) means None and the prompt falls through.
    if !crate::router::is_installed() {
        return LocalRoute::None;
    }
    use crate::router::T1Match;
    match crate::router::t1_route(trimmed) {
        T1Match::One { workflow_id, .. } => {
            match registry.find(&workflow_id).filter(|wf| wf.enabled).cloned() {
                Some(workflow) => {
                    if workflow.validate().is_ok() {
                        LocalRoute::Workflow {
                            workflow: Box::new(workflow),
                            params: BTreeMap::new(),
                            tier: alterc_core::Tier::T1,
                        }
                    } else {
                        LocalRoute::None
                    }
                }
                None => LocalRoute::None,
            }
        }
        T1Match::Ambiguous { candidates } => {
            if provider_ready {
                LocalRoute::None
            } else {
                LocalRoute::NeedsConfirmation { candidates }
            }
        }
        T1Match::None => LocalRoute::None,
    }
}

/// Execute a compiled T0 workflow. Sync so the caller can run it in a blocking
/// task and keep the UI ticker free.
pub fn run_local(
    workflow: &Workflow,
    params: &BTreeMap<String, String>,
    lang: &str,
    tier: alterc_core::Tier,
) -> (TaskOutcome, Vec<RunEvent>) {
    let mut backend = MacBackend;
    let mut events: Vec<RunEvent> = Vec::new();
    let started = Instant::now();
    let mut outcome = run_workflow(&mut backend, workflow, params, lang, &mut events, started);
    outcome.tier = tier;
    (outcome, events)
}

/// Resolve an explicit LLM Workflow IR/slot-fill response against the merged
/// registry (built-in, Docs Pack, user and confirmed learned recipes).
pub fn resolve_ir(
    ir: &alterc_core::WorkflowIrResponse,
) -> Result<(Workflow, BTreeMap<String, String>), String> {
    registry().resolve_ir(ir)
}

/// Compile a successful T2 trace into a pending learned workflow and save it
/// atomically under Application Support/AlterC/recipes. It is disabled and
/// requires explicit confirmation in Settings → Recipes. Returns None when the
/// trace has no verifiable predicate (never save an unverifiable workflow).
pub fn learn_from_trace(
    prompt: &str,
    steps: Vec<alterc_core::TraceStep>,
    summary: &str,
) -> Result<Option<Workflow>, String> {
    let mut verify = Vec::new();
    for step in &steps {
        if step.uses == "native.set_appearance" {
            if let Some(mode) = step.args.get("mode").and_then(serde_json::Value::as_str) {
                verify.push(Predicate::SettingEquals {
                    key: "appearance".to_owned(),
                    value: mode.to_owned(),
                });
            }
        }
    }
    if verify.is_empty() {
        return Ok(None);
    }
    let trace = alterc_core::SuccessfulTrace {
        prompt: prompt.to_owned(),
        steps,
        verify,
        summary: summary.to_owned(),
    };
    let (mut registry, _) = load_registry();
    let ordinal = registry
        .workflows
        .iter()
        .filter(|wf| wf.source == RecipeSource::Learned)
        .count()
        + 1;
    let workflow = alterc_core::compile_learned(&trace, ordinal)?;
    workflow.validate().map_err(|errors| errors.join("; "))?;
    registry.insert(workflow.clone());
    save_registry(&registry)?;
    Ok(Some(workflow))
}

/// For tests and Settings: a path display helper.
pub fn recipe_file_name(id: &str) -> String {
    format!("{id}.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_route_wins_even_when_provider_ready() {
        let route = route_local("dark mode", true);
        match route {
            LocalRoute::Workflow { workflow, .. } => assert_eq!(workflow.id, "set-appearance-dark"),
            other => panic!("expected workflow, got {other:?}"),
        }
        let route = route_local("open appearance settings", true);
        match route {
            LocalRoute::Workflow { workflow, .. } => {
                assert_eq!(workflow.id, "open-appearance-settings")
            }
            other => panic!("expected settings workflow, got {other:?}"),
        }
    }

    #[test]
    fn legacy_commands_still_route_locally() {
        assert!(matches!(
            route_local("help", true),
            LocalRoute::Legacy(Command::Help)
        ));
        assert!(matches!(
            route_local("scan Finder", true),
            LocalRoute::Legacy(Command::Scan { .. })
        ));
        assert!(matches!(
            route_local("open https://altermode.xyz", true),
            LocalRoute::Legacy(Command::Open { .. })
        ));
        assert!(matches!(
            route_local("hello friend", true),
            LocalRoute::None
        ));
    }

    #[test]
    fn installed_apps_include_finder_or_safari() {
        let apps = installed_apps();
        assert!(
            apps.iter().any(|app| app == "Finder" || app == "Safari"),
            "apps: {apps:?}"
        );
    }

    #[test]
    fn open_app_workflow_has_verifier_and_no_keychain() {
        let wf = open_app_workflow("Finder");
        wf.validate().unwrap();
        assert_eq!(wf.policy.side_effect, SideEffect::Ui);
        assert!(
            wf.verify
                .iter()
                .any(|p| matches!(p, Predicate::AppFrontmost { app } if app == "Finder"))
        );
    }
}
