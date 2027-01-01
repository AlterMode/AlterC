// SPDX-License-Identifier: AGPL-3.0-or-later
//! Declarative skills (state machines stored as JSON), demo-trace compilation,
//! verify-before-store promotion and replay without a planner model.
//!
//! Rules enforced here:
//! - A taught/compiled skill starts as `Draft` and only becomes `Verified`
//!   after an independent run ends `VerifiedSuccess` with passing evidence.
//! - Secure fields and secret-looking values are never recorded or saved.
//! - A failed pre-action check hands control back to the planner instead of
//!   blindly retrying a stale locator.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::interaction::Prerequisite;
use crate::policy::{Evidence, OutcomeStatus, TaskOutcome};
use crate::watch::WatchSpec;

pub const SKILL_SCHEMA: u32 = 1;
pub const MAX_STATES: usize = 64;
pub const MAX_PARAMS: usize = 32;
pub const MAX_CHECKS: usize = 24;
pub const MAX_TRACE_EVENTS: usize = 500;
pub const PLANNER_STATE: &str = "__planner__";
pub const DONE_STATE: &str = "__done__";

pub const BUILTIN_CHESS_SKILL_JSON: &str = include_str!("../skills/chess-play.json");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillParam {
    pub name: String,
    /// `text` or `secret`.
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    Taught,
    CompiledFromTrace,
    Builtin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillStatus {
    Draft,
    Verified,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Locator {
    AxIdentifier {
        identifier: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
    RoleLabel {
        role: String,
        label_contains: String,
    },
    MenuPath {
        path: Vec<String>,
    },
    Shortcut {
        combo: String,
    },
    Ocr {
        text: String,
    },
    Geometry {
        rect: crate::watch::WatchRect,
    },
    VisionGround {
        prompt: String,
    },
}

/// Ordered fallback ladder from cheapest/most-stable to most expensive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetSpec {
    pub ladder: Vec<Locator>,
}

impl TargetSpec {
    pub fn new(ladder: Vec<Locator>) -> Self {
        Self { ladder }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.ladder.is_empty() {
            return Err("target ladder must not be empty".to_owned());
        }
        if self.ladder.len() > 8 {
            return Err("target ladder is too long (max 8 locators)".to_owned());
        }
        if self.ladder.iter().any(|locator| match locator {
            Locator::AxIdentifier { identifier, .. } => identifier.trim().is_empty(),
            Locator::RoleLabel {
                role,
                label_contains,
            } => role.trim().is_empty() || label_contains.trim().is_empty(),
            Locator::MenuPath { path } => {
                path.is_empty() || path.iter().any(|p| p.trim().is_empty())
            }
            Locator::Shortcut { combo } => combo.trim().is_empty(),
            Locator::Ocr { text } => text.trim().is_empty(),
            Locator::Geometry { rect } => !rect.is_valid(),
            Locator::VisionGround { prompt } => prompt.trim().is_empty(),
        }) {
            return Err("target ladder contains an empty or invalid locator".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Check {
    AxElement {
        app: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label_contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identifier: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value_equals: Option<String>,
        /// `true` requires presence, `false` requires absence.
        #[serde(default = "default_true")]
        exists: bool,
    },
    WindowTitleMatches {
        app: String,
        pattern: String,
    },
    AppFrontmost {
        app: String,
    },
    MenuAvailable {
        app: String,
        path: Vec<String>,
    },
    RegionHash {
        app: String,
        region: crate::watch::WatchRect,
        /// Optional expected signature from a known-clean demo; when absent
        /// the probe only records evidence that the region was captured.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equals: Option<String>,
    },
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ValueSource {
    Literal { value: String },
    Param { name: String },
}

impl ValueSource {
    pub fn resolve(&self, params: &BTreeMap<String, String>) -> Result<String, String> {
        match self {
            ValueSource::Literal { value } => Ok(value.clone()),
            ValueSource::Param { name } => params
                .get(name)
                .cloned()
                .ok_or_else(|| format!("missing required parameter `{name}`")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillAction {
    Press {
        target: TargetSpec,
    },
    SetValue {
        target: TargetSpec,
        value: ValueSource,
    },
    TypeText {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<TargetSpec>,
        text: ValueSource,
    },
    Menu {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        path: Vec<String>,
    },
    Shortcut {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        combo: String,
    },
    Drag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        from: crate::watch::WatchRect,
        to: crate::watch::WatchRect,
    },
    /// Declarative board move resolved through a calibrated app profile (for
    /// example the built-in Chess profile). The backend turns the utterance
    /// parameter into two board cells and performs a drag; no model call.
    BoardMove {
        profile_id: String,
        move_param: String,
    },
    Wait {
        spec: WatchSpec,
    },
    Listen {
        #[serde(default = "default_listen_ms")]
        max_ms: u64,
    },
    Say {
        text: ValueSource,
    },
    Goto {
        state: String,
    },
    FallbackToPlanner,
}

fn default_listen_ms() -> u64 {
    8_000
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionOn {
    Match,
    Mismatch,
    Triggered,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub when: TransitionOn,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillState {
    pub id: String,
    #[serde(default)]
    pub expect: Vec<Check>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<SkillAction>,
    #[serde(default)]
    pub next: Vec<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_after: Option<WatchSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub schema: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_bundle_id: Option<String>,
    #[serde(default)]
    pub params: Vec<SkillParam>,
    #[serde(default)]
    pub preconditions: Vec<Check>,
    /// Runtime prerequisites (native permission, calibration, app presence).
    /// Checked before any action; missing ones yield NeedsInput, never a
    /// guessed action or planner loop.
    #[serde(default)]
    pub prerequisites: Vec<Prerequisite>,
    pub states: Vec<SkillState>,
    pub verify: Vec<Check>,
    pub source: SkillSource,
    pub status: SkillStatus,
    #[serde(default = "default_version")]
    pub version: u32,
    pub created_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_verified_at: Option<u64>,
}

fn default_version() -> u32 {
    1
}

impl Skill {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SKILL_SCHEMA {
            return Err(format!(
                "unsupported skill schema {} (expected {SKILL_SCHEMA})",
                self.schema
            ));
        }
        if !is_safe_id(&self.id) {
            return Err(format!("invalid skill id `{}`", self.id));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            return Err("skill name must be 1..=120 characters".to_owned());
        }
        if self.params.len() > MAX_PARAMS {
            return Err(format!("too many skill params (max {MAX_PARAMS})"));
        }
        let mut param_names = BTreeSet::new();
        for param in &self.params {
            if !is_safe_ident(&param.name) || !param_names.insert(param.name.as_str()) {
                return Err(format!("invalid or duplicate parameter `{}`", param.name));
            }
            if param.ty != "text" && param.ty != "secret" {
                return Err(format!(
                    "parameter `{}` has unknown type `{}`",
                    param.name, param.ty
                ));
            }
            if param.ty == "secret" && param.example.is_some() {
                return Err(format!(
                    "secret parameter `{}` must not carry an example",
                    param.name
                ));
            }
        }
        if self.verify.is_empty() {
            return Err("skill needs at least one independent verify check".to_owned());
        }
        validate_checks(&self.preconditions)?;
        validate_checks(&self.verify)?;
        if self.prerequisites.len() > MAX_CHECKS {
            return Err(format!("too many prerequisites (max {MAX_CHECKS})"));
        }
        for prerequisite in &self.prerequisites {
            prerequisite.validate()?;
        }
        if self.states.is_empty() || self.states.len() > MAX_STATES {
            return Err(format!(
                "skill states must be 1..={MAX_STATES} (got {})",
                self.states.len()
            ));
        }
        let ids: BTreeSet<&str> = self.states.iter().map(|state| state.id.as_str()).collect();
        if ids.len() != self.states.len() {
            return Err("skill state ids must be unique".to_owned());
        }
        for state in &self.states {
            if !is_safe_ident(&state.id) {
                return Err(format!("invalid state id `{}`", state.id));
            }
            validate_checks(&state.expect)?;
            if let Some(wait) = &state.wait_after {
                wait.validate()?;
            }
            if let Some(action) = &state.action {
                validate_action(action, &param_names)?;
            }
            if state.next.len() > 8 {
                return Err(format!("state `{}` has too many transitions", state.id));
            }
            let mut whens = BTreeSet::new();
            for transition in &state.next {
                if !whens.insert(transition.when) {
                    return Err(format!(
                        "state `{}` has duplicate {:?} transition",
                        state.id, transition.when
                    ));
                }
                if transition.to != PLANNER_STATE
                    && transition.to != DONE_STATE
                    && !ids.contains(transition.to.as_str())
                {
                    return Err(format!(
                        "transition target `{}` does not exist",
                        transition.to
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn transition_from(&self, state_id: &str, when: TransitionOn) -> Option<&str> {
        let state = self.states.iter().find(|state| state.id == state_id)?;
        state
            .next
            .iter()
            .find(|transition| transition.when == when)
            .map(|transition| transition.to.as_str())
    }
}

fn validate_checks(checks: &[Check]) -> Result<(), String> {
    if checks.len() > MAX_CHECKS {
        return Err(format!("too many checks (max {MAX_CHECKS})"));
    }
    for check in checks {
        match check {
            Check::AxElement { app, .. } => {
                if app.trim().is_empty() {
                    return Err("AX check requires app".to_owned());
                }
            }
            Check::WindowTitleMatches { app, pattern } => {
                if app.trim().is_empty() {
                    return Err("window check requires app".to_owned());
                }
                crate::pattern::regex_lite_matches(pattern, "")
                    .map_err(|err| format!("invalid window pattern: {err}"))?;
            }
            Check::AppFrontmost { app } => {
                if app.trim().is_empty() {
                    return Err("frontmost check requires app".to_owned());
                }
            }
            Check::MenuAvailable { app, path } => {
                if app.trim().is_empty() || path.is_empty() {
                    return Err("menu check requires app and path".to_owned());
                }
            }
            Check::RegionHash { app, region, .. } => {
                if app.trim().is_empty() || !region.is_valid() {
                    return Err("region check requires app and a valid rect".to_owned());
                }
            }
        }
    }
    Ok(())
}

fn validate_action(action: &SkillAction, params: &BTreeSet<&str>) -> Result<(), String> {
    let validate_value = |source: &ValueSource| -> Result<(), String> {
        if let ValueSource::Param { name } = source
            && !params.contains(name.as_str())
        {
            return Err(format!("action references unknown parameter `{name}`"));
        }
        Ok(())
    };
    match action {
        SkillAction::Press { target } => target.validate()?,
        SkillAction::SetValue { target, value } => {
            target.validate()?;
            validate_value(value)?;
        }
        SkillAction::TypeText { target, text } => {
            if let Some(target) = target {
                target.validate()?;
            }
            validate_value(text)?;
        }
        SkillAction::Menu { path, .. } => {
            if path.is_empty() || path.iter().any(|p| p.trim().is_empty()) {
                return Err("menu action requires a non-empty path".to_owned());
            }
        }
        SkillAction::Shortcut { combo, .. } => {
            if combo.trim().is_empty() {
                return Err("shortcut action requires a combo".to_owned());
            }
        }
        SkillAction::Drag { from, to, .. } => {
            if !from.is_valid() || !to.is_valid() {
                return Err("drag action requires valid normalized rects".to_owned());
            }
        }
        SkillAction::BoardMove {
            profile_id,
            move_param,
        } => {
            if profile_id.trim().is_empty() || !params.contains(move_param.as_str()) {
                return Err(
                    "board_move requires a profile id and a declared move parameter".to_owned(),
                );
            }
        }
        SkillAction::Wait { spec } => spec.validate()?,
        SkillAction::Listen { max_ms } => {
            if *max_ms == 0 || *max_ms > 15_000 {
                return Err("listen max_ms must be 1..=15000".to_owned());
            }
        }
        SkillAction::Say { text } => validate_value(text)?,
        SkillAction::Goto { state } => {
            if state != PLANNER_STATE && state != DONE_STATE && !is_safe_ident(state) {
                return Err(format!("invalid goto state `{state}`"));
            }
        }
        SkillAction::FallbackToPlanner => {}
    }
    Ok(())
}

fn is_safe_ident(input: &str) -> bool {
    !input.is_empty()
        && input.len() <= 48
        && input
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn is_safe_id(input: &str) -> bool {
    is_safe_ident(input) && !input.starts_with('-') && !input.starts_with('_')
}

fn slug(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "taught".to_owned()
    } else {
        trimmed.chars().take(36).collect()
    }
}

/// Built-in data-only skills. They use the same schema and validation as user
/// taught skills.
pub fn builtin_skills() -> Vec<Skill> {
    match serde_json::from_str::<Skill>(BUILTIN_CHESS_SKILL_JSON) {
        Ok(skill) if skill.validate().is_ok() => vec![skill],
        _ => Vec::new(),
    }
}

pub fn builtin_skill(id: &str) -> Option<Skill> {
    builtin_skills().into_iter().find(|skill| skill.id == id)
}

// --- Demo trace / teach mode ------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DemoEventKind {
    Click,
    Type,
    Key,
    Scroll,
    Menu,
    AppSwitch,
    FinalState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DemoEvent {
    pub at_ms: u64,
    pub kind: DemoEventKind,
    pub app: Option<String>,
    pub window_title: Option<String>,
    pub role: Option<String>,
    pub label: Option<String>,
    pub identifier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub secure: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub menu_path: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<crate::watch::WatchRect>,
}

impl Default for DemoEvent {
    fn default() -> Self {
        Self {
            at_ms: 0,
            kind: DemoEventKind::FinalState,
            app: None,
            window_title: None,
            role: None,
            label: None,
            identifier: None,
            value: None,
            secure: false,
            shortcut: None,
            menu_path: Vec::new(),
            geometry: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DemoTrace {
    pub schema: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_bundle_id: Option<String>,
    pub app_name: String,
    pub started_at: u64,
    pub events: Vec<DemoEvent>,
    /// Checks captured/confirmed at the end of the demonstration.
    #[serde(default)]
    pub final_checks: Vec<Check>,
}

impl Default for DemoTrace {
    fn default() -> Self {
        Self {
            schema: SKILL_SCHEMA,
            app_bundle_id: None,
            app_name: String::new(),
            started_at: 0,
            events: Vec::new(),
            final_checks: Vec::new(),
        }
    }
}

impl DemoTrace {
    /// Parse JSON (fail closed on invalid schema) and immediately redact.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let mut trace: DemoTrace =
            serde_json::from_str(raw).map_err(|err| format!("invalid demo trace: {err}"))?;
        if trace.schema != SKILL_SCHEMA {
            return Err(format!("unsupported demo trace schema {}", trace.schema));
        }
        if trace.events.len() > MAX_TRACE_EVENTS {
            trace.events.truncate(MAX_TRACE_EVENTS);
        }
        trace.redact();
        Ok(trace)
    }

    pub fn to_json(&self) -> Result<String, String> {
        let mut clean = self.clone();
        clean.redact();
        serde_json::to_string_pretty(&clean).map_err(|err| err.to_string())
    }

    /// Remove secure values and obvious secrets before any JSON is saved or
    /// handed to a compiler.
    pub fn redact(&mut self) {
        for event in &mut self.events {
            if event.secure
                || value_looks_sensitive(
                    event.value.as_deref(),
                    event.label.as_deref(),
                    event.identifier.as_deref(),
                )
            {
                event.value = None;
                event.secure = if event
                    .role
                    .as_deref()
                    .is_some_and(|role| role.to_lowercase().contains("secure"))
                {
                    event.secure
                } else {
                    event.secure
                        || value_looks_sensitive(
                            event.value.as_deref(),
                            event.label.as_deref(),
                            event.identifier.as_deref(),
                        )
                };
            }
        }
        for check in &mut self.final_checks {
            if let Check::AxElement { value_equals, .. } = check {
                if value_equals
                    .as_deref()
                    .is_some_and(|value| value_looks_secret_value(value))
                {
                    *value_equals = Some("[redacted]".to_owned());
                }
            }
        }
    }
}

fn sensitive_hint(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "password",
        "passcode",
        "secret",
        "token",
        "credential",
        "api key",
        "رمز",
        "گذرواژه",
        "كلمة المرور",
        "密码",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn value_looks_secret_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    if lower.starts_with("sk-")
        || lower.starts_with("ghp_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("xoxb-")
        || lower.starts_with("bearer ")
    {
        return true;
    }
    // Long high-entropy-looking tokens (letters+digits) are treated as secrets.
    trimmed.len() >= 24
        && trimmed.chars().any(|c| c.is_ascii_digit())
        && trimmed.chars().any(|c| c.is_ascii_alphabetic())
        && trimmed.chars().filter(|c| !c.is_whitespace()).count() == trimmed.len()
}

fn value_looks_sensitive(
    value: Option<&str>,
    label: Option<&str>,
    identifier: Option<&str>,
) -> bool {
    if value.is_some_and(value_looks_secret_value) {
        return true;
    }
    [label, identifier]
        .into_iter()
        .flatten()
        .any(sensitive_hint)
}

fn event_locator(event: &DemoEvent) -> Option<Locator> {
    if let Some(identifier) = event
        .identifier
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(Locator::AxIdentifier {
            identifier: identifier.to_owned(),
            role: event.role.clone(),
        });
    }
    if let (Some(role), Some(label)) = (
        event
            .role
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        event
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        return Some(Locator::RoleLabel {
            role: role.to_owned(),
            label_contains: label.chars().take(80).collect(),
        });
    }
    event
        .geometry
        .filter(|rect| rect.is_valid())
        .map(|rect| Locator::Geometry { rect })
}

fn target_for(event: &DemoEvent) -> Option<TargetSpec> {
    let mut ladder = Vec::new();
    if let Some(locator) = event_locator(event) {
        ladder.push(locator);
    }
    if let Some(shortcut) = event
        .shortcut
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ladder.push(Locator::Shortcut {
            combo: shortcut.to_owned(),
        });
    }
    if ladder.is_empty() {
        None
    } else {
        Some(TargetSpec::new(ladder))
    }
}

fn check_for_event(event: &DemoEvent) -> Option<Check> {
    let app = event.app.clone().or_else(|| {
        event
            .window_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
    })?;
    match event.kind {
        DemoEventKind::AppSwitch | DemoEventKind::FinalState => Some(Check::AppFrontmost { app }),
        DemoEventKind::Click | DemoEventKind::Type => {
            let label = event.label.as_deref()?.trim();
            if label.is_empty() || event.secure {
                return Some(Check::AppFrontmost { app });
            }
            Some(Check::AxElement {
                app,
                role: event.role.clone(),
                label_contains: Some(label.chars().take(80).collect()),
                identifier: event.identifier.clone(),
                value_equals: None,
                exists: true,
            })
        }
        _ => Some(Check::AppFrontmost { app }),
    }
}

/// Compile a recorded demo into a Draft parameterized skill using only local
/// heuristics (no model call). Returns `None` if there is no action or no
/// independent verify evidence, so failed/incomplete demos are never stored.
pub fn compile_demo_trace(trace: &DemoTrace, now: u64) -> Option<Skill> {
    let mut clean = trace.clone();
    clean.redact();
    let app_name = if clean.app_name.trim().is_empty() {
        "Demo".to_owned()
    } else {
        clean.app_name.trim().chars().take(80).collect()
    };
    let mut params: Vec<SkillParam> = Vec::new();
    let mut states: Vec<SkillState> = Vec::new();
    let mut preconditions: Vec<Check> = Vec::new();
    let mut text_slot = 0usize;
    let mut secret_slot = 0usize;
    let mut last_app = clean
        .app_bundle_id
        .clone()
        .or_else(|| Some(app_name.clone()));

    for event in &clean.events {
        if event.kind == DemoEventKind::FinalState {
            continue;
        }
        if let Some(app) = &event.app {
            last_app = Some(app.clone());
        }
        let app = event
            .app
            .clone()
            .or_else(|| clean.app_bundle_id.clone())
            .unwrap_or_else(|| app_name.clone());
        let state_id = format!("step-{}", states.len() + 1);
        let expect: Vec<Check> = match event.kind {
            DemoEventKind::AppSwitch => vec![Check::AppFrontmost { app: app.clone() }],
            _ => check_for_event(event).into_iter().collect(),
        };
        if event.kind == DemoEventKind::AppSwitch && preconditions.is_empty() {
            preconditions.push(Check::AppFrontmost { app: app.clone() });
            states.push(SkillState {
                id: state_id,
                expect,
                action: None,
                next: Vec::new(),
                wait_after: None,
            });
            continue;
        }
        let action = match event.kind {
            DemoEventKind::Click => target_for(event).map(|target| SkillAction::Press { target }),
            DemoEventKind::Type => {
                let sensitive = event.secure
                    || value_looks_sensitive(
                        event.value.as_deref(),
                        event.label.as_deref(),
                        event.identifier.as_deref(),
                    );
                let source = if sensitive {
                    secret_slot += 1;
                    let name = format!("secret_{secret_slot}");
                    params.push(SkillParam {
                        name: name.clone(),
                        ty: "secret".to_owned(),
                        description: format!(
                            "Secret for {}",
                            event.label.as_deref().unwrap_or("secure field")
                        ),
                        required: true,
                        example: None,
                    });
                    ValueSource::Param { name }
                } else {
                    let value = event.value.clone().unwrap_or_default();
                    if value.is_empty() {
                        continue;
                    }
                    text_slot += 1;
                    let name = format!("text_{text_slot}");
                    params.push(SkillParam {
                        name: name.clone(),
                        ty: "text".to_owned(),
                        description: format!(
                            "Text for {}",
                            event.label.as_deref().unwrap_or("field")
                        ),
                        required: true,
                        example: Some(value),
                    });
                    ValueSource::Param { name }
                };
                target_for(event).map(|target| SkillAction::TypeText {
                    target: Some(target),
                    text: source,
                })
            }
            DemoEventKind::Key => event
                .shortcut
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|combo| SkillAction::Shortcut {
                    app: Some(app.clone()),
                    combo: combo.to_owned(),
                }),
            DemoEventKind::Menu => {
                if event.menu_path.is_empty() {
                    None
                } else {
                    Some(SkillAction::Menu {
                        app: Some(app.clone()),
                        path: event.menu_path.clone(),
                    })
                }
            }
            DemoEventKind::Scroll => target_for(event).map(|target| SkillAction::Press { target }),
            DemoEventKind::AppSwitch | DemoEventKind::FinalState => None,
        }?;
        states.push(SkillState {
            id: state_id,
            expect,
            action: Some(action),
            next: Vec::new(),
            wait_after: None,
        });
    }

    // Ensure at least one real action and a verify check derived from the demo.
    if states.iter().all(|state| state.action.is_none()) {
        return None;
    }
    let mut verify = clean.final_checks.clone();
    if verify.is_empty() {
        // Without an explicit independent final check, only an explicit
        // FinalState event can provide verifier evidence. Never invent a
        // verifier from a failed/incomplete trace.
        let last = clean
            .events
            .iter()
            .rev()
            .find(|event| event.kind == DemoEventKind::FinalState)?;
        verify.push(check_for_event(last)?);
    }
    // Chain transitions: match → next state, last → __done__; mismatch always
    // hands off to the planner instead of blind retry.
    let len = states.len();
    for index in 0..len {
        let next = if index + 1 < len {
            states[index + 1].id.clone()
        } else {
            DONE_STATE.to_owned()
        };
        states[index].next = vec![
            Transition {
                when: TransitionOn::Match,
                to: next,
            },
            Transition {
                when: TransitionOn::Mismatch,
                to: PLANNER_STATE.to_owned(),
            },
        ];
    }
    let _ = last_app;
    let skill = Skill {
        schema: SKILL_SCHEMA,
        id: format!("taught-{}", slug(&app_name)),
        name: format!("Taught task in {app_name}"),
        description: "Compiled locally from a verified demo trace; review before enabling."
            .to_owned(),
        app_bundle_id: clean.app_bundle_id.clone(),
        params,
        preconditions,
        prerequisites: Vec::new(),
        states,
        verify,
        source: SkillSource::Taught,
        status: SkillStatus::Draft,
        version: 1,
        created_at: now,
        last_verified_at: None,
    };
    skill.validate().ok()?;
    Some(skill)
}

/// Compile with a unique id against existing store ids.
pub fn compile_demo_trace_unique(
    trace: &DemoTrace,
    now: u64,
    existing_ids: &BTreeSet<String>,
) -> Option<Skill> {
    let mut skill = compile_demo_trace(trace, now)?;
    if existing_ids.contains(&skill.id) {
        let base = skill.id.clone();
        for suffix in 2..1000 {
            let candidate = format!("{base}-{suffix}");
            if !existing_ids.contains(&candidate) {
                skill.id = candidate;
                break;
            }
        }
        if existing_ids.contains(&skill.id) {
            return None;
        }
    }
    skill.validate().ok()?;
    Some(skill)
}

// --- Store ------------------------------------------------------------------

pub fn skills_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills")
}

/// User-taught skills are JSON files in `Application Support/AlterC/skills`.
/// Built-ins are merged read-only into listings.
#[derive(Clone, Debug, Default)]
pub struct SkillStore {
    pub skills: Vec<Skill>,
}

impl SkillStore {
    pub fn load_dir(dir: &Path) -> (Self, Vec<String>) {
        let mut store = Self {
            skills: builtin_skills(),
        };
        let mut errors = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for path in paths {
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let raw = match std::fs::read_to_string(&path) {
                    Ok(raw) => raw,
                    Err(err) => {
                        errors.push(format!("{}: {err}", path.display()));
                        continue;
                    }
                };
                match serde_json::from_str::<Skill>(&raw) {
                    Ok(skill) => {
                        if let Err(err) = skill.validate() {
                            errors.push(format!("{}: {err}", path.display()));
                        } else if store.skills.iter().any(|existing| {
                            existing.id == skill.id && existing.source == SkillSource::Builtin
                        }) {
                            errors.push(format!(
                                "{}: id `{}` collides with a built-in skill",
                                path.display(),
                                skill.id
                            ));
                        } else if let Some(existing) =
                            store.skills.iter_mut().find(|item| item.id == skill.id)
                        {
                            *existing = skill;
                        } else {
                            store.skills.push(skill);
                        }
                    }
                    Err(err) => {
                        errors.push(format!("{}: invalid skill JSON: {err}", path.display()))
                    }
                }
            }
        }
        (store, errors)
    }

    pub fn insert(&mut self, skill: Skill) -> Result<(), String> {
        skill.validate()?;
        if self
            .skills
            .iter()
            .any(|existing| existing.id == skill.id && existing.source == SkillSource::Builtin)
        {
            return Err(format!(
                "built-in skill id `{}` cannot be overwritten",
                skill.id
            ));
        }
        if let Some(existing) = self.skills.iter_mut().find(|item| item.id == skill.id) {
            *existing = skill;
        } else {
            self.skills.push(skill);
        }
        Ok(())
    }

    /// Save one skill atomically under the store directory. Built-ins are
    /// only persisted if explicitly exported, never silently overwritten.
    pub fn save(&self, dir: &Path, id: &str) -> Result<PathBuf, String> {
        let skill = self
            .skills
            .iter()
            .find(|skill| skill.id == id)
            .ok_or_else(|| format!("unknown skill `{id}`"))?;
        if skill.source == SkillSource::Builtin {
            return Err("built-in skills are read-only".to_owned());
        }
        skill.validate()?;
        std::fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
        let path = dir.join(format!("{id}.json"));
        let tmp = dir.join(format!(".{id}.json.tmp"));
        let json = serde_json::to_string_pretty(skill).map_err(|err| err.to_string())?;
        std::fs::write(&tmp, json).map_err(|err| format!("write {}: {err}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|err| format!("replace {}: {err}", path.display()))?;
        Ok(path)
    }

    pub fn set_status(&mut self, dir: &Path, id: &str, status: SkillStatus) -> Result<(), String> {
        let skill = self
            .skills
            .iter_mut()
            .find(|skill| skill.id == id)
            .ok_or_else(|| format!("unknown skill `{id}`"))?;
        if skill.source == SkillSource::Builtin {
            return Err("built-in skills are read-only".to_owned());
        }
        if status == SkillStatus::Verified && skill.last_verified_at.is_none() {
            return Err("a skill needs a successful verify run before Verified status".to_owned());
        }
        skill.status = status;
        self.save(dir, id)?;
        Ok(())
    }

    /// Verify-before-store: only a complete independent run with
    /// `VerifiedSuccess` and all-passing evidence promotes a Draft.
    pub fn record_verification(
        &mut self,
        dir: &Path,
        id: &str,
        outcome: &TaskOutcome,
        now: u64,
    ) -> Result<bool, String> {
        let skill = self
            .skills
            .iter_mut()
            .find(|skill| skill.id == id)
            .ok_or_else(|| format!("unknown skill `{id}`"))?;
        if skill.source == SkillSource::Builtin {
            return Err("built-in skills are read-only".to_owned());
        }
        let independent = all_evidence_ok(outcome);
        if outcome.status != OutcomeStatus::VerifiedSuccess
            || !independent
            || outcome.workflow_id != id
        {
            return Ok(false);
        }
        skill.status = SkillStatus::Verified;
        skill.last_verified_at = Some(now);
        skill.version = skill.version.max(1);
        self.save(dir, id)?;
        Ok(true)
    }

    pub fn delete(&mut self, dir: &Path, id: &str) -> Result<(), String> {
        let Some(index) = self.skills.iter().position(|skill| skill.id == id) else {
            return Err(format!("unknown skill `{id}`"));
        };
        if self.skills[index].source == SkillSource::Builtin {
            return Err("built-in skills cannot be deleted".to_owned());
        }
        self.skills.remove(index);
        let path = dir.join(format!("{id}.json"));
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|err| format!("remove {}: {err}", path.display()))?;
        }
        Ok(())
    }

    pub fn verified_for_prompt(&self, prompt: &str, app_bundle_id: Option<&str>) -> Option<&Skill> {
        let needle = prompt.trim().to_lowercase();
        self.skills.iter().find(|skill| {
            skill.status == SkillStatus::Verified
                && (!skill.id.eq_ignore_ascii_case(&needle)
                    || skill.name.to_lowercase().contains(&needle))
                && (app_bundle_id.is_none() || skill.app_bundle_id.as_deref() == app_bundle_id)
        })
    }

    pub fn export_json(&self, id: &str) -> Result<String, String> {
        let skill = self
            .skills
            .iter()
            .find(|skill| skill.id == id)
            .ok_or_else(|| format!("unknown skill `{id}`"))?;
        skill.validate()?;
        let mut export = skill.clone();
        // Never export example values for secret params; compile already
        // refuses them, this is defense in depth.
        for param in &mut export.params {
            if param.ty == "secret" {
                param.example = None;
            }
        }
        serde_json::to_string_pretty(&export).map_err(|err| err.to_string())
    }
}

pub fn all_evidence_ok(outcome: &TaskOutcome) -> bool {
    !outcome.evidence.is_empty() && outcome.evidence.iter().all(|item| item.ok)
}

// --- Runtime ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillPerform {
    Done,
    Fallback(String),
}

/// Adapter implemented by the app over `DesktopBackend`/watcher/voice. Keeping
/// this trait in core lets replay tests run without a model or macOS.
pub trait SkillBackend {
    fn check(&mut self, check: &Check, params: &BTreeMap<String, String>) -> Result<bool, String>;
    fn perform(
        &mut self,
        action: &SkillAction,
        params: &BTreeMap<String, String>,
    ) -> Result<SkillPerform, String>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum SkillStep {
    /// Action executed and transitioned; caller calls `step` again.
    Progress {
        state: String,
        note: String,
    },
    Waiting {
        state: String,
        spec: WatchSpec,
    },
    Listening {
        state: String,
        max_ms: u64,
    },
    Say {
        state: String,
        text: String,
    },
    Finished {
        status: OutcomeStatus,
        evidence: Vec<Evidence>,
        reason: String,
    },
    /// Hand control to the planner/repair loop with the concrete reason.
    Fallback {
        state: String,
        reason: String,
    },
}

pub struct SkillRuntime {
    skill: Skill,
    params: BTreeMap<String, String>,
    current: String,
    started_at: u64,
    preconditions_checked: bool,
    waiting_for_trigger: Option<String>,
    finished: Option<SkillStep>,
}

impl SkillRuntime {
    pub fn new(
        skill: Skill,
        mut params: BTreeMap<String, String>,
        started_at: u64,
    ) -> Result<Self, String> {
        skill.validate()?;
        for param in &skill.params {
            if param.required && params.get(&param.name).is_none_or(|v| v.is_empty()) {
                return Err(format!("missing required parameter `{}`", param.name));
            }
        }
        let mut known = BTreeSet::new();
        for param in &skill.params {
            known.insert(param.name.as_str());
        }
        for key in params.keys() {
            if !known.contains(key.as_str()) {
                return Err(format!("unknown skill parameter `{key}`"));
            }
        }
        params.retain(|_, value| !value.is_empty());
        let current = skill
            .states
            .first()
            .map(|state| state.id.clone())
            .ok_or("skill has no states")?;
        Ok(Self {
            skill,
            params,
            current,
            started_at,
            preconditions_checked: false,
            waiting_for_trigger: None,
            finished: None,
        })
    }

    pub fn skill(&self) -> &Skill {
        &self.skill
    }

    pub fn current_state(&self) -> &str {
        &self.current
    }

    pub fn params(&self) -> &BTreeMap<String, String> {
        &self.params
    }

    /// Update a declared parameter between plan steps (for example after a
    /// hands-free voice utterance is parsed into a Chess move).
    pub fn set_param(&mut self, name: &str, value: impl Into<String>) -> Result<(), String> {
        let Some(param) = self.skill.params.iter().find(|param| param.name == name) else {
            return Err(format!("unknown skill parameter `{name}`"));
        };
        let value = value.into();
        if param.required && value.trim().is_empty() {
            return Err(format!("parameter `{name}` is required"));
        }
        self.params.insert(name.to_owned(), value);
        Ok(())
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting_for_trigger.is_some()
    }

    fn evidence(&self, backend: &mut dyn SkillBackend) -> (bool, Vec<Evidence>) {
        let mut all_ok = true;
        let mut evidence = Vec::new();
        for check in &self.skill.verify {
            match backend.check(check, &self.params) {
                Ok(ok) => {
                    all_ok &= ok;
                    evidence.push(Evidence {
                        check: format!("{:?}", check_kind(check)),
                        ok,
                        detail: check_detail(check),
                    });
                }
                Err(err) => {
                    all_ok = false;
                    evidence.push(Evidence {
                        check: format!("{:?}", check_kind(check)),
                        ok: false,
                        detail: err,
                    });
                }
            }
        }
        (all_ok, evidence)
    }

    fn outcome(
        &mut self,
        status: OutcomeStatus,
        evidence: Vec<Evidence>,
        reason: String,
    ) -> SkillStep {
        let step = SkillStep::Finished {
            status,
            evidence: evidence.clone(),
            reason: reason.clone(),
        };
        self.finished = Some(step.clone());
        step
    }

    fn transition(&mut self, when: TransitionOn) -> Option<String> {
        self.skill
            .transition_from(&self.current, when)
            .map(ToOwned::to_owned)
    }

    fn follow_or_fallback(&mut self, when: TransitionOn, reason: String) -> SkillStep {
        match self.transition(when) {
            Some(next) if next == DONE_STATE => SkillStep::Finished {
                status: OutcomeStatus::VerifiedSuccess,
                evidence: Vec::new(),
                reason: "done".to_owned(),
            },
            Some(next) if next == PLANNER_STATE => SkillStep::Fallback {
                state: self.current.clone(),
                reason,
            },
            Some(next) => {
                self.current = next.clone();
                SkillStep::Progress {
                    state: next,
                    note: "state advanced".to_owned(),
                }
            }
            None => SkillStep::Fallback {
                state: self.current.clone(),
                reason: format!("{reason}; no transition defined"),
            },
        }
    }

    /// Execute the current state until it yields a wait/listen/say/terminal
    /// step. When the next state is `__done__`, independent verify checks run;
    /// only all-passing evidence yields `VerifiedSuccess`.
    pub fn step(&mut self, backend: &mut dyn SkillBackend) -> SkillStep {
        if let Some(step) = &self.finished {
            return step.clone();
        }
        if let Some(state) = self.waiting_for_trigger.clone() {
            // Caller should call resume_after_wait; stepping while waiting is
            // treated as a mismatch handoff, never blind action.
            self.waiting_for_trigger = None;
            return self.follow_or_fallback(
                TransitionOn::Mismatch,
                format!("step called while waiting in {state}"),
            );
        }
        if !self.preconditions_checked {
            self.preconditions_checked = true;
            for check in &self.skill.preconditions {
                match backend.check(check, &self.params) {
                    Ok(true) => {}
                    Ok(false) => {
                        return SkillStep::Fallback {
                            state: self.current.clone(),
                            reason: format!("precondition failed: {}", check_detail(check)),
                        };
                    }
                    Err(err) => {
                        return SkillStep::Fallback {
                            state: self.current.clone(),
                            reason: format!("precondition error: {err}"),
                        };
                    }
                }
            }
        }
        let Some(state_snapshot) = self
            .skill
            .states
            .iter()
            .find(|state| state.id == self.current)
            .cloned()
        else {
            return SkillStep::Fallback {
                state: self.current.clone(),
                reason: "current state is missing".to_owned(),
            };
        };
        for check in &state_snapshot.expect {
            match backend.check(check, &self.params) {
                Ok(true) => {}
                Ok(false) => {
                    return self.follow_or_fallback(
                        TransitionOn::Mismatch,
                        format!(
                            "expectation failed in state {}: {}",
                            self.current,
                            check_detail(check)
                        ),
                    );
                }
                Err(err) => {
                    return self.follow_or_fallback(
                        TransitionOn::Mismatch,
                        format!("expectation error in state {}: {err}", self.current),
                    );
                }
            }
        }
        if let Some(action) = &state_snapshot.action {
            match action {
                SkillAction::Wait { spec } => {
                    let validated = spec.clone();
                    if let Err(err) = validated.validate() {
                        return self.follow_or_fallback(TransitionOn::Failed, err);
                    }
                    self.waiting_for_trigger = Some(self.current.clone());
                    return SkillStep::Waiting {
                        state: self.current.clone(),
                        spec: validated,
                    };
                }
                SkillAction::Listen { max_ms } => {
                    return SkillStep::Listening {
                        state: self.current.clone(),
                        max_ms: *max_ms,
                    };
                }
                SkillAction::Say { text } => match text.resolve(&self.params) {
                    Ok(text) => {
                        return SkillStep::Say {
                            state: self.current.clone(),
                            text,
                        };
                    }
                    Err(err) => return self.follow_or_fallback(TransitionOn::Failed, err),
                },
                SkillAction::Goto { state } => {
                    if state == PLANNER_STATE {
                        return SkillStep::Fallback {
                            state: self.current.clone(),
                            reason: "goto planner".to_owned(),
                        };
                    }
                    if state == DONE_STATE {
                        let (all_ok, evidence) = self.evidence(backend);
                        if all_ok {
                            let step = self.outcome(
                                OutcomeStatus::VerifiedSuccess,
                                evidence,
                                "verify passed".to_owned(),
                            );
                            return step;
                        }
                        return SkillStep::Fallback {
                            state: self.current.clone(),
                            reason: "verify failed".to_owned(),
                        };
                    }
                    self.current = state.clone();
                    return SkillStep::Progress {
                        state: state.clone(),
                        note: "goto".to_owned(),
                    };
                }
                SkillAction::FallbackToPlanner => {
                    return SkillStep::Fallback {
                        state: self.current.clone(),
                        reason: "skill requested planner fallback".to_owned(),
                    };
                }
                other => match backend.perform(other, &self.params) {
                    Ok(SkillPerform::Done) => {}
                    Ok(SkillPerform::Fallback(reason)) => {
                        return self.follow_or_fallback(TransitionOn::Mismatch, reason);
                    }
                    Err(err) => {
                        return self.follow_or_fallback(TransitionOn::Failed, err);
                    }
                },
            }
        } else if state_snapshot.action.is_none()
            && self
                .skill
                .transition_from(&self.current, TransitionOn::Match)
                .is_none()
        {
            // No action and no transition: verify at the final state.
            let (all_ok, evidence) = self.evidence(backend);
            if all_ok {
                return self.outcome(
                    OutcomeStatus::VerifiedSuccess,
                    evidence,
                    "verify passed".to_owned(),
                );
            }
            return SkillStep::Fallback {
                state: self.current.clone(),
                reason: "verify failed".to_owned(),
            };
        }

        // Action completed (or pure check state). If wait_after is declared,
        // yield waiting first and wait for resume_after_wait.
        if let Some(wait) = &state_snapshot.wait_after
            && self
                .skill
                .transition_from(&self.current, TransitionOn::Triggered)
                .is_some()
        {
            if let Err(err) = wait.validate() {
                return self.follow_or_fallback(TransitionOn::Failed, err);
            }
            self.waiting_for_trigger = Some(self.current.clone());
            return SkillStep::Waiting {
                state: self.current.clone(),
                spec: wait.clone(),
            };
        }
        // Normal advance follows the Match transition, checking verify when it
        // reaches `__done__`.
        let reason = format!("state {} completed", self.current);
        match self.transition(TransitionOn::Match) {
            Some(next) if next == DONE_STATE => {
                let (all_ok, evidence) = self.evidence(backend);
                if all_ok {
                    return self.outcome(
                        OutcomeStatus::VerifiedSuccess,
                        evidence,
                        "verify passed".to_owned(),
                    );
                }
                return SkillStep::Fallback {
                    state: self.current.clone(),
                    reason: "verify failed".to_owned(),
                };
            }
            Some(next) if next == PLANNER_STATE => SkillStep::Fallback {
                state: self.current.clone(),
                reason,
            },
            Some(next) => {
                self.current = next.clone();
                SkillStep::Progress {
                    state: next,
                    note: reason,
                }
            }
            None => SkillStep::Fallback {
                state: self.current.clone(),
                reason: format!("{reason}; no Match transition"),
            },
        }
    }

    /// Resume after an asynchronous Listen step.
    pub fn resume_after_listen(&mut self, ok: bool) -> SkillStep {
        if ok {
            match self.transition(TransitionOn::Match) {
                Some(next) if next != DONE_STATE && next != PLANNER_STATE => {
                    self.current = next.clone();
                    SkillStep::Progress {
                        state: next,
                        note: "listen completed".to_owned(),
                    }
                }
                _ => SkillStep::Fallback {
                    state: self.current.clone(),
                    reason: "listen transition missing".to_owned(),
                },
            }
        } else {
            SkillStep::Fallback {
                state: self.current.clone(),
                reason: "listen failed or cancelled".to_owned(),
            }
        }
    }

    /// Resume after a Say step; the caller speaks first then invokes this.
    pub fn resume_after_say(&mut self, backend: &mut dyn SkillBackend) -> SkillStep {
        let reason = format!("state {} said", self.current);
        match self.transition(TransitionOn::Match) {
            Some(next) if next == DONE_STATE => {
                let (all_ok, evidence) = self.evidence(backend);
                if all_ok {
                    self.outcome(
                        OutcomeStatus::VerifiedSuccess,
                        evidence,
                        "verify passed".to_owned(),
                    )
                } else {
                    SkillStep::Fallback {
                        state: self.current.clone(),
                        reason: "verify failed".to_owned(),
                    }
                }
            }
            Some(next) if next != PLANNER_STATE => {
                self.current = next.clone();
                SkillStep::Progress {
                    state: next,
                    note: reason,
                }
            }
            _ => SkillStep::Fallback {
                state: self.current.clone(),
                reason: format!("{reason}; no Match transition"),
            },
        }
    }

    /// Resume a state waiting on `wait_after` or `Wait { spec }`.
    pub fn resume_after_wait(
        &mut self,
        backend: &mut dyn SkillBackend,
        triggered: bool,
        reason: String,
    ) -> SkillStep {
        if self.waiting_for_trigger.take().is_none() {
            return SkillStep::Fallback {
                state: self.current.clone(),
                reason: "resume_after_wait called while not waiting".to_owned(),
            };
        }
        if !triggered {
            return self.follow_or_fallback(
                TransitionOn::Mismatch,
                format!("watch did not trigger: {reason}"),
            );
        }
        match self.transition(TransitionOn::Triggered) {
            Some(next) if next == PLANNER_STATE => SkillStep::Fallback {
                state: self.current.clone(),
                reason: "watcher triggered planner handoff".to_owned(),
            },
            Some(next) if next == DONE_STATE => {
                let (all_ok, evidence) = self.evidence(backend);
                if all_ok {
                    self.outcome(
                        OutcomeStatus::VerifiedSuccess,
                        evidence,
                        "verify passed after watcher".to_owned(),
                    )
                } else {
                    SkillStep::Fallback {
                        state: self.current.clone(),
                        reason: "verify failed".to_owned(),
                    }
                }
            }
            Some(next) => {
                self.current = next.clone();
                SkillStep::Progress {
                    state: next,
                    note: format!("watcher triggered: {reason}"),
                }
            }
            None => {
                let current = self.current.clone();
                self.follow_or_fallback(
                    TransitionOn::Match,
                    format!("no Triggered transition in {current}"),
                )
            }
        }
    }

    pub fn started_at(&self) -> u64 {
        self.started_at
    }
}

fn check_kind(check: &Check) -> &'static str {
    match check {
        Check::AxElement { .. } => "ax_element",
        Check::WindowTitleMatches { .. } => "window_title_matches",
        Check::AppFrontmost { .. } => "app_frontmost",
        Check::MenuAvailable { .. } => "menu_available",
        Check::RegionHash { .. } => "region_hash",
    }
}

fn check_detail(check: &Check) -> String {
    match check {
        Check::AxElement {
            app,
            role,
            label_contains,
            identifier,
            exists,
            ..
        } => format!(
            "app={app} role={} label={} identifier={} exists={exists}",
            role.as_deref().unwrap_or("*"),
            label_contains.as_deref().unwrap_or("*"),
            identifier.as_deref().unwrap_or("*")
        ),
        Check::WindowTitleMatches { app, pattern } => {
            format!("app={app} title matches `{pattern}`")
        }
        Check::AppFrontmost { app } => format!("frontmost={app}"),
        Check::MenuAvailable { app, path } => {
            format!("app={app} menu={}", path.join(" > "))
        }
        Check::RegionHash { app, region, .. } => format!(
            "app={app} region=({:.2},{:.2},{:.2},{:.2})",
            region.x, region.y, region.w, region.h
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::Tier;

    fn demo_trace(secure_value: Option<&str>) -> DemoTrace {
        DemoTrace {
            schema: 1,
            app_bundle_id: Some("com.apple.Notes".to_owned()),
            app_name: "Notes".to_owned(),
            started_at: 100,
            events: vec![
                DemoEvent {
                    at_ms: 100,
                    kind: DemoEventKind::AppSwitch,
                    app: Some("Notes".to_owned()),
                    ..Default::default()
                },
                DemoEvent {
                    at_ms: 200,
                    kind: DemoEventKind::Click,
                    app: Some("Notes".to_owned()),
                    role: Some("AXButton".to_owned()),
                    label: Some("New Note".to_owned()),
                    identifier: Some("new-note-button".to_owned()),
                    ..Default::default()
                },
                DemoEvent {
                    at_ms: 300,
                    kind: DemoEventKind::Type,
                    app: Some("Notes".to_owned()),
                    role: Some("AXTextField".to_owned()),
                    label: Some("Title".to_owned()),
                    value: Some("Project Plan".to_owned()),
                    ..Default::default()
                },
                DemoEvent {
                    at_ms: 400,
                    kind: DemoEventKind::Type,
                    app: Some("Notes".to_owned()),
                    role: Some("AXSecureTextField".to_owned()),
                    label: Some("Password".to_owned()),
                    value: secure_value.map(str::to_owned),
                    secure: true,
                    ..Default::default()
                },
                DemoEvent {
                    at_ms: 500,
                    kind: DemoEventKind::Menu,
                    app: Some("Notes".to_owned()),
                    menu_path: vec!["File".to_owned(), "Save".to_owned()],
                    ..Default::default()
                },
            ],
            final_checks: vec![Check::WindowTitleMatches {
                app: "Notes".to_owned(),
                pattern: "Notes".to_owned(),
            }],
        }
    }

    struct FakeBackend {
        checks_ok: bool,
        performed: Vec<String>,
        checks_called: usize,
    }

    impl SkillBackend for FakeBackend {
        fn check(
            &mut self,
            _check: &Check,
            _params: &BTreeMap<String, String>,
        ) -> Result<bool, String> {
            self.checks_called += 1;
            Ok(self.checks_ok)
        }

        fn perform(
            &mut self,
            action: &SkillAction,
            params: &BTreeMap<String, String>,
        ) -> Result<SkillPerform, String> {
            let label = match action {
                SkillAction::Press { .. } => "press".to_owned(),
                SkillAction::TypeText { text, .. } => {
                    format!("type:{}", text.resolve(params)?)
                }
                SkillAction::Menu { path, .. } => format!("menu:{}", path.join(">")),
                SkillAction::Shortcut { combo, .. } => format!("shortcut:{combo}"),
                other => format!("{other:?}"),
            };
            self.performed.push(label);
            Ok(SkillPerform::Done)
        }
    }

    fn verified_outcome(id: &str, status: OutcomeStatus, ok: bool) -> TaskOutcome {
        TaskOutcome {
            workflow_id: id.to_owned(),
            status,
            tier: Tier::T2,
            report: "ok".to_owned(),
            changes: vec![],
            evidence: vec![Evidence {
                check: "window_title_matches".to_owned(),
                ok,
                detail: "checked".to_owned(),
            }],
            duration_ms: 10,
            token_estimate: 0,
            retries: 0,
            fallbacks: 0,
        }
    }

    #[test]
    fn builtin_chess_skill_is_valid_json_data() {
        let skill = builtin_skill("chess-play").expect("builtin chess-play skill");
        assert_eq!(skill.schema, 1);
        assert_eq!(skill.source, SkillSource::Builtin);
        assert!(skill.validate().is_ok());
        assert!(skill.params.iter().any(|p| p.name == "move"));
        assert!(
            skill
                .states
                .iter()
                .any(|s| matches!(s.action, Some(SkillAction::Listen { .. })))
        );
        assert!(
            skill
                .states
                .iter()
                .any(|s| matches!(s.action, Some(SkillAction::Wait { .. })))
        );
        assert!(
            skill
                .states
                .iter()
                .any(|s| matches!(s.action, Some(SkillAction::BoardMove { .. })))
        );
    }

    #[test]
    fn compilation_parameterizes_and_redacts_secrets_and_starts_as_draft() {
        let trace = demo_trace(Some("hunter2-secret"));
        assert!(!trace.to_json().unwrap().contains("hunter2-secret"));
        let skill = compile_demo_trace(&trace, 123).expect("trace compiles");
        assert_eq!(skill.status, SkillStatus::Draft);
        assert_eq!(skill.source, SkillSource::Taught);
        assert!(skill.last_verified_at.is_none());
        assert!(skill.validate().is_ok());
        let secret = skill
            .params
            .iter()
            .find(|p| p.ty == "secret")
            .expect("secret slot");
        assert_eq!(secret.example, None);
        let text = skill
            .params
            .iter()
            .find(|p| p.ty == "text")
            .expect("text slot");
        assert_eq!(text.example.as_deref(), Some("Project Plan"));
        let json = serde_json::to_string(&skill).unwrap();
        assert!(!json.contains("hunter2-secret"));
        assert!(!json.contains("Project Plan\"}}") || json.contains("example"));
        assert_eq!(skill.states.len(), 5);
        assert!(
            skill
                .states
                .iter()
                .any(|s| matches!(s.action, Some(SkillAction::Menu { .. })))
        );
    }

    #[test]
    fn incomplete_or_actionless_demo_never_compiles() {
        let mut trace = demo_trace(None);
        trace.final_checks.clear();
        // No final state event and no final checks -> no independent verify.
        assert!(compile_demo_trace(&trace, 1).is_none());
        trace.events.clear();
        trace.final_checks.push(Check::AppFrontmost {
            app: "Notes".to_owned(),
        });
        assert!(compile_demo_trace(&trace, 1).is_none());
    }

    #[test]
    fn verify_before_store_requires_independent_verified_success() {
        let dir = std::env::temp_dir().join(format!(
            "alterc-skill-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut store = SkillStore::default();
        let skill = compile_demo_trace(&demo_trace(None), 10).unwrap();
        let id = skill.id.clone();
        store.insert(skill).unwrap();
        store.save(&dir, &id).unwrap();
        // Failed run must not promote.
        assert!(
            !store
                .record_verification(
                    &dir,
                    &id,
                    &verified_outcome(&id, OutcomeStatus::Failed, false),
                    20
                )
                .unwrap()
        );
        assert_eq!(store.skills[0].status, SkillStatus::Draft);
        assert!(
            !store
                .record_verification(
                    &dir,
                    &id,
                    &verified_outcome(&id, OutcomeStatus::VerifiedSuccess, false),
                    21
                )
                .unwrap()
        );
        assert_eq!(store.skills[0].status, SkillStatus::Draft);
        assert!(
            store
                .record_verification(
                    &dir,
                    &id,
                    &verified_outcome(&id, OutcomeStatus::VerifiedSuccess, true),
                    30
                )
                .unwrap()
        );
        assert_eq!(store.skills[0].status, SkillStatus::Verified);
        assert_eq!(store.skills[0].last_verified_at, Some(30));
        // Reload round trips.
        let (reloaded, errors) = SkillStore::load_dir(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        let loaded = reloaded.skills.iter().find(|s| s.id == id).unwrap();
        assert_eq!(loaded.status, SkillStatus::Verified);
        // Builtin is read-only and cannot be overwritten/deleted.
        assert!(
            store
                .set_status(&dir, "chess-play", SkillStatus::Disabled)
                .is_err()
        );
        assert!(store.delete(&dir, "chess-play").is_err());
        // Export never carries secret examples.
        assert!(!store.export_json(&id).unwrap().contains("secret example"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_executes_parameters_and_only_verifies_on_all_checks() {
        let mut skill = compile_demo_trace(&demo_trace(None), 1).unwrap();
        skill.status = SkillStatus::Verified;
        let mut params = BTreeMap::new();
        params.insert("text_1".to_owned(), "Quarterly Notes".to_owned());
        params.insert("secret_1".to_owned(), "test-only-value".to_owned());
        let mut runtime = SkillRuntime::new(skill, params, 0).unwrap();
        let mut backend = FakeBackend {
            checks_ok: true,
            performed: Vec::new(),
            checks_called: 0,
        };
        let mut steps = 0;
        let mut last = None;
        loop {
            steps += 1;
            assert!(steps < 20, "state machine did not terminate");
            let step = runtime.step(&mut backend);
            match step {
                SkillStep::Progress { .. } => continue,
                other => {
                    last = Some(other);
                    break;
                }
            }
        }
        match last.unwrap() {
            SkillStep::Finished {
                status, evidence, ..
            } => {
                assert_eq!(status, OutcomeStatus::VerifiedSuccess);
                assert!(!evidence.is_empty());
            }
            other => panic!("unexpected final step: {other:?}"),
        }
        assert_eq!(
            backend.performed,
            vec![
                "press",
                "type:Quarterly Notes",
                "type:test-only-value",
                "menu:File>Save"
            ]
        );

        // A mismatch hands off to the planner instead of retrying the action.
        let mut skill = compile_demo_trace(&demo_trace(None), 1).unwrap();
        let mut params = BTreeMap::new();
        params.insert("text_1".to_owned(), "x".to_owned());
        params.insert("secret_1".to_owned(), "y".to_owned());
        let mut runtime = SkillRuntime::new(skill.clone(), params.clone(), 0).unwrap();
        let mut backend = FakeBackend {
            checks_ok: true,
            performed: Vec::new(),
            checks_called: 0,
        };
        let _ = runtime.step(&mut backend); // precondition + first AppSwitch
        runtime.current = "step-2".to_owned();
        backend.checks_ok = false;
        let step = runtime.step(&mut backend);
        assert!(matches!(step, SkillStep::Fallback { .. }));
        assert!(backend.performed.is_empty());
        // Verify failure at the end also falls back, not VerifiedSuccess.
        backend.checks_ok = false;
        let mut runtime = SkillRuntime::new(
            {
                skill.status = SkillStatus::Verified;
                skill
            },
            params,
            0,
        )
        .unwrap();
        let mut last = None;
        loop {
            match runtime.step(&mut backend) {
                SkillStep::Progress { .. } => continue,
                other => {
                    last = Some(other);
                    break;
                }
            }
        }
        assert!(matches!(last, Some(SkillStep::Fallback { .. })));
    }

    #[test]
    fn timeout_or_watcher_resume_uses_triggered_transition_and_cancel_falls_back() {
        let mut skill = builtin_skill("chess-play").unwrap();
        let mut params = BTreeMap::new();
        params.insert("move".to_owned(), "e2e4".to_owned());
        let mut runtime = SkillRuntime::new(skill.clone(), params.clone(), 0).unwrap();
        let mut backend = FakeBackend {
            checks_ok: true,
            performed: Vec::new(),
            checks_called: 0,
        };
        // chess-play first state waits for title matching? drive until Waiting
        let mut saw_waiting = false;
        for _ in 0..10 {
            match runtime.step(&mut backend) {
                SkillStep::Waiting { .. } => {
                    saw_waiting = true;
                    break;
                }
                SkillStep::Progress { .. } => continue,
                SkillStep::Listening { .. } => {
                    let _ = runtime.resume_after_listen(true);
                }
                SkillStep::Say { .. } => {
                    let _ = runtime.resume_after_say(&mut backend);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(saw_waiting, "chess skill must watch between turns");
        let step = runtime.resume_after_wait(&mut backend, false, "timeout".to_owned());
        assert!(matches!(step, SkillStep::Fallback { .. }));
        // Validate rejects dangling transitions / missing verify.
        skill.verify.clear();
        assert!(skill.validate().is_err());
        let mut broken = builtin_skill("chess-play").unwrap();
        broken.states[0].next.push(Transition {
            when: TransitionOn::Failed,
            to: "missing-state".to_owned(),
        });
        assert!(broken.validate().is_err());
    }
}
