// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optional macOS adapter over `computer-use-rs` 0.3.3.
//!
//! The dependency is pinned exactly and kept behind [`DesktopBackend`]:
//! nothing else in AlterC names its types. Default behavior is accessibility
//! actions plus background event delivery. Private `SkyLight` synthetic focus
//! (`Delivery::FocusedBackground`) is opt-in through [`MacOptions`] or
//! `ALTERC_GUI_PRIVATE_SKYLIGHT=1`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use computer_use::{
    CaptureOptions, ClickMethod, ClickOptions, ClickTarget, Computer, Delivery, ElementStates,
    Error as ComputerError, NativeBackend, Point, ScrollDirection, TextSelection, WindowSelector,
};

use crate::{
    ActOutcome, Action, ActionPlan, DesktopBackend, Element, ElementId, ElementRef, GuiError,
    GuiResult, MAX_TEXT_LEN, MAX_WALK_NODES, Observation, ObserveRequest, Predicate, Rect,
    Screenshot, SnapshotId, Step, StepResult, WindowInfo, diff_elements, select_page,
    truncate_text,
};

const MAX_PLAN_STEPS: usize = 256;

/// macOS permission snapshot mapped from the adapter's permission API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacPermissions {
    pub accessibility: bool,
    pub screen_recording: bool,
}

impl MacPermissions {
    pub const fn new(accessibility: bool, screen_recording: bool) -> Self {
        Self {
            accessibility,
            screen_recording,
        }
    }

    pub const fn all_granted(self) -> bool {
        self.accessibility && self.screen_recording
    }
}

/// Controls how the macOS adapter delivers input and captures trees.
#[derive(Clone, Debug)]
pub struct MacOptions {
    /// Opt-in to `computer-use-rs`'s private SkyLight synthetic-focus path
    /// (`Delivery::FocusedBackground`) for Chromium/Electron-style apps.
    /// Off by default; the default is AX actions over background delivery.
    pub allow_private_skylight: bool,
    /// Delay after each action so the target app can repaint.
    pub settle_delay_ms: u64,
    /// If true, AX capture launches an installed but stopped app. Off by
    /// default because the existing `app_launch` tool owns launching.
    pub launch_if_needed: bool,
    /// Downscale screenshots to this maximum side length.
    pub max_screenshot_dimension: u32,
    /// Poll interval for `WaitFor` predicates.
    pub poll_interval_ms: u64,
}

impl Default for MacOptions {
    fn default() -> Self {
        Self {
            allow_private_skylight: false,
            settle_delay_ms: 80,
            launch_if_needed: false,
            max_screenshot_dimension: 1280,
            poll_interval_ms: 100,
        }
    }
}

impl MacOptions {
    /// Explicit opt-in through `ALTERC_GUI_PRIVATE_SKYLIGHT=1`.
    pub fn from_env() -> Self {
        let mut options = Self::default();
        options.allow_private_skylight = std::env::var("ALTERC_GUI_PRIVATE_SKYLIGHT")
            .map(|value| value.trim() == "1")
            .unwrap_or(false);
        options
    }
}

struct Captured {
    app: String,
    window_query: Option<String>,
    window: Option<WindowInfo>,
    elements: Vec<Element>,
    screenshot: Option<Screenshot>,
    truncated: bool,
    total_elements: usize,
}

struct Inner {
    computer: Computer<NativeBackend>,
    options: MacOptions,
    snapshot: SnapshotId,
    next_snapshot: u64,
    captured: Option<Captured>,
    last_elements: Vec<Element>,
}

/// Real macOS desktop backend. All calls are serialized through a mutex;
/// snapshots are pure ids over the last capture and never retried blindly.
pub struct MacDesktop {
    inner: Mutex<Inner>,
}

impl MacDesktop {
    pub fn new() -> GuiResult<Self> {
        Self::with_options(MacOptions::default())
    }

    pub fn with_options(options: MacOptions) -> GuiResult<Self> {
        let mut computer = Computer::new().map_err(map_error)?;
        if options.allow_private_skylight {
            computer = computer.delivery(Delivery::FocusedBackground);
        }
        if options.settle_delay_ms > 0 {
            computer = computer.settle_delay(Duration::from_millis(options.settle_delay_ms));
        }
        Ok(Self {
            inner: Mutex::new(Inner {
                computer,
                options,
                snapshot: SnapshotId(0),
                next_snapshot: 0,
                captured: None,
                last_elements: Vec::new(),
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn permissions(&self) -> MacPermissions {
        let inner = self.lock();
        map_permissions(inner.computer.permissions())
    }

    /// Ask macOS to prompt for missing Accessibility/Screen Recording access.
    pub fn request_permissions(&self) -> MacPermissions {
        let inner = self.lock();
        map_permissions(inner.computer.request_permissions())
    }
}

impl DesktopBackend for MacDesktop {
    fn observe(&self, req: &ObserveRequest) -> GuiResult<Observation> {
        let mut inner = self.lock();
        let options = inner.options.clone();
        let captured = capture(
            &mut inner.computer,
            &options,
            &req.app,
            req.window.as_deref(),
            req.include_screenshot,
        )?;
        inner.next_snapshot = inner.next_snapshot.saturating_add(1);
        let snapshot = SnapshotId(inner.next_snapshot);
        inner.snapshot = snapshot;
        inner.last_elements = captured.elements.clone();
        let query_provided = req
            .query
            .as_deref()
            .map(str::trim)
            .is_some_and(|q| !q.is_empty());
        let (elements, page_truncated, matched_total) = select_page(
            &captured.elements,
            req.query.as_deref(),
            req.page,
            req.page_size,
        );
        let total_elements = if query_provided {
            matched_total
        } else {
            captured.total_elements
        };
        let window_info = captured.window.clone();
        let app = captured.app.clone();
        let screenshot = captured.screenshot.clone();
        let truncated = captured.truncated || page_truncated;
        inner.captured = Some(captured);
        Ok(Observation {
            snapshot,
            app,
            window: window_info,
            elements,
            screenshot,
            truncated,
            total_elements,
        })
    }

    fn act(&self, plan: ActionPlan, cancel: &AtomicBool) -> GuiResult<ActOutcome> {
        let mut inner = self.lock();
        if plan.snapshot != inner.snapshot || inner.captured.is_none() {
            return Err(GuiError::StaleSnapshot {
                expected: plan.snapshot,
                current: inner.snapshot,
            });
        }
        let current_snapshot = inner.snapshot;
        let (app, window_query) = {
            let captured = inner.captured.as_ref().expect("checked above");
            validate_plan(captured, &plan, current_snapshot)?;
            (captured.app.clone(), captured.window_query.clone())
        };

        let mut results: Vec<StepResult> = Vec::new();
        let mut cancelled = false;
        for step in &plan.steps {
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            let started = Instant::now();
            let options = inner.options.clone();
            let status = execute_step(
                &mut inner.computer,
                &options,
                &app,
                window_query.as_deref(),
                plan.snapshot,
                step,
                cancel,
            );
            match status {
                Ok(MacStepStatus::Done) => results.push(StepResult {
                    ok: true,
                    error: None,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                }),
                Ok(MacStepStatus::Cancelled) => {
                    cancelled = true;
                    break;
                }
                Err(error) => {
                    if plan.stop_on_error {
                        invalidate(&mut inner);
                        return Err(error);
                    }
                    results.push(StepResult {
                        ok: false,
                        error: Some(error.to_string()),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                    if matches!(error, GuiError::StaleSnapshot { .. }) {
                        cancelled = false;
                        break;
                    }
                }
            }
        }

        let outcome = finish_capture(&mut inner, &app, window_query.as_deref(), results);
        if cancelled {
            match outcome {
                Ok(partial) => {
                    return Err(GuiError::Cancelled {
                        partial: Box::new(partial),
                    });
                }
                Err(error) => {
                    invalidate(&mut inner);
                    return Err(error);
                }
            }
        }
        outcome
    }
}

fn map_permissions(permissions: computer_use::Permissions) -> MacPermissions {
    MacPermissions::new(permissions.accessibility, permissions.screen_recording)
}

fn map_error(error: ComputerError) -> GuiError {
    match error {
        ComputerError::PermissionDenied(_) => GuiError::PermissionDenied,
        ComputerError::AppNotFound(_)
        | ComputerError::AmbiguousApp { .. }
        | ComputerError::WindowNotFound(_)
        | ComputerError::AmbiguousWindow { .. } => GuiError::AppNotFound,
        ComputerError::ElementNotFound { .. } => GuiError::ElementNotFound,
        other => GuiError::Backend(other.to_string()),
    }
}

fn is_secure_element(element: &computer_use::Element) -> bool {
    let platform = element.platform_role.to_ascii_lowercase();
    let display = element.role.to_ascii_lowercase();
    if platform.contains("secure")
        || platform.contains("password")
        || display.contains("secure")
        || display.contains("password")
    {
        return true;
    }
    // computer-use-rs 0.3.3 does not expose AXSubrole. AppKit secure text
    // fields can report AXRole=AXTextField with AXSubrole=AXSecureTextField,
    // so also mask text fields whose label/placeholder says password/passcode.
    let text_field = platform.contains("textfield")
        || platform.contains("text field")
        || display.contains("text field")
        || display.contains("secure");
    if !text_field {
        return false;
    }
    let hints = [
        element.title.as_deref(),
        element.description.as_deref(),
        element.placeholder.as_deref(),
        element.identifier.as_deref(),
    ];
    hints.into_iter().flatten().any(|hint| {
        let lower = hint.to_ascii_lowercase();
        lower.contains("password")
            || lower.contains("passcode")
            || lower.contains("secret")
            || hint.contains("رمز")
            || hint.contains("گذرواژه")
    })
}

fn capture(
    computer: &mut Computer<NativeBackend>,
    options: &MacOptions,
    app: &str,
    window_query: Option<&str>,
    include_screenshot: bool,
) -> GuiResult<Captured> {
    let mut capture_options = CaptureOptions::default();
    capture_options.include_tree = true;
    capture_options.include_screenshot = include_screenshot;
    capture_options.text_limit = Some(MAX_TEXT_LEN);
    capture_options.max_nodes = MAX_WALK_NODES;
    capture_options.max_depth = 64;
    capture_options.max_screenshot_dimension = Some(options.max_screenshot_dimension);
    capture_options.launch_if_needed = options.launch_if_needed;
    capture_options.window = window_query.map(|query| {
        query
            .trim()
            .parse::<u64>()
            .map(WindowSelector::Id)
            .unwrap_or_else(|_| WindowSelector::Title(query.trim().to_owned()))
    });
    let state = computer
        .get_app_state(app, &capture_options)
        .map_err(map_error)?;
    let window = Some(WindowInfo {
        id: state
            .window
            .id
            .map(|id| id.to_string())
            .or_else(|| state.window.title.clone())
            .unwrap_or_default(),
        title: state.window.title.clone(),
        app: state.app.name.clone(),
    });
    let screenshot = state.screenshot.as_ref().map(|shot| Screenshot {
        png: shot.png().to_vec(),
        width: shot.width(),
        height: shot.height(),
    });
    let mut elements = Vec::with_capacity(state.elements.len());
    for source in &state.elements {
        let secure_element = is_secure_element(source);
        let id = ElementId(source.index as u32);
        let label = source
            .title
            .clone()
            .or_else(|| source.description.clone())
            .or_else(|| source.placeholder.clone())
            .map(|label| truncate_text(&label));
        let value = if secure_element {
            // Never clone value out of a secure field.
            None
        } else {
            source.value.as_deref().map(truncate_text)
        };
        let bounds = source.frame.map(|frame| {
            Rect::new(
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            )
        });
        elements.push(Element {
            id,
            role: if source.platform_role.trim().is_empty() {
                source.role.clone()
            } else {
                source.platform_role.clone()
            },
            label,
            value,
            enabled: !source.states.contains(ElementStates::DISABLED),
            focused: source.states.contains(ElementStates::FOCUSED)
                || state.focused == Some(source.index),
            bounds,
            actions: source
                .actions
                .iter()
                .map(|action| action.label.clone())
                .take(12)
                .collect(),
            editable: source.states.contains(ElementStates::EDITABLE),
            secure: secure_element,
        });
    }
    let total_elements = elements.len();
    Ok(Captured {
        app: state.app.name.clone(),
        window_query: window_query.map(str::to_owned),
        window,
        elements,
        screenshot,
        truncated: state.truncated,
        total_elements,
    })
}

fn validate_plan(captured: &Captured, plan: &ActionPlan, current: SnapshotId) -> GuiResult<()> {
    if plan.steps.len() > MAX_PLAN_STEPS {
        return Err(GuiError::Backend(format!(
            "action plan too long (max {MAX_PLAN_STEPS} steps)"
        )));
    }
    for step in &plan.steps {
        match &step.action {
            Action::Press | Action::SetValue(_) | Action::SelectText(_) => {
                let target = step.target.as_ref().ok_or(GuiError::ElementNotFound)?;
                let element = validate_target(captured, current, target)?;
                if element.secure
                    && matches!(step.action, Action::SetValue(_) | Action::SelectText(_))
                {
                    return Err(GuiError::SecureField);
                }
                if !element.enabled {
                    return Err(GuiError::Disabled);
                }
            }
            Action::TypeText(_) => {
                if let Some(target) = &step.target {
                    let element = validate_target(captured, current, target)?;
                    if !element.enabled {
                        return Err(GuiError::Disabled);
                    }
                }
            }
            Action::Key { combo } => {
                if combo.trim().is_empty() {
                    return Err(GuiError::Backend("key combo cannot be empty".to_owned()));
                }
                if let Some(target) = &step.target {
                    validate_target(captured, current, target)?;
                }
            }
            Action::Scroll { dx, dy } => {
                if !dx.is_finite() || !dy.is_finite() || (*dx == 0.0 && *dy == 0.0) {
                    return Err(GuiError::Backend(
                        "scroll delta must be finite and non-zero".to_owned(),
                    ));
                }
                let target = step.target.as_ref().ok_or(GuiError::ElementNotFound)?;
                validate_target(captured, current, target)?;
            }
            Action::Drag { from, to } => {
                for rect in [from, to] {
                    if !rect.x.is_finite()
                        || !rect.y.is_finite()
                        || !rect.width.is_finite()
                        || !rect.height.is_finite()
                    {
                        return Err(GuiError::Backend("drag rect must be finite".to_owned()));
                    }
                }
            }
            Action::WaitFor { predicate, .. } => match predicate {
                Predicate::ElementValueContains { target, .. } => {
                    validate_target(captured, current, target)?;
                }
                Predicate::ElementExists { .. } | Predicate::TextAppears { .. } => {}
            },
        }
    }
    Ok(())
}

fn validate_target<'a>(
    captured: &'a Captured,
    current: SnapshotId,
    target: &ElementRef,
) -> GuiResult<&'a Element> {
    if target.snapshot != current {
        return Err(GuiError::StaleSnapshot {
            expected: target.snapshot,
            current,
        });
    }
    captured
        .elements
        .iter()
        .find(|element| element.id == target.element)
        .ok_or(GuiError::ElementNotFound)
}

enum MacStepStatus {
    Done,
    Cancelled,
}

fn target_index(step: &Step) -> GuiResult<usize> {
    step.target
        .as_ref()
        .map(|target| target.element.0 as usize)
        .ok_or(GuiError::ElementNotFound)
}

fn execute_step(
    computer: &mut Computer<NativeBackend>,
    options: &MacOptions,
    app: &str,
    window_query: Option<&str>,
    snapshot: SnapshotId,
    step: &Step,
    cancel: &AtomicBool,
) -> GuiResult<MacStepStatus> {
    if cancel.load(Ordering::SeqCst) {
        return Ok(MacStepStatus::Cancelled);
    }
    match &step.action {
        Action::Press => {
            let index = target_index(step)?;
            computer
                .click(
                    app,
                    ClickTarget::Element(index),
                    ClickOptions {
                        method: ClickMethod::Auto,
                        ..ClickOptions::default()
                    },
                )
                .map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::SetValue(value) => {
            let index = target_index(step)?;
            computer.set_value(app, index, value).map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::TypeText(text) => {
            if let Some(target) = &step.target {
                let index = target.element.0 as usize;
                computer
                    .click(
                        app,
                        ClickTarget::Element(index),
                        ClickOptions {
                            method: ClickMethod::Auto,
                            ..ClickOptions::default()
                        },
                    )
                    .map_err(map_error)?;
            }
            computer.type_text(app, text).map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::Key { combo } => {
            let normalized = normalize_key_combo(combo)?;
            computer.press_key(app, &normalized).map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::Scroll { dx, dy } => {
            let index = target_index(step)?;
            let (direction, pages) = if dy.abs() >= dx.abs() {
                (
                    if *dy > 0.0 {
                        ScrollDirection::Down
                    } else {
                        ScrollDirection::Up
                    },
                    dy.abs() / 120.0,
                )
            } else {
                (
                    if *dx > 0.0 {
                        ScrollDirection::Right
                    } else {
                        ScrollDirection::Left
                    },
                    dx.abs() / 120.0,
                )
            };
            computer
                .scroll(app, index, direction, pages.max(0.1))
                .map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::Drag { from, to } => {
            let (fx, fy) = from.center();
            let (tx, ty) = to.center();
            computer
                .drag_screen(app, Point::new(fx, fy), Point::new(tx, ty))
                .map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
        Action::WaitFor {
            predicate,
            timeout_ms,
        } => {
            let started = Instant::now();
            let poll = Duration::from_millis(options.poll_interval_ms.max(10));
            loop {
                if cancel.load(Ordering::SeqCst) {
                    return Ok(MacStepStatus::Cancelled);
                }
                let fresh = capture(computer, options, app, window_query, false)?;
                if evaluate_predicate(&fresh, snapshot, predicate) {
                    return Ok(MacStepStatus::Done);
                }
                let elapsed = started.elapsed().as_millis() as u64;
                if elapsed >= *timeout_ms {
                    return Err(GuiError::Timeout);
                }
                let remaining = timeout_ms.saturating_sub(elapsed);
                thread::sleep(poll.min(Duration::from_millis(remaining.max(1))));
            }
        }
        Action::SelectText(text) => {
            let index = target_index(step)?;
            computer
                .select_text(app, index, &TextSelection::new(text))
                .map_err(map_error)?;
            Ok(MacStepStatus::Done)
        }
    }
}

fn evaluate_predicate(captured: &Captured, snapshot: SnapshotId, predicate: &Predicate) -> bool {
    match predicate {
        Predicate::ElementExists {
            role,
            label_contains,
        } => {
            let needle = label_contains.to_lowercase();
            captured.elements.iter().any(|element| {
                let role_ok = role.as_deref().is_none_or(|wanted| {
                    element.role.eq_ignore_ascii_case(wanted)
                        || element
                            .role
                            .eq_ignore_ascii_case(wanted.strip_prefix("AX").unwrap_or(wanted))
                });
                role_ok
                    && element
                        .label
                        .as_deref()
                        .map(|label| label.to_lowercase().contains(&needle))
                        .unwrap_or(false)
            })
        }
        Predicate::ElementValueContains { target, text } => {
            if target.snapshot != snapshot {
                return false;
            }
            captured
                .elements
                .iter()
                .find(|element| element.id == target.element)
                .filter(|element| !element.secure)
                .and_then(|element| element.value.as_deref())
                .map(|value| value.contains(text.as_str()))
                .unwrap_or(false)
        }
        Predicate::TextAppears { text } => {
            let needle = text.to_lowercase();
            captured.elements.iter().any(|element| {
                element
                    .label
                    .as_deref()
                    .map(|label| label.to_lowercase().contains(&needle))
                    .unwrap_or(false)
                    || (!element.secure
                        && element
                            .value
                            .as_deref()
                            .map(|value| value.to_lowercase().contains(&needle))
                            .unwrap_or(false))
            })
        }
    }
}

fn normalize_key_combo(input: &str) -> GuiResult<String> {
    let mut modifiers: Vec<&str> = Vec::new();
    let mut key: Option<String> = None;
    for part in input.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let lower = part.to_ascii_lowercase();
        let modifier = match lower.as_str() {
            "cmd" | "command" | "super" | "meta" | "win" | "windows" | "super_l" | "super_r" => {
                Some("super")
            }
            "ctrl" | "control" | "control_l" | "control_r" => Some("ctrl"),
            "alt" | "option" | "alt_l" | "alt_r" => Some("alt"),
            "shift" | "shift_l" | "shift_r" => Some("shift"),
            _ => None,
        };
        if let Some(modifier) = modifier {
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
            continue;
        }
        let mapped = match lower.as_str() {
            "return" | "enter" => "Return",
            "escape" | "esc" => "Escape",
            "tab" => "Tab",
            "space" | "spacebar" => "Space",
            "backspace" => "BackSpace",
            "delete" | "del" => "Delete",
            "up" => "Up",
            "down" => "Down",
            "left" => "Left",
            "right" => "Right",
            _ => part,
        };
        key = Some(mapped.to_owned());
    }
    let Some(key) = key else {
        return Err(GuiError::Backend(format!("key combo {input:?} has no key")));
    };
    if modifiers.is_empty() {
        Ok(key)
    } else {
        Ok(format!("{}+{key}", modifiers.join("+")))
    }
}

fn finish_capture(
    inner: &mut Inner,
    app: &str,
    window_query: Option<&str>,
    results: Vec<StepResult>,
) -> GuiResult<ActOutcome> {
    let options = inner.options.clone();
    let fresh = capture(&mut inner.computer, &options, app, window_query, false)?;
    inner.next_snapshot = inner.next_snapshot.saturating_add(1);
    let snapshot = SnapshotId(inner.next_snapshot);
    inner.snapshot = snapshot;
    let delta = diff_elements(&inner.last_elements, &fresh.elements);
    inner.last_elements = fresh.elements.clone();
    let observation = Observation {
        snapshot,
        app: fresh.app.clone(),
        window: fresh.window.clone(),
        elements: fresh.elements.clone(),
        screenshot: None,
        truncated: fresh.truncated,
        total_elements: fresh.total_elements,
    };
    inner.captured = Some(fresh);
    Ok(ActOutcome {
        results,
        delta,
        new_snapshot: Some(snapshot),
        observation: Some(observation),
    })
}

fn invalidate(inner: &mut Inner) {
    inner.next_snapshot = inner.next_snapshot.saturating_add(1);
    inner.snapshot = SnapshotId(inner.next_snapshot);
    inner.captured = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_combo_normalizes_to_xdotool_style() {
        assert_eq!(normalize_key_combo("cmd+a").unwrap(), "super+a");
        assert_eq!(normalize_key_combo("cmd+shift+p").unwrap(), "super+shift+p");
        assert_eq!(normalize_key_combo("escape").unwrap(), "Escape");
        assert_eq!(normalize_key_combo("return").unwrap(), "Return");
        assert_eq!(normalize_key_combo("alt+space").unwrap(), "alt+Space");
        assert!(normalize_key_combo("cmd+").is_err());
        assert!(normalize_key_combo("").is_err());
    }

    #[test]
    fn default_options_keep_private_skylight_off() {
        let options = MacOptions::default();
        assert!(!options.allow_private_skylight);
        assert!(!options.launch_if_needed);
        assert_eq!(options.poll_interval_ms, 100);
    }

    #[test]
    fn permission_and_error_variants_map_to_gui_errors() {
        use computer_use::{Permission, Permissions};
        assert_eq!(
            map_permissions(Permissions::new(true, false)),
            MacPermissions::new(true, false)
        );
        assert!(MacPermissions::new(true, false).all_granted() == false);
        assert!(MacPermissions::new(true, true).all_granted());
        assert_eq!(
            map_error(ComputerError::PermissionDenied(Permission::Accessibility)),
            GuiError::PermissionDenied
        );
        assert_eq!(
            map_error(ComputerError::PermissionDenied(Permission::ScreenRecording)),
            GuiError::PermissionDenied
        );
        assert_eq!(
            map_error(ComputerError::AppNotFound("Calculator".to_owned())),
            GuiError::AppNotFound
        );
        assert_eq!(
            map_error(ComputerError::ElementNotFound {
                app: "Calculator".to_owned(),
                index: 9,
            }),
            GuiError::ElementNotFound
        );
        assert!(matches!(
            map_error(ComputerError::ActionFailed("denied".to_owned())),
            GuiError::Backend(message) if message.contains("denied")
        ));
    }
}
