// SPDX-License-Identifier: AGPL-3.0-or-later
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
    /// Deterministic local Reminders creation (no planner/GUI loop).
    Reminder {
        request: alterc_core::reminder::ReminderRequest,
    },
    /// A local intent parser needs a clarification before doing anything.
    NeedsClarification {
        message: String,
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

fn set_volume_workflow(level: u8) -> Workflow {
    let value = level.to_string();
    let verify = Predicate::SettingEquals {
        key: "volume".to_owned(),
        value: value.clone(),
    };
    Workflow {
        schema: 1,
        id: format!("set-volume-{level}"),
        source: RecipeSource::Builtin,
        triggers: vec![
            format!("set volume to {level}"),
            format!("set volume {level}"),
            format!("volume {level}"),
        ],
        params: BTreeMap::<String, ParamSpec>::new(),
        preconditions: vec![Predicate::Always],
        steps: vec![Step {
            id: "set".to_owned(),
            uses: "native.set_volume".to_owned(),
            args: [("level".to_owned(), serde_json::Value::String(value))]
                .into_iter()
                .collect(),
            expect: vec![verify.clone()],
            on_fail: vec![],
            parallel: false,
        }],
        verify: vec![verify],
        policy: Policy {
            side_effect: SideEffect::System,
            permissions: vec![],
            timeout_ms: 5000,
            max_retries: 0,
            idempotent: true,
            snapshot: true,
            tools: vec!["native.set_volume".to_owned()],
            requires_confirmation: false,
        },
        report: LocalizedText {
            en: format!("Mac output volume set to {level}% and verified."),
            fa: format!("صدای خروجی مک روی {level}٪ تنظیم و بررسی شد."),
            ar: format!("تم ضبط صوت الإخراج على {level}٪ والتحقق منه."),
            zh: format!("已将 Mac 输出音量设为 {level}% 并验证。"),
        },
        source_url: None,
        verified_on: None,
        status: None,
        enabled: true,
    }
}

/// Deterministic macOS volume requests in English, Persian, Arabic or
/// Chinese. Parsing happens before the registry/planner so the command works
/// without System Settings, Terminal, UI permissions or a network provider.
fn match_volume_prompt(input: &str) -> Option<Workflow> {
    let norm = normalize_text(input);
    if norm.is_empty() {
        return None;
    }
    let lower = norm.to_lowercase();
    let open_prefixes = [
        "open ",
        "launch ",
        "باز کن",
        "باز کردن",
        "فتح ",
        "افتح ",
        "打开",
    ];
    if open_prefixes.iter().any(|prefix| lower.starts_with(prefix)) {
        return None;
    }
    let volume_keyword = [
        "volume",
        "output volume",
        "صدای",
        "صدا",
        "بلندی صدا",
        "الصوت",
        "صوت",
        "音量",
        "声音",
    ]
    .iter()
    .any(|keyword| lower.contains(keyword));
    if !volume_keyword {
        return None;
    }
    let mut levels = Vec::new();
    for token in lower.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            matches!(
                c,
                '%' | '٪' | ',' | '،' | '.' | '!' | '?' | '؟' | '؛' | ';' | ':'
            )
        });
        if let Some(level) = alterc_core::slot::parse_percent(cleaned) {
            levels.push(level);
        }
    }
    let level = *levels.last()?;
    let workflow = set_volume_workflow(level);
    workflow.validate().ok()?;
    Some(workflow)
}

/// Resolve a prompt locally. `provider_ready` only decides whether a T0
/// ambiguity escalates to T2 (None) or asks for confirmation locally.
pub fn route_local(input: &str, provider_ready: bool) -> LocalRoute {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return LocalRoute::None;
    }
    match alterc_core::reminder::parse_reminder_request(trimmed) {
        alterc_core::reminder::ReminderParse::Ready(request) => {
            return LocalRoute::Reminder { request };
        }
        alterc_core::reminder::ReminderParse::Clarify(message) => {
            return LocalRoute::NeedsClarification { message };
        }
        alterc_core::reminder::ReminderParse::NotReminder => {}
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
    if let Some(workflow) = match_volume_prompt(trimmed) {
        return LocalRoute::Workflow {
            workflow: Box::new(workflow),
            params: BTreeMap::new(),
            tier: alterc_core::Tier::T0,
        };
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
    // T1: deterministic rules always run without a model; the optional Blink
    // static router is loaded lazily only after explicit Install and serves as
    // fallback for uncovered paraphrases. No model means None (planner).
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
/// requires explicit confirmation in Settings → Recipes. Observation-only
/// tools are dropped, supported planner tools are normalized to deterministic
/// workflow tools, and verifiers are derived from appearance, Settings pane
/// opens, wait_text and click/wait traces. Returns None when the trace has no
/// runnable steps or no verifiable predicate (never save an unverifiable
/// workflow).
pub fn learned_workflow_from_trace(
    prompt: &str,
    steps: Vec<alterc_core::TraceStep>,
    summary: &str,
    ordinal: usize,
) -> Result<Option<Workflow>, String> {
    let Some((steps, verify)) = alterc_core::normalize_t2_trace(&steps) else {
        return Ok(None);
    };
    let trace = alterc_core::SuccessfulTrace {
        prompt: prompt.to_owned(),
        steps,
        verify,
        summary: summary.to_owned(),
    };
    let workflow = alterc_core::compile_learned(&trace, ordinal)?;
    workflow.validate().map_err(|errors| errors.join("; "))?;
    Ok(Some(workflow))
}

pub fn learn_from_trace(
    prompt: &str,
    steps: Vec<alterc_core::TraceStep>,
    summary: &str,
) -> Result<Option<Workflow>, String> {
    let (mut registry, _) = load_registry();
    let ordinal = registry
        .workflows
        .iter()
        .filter(|wf| wf.source == RecipeSource::Learned)
        .count()
        + 1;
    let Some(workflow) = learned_workflow_from_trace(prompt, steps, summary, ordinal)? else {
        return Ok(None);
    };
    registry.insert(workflow.clone());
    save_registry(&registry)?;
    Ok(Some(workflow))
}

/// Export a user/learned workflow as redacted JSON (local only) into a target
/// directory; the caller decides the directory (Settings uses Downloads with a
/// fallback to Application Support/AlterC/exports).
pub fn write_export_file(workflow: &Workflow, dir: &Path) -> Result<PathBuf, String> {
    let json = alterc_core::export_workflow_json(workflow)?;
    std::fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let safe_id: String = workflow
        .id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("AlterC-recipe-{safe_id}.json"));
    std::fs::write(&path, json).map_err(|err| format!("write {}: {err}", path.display()))?;
    Ok(path)
}

pub fn export_recipe_file(workflow: &Workflow) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let downloads = home.join("Downloads");
    let dir = if downloads.is_dir() {
        downloads
    } else {
        config_store::data_dir().join("exports")
    };
    write_export_file(workflow, &dir)
}

/// Import a workflow JSON string as a disabled pending `Learned` recipe. Refuses
/// to overwrite built-in or Docs Pack ids; saves atomically.
pub fn import_recipe_json(raw: &str) -> Result<Workflow, String> {
    let workflow = alterc_core::import_workflow_json(raw)?;
    let (mut registry, _) = load_registry();
    if let Some(existing) = registry.find(&workflow.id)
        && matches!(
            existing.source,
            RecipeSource::Builtin | RecipeSource::DocsPack
        )
    {
        return Err(format!(
            "a built-in or Docs Pack workflow already uses id `{}`",
            workflow.id
        ));
    }
    registry.insert(workflow.clone());
    save_registry(&registry)?;
    Ok(workflow)
}

/// Import a workflow JSON file from a local path (leading `~/` allowed).
pub fn import_recipe_file(path: &str) -> Result<Workflow, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("recipe file path is empty".to_owned());
    }
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    let raw = std::fs::read_to_string(&expanded)
        .map_err(|err| format!("read {}: {err}", expanded.display()))?;
    import_recipe_json(&raw)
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
    fn volume_prompts_route_to_native_set_volume_without_planner() {
        let cases = [
            ("صدای مک رو ۶۰ کن", "60"),
            ("صدای مک را به ۴۵٪ برسان", "45"),
            ("set volume to 60%", "60"),
            ("set mac volume to 35", "35"),
            ("اضبط صوت الجهاز على 70", "70"),
            ("把音量调到 25", "25"),
        ];
        for (prompt, expected) in cases {
            match route_local(prompt, true) {
                LocalRoute::Workflow { workflow, .. } => {
                    assert_eq!(workflow.id, format!("set-volume-{expected}"), "{prompt}");
                    assert_eq!(workflow.steps[0].uses, "native.set_volume");
                    assert!(workflow.policy.snapshot);
                    assert!(workflow.validate().is_ok());
                }
                other => panic!("expected volume workflow for {prompt}, got {other:?}"),
            }
        }
        assert!(matches!(
            route_local("open sound settings", true),
            LocalRoute::Workflow { workflow, .. } if workflow.id == "open-sound-settings"
        ));
        assert!(match_volume_prompt("volume is too loud").is_none());
        assert!(match_volume_prompt("set volume to 101").is_none());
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

    #[test]
    fn export_file_redacts_secrets_and_roundtrips_as_pending() {
        use alterc_core::{RecipeSource, SuccessfulTrace, TraceStep, compile_learned};
        let dir = std::env::temp_dir().join(format!("alterc-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut trace = SuccessfulTrace {
            prompt: "dark appearance".into(),
            steps: vec![TraceStep {
                uses: "native.set_appearance".into(),
                args: BTreeMap::from([
                    ("mode".to_owned(), serde_json::json!("dark")),
                    ("api_token".to_owned(), serde_json::json!("secret-value")),
                ]),
            }],
            verify: vec![Predicate::SettingEquals {
                key: "appearance".into(),
                value: "dark".into(),
            }],
            summary: "done".into(),
        };
        let mut wf = compile_learned(&trace, 3).unwrap();
        wf.source = RecipeSource::Learned;
        let path = write_export_file(&wf, &dir).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("secret-value"));
        assert!(raw.contains("[redacted]"));
        // Core import path (registry write is covered by the core compile-save test).
        let imported = alterc_core::import_workflow_json(&raw).unwrap();
        assert!(!imported.enabled && imported.policy.requires_confirmation);
        assert_eq!(imported.status.as_deref(), Some("pending-confirmation"));
        // Built-in workflows cannot be exported.
        let mut builtin = wf.clone();
        builtin.source = RecipeSource::Builtin;
        assert!(alterc_core::export_workflow_json(&builtin).is_err());
        // Unsupported action traces produce no learned recipe.
        trace.steps = vec![TraceStep {
            uses: "type_text".into(),
            args: BTreeMap::new(),
        }];
        assert!(alterc_core::normalize_t2_trace(&trace.steps).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t2_trace_normalizes_to_valid_pending_learned_workflow() {
        use alterc_core::TraceStep;
        let steps = vec![
            TraceStep {
                uses: "scan_window".into(),
                args: BTreeMap::new(),
            },
            TraceStep {
                uses: "open_settings".into(),
                args: BTreeMap::from([("pane".to_owned(), serde_json::json!("appearance"))]),
            },
            TraceStep {
                uses: "click_text".into(),
                args: BTreeMap::from([
                    ("app".to_owned(), serde_json::json!("System Settings")),
                    ("text".to_owned(), serde_json::json!("Battery")),
                    ("exact".to_owned(), serde_json::json!(true)),
                ]),
            },
            TraceStep {
                uses: "wait_text".into(),
                args: BTreeMap::from([
                    ("app".to_owned(), serde_json::json!("System Settings")),
                    ("text".to_owned(), serde_json::json!("Low Power Mode")),
                ]),
            },
        ];
        let workflow = learned_workflow_from_trace("open battery", steps, "done", 11)
            .unwrap()
            .expect("normalizable trace");
        assert_eq!(workflow.source, RecipeSource::Learned);
        assert_eq!(workflow.id, "learned-open-battery-11");
        assert!(!workflow.enabled && workflow.policy.requires_confirmation);
        assert_eq!(workflow.status.as_deref(), Some("pending-confirmation"));
        assert_eq!(
            workflow
                .steps
                .iter()
                .map(|s| s.uses.as_str())
                .collect::<Vec<_>>(),
            vec![
                "native.open_settings",
                "native.click_text",
                "native.wait_text"
            ]
        );
        assert!(
            workflow.verify.iter().any(
                |p| matches!(p, Predicate::TextPresent { text, .. } if text == "Low Power Mode")
            )
        );
        assert!(workflow.verify.iter().any(|p| matches!(p, Predicate::AppRunning { bundle_id } if bundle_id == "com.apple.systempreferences")));
        workflow.validate().unwrap();
        // Unsupported action tools skip learning instead of saving a broken recipe.
        let skipped = learned_workflow_from_trace(
            "type hello",
            vec![TraceStep {
                uses: "type_text".into(),
                args: BTreeMap::from([("text".to_owned(), serde_json::json!("hello"))]),
            }],
            "done",
            12,
        )
        .unwrap();
        assert!(skipped.is_none());
        // Appearance trace maps to native.set_appearance and verification.
        let wf = learned_workflow_from_trace(
            "dark mode",
            vec![TraceStep {
                uses: "set_appearance".into(),
                args: BTreeMap::from([("mode".to_owned(), serde_json::json!("dark"))]),
            }],
            "done",
            13,
        )
        .unwrap()
        .unwrap();
        assert_eq!(wf.steps[0].uses, "native.set_appearance");
        assert!(wf.policy.snapshot);
    }
    #[test]
    fn reminder_prompts_route_native_without_planner_and_ambiguous_time_clarifies() {
        let route = route_local("یه ریمایندر برای ۱۵ دقیقه برام ایجاد کن", true);
        match route {
            LocalRoute::Reminder { request } => {
                assert_eq!(request.due_in_minutes, 15);
            }
            other => panic!("expected native reminder, got {other:?}"),
        }
        let route = route_local("remind me in 20 minutes to call Ali", true);
        match route {
            LocalRoute::Reminder { request } => {
                assert_eq!(request.due_in_minutes, 20);
                assert!(request.title.contains("call ali"));
            }
            other => panic!("expected native reminder, got {other:?}"),
        }
        match route_local("remind me tomorrow to call Ali", true) {
            LocalRoute::NeedsClarification { message } => {
                assert!(message.contains("relative time"));
            }
            other => panic!("expected clarification, got {other:?}"),
        }
    }
}
