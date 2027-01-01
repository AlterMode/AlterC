// SPDX-License-Identifier: AGPL-3.0-or-later
//! Live task-session runtime: event-driven watchers, skill execution over the
//! in-process `DesktopBackend`, and the hands-free voice loop. The planner
//! (LLM) is not called by a healthy skill replay or while Waiting.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use alterc_core::chess::{
    AppProfile, ChessMove, move_drag_rects, parse_ax_piece_label, parse_spoken_move,
    validate_move_with_ax_pieces,
};
use alterc_core::interaction::{ControlWaitOwner, Prerequisite, WaitOutcome, WaitSet, WakeReason};
use alterc_core::policy::{Evidence, OutcomeStatus, TaskOutcome, Tier};
use alterc_core::session::{SessionState, SessionTurn, TaskSession};
use alterc_core::skill::{
    Check, Locator, Skill, SkillAction, SkillBackend, SkillPerform, SkillRuntime, SkillStep,
    TargetSpec,
};
use alterc_core::watch::{WatchEvent, WatchRect, WatchSpec};
use alterc_gui::{
    Action, ActionPlan, DesktopBackend, ElementRef, GuiError, ObserveRequest, Rect, Step,
};

/// Adapter from the desktop backend to the core skill runtime.
pub struct BackendSkillBackend {
    pub backend: Arc<dyn DesktopBackend>,
    pub app: String,
    pub allow_screenshots: bool,
    /// Test seam: when set, AppFrontmost checks compare against this name
    /// instead of shelling out to lsappinfo.
    pub frontmost_override: Option<String>,
    pub profile_override: Option<AppProfile>,
}

impl BackendSkillBackend {
    pub fn new(backend: Arc<dyn DesktopBackend>, app: impl Into<String>) -> Self {
        Self {
            backend,
            app: app.into(),
            allow_screenshots: false,
            frontmost_override: None,
            profile_override: None,
        }
    }

    fn app_for_check<'a>(&'a self, app: &'a str) -> &'a str {
        if app.trim().is_empty() {
            &self.app
        } else {
            app
        }
    }

    fn observe(&self, app: &str) -> Result<alterc_gui::Observation, String> {
        self.backend
            .observe(&ObserveRequest::new(self.app_for_check(app)))
            .map_err(|err| err.to_string())
    }

    fn resolve_locator(
        &self,
        obs: &alterc_gui::Observation,
        locator: &Locator,
    ) -> Result<Option<ElementRef>, String> {
        let found = match locator {
            Locator::AxIdentifier { identifier, role } => obs.elements.iter().find(|element| {
                element
                    .identifier
                    .as_deref()
                    .is_some_and(|id| id == identifier)
                    && role
                        .as_deref()
                        .is_none_or(|wanted| element.role.eq_ignore_ascii_case(wanted))
            }),
            Locator::RoleLabel {
                role,
                label_contains,
            } => {
                let needle = label_contains.to_lowercase();
                obs.elements.iter().find(|element| {
                    let role_ok = element.role.eq_ignore_ascii_case(role)
                        || element
                            .role
                            .eq_ignore_ascii_case(role.strip_prefix("AX").unwrap_or(role));
                    let label_ok = element
                        .label
                        .as_deref()
                        .map(|label| label.to_lowercase().contains(&needle))
                        .unwrap_or(false);
                    role_ok && label_ok
                })
            }
            Locator::Ocr { text } => {
                let needle = text.to_lowercase();
                obs.elements.iter().find(|element| {
                    element
                        .label
                        .as_deref()
                        .map(|label| label.to_lowercase().contains(&needle))
                        .unwrap_or(false)
                })
            }
            Locator::Geometry { rect } => {
                let Some(frame) = obs.window.as_ref().and_then(|w| w.frame) else {
                    return Ok(None);
                };
                let target = normalized_to_screen(frame, *rect);
                obs.elements.iter().find(|element| {
                    element
                        .bounds
                        .is_some_and(|b| b.center() == target.center())
                })
            }
            Locator::MenuPath { .. } | Locator::Shortcut { .. } | Locator::VisionGround { .. } => {
                None
            }
        };
        Ok(found.map(|element| ElementRef::new(obs.snapshot, element.id)))
    }

    fn resolve_ladder(
        &self,
        obs: &alterc_gui::Observation,
        target: &TargetSpec,
    ) -> Result<ElementRef, String> {
        for locator in &target.ladder {
            if let Some(found) = self.resolve_locator(obs, locator)? {
                return Ok(found);
            }
        }
        Err(format!("no locator matched: {:?}", target.ladder.first()))
    }

    fn execute_plan(&self, plan: ActionPlan) -> Result<SkillPerform, String> {
        let cancel = AtomicBool::new(false);
        match self.backend.act(plan, &cancel) {
            Ok(outcome) if outcome.results.iter().all(|result| result.ok) => Ok(SkillPerform::Done),
            Ok(outcome) => {
                let failed = outcome
                    .results
                    .iter()
                    .find(|result| !result.ok)
                    .and_then(|result| result.error.clone())
                    .unwrap_or_else(|| "action failed".to_owned());
                Ok(SkillPerform::Fallback(failed))
            }
            Err(GuiError::StaleSnapshot { .. }) => Ok(SkillPerform::Fallback(
                "stale snapshot; planner/observe must refresh refs".to_owned(),
            )),
            Err(GuiError::Cancelled { .. }) => Ok(SkillPerform::Fallback("cancelled".to_owned())),
            Err(GuiError::PermissionDenied) => {
                Err("accessibility/screen recording permission denied in AlterC.app".to_owned())
            }
            Err(err) => Ok(SkillPerform::Fallback(err.to_string())),
        }
    }

    fn load_chess_profile(&self) -> Result<AppProfile, String> {
        if let Some(profile) = &self.profile_override {
            return Ok(profile.clone());
        }
        let (profile, warning) = crate::config_store::load_chess_profile();
        if let Some(warning) = warning {
            return Err(warning);
        }
        Ok(profile)
    }
}

impl SkillBackend for BackendSkillBackend {
    fn check(&mut self, check: &Check, _params: &BTreeMap<String, String>) -> Result<bool, String> {
        match check {
            Check::AxElement {
                app,
                role,
                label_contains,
                identifier,
                value_equals,
                exists,
            } => {
                let obs = self.observe(app)?;
                let needle = label_contains.as_deref().unwrap_or("").to_lowercase();
                let found = obs.elements.iter().any(|element| {
                    let role_ok = role.as_deref().is_none_or(|wanted| {
                        element.role.eq_ignore_ascii_case(wanted)
                            || element
                                .role
                                .eq_ignore_ascii_case(wanted.strip_prefix("AX").unwrap_or(wanted))
                    });
                    let label_ok = element
                        .label
                        .as_deref()
                        .map(|label| label.to_lowercase().contains(&needle))
                        .unwrap_or(needle.is_empty());
                    let id_ok = identifier
                        .as_deref()
                        .is_none_or(|id| element.identifier.as_deref() == Some(id));
                    let value_ok = value_equals.as_deref().is_none_or(|expected| {
                        !element.secure && element.value.as_deref() == Some(expected)
                    });
                    role_ok && label_ok && id_ok && value_ok
                });
                Ok(found == *exists)
            }
            Check::WindowTitleMatches { app, pattern } => {
                let obs = self.observe(app)?;
                Ok(obs
                    .window
                    .and_then(|window| window.title)
                    .map(|title| alterc_core::pattern::regex_lite_matches_lenient(pattern, &title))
                    .unwrap_or(false))
            }
            Check::AppFrontmost { app } => {
                if let Some(override_name) = &self.frontmost_override {
                    return Ok(override_name.eq_ignore_ascii_case(app));
                }
                let front = crate::native::frontmost_app().map_err(|err| err.to_string())?;
                Ok(front.eq_ignore_ascii_case(app))
            }
            Check::MenuAvailable { app, path } => {
                let actions = self
                    .backend
                    .mine_menu_actions(self.app_for_check(app))
                    .map_err(|err| err.to_string())?;
                let wanted: Vec<String> = path.iter().map(|p| p.trim().to_lowercase()).collect();
                Ok(actions.iter().any(|action| {
                    if action.title.trim().to_lowercase()
                        != *wanted.last().unwrap_or(&String::new())
                    {
                        return false;
                    }
                    if action.menu_path.len() + 1 != wanted.len() {
                        return false;
                    }
                    action
                        .menu_path
                        .iter()
                        .map(|p| p.trim().to_lowercase())
                        .eq(wanted[..wanted.len().saturating_sub(1)].iter().cloned())
                }))
            }
            Check::RegionHash { app, equals, .. } => {
                let mut request = ObserveRequest::new(self.app_for_check(app));
                request.include_screenshot = self.allow_screenshots;
                let obs = self
                    .backend
                    .observe(&request)
                    .map_err(|err| err.to_string())?;
                let Some(shot) = obs.screenshot else {
                    return Err(
                        "region check requires Screen Recording and both privacy opt-ins"
                            .to_owned(),
                    );
                };
                let hash = screenshot_hash(&shot.png);
                Ok(equals.as_deref().is_none_or(|expected| expected == hash))
            }
        }
    }

    fn perform(
        &mut self,
        action: &SkillAction,
        params: &BTreeMap<String, String>,
    ) -> Result<SkillPerform, String> {
        let app = self.app.clone();
        match action {
            SkillAction::Press { target } => {
                let obs = self.observe(&app)?;
                if let Some(Locator::MenuPath { path }) = target
                    .ladder
                    .iter()
                    .find(|locator| matches!(locator, Locator::MenuPath { .. }))
                {
                    return self.execute_plan(ActionPlan::new(
                        obs.snapshot,
                        vec![Step::new(None, Action::Menu { path: path.clone() })],
                    ));
                }
                let element = self.resolve_ladder(&obs, target)?;
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(Some(element), Action::Press)],
                ))
            }
            SkillAction::SetValue { target, value } => {
                let resolved = value.resolve(params)?;
                let obs = self.observe(&app)?;
                let element = self.resolve_ladder(&obs, target)?;
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(Some(element), Action::SetValue(resolved))],
                ))
            }
            SkillAction::TypeText { target, text } => {
                let resolved = text.resolve(params)?;
                let obs = self.observe(&app)?;
                let element = match target {
                    Some(target) => Some(self.resolve_ladder(&obs, target)?),
                    None => None,
                };
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(element, Action::TypeText(resolved))],
                ))
            }
            SkillAction::Menu {
                app: menu_app,
                path,
            } => {
                let obs = self.observe(menu_app.as_deref().unwrap_or(&app))?;
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(None, Action::Menu { path: path.clone() })],
                ))
            }
            SkillAction::Shortcut {
                app: key_app,
                combo,
            } => {
                let obs = self.observe(key_app.as_deref().unwrap_or(&app))?;
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        None,
                        Action::Key {
                            combo: combo.clone(),
                        },
                    )],
                ))
            }
            SkillAction::Drag {
                app: drag_app,
                from,
                to,
            } => {
                let obs = self.observe(drag_app.as_deref().unwrap_or(&app))?;
                let Some(frame) = obs.window.as_ref().and_then(|w| w.frame) else {
                    return Ok(SkillPerform::Fallback(
                        "window frame unavailable for normalized drag".to_owned(),
                    ));
                };
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        None,
                        Action::Drag {
                            from: normalized_to_screen(frame, *from),
                            to: normalized_to_screen(frame, *to),
                        },
                    )],
                ))
            }
            SkillAction::BoardMove {
                profile_id,
                move_param,
            } => {
                if profile_id != "chess" {
                    return Ok(SkillPerform::Fallback(format!(
                        "unsupported board profile `{profile_id}`"
                    )));
                }
                let profile = match self.load_chess_profile() {
                    Ok(profile) => profile,
                    Err(err) => return Ok(SkillPerform::Fallback(err)),
                };
                if !profile.calibrated() {
                    return Ok(SkillPerform::Fallback(
                        "Chess board region is not calibrated yet; calibrate it once in Settings → Skills (no guessed coordinates are used)"
                            .to_owned(),
                    ));
                }
                let Some(board) = profile.regions.board else {
                    return Ok(SkillPerform::Fallback(
                        "Chess profile has no board region".to_owned(),
                    ));
                };
                let utterance = params.get(move_param).cloned().unwrap_or_default();
                let chess_move = match parse_spoken_move(&utterance) {
                    Ok(chess_move) => chess_move,
                    Err(err) => return Ok(SkillPerform::Fallback(err)),
                };
                let (from, to) = match move_drag_rects(
                    board,
                    profile.board.cols,
                    profile.board.rows,
                    chess_move,
                ) {
                    Ok(rects) => rects,
                    Err(err) => return Ok(SkillPerform::Fallback(err)),
                };
                let obs = self.observe(&app)?;
                let Some(frame) = obs.window.as_ref().and_then(|w| w.frame) else {
                    return Ok(SkillPerform::Fallback(
                        "Chess window frame unavailable".to_owned(),
                    ));
                };
                let title = obs
                    .window
                    .as_ref()
                    .and_then(|w| w.title.as_deref())
                    .unwrap_or("");
                let user_turn = profile.user_turn(title);
                if !user_turn && !profile.opponent_turn(title) {
                    return Ok(SkillPerform::Fallback(
                        "Chess window title does not match the calibrated user/opponent turn profile"
                            .to_owned(),
                    ));
                }
                // Use AX-observed piece labels as a deterministic safety check
                // when Chess exposes them (e.g. "black pawn, e5"). If labels
                // are absent, calibrated geometry remains the fallback.
                let ax_pieces: Vec<_> = obs
                    .elements
                    .iter()
                    .filter_map(|element| element.label.as_deref().and_then(parse_ax_piece_label))
                    .collect();
                if let Err(reason) = validate_move_with_ax_pieces(&ax_pieces, chess_move, user_turn)
                {
                    return Ok(SkillPerform::Fallback(reason));
                }
                self.execute_plan(ActionPlan::new(
                    obs.snapshot,
                    vec![Step::new(
                        None,
                        Action::Drag {
                            from: normalized_to_screen(frame, from),
                            to: normalized_to_screen(frame, to),
                        },
                    )],
                ))
            }
            SkillAction::Wait { .. }
            | SkillAction::Listen { .. }
            | SkillAction::Say { .. }
            | SkillAction::Goto { .. }
            | SkillAction::FallbackToPlanner => Ok(SkillPerform::Done),
        }
    }
}

fn normalized_to_screen(frame: Rect, normalized: WatchRect) -> Rect {
    Rect::new(
        frame.x + normalized.x * frame.width,
        frame.y + normalized.y * frame.height,
        normalized.w * frame.width,
        normalized.h * frame.height,
    )
}

fn screenshot_hash(png: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in png {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Deterministic one-shot typed move for the Chess skill: no voice loop, no
/// planner call. The calibrated profile and optional AX piece validation are
/// enforced by `BackendSkillBackend`.
pub fn execute_chess_move_once(
    backend: Arc<dyn DesktopBackend>,
    movement: ChessMove,
    profile_override: Option<AppProfile>,
    allow_screenshots: bool,
) -> Result<String, String> {
    let mut backend = BackendSkillBackend::new(backend, "Chess");
    backend.allow_screenshots = allow_screenshots;
    backend.profile_override = profile_override;
    let mut params = BTreeMap::new();
    params.insert("move".to_owned(), movement.compact());
    let action = SkillAction::BoardMove {
        profile_id: "chess".to_owned(),
        move_param: "move".to_owned(),
    };
    match backend.perform(&action, &params)? {
        SkillPerform::Done => Ok(format!(
            "Played move {} on Chess via the calibrated skill (no planner calls).",
            movement.compact()
        )),
        SkillPerform::Fallback(reason) => Err(reason),
    }
}

/// Input/output seam for the hands-free session loop. Tests supply a fake
/// that counts listen/say/wait and asserts the microphone is closed during
/// Waiting; the real implementation uses in-process audio and `say`.
pub trait SessionIo {
    fn backend(&mut self) -> &mut dyn SkillBackend;
    fn listen(&mut self, max_ms: u64, cancel: &Arc<AtomicBool>) -> Result<String, String>;
    fn say(&mut self, text: &str) -> Result<(), String>;
    fn wait(&mut self, spec: &WatchSpec, cancel: &AtomicBool) -> WatchEvent;
    /// Generic prerequisite check. Fakes default to ready; RealSessionIo maps
    /// permission/calibration/app checks to native probes.
    fn prerequisite_ready(&mut self, prerequisite: &Prerequisite) -> bool {
        let _ = prerequisite;
        true
    }
}

pub struct RealSessionIo {
    pub backend: BackendSkillBackend,
    pub speak_turns: bool,
    pub allow_region_screenshots: bool,
}

impl SessionIo for RealSessionIo {
    fn backend(&mut self) -> &mut dyn SkillBackend {
        &mut self.backend
    }

    fn listen(&mut self, max_ms: u64, cancel: &Arc<AtomicBool>) -> Result<String, String> {
        if crate::audio::mic_authorization() != 3 {
            return Err(
                "Microphone permission is not granted. Open Settings → Permissions and grant Microphone."
                    .to_owned(),
            );
        }
        let path = std::env::temp_dir().join(format!(
            "alterc-session-listen-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let handle =
            crate::audio::start_recording_ms(max_ms.clamp(1_500, 15_000), path.clone(), None)?;
        let recording_cancel = handle.cancel_flag();
        let external_cancel = cancel.clone();
        let watcher_done = Arc::new(AtomicBool::new(false));
        let watcher_done_thread = watcher_done.clone();
        let _watcher = std::thread::spawn(move || {
            while !watcher_done_thread.load(Ordering::SeqCst) {
                if external_cancel.load(Ordering::SeqCst) {
                    recording_cancel.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        });
        let outcome = handle.wait();
        watcher_done.store(true, Ordering::SeqCst);
        if cancel.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&path);
            return Err("Listening cancelled.".to_owned());
        }
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = std::fs::remove_file(&path);
                return Err(err);
            }
        };
        if !outcome.speech_detected {
            let _ = std::fs::remove_file(&path);
            return Err(outcome
                .error_message()
                .map(str::to_owned)
                .unwrap_or_else(|| "No speech was detected.".to_owned()));
        }
        let models_dir = crate::voice_models::tinyasr_dir();
        let wav = path.to_string_lossy().into_owned();
        let worker_result =
            crate::tinyasr_worker::transcribe_wav(std::path::Path::new(&wav), &models_dir);
        let _ = std::fs::remove_file(&path);
        match worker_result {
            crate::tinyasr_worker::WorkerOutcome::Success { text, .. } => Ok(text),
            crate::tinyasr_worker::WorkerOutcome::Error { error, .. } => Err(error.message),
        }
    }

    fn say(&mut self, text: &str) -> Result<(), String> {
        if !self.speak_turns || text.trim().is_empty() {
            return Ok(());
        }
        let status = std::process::Command::new("/usr/bin/say")
            .arg(text.trim())
            .status()
            .map_err(|err| format!("say failed: {err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("say exited with {status}"))
        }
    }

    fn wait(&mut self, spec: &WatchSpec, cancel: &AtomicBool) -> WatchEvent {
        let set = WaitSet::from_watch_spec(spec, "waiting for the app to reach the desired state");
        let outcome = crate::interaction_runtime::wait_for_wait_set_sync(
            self.backend.backend.clone(),
            &set,
            cancel,
            self.allow_region_screenshots,
            None,
        );
        match outcome.reason {
            WakeReason::PredicateMet { detail, .. } | WakeReason::ExternalChange { detail } => {
                WatchEvent::Triggered {
                    detail,
                    elapsed_ms: outcome.elapsed_ms,
                }
            }
            WakeReason::UserInput { kind } => WatchEvent::Triggered {
                detail: format!("user input: {kind}"),
                elapsed_ms: outcome.elapsed_ms,
            },
            WakeReason::Timeout | WakeReason::BackendUnavailable { .. } => WatchEvent::Timeout {
                elapsed_ms: outcome.elapsed_ms,
            },
            WakeReason::Cancelled => WatchEvent::Cancelled {
                elapsed_ms: outcome.elapsed_ms,
            },
        }
    }

    fn prerequisite_ready(&mut self, prerequisite: &Prerequisite) -> bool {
        match prerequisite {
            Prerequisite::Permission { service, .. } => {
                let doctor = crate::sidecars::permission_doctor_with_mic_probe(false);
                match service.as_str() {
                    "accessibility" => doctor
                        .get("accessibility")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    "screen_recording" => doctor
                        .get("screen_capture")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    "microphone" => doctor.get("microphone").and_then(|v| v.as_i64()) == Some(3),
                    "input_monitoring" => doctor
                        .get("input_monitoring")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    "reminders" => matches!(crate::reminders::authorization_raw(), 3 | 4),
                    _ => false,
                }
            }
            Prerequisite::Calibration { profile_id, .. } => {
                if profile_id == "chess" {
                    crate::config_store::load_chess_profile().0.calibrated()
                } else {
                    false
                }
            }
            Prerequisite::AppAvailable { app, .. } => self
                .backend
                .backend
                .observe(&ObserveRequest::new(app))
                .is_ok(),
            Prerequisite::Custom { .. } => false,
        }
    }
}

fn transition(session: &mut TaskSession, state: SessionState, now: u64) {
    if session.state == state {
        return;
    }
    if session.transition(state.clone(), now).is_err() {
        // Route through Planning for cross-cutting state changes (e.g.
        // Waiting -> Listening after a watcher trigger). Never terminal.
        if !session.state.is_terminal() && !state.is_terminal() {
            let _ = session.transition(SessionState::Planning, now);
            let _ = session.transition(state, now);
        }
    }
}

fn add_turn(session: &mut TaskSession, role: &str, text: impl Into<String>, now: u64) {
    session.add_turn(SessionTurn {
        at_epoch: now,
        role: role.to_owned(),
        text: text.into(),
        ..Default::default()
    });
}

fn failed_outcome(
    skill: &Skill,
    status: OutcomeStatus,
    report: String,
    elapsed_ms: u64,
) -> TaskOutcome {
    TaskOutcome {
        workflow_id: skill.id.clone(),
        status,
        tier: Tier::T2,
        report,
        changes: Vec::new(),
        evidence: vec![Evidence {
            check: "verify".to_owned(),
            ok: status == OutcomeStatus::VerifiedSuccess,
            detail: "skill session completed".to_owned(),
        }],
        duration_ms: elapsed_ms,
        token_estimate: 0,
        retries: 0,
        fallbacks: 0,
    }
}

/// Run a skill to completion/yield. For `chess-play` the loop waits with the
/// microphone closed, parses the spoken move locally, performs the calibrated
/// BoardMove, and continues listening after the opponent turn; no planner
/// model is called for any standard utterance.
pub fn run_skill_session(
    skill: Skill,
    params: BTreeMap<String, String>,
    prompt: &str,
    io: &mut dyn SessionIo,
    cancel: &Arc<AtomicBool>,
    started_at: u64,
    mut on_state: impl FnMut(&SessionState),
) -> (TaskSession, TaskOutcome) {
    let started = Instant::now();
    let mut session = TaskSession::new(
        crate::config_store::new_session_id(started_at),
        prompt,
        Some(skill.id.clone()),
        started_at,
    );
    let Some(move_param) = skill.states.iter().find_map(|state| match &state.action {
        Some(SkillAction::BoardMove { move_param, .. }) => Some(move_param.clone()),
        _ => None,
    }) else {
        session.state = SessionState::Failed;
        let outcome = failed_outcome(
            &skill,
            OutcomeStatus::Failed,
            "Skill has no move parameter for hands-free input.".to_owned(),
            0,
        );
        return (session, outcome);
    };
    for prerequisite in &skill.prerequisites {
        if !io.prerequisite_ready(prerequisite) {
            session.state = SessionState::NeedsInput;
            add_turn(
                &mut session,
                "event",
                format!("needs input: {}", prerequisite.message()),
                started_at,
            );
            session.interaction.phase =
                alterc_core::interaction::InteractionPhase::NeedsConfirmation;
            session.interaction.owner = alterc_core::interaction::ControlOwner::User;
            let outcome = failed_outcome(
                &skill,
                OutcomeStatus::NeedsConfirmation,
                prerequisite.message().to_owned(),
                0,
            );
            on_state(&session.state);
            return (session, outcome);
        }
    }
    let mut runtime = match SkillRuntime::new(skill.clone(), params, started_at) {
        Ok(runtime) => runtime,
        Err(err) => {
            session.state = SessionState::Failed;
            let outcome = failed_outcome(&skill, OutcomeStatus::Failed, err, 0);
            return (session, outcome);
        }
    };
    let mut now = started_at;
    let mut terminal: Option<(OutcomeStatus, String, Vec<Evidence>)> = None;
    for _ in 0..500 {
        if cancel.load(Ordering::SeqCst) || now > u64::MAX - 10_000 {
            terminal = Some((
                OutcomeStatus::Cancelled,
                "Session cancelled by the user.".to_owned(),
                Vec::new(),
            ));
            break;
        }
        let step = runtime.step(io.backend());
        now = now.saturating_add(1);
        match step {
            SkillStep::Progress { state, note } => {
                transition(&mut session, SessionState::Planning, now);
                add_turn(&mut session, "event", format!("{state}: {note}"), now);
                on_state(&session.state);
            }
            SkillStep::Say { state, text } => {
                add_turn(&mut session, "assistant", format!("say: {text}"), now);
                let _ = io.say(&text);
                now = now.saturating_add(1);
                let next = runtime.resume_after_say(io.backend());
                match next {
                    SkillStep::Finished {
                        status,
                        evidence,
                        reason,
                    } => {
                        terminal = Some((status, reason, evidence));
                        break;
                    }
                    SkillStep::Fallback {
                        state: fallback,
                        reason,
                    } => {
                        terminal = Some((
                            OutcomeStatus::Failed,
                            format!("planner handoff in {fallback}: {reason}"),
                            Vec::new(),
                        ));
                        break;
                    }
                    SkillStep::Progress { .. } => {
                        transition(&mut session, SessionState::Planning, now);
                        add_turn(&mut session, "event", format!("{state} announced"), now);
                        on_state(&session.state);
                    }
                    other => {
                        transition(&mut session, SessionState::Planning, now);
                        add_turn(&mut session, "event", format!("{other:?}"), now);
                    }
                }
            }
            SkillStep::Listening { max_ms, .. } => {
                transition(&mut session, SessionState::Listening, now);
                add_turn(
                    &mut session,
                    "event",
                    "listening (microphone open only now)",
                    now,
                );
                on_state(&session.state);
                let utterance = match io.listen(max_ms, cancel) {
                    Ok(text) => text,
                    Err(err) => {
                        if cancel.load(Ordering::SeqCst) {
                            terminal = Some((
                                OutcomeStatus::Cancelled,
                                "Session cancelled by the user.".to_owned(),
                                Vec::new(),
                            ));
                        } else {
                            terminal = Some((
                                OutcomeStatus::NeedsConfirmation,
                                format!("Needs input: {err}"),
                                Vec::new(),
                            ));
                        }
                        break;
                    }
                };
                now = now.saturating_add(1);
                match parse_spoken_move(&utterance) {
                    Ok(chess_move) => {
                        let compact = chess_move.compact();
                        add_turn(&mut session, "user", format!("voice move: {compact}"), now);
                        if let Err(err) = runtime.set_param(&move_param, compact) {
                            terminal = Some((
                                OutcomeStatus::Failed,
                                format!("could not bind move parameter: {err}"),
                                Vec::new(),
                            ));
                            break;
                        }
                        let next = runtime.resume_after_listen(true);
                        transition(&mut session, SessionState::Planning, now);
                        add_turn(
                            &mut session,
                            "event",
                            format!("parsed move: {}", chess_move.compact()),
                            now,
                        );
                        on_state(&session.state);
                        if let SkillStep::Fallback { reason, .. } = next {
                            terminal = Some((OutcomeStatus::Failed, reason, Vec::new()));
                            break;
                        }
                    }
                    Err(err) => {
                        add_turn(&mut session, "assistant", format!("clarify: {err}"), now);
                        terminal = Some((OutcomeStatus::NeedsConfirmation, err, Vec::new()));
                        break;
                    }
                }
            }
            SkillStep::Waiting { spec, .. } => {
                transition(&mut session, SessionState::Waiting, now);
                session.set_wait(Some(spec.clone()));
                let wait_set =
                    WaitSet::from_watch_spec(&spec, format!("waiting for {:?}", spec.condition));
                let _ = session.interaction.begin_wait(
                    wait_set.clone(),
                    ControlWaitOwner::External,
                    now,
                );
                add_turn(
                    &mut session,
                    "event",
                    format!(
                        "waiting started: {:?} (microphone closed, no planner call)",
                        spec.condition
                    ),
                    now,
                );
                on_state(&session.state);
                let event = io.wait(&spec, cancel);
                now = now.saturating_add(1);
                match event {
                    WatchEvent::Triggered { detail, elapsed_ms } => {
                        let outcome = WaitOutcome {
                            wait_id: wait_set.id,
                            reason: WakeReason::PredicateMet {
                                index: 0,
                                detail: detail.clone(),
                            },
                            elapsed_ms,
                        };
                        let _ = session.interaction.record_wake(
                            &outcome,
                            alterc_core::interaction::InteractionPhase::Planning,
                            now,
                        );
                        add_turn(
                            &mut session,
                            "event",
                            format!(
                                "wake reason: {} (wait {} ms)",
                                outcome.reason.label(),
                                elapsed_ms
                            ),
                            now,
                        );
                        let next = runtime.resume_after_wait(io.backend(), true, detail);
                        transition(&mut session, SessionState::Planning, now);
                        session.set_wait(None);
                        on_state(&session.state);
                        if let SkillStep::Fallback { reason, .. } = next {
                            terminal = Some((OutcomeStatus::Failed, reason, Vec::new()));
                            break;
                        }
                    }
                    WatchEvent::Timeout { elapsed_ms } => {
                        let outcome = WaitOutcome {
                            wait_id: wait_set.id,
                            reason: WakeReason::Timeout,
                            elapsed_ms,
                        };
                        let _ = session.interaction.record_wake(
                            &outcome,
                            alterc_core::interaction::InteractionPhase::NeedsConfirmation,
                            now,
                        );
                        add_turn(
                            &mut session,
                            "event",
                            format!("wake reason: timeout after {elapsed_ms} ms; needs input"),
                            now,
                        );
                        let _ = runtime.resume_after_wait(
                            io.backend(),
                            false,
                            format!("timeout after {elapsed_ms} ms"),
                        );
                        terminal = Some((
                            OutcomeStatus::NeedsConfirmation,
                            "Watcher timed out; session needs input.".to_owned(),
                            Vec::new(),
                        ));
                        break;
                    }
                    WatchEvent::Cancelled { elapsed_ms } => {
                        let _ = elapsed_ms;
                        terminal = Some((
                            OutcomeStatus::Cancelled,
                            "Session cancelled while waiting.".to_owned(),
                            Vec::new(),
                        ));
                        break;
                    }
                    WatchEvent::Pending => {}
                }
            }
            SkillStep::Finished {
                status,
                evidence,
                reason,
            } => {
                terminal = Some((status, reason, evidence));
                break;
            }
            SkillStep::Fallback { state, reason } => {
                terminal = Some((
                    OutcomeStatus::Failed,
                    format!("planner handoff in {state}: {reason}"),
                    Vec::new(),
                ));
                break;
            }
        }
    }
    let (status, report, evidence) = terminal.unwrap_or((
        OutcomeStatus::Failed,
        "Session exceeded the maximum loop count.".to_owned(),
        Vec::new(),
    ));
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let mut outcome = failed_outcome(&skill, status, report, elapsed_ms);
    if !evidence.is_empty() {
        outcome.evidence = evidence;
    }
    match status {
        OutcomeStatus::NeedsConfirmation => {
            // NeedsInput is the clearer UI state for an unrecognized phrase.
            if session.state != SessionState::Waiting {
                session.state = SessionState::NeedsInput;
            }
        }
        _ => {
            let _ = session.finish(outcome.clone(), now);
            if session.state.is_terminal() {
                // finished
            }
        }
    }
    on_state(&session.state);
    (session, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alterc_core::skill::{SkillSource, SkillState, SkillStatus};
    use alterc_core::watch::WatchCondition;
    use alterc_gui::DesktopBackend;

    #[test]
    fn backend_skill_backend_presses_ui_by_ref_and_verifies_value() {
        let mock = Arc::new(alterc_gui::MockDesktop::new());
        let mut backend = BackendSkillBackend::new(mock.clone(), "Notes");
        backend.frontmost_override = Some("Notes".to_owned());
        let skill = Skill {
            schema: 1,
            id: "toggle-dark".to_owned(),
            name: "Toggle dark".to_owned(),
            description: String::new(),
            app_bundle_id: Some("com.apple.Notes".to_owned()),
            params: Vec::new(),
            preconditions: vec![Check::AppFrontmost {
                app: "Notes".to_owned(),
            }],
            prerequisites: Vec::new(),
            states: vec![SkillState {
                id: "toggle".to_owned(),
                expect: vec![Check::AxElement {
                    app: "Notes".to_owned(),
                    role: Some("AXCheckBox".to_owned()),
                    label_contains: Some("Dark mode".to_owned()),
                    identifier: None,
                    value_equals: Some("0".to_owned()),
                    exists: true,
                }],
                action: Some(SkillAction::Press {
                    target: TargetSpec::new(vec![Locator::RoleLabel {
                        role: "AXCheckBox".to_owned(),
                        label_contains: "Dark mode".to_owned(),
                    }]),
                }),
                next: vec![alterc_core::skill::Transition {
                    when: alterc_core::skill::TransitionOn::Match,
                    to: alterc_core::skill::DONE_STATE.to_owned(),
                }],
                wait_after: None,
            }],
            verify: vec![Check::AxElement {
                app: "Notes".to_owned(),
                role: Some("AXCheckBox".to_owned()),
                label_contains: Some("Dark mode".to_owned()),
                identifier: None,
                value_equals: Some("1".to_owned()),
                exists: true,
            }],
            source: SkillSource::Taught,
            status: SkillStatus::Verified,
            version: 1,
            created_at: 0,
            last_verified_at: Some(1),
        };
        let mut runtime = SkillRuntime::new(skill, BTreeMap::new(), 0).unwrap();
        let step = runtime.step(&mut backend);
        assert!(
            matches!(
                step,
                SkillStep::Finished {
                    status: OutcomeStatus::VerifiedSuccess,
                    ..
                }
            ),
            "{step:?}"
        );
        let fresh = mock.observe(&ObserveRequest::new("Notes")).unwrap();
        let dark = fresh
            .elements
            .iter()
            .find(|element| element.label.as_deref() == Some("Dark mode"))
            .unwrap();
        assert_eq!(dark.value.as_deref(), Some("1"));
    }

    struct FakeChessBackend {
        moves: Vec<String>,
        checks_ok: bool,
    }

    impl SkillBackend for FakeChessBackend {
        fn check(
            &mut self,
            _check: &Check,
            _params: &BTreeMap<String, String>,
        ) -> Result<bool, String> {
            Ok(self.checks_ok)
        }

        fn perform(
            &mut self,
            action: &SkillAction,
            params: &BTreeMap<String, String>,
        ) -> Result<SkillPerform, String> {
            if let SkillAction::BoardMove { move_param, .. } = action {
                self.moves
                    .push(params.get(move_param).cloned().unwrap_or_default());
            }
            Ok(SkillPerform::Done)
        }
    }

    struct FakeChessIo {
        backend: FakeChessBackend,
        listen_calls: usize,
        say_calls: usize,
        wait_calls: usize,
        mic_open: bool,
        cancel: Arc<AtomicBool>,
    }

    impl SessionIo for FakeChessIo {
        fn backend(&mut self) -> &mut dyn SkillBackend {
            &mut self.backend
        }

        fn listen(&mut self, _max_ms: u64, _cancel: &Arc<AtomicBool>) -> Result<String, String> {
            assert!(!self.mic_open, "listen must not overlap another listen");
            self.mic_open = true;
            self.listen_calls += 1;
            let result = if self.listen_calls == 1 {
                Ok("e2 به e4".to_owned())
            } else {
                Ok("d2 to d4".to_owned())
            };
            self.mic_open = false;
            result
        }

        fn say(&mut self, _text: &str) -> Result<(), String> {
            self.say_calls += 1;
            Ok(())
        }

        fn wait(&mut self, spec: &WatchSpec, cancel: &AtomicBool) -> WatchEvent {
            assert!(!self.mic_open, "microphone must be closed while waiting");
            assert!(spec.validate().is_ok());
            self.wait_calls += 1;
            if self.wait_calls >= 4 {
                cancel.store(true, Ordering::SeqCst);
            }
            WatchEvent::Triggered {
                detail: "window title matched (White to Move)".to_owned(),
                elapsed_ms: 250,
            }
        }
    }

    #[test]
    fn chess_hands_free_loop_keeps_mic_closed_while_waiting_and_uses_no_llm() {
        let skill = alterc_core::skill::builtin_skill("chess-play").expect("chess skill");
        let profile = AppProfile::builtin_chess()
            .with_board_region(WatchRect {
                x: 0.1,
                y: 0.1,
                w: 0.8,
                h: 0.8,
            })
            .unwrap();
        // This test drives the loop with a fake backend; the real calibrated
        // profile is checked separately.
        assert!(profile.calibrated());
        let cancel = Arc::new(AtomicBool::new(false));
        let mut io = FakeChessIo {
            backend: FakeChessBackend {
                moves: Vec::new(),
                checks_ok: true,
            },
            listen_calls: 0,
            say_calls: 0,
            wait_calls: 0,
            mic_open: false,
            cancel: cancel.clone(),
        };
        let mut observed_states = Vec::new();
        let (session, outcome) = run_skill_session(
            skill,
            BTreeMap::new(),
            "play chess",
            &mut io,
            &cancel,
            100,
            |state| observed_states.push(state.clone()),
        );
        assert_eq!(io.listen_calls, 2);
        assert_eq!(io.wait_calls, 4);
        assert_eq!(io.say_calls, 1);
        assert_eq!(io.backend.moves, vec!["e2e4", "d2d4"]);
        assert!(observed_states.contains(&SessionState::Waiting));
        assert!(observed_states.contains(&SessionState::Listening));
        assert_eq!(session.state, SessionState::Done(OutcomeStatus::Cancelled));
        assert_eq!(outcome.status, OutcomeStatus::Cancelled);
        assert!(
            session.turns.iter().any(
                |turn| turn.text.contains("waiting") && turn.text.contains("microphone closed")
            )
        );
        assert!(session.turns.iter().any(|turn| turn.text.contains("e2e4")));
        // No planner/LLM is reachable from this loop: SkillBackend is the only
        // backend seam and FakeChessBackend has no network/model client.
    }

    #[test]
    fn unrecognized_utterance_returns_needs_input_instead_of_blind_action() {
        struct ClarifyIo {
            backend: FakeChessBackend,
        }
        impl SessionIo for ClarifyIo {
            fn backend(&mut self) -> &mut dyn SkillBackend {
                &mut self.backend
            }
            fn listen(&mut self, _max_ms: u64, cancel: &Arc<AtomicBool>) -> Result<String, String> {
                let _ = cancel;
                Ok("castle kingside please".to_owned())
            }
            fn say(&mut self, _text: &str) -> Result<(), String> {
                Ok(())
            }
            fn wait(&mut self, _spec: &WatchSpec, _cancel: &AtomicBool) -> WatchEvent {
                WatchEvent::Triggered {
                    detail: "unexpected".to_owned(),
                    elapsed_ms: 1,
                }
            }
        }
        let skill = alterc_core::skill::builtin_skill("chess-play").unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut io = ClarifyIo {
            backend: FakeChessBackend {
                moves: Vec::new(),
                checks_ok: true,
            },
        };
        let (session, outcome) = run_skill_session(
            skill,
            BTreeMap::new(),
            "play chess",
            &mut io,
            &cancel,
            1,
            |_| {},
        );
        assert_eq!(session.state, SessionState::NeedsInput);
        assert_eq!(outcome.status, OutcomeStatus::NeedsConfirmation);
        assert!(io.backend.moves.is_empty());
        assert!(outcome.report.contains("two squares"));
    }
    #[test]
    fn missing_skill_prerequisite_returns_needs_input_without_actions() {
        use alterc_core::interaction::Prerequisite;
        struct GatedIo {
            backend: FakeChessBackend,
            listens: usize,
            gate_ok: bool,
        }
        impl SessionIo for GatedIo {
            fn backend(&mut self) -> &mut dyn SkillBackend {
                &mut self.backend
            }
            fn listen(
                &mut self,
                _max_ms: u64,
                _cancel: &Arc<AtomicBool>,
            ) -> Result<String, String> {
                self.listens += 1;
                Ok("e2 to e4".to_owned())
            }
            fn say(&mut self, _text: &str) -> Result<(), String> {
                Ok(())
            }
            fn wait(&mut self, _spec: &WatchSpec, _cancel: &AtomicBool) -> WatchEvent {
                WatchEvent::Triggered {
                    detail: "unexpected".to_owned(),
                    elapsed_ms: 1,
                }
            }
            fn prerequisite_ready(&mut self, prerequisite: &Prerequisite) -> bool {
                let _ = prerequisite;
                self.gate_ok
            }
        }
        let mut skill = alterc_core::skill::builtin_skill("chess-play").unwrap();
        skill.prerequisites.push(Prerequisite::Permission {
            service: "accessibility".to_owned(),
            message: "Grant Accessibility to AlterC first.".to_owned(),
        });
        let cancel = Arc::new(AtomicBool::new(false));
        let mut io = GatedIo {
            backend: FakeChessBackend {
                moves: Vec::new(),
                checks_ok: true,
            },
            listens: 0,
            gate_ok: false,
        };
        let (session, outcome) = run_skill_session(
            skill,
            BTreeMap::new(),
            "play chess",
            &mut io,
            &cancel,
            100,
            |_| {},
        );
        assert_eq!(
            io.listens, 0,
            "prerequisite must stop before microphone/actions"
        );
        assert!(io.backend.moves.is_empty());
        assert_eq!(session.state, SessionState::NeedsInput);
        assert!(
            session
                .turns
                .iter()
                .any(|t| t.text.contains("Grant Accessibility"))
        );
        assert_eq!(outcome.status, OutcomeStatus::NeedsConfirmation);
        assert!(outcome.report.contains("Grant Accessibility"));
    }
}
