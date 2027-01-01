// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runtime adapter for the pure `alterc_core::interaction` model: event-driven
//! waits, cached probes, stable target resolution and compact state cards.
//! All functions here are only used by the `gui-v2` desktop paths.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alterc_core::interaction::{
    CardElement, InteractionProbe, InteractionState, StateCard, WaitEngine, WaitOutcome, WaitSet,
    WaitTick, WakeReason, WindowTarget,
};
use alterc_gui::{
    DesktopBackend, DesktopEvent, DesktopEventKind, EventInterest, EventPoll, GuiError,
    ObserveRequest,
};

/// Event-driven probe over `DesktopBackend`. Each tick clears its observation
/// cache so at most one observe per window happens when predicates are
/// actually evaluated; idle event-driven waits do not observe at all.
pub struct EventBackendProbe {
    pub backend: Arc<dyn DesktopBackend>,
    pub allow_screenshots: bool,
    pub target: Option<WindowTarget>,
    pub pending_events: Vec<DesktopEvent>,
    pub pending_user_input: Vec<String>,
    pub available: bool,
    cache: HashMap<(String, Option<String>), Option<alterc_gui::Observation>>,
}

impl EventBackendProbe {
    pub fn new(
        backend: Arc<dyn DesktopBackend>,
        allow_screenshots: bool,
        target: Option<WindowTarget>,
    ) -> Self {
        Self {
            backend,
            allow_screenshots,
            target,
            pending_events: Vec::new(),
            pending_user_input: Vec::new(),
            available: true,
            cache: HashMap::new(),
        }
    }

    pub fn set_events(&mut self, events: Vec<DesktopEvent>) {
        self.pending_events = events;
    }

    pub fn push_user_input(&mut self, text: String) {
        self.pending_user_input.push(text);
    }

    fn window_query(&self, app: &str, window: Option<&str>) -> Option<String> {
        if let Some(window) = window {
            return Some(window.to_owned());
        }
        let target = self.target.as_ref()?;
        if !target.app.eq_ignore_ascii_case(app.trim()) {
            return None;
        }
        target
            .window_id
            .clone()
            .or_else(|| target.title_hint.clone())
    }

    fn observe(&mut self, app: &str, window: Option<&str>) -> Option<alterc_gui::Observation> {
        let query = self.window_query(app, window);
        let key = (app.trim().to_lowercase(), query.clone());
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        let mut req = ObserveRequest::new(app);
        req.window = query;
        req.page_size = Some(200);
        let obs = match self.backend.observe(&req) {
            Ok(obs) => {
                if let Some(target) = &self.target
                    && target.app.eq_ignore_ascii_case(app.trim())
                {
                    let window = obs.window.as_ref();
                    let matches = target.matches_window(
                        &obs.app,
                        window.map(|w| w.id.as_str()),
                        window.and_then(|w| w.title.as_deref()),
                    ) && target.anchor_present(
                        obs.elements
                            .iter()
                            .filter_map(|element| element.label.as_deref()),
                    );
                    if matches { Some(obs) } else { None }
                } else {
                    Some(obs)
                }
            }
            Err(GuiError::PermissionDenied) => {
                self.available = false;
                None
            }
            Err(_) => None,
        };
        self.cache.insert(key, obs.clone());
        obs
    }
}

impl InteractionProbe for EventBackendProbe {
    fn begin_tick(&mut self, _now_ms: u64) {
        self.cache.clear();
    }

    fn window_title(&mut self, app: &str, window: Option<&str>) -> Option<String> {
        self.observe(app, window)?
            .window
            .and_then(|window| window.title)
    }

    fn window_focused(&mut self, app: &str, window: Option<&str>) -> Option<bool> {
        let front = self.frontmost_app()?;
        if !front.eq_ignore_ascii_case(app.trim()) {
            return Some(false);
        }
        if window.is_none() {
            return Some(true);
        }
        Some(self.observe(app, window).is_some())
    }

    fn window_present(
        &mut self,
        app: &str,
        window: Option<&str>,
        title_contains: Option<&str>,
    ) -> Option<bool> {
        let windows = self.backend.list_windows(app).ok()?;
        let wanted_id = window.unwrap_or("");
        let needle = title_contains.unwrap_or("").to_lowercase();
        Some(windows.iter().any(|candidate| {
            let id_ok = wanted_id.is_empty() || candidate.id == wanted_id;
            let title_ok = needle.is_empty()
                || candidate
                    .title
                    .as_deref()
                    .map(|title| title.to_lowercase().contains(&needle))
                    .unwrap_or(false);
            id_ok && title_ok
        }))
    }

    fn ax_element(
        &mut self,
        app: &str,
        window: Option<&str>,
        role: Option<&str>,
        label_contains: Option<&str>,
        state: Option<&str>,
    ) -> Option<bool> {
        let obs = self.observe(app, window)?;
        let needle = label_contains.unwrap_or("").to_lowercase();
        Some(obs.elements.iter().any(|element| {
            let role_ok = role.is_none_or(|wanted| {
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
            let state_ok = match state.map(str::to_ascii_lowercase).as_deref() {
                None | Some("exists" | "present") => true,
                Some("enabled") => element.enabled,
                Some("disabled") => !element.enabled,
                Some("focused") => element.focused,
                Some("editable") => element.editable,
                Some("gone" | "missing") => false,
                _ => true,
            };
            role_ok && label_ok && state_ok
        }))
    }

    fn frontmost_app(&mut self) -> Option<String> {
        self.backend
            .frontmost_app_name()
            .or_else(|| crate::native::frontmost_app().ok())
    }

    fn region_signature(
        &mut self,
        app: &str,
        _region: &alterc_core::watch::WatchRect,
        baseline: Option<u64>,
    ) -> Option<(u64, f32)> {
        if !self.allow_screenshots {
            return None;
        }
        let mut request = ObserveRequest::new(app);
        request.include_screenshot = true;
        request.page_size = Some(1);
        request.window = self.window_query(app, None);
        let obs = self.backend.observe(&request).ok()?;
        let screenshot = obs.screenshot?;
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in &screenshot.png {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        let diff = match baseline {
            None => 0.0,
            Some(previous) if previous == hash => 0.0,
            Some(_) => 1.0,
        };
        Some((hash, diff))
    }

    fn backend_available(&mut self) -> bool {
        self.available
    }

    fn take_external_change(&mut self, app: Option<&str>) -> Option<String> {
        let wanted = app.map(|a| a.trim().to_lowercase());
        let index = self.pending_events.iter().position(|event| {
            let kind_ok = matches!(
                event.kind,
                DesktopEventKind::ExternalChange
                    | DesktopEventKind::WindowTitleChanged
                    | DesktopEventKind::ElementChanged
                    | DesktopEventKind::ElementAppeared
                    | DesktopEventKind::ElementDisappeared
                    | DesktopEventKind::FocusChanged
                    | DesktopEventKind::AppActivated
                    | DesktopEventKind::AppDeactivated
                    | DesktopEventKind::WindowAppeared
                    | DesktopEventKind::WindowDisappeared
            );
            let app_ok = wanted
                .as_deref()
                .is_none_or(|wanted| event.app.to_lowercase().contains(wanted));
            kind_ok && app_ok
        })?;
        let event = self.pending_events.remove(index);
        Some(format!("{:?}: {}", event.kind, event.summary))
    }

    fn take_user_input(&mut self, _kind: Option<&str>) -> Option<String> {
        if self.pending_user_input.is_empty() {
            None
        } else {
            Some(self.pending_user_input.remove(0))
        }
    }
}

/// Build a bounded, prompt-safe state card from an observation and interaction
/// state. Secure values are never copied.
pub fn state_card_from_observation(
    observation: &alterc_gui::Observation,
    interaction: &InteractionState,
    target: Option<&WindowTarget>,
    delta: Option<String>,
) -> StateCard {
    let mut actionable = Vec::new();
    let mut focused = None;
    for element in observation.elements.iter().take(40) {
        let item = CardElement {
            id: element.id.0,
            role: alterc_gui::truncate_text(&element.role),
            label: element.label.as_deref().map(alterc_gui::truncate_text),
            enabled: element.enabled,
            focused: element.focused,
            secure: element.secure,
        };
        if element.focused && focused.is_none() {
            focused = Some(item.clone());
        }
        if element.focused || element.editable || !element.actions.is_empty() || element.secure {
            actionable.push(item);
        }
    }
    StateCard {
        version: interaction.revision,
        snapshot_id: Some(observation.snapshot.0),
        app: observation.app.clone(),
        target: target.cloned(),
        title: observation
            .window
            .as_ref()
            .and_then(|window| window.title.clone()),
        phase: interaction.phase,
        owner: interaction.owner,
        focused,
        actionable,
        delta,
        wait: interaction.wait.clone(),
        last_wake: interaction.last_wake.clone(),
        active_elapsed_ms: interaction.active_elapsed_ms(),
        last_action: interaction.ledger.last_side_effect().cloned(),
        last_change: interaction.last_change,
    }
}

/// Resolve a stable target window. Never falls back to the frontmost window
/// when the anchored id/title/anchor is missing.
pub fn resolve_target_observation(
    backend: &dyn DesktopBackend,
    target: &WindowTarget,
) -> Result<alterc_gui::Observation, String> {
    let mut req = ObserveRequest::new(&target.app);
    req.window = target
        .window_id
        .clone()
        .or_else(|| target.title_hint.clone());
    req.page_size = Some(200);
    let obs = backend
        .observe(&req)
        .map_err(|err| format!("target window unavailable: {err}"))?;
    let window = obs.window.as_ref();
    if !target.matches_window(
        &obs.app,
        window.map(|w| w.id.as_str()),
        window.and_then(|w| w.title.as_deref()),
    ) || !target.anchor_present(obs.elements.iter().filter_map(|e| e.label.as_deref()))
    {
        return Err(format!(
            "target window `{}` is no longer the observed window (expected id={} title={})",
            target.app,
            target.window_id.as_deref().unwrap_or("*"),
            target.title_hint.as_deref().unwrap_or("*")
        ));
    }
    Ok(obs)
}

pub fn wait_set_target(set: &WaitSet, engine: &WaitEngine) -> Option<WindowTarget> {
    set.target
        .clone()
        .or_else(|| engine.primary_app().map(WindowTarget::app))
}

fn wait_tick_outcome(
    engine: &mut WaitEngine,
    probe: &mut EventBackendProbe,
    elapsed_ms: u64,
    cancel: &AtomicBool,
) -> Option<WaitOutcome> {
    match engine.tick(probe, elapsed_ms, cancel.load(Ordering::SeqCst)) {
        WaitTick::Pending => None,
        WaitTick::Woken(outcome) => Some(outcome),
    }
}

/// Sync event-driven wait used by skill/background threads. Native event
/// streams wake via `recv_timeout`; when events are unavailable or the
/// condition needs periodic probing it falls back to adaptive polling with
/// backoff. Cancellation is checked every short slice.
pub fn wait_for_wait_set_sync(
    backend: Arc<dyn DesktopBackend>,
    set: &WaitSet,
    cancel: &AtomicBool,
    allow_screenshots: bool,
    steer_queue: Option<Arc<Mutex<Vec<String>>>>,
) -> WaitOutcome {
    let mut engine = match WaitEngine::new(set.clone()) {
        Ok(engine) => engine,
        Err(err) => {
            return WaitOutcome {
                wait_id: set.id,
                reason: WakeReason::BackendUnavailable { detail: err },
                elapsed_ms: 0,
            };
        }
    };
    let target = wait_set_target(set, &engine);
    let subscribe_target = target.clone().unwrap_or_else(|| WindowTarget::app(""));
    let mut stream = backend
        .subscribe_events(&subscribe_target, EventInterest::all())
        .ok();
    let mut probe = EventBackendProbe::new(backend, allow_screenshots, target);
    let started = Instant::now();
    let mut next_poll_ms = set.poll_ms.max(20);
    let mut last_probe_ms = 0u64;
    loop {
        let slice_ms = 25u64;
        let mut events = Vec::new();
        if let Some(ev_stream) = stream.as_mut() {
            match ev_stream.recv_timeout(slice_ms) {
                EventPoll::Events(batch) => events.extend(batch),
                EventPoll::Disconnected => {
                    stream = None;
                }
                EventPoll::Timeout => {}
            }
        } else {
            std::thread::sleep(Duration::from_millis(slice_ms.min(next_poll_ms)));
        }
        if let Some(queue) = &steer_queue
            && let Ok(mut pending) = queue.lock()
        {
            for text in pending.drain(..) {
                probe.push_user_input(text);
            }
        }
        let now = started.elapsed().as_millis() as u64;
        let cancel_now = cancel.load(Ordering::SeqCst);
        if cancel_now && let Some(outcome) = wait_tick_outcome(&mut engine, &mut probe, now, cancel)
        {
            return outcome;
        }
        let event_driven = stream.is_some() && !engine.contains_periodic_condition();
        let periodic_due = !event_driven
            || engine.has_pending_stability()
            || now.saturating_sub(last_probe_ms) >= next_poll_ms
            || now >= set.timeout_ms;
        if !events.is_empty() || periodic_due {
            probe.set_events(events);
            if let Some(outcome) = wait_tick_outcome(&mut engine, &mut probe, now, cancel) {
                if let Some(stream) = stream.as_mut() {
                    stream.close();
                }
                return outcome;
            }
            last_probe_ms = now;
            if !event_driven {
                next_poll_ms = (next_poll_ms.saturating_mul(2)).clamp(set.poll_ms.max(20), 2000);
            }
        }
        if now >= set.timeout_ms.saturating_add(50)
            && let Some(outcome) =
                wait_tick_outcome(&mut engine, &mut probe, set.timeout_ms, cancel)
        {
            return outcome;
        }
    }
}

/// Async select-based wait for the planner loop. The async task never blocks
/// on a thread sleep or a direct observe: predicate ticks are offloaded to
/// blocking helpers, while the timer/cancel loop uses tokio. Event-driven
/// waits do not probe on idle slices.
pub async fn wait_for_wait_set_async(
    backend: Arc<dyn DesktopBackend>,
    set: &WaitSet,
    cancel: Arc<AtomicBool>,
    allow_screenshots: bool,
    steer_queue: Option<Arc<Mutex<Vec<String>>>>,
    control: Option<Arc<crate::agent::RunControl>>,
) -> WaitOutcome {
    let mut engine = match WaitEngine::new(set.clone()) {
        Ok(engine) => engine,
        Err(err) => {
            return WaitOutcome {
                wait_id: set.id,
                reason: WakeReason::BackendUnavailable { detail: err },
                elapsed_ms: 0,
            };
        }
    };
    let target = wait_set_target(set, &engine);
    let subscribe_target = target.clone().unwrap_or_else(|| WindowTarget::app(""));
    let mut stream = backend
        .subscribe_events(&subscribe_target, EventInterest::all())
        .ok();
    let started = Instant::now();
    let mut next_poll_ms = set.poll_ms.max(20);
    let mut last_probe_ms = 0u64;
    let mut pending_events: Vec<DesktopEvent> = Vec::new();
    let mut pending_user: Vec<String> = Vec::new();
    let mut baseline_checked = false;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let probe_backend = backend.clone();
            let target_clone = target.clone();
            let mut probe = EventBackendProbe::new(probe_backend, allow_screenshots, target_clone);
            if let Some(outcome) = wait_tick_outcome(
                &mut engine,
                &mut probe,
                started.elapsed().as_millis() as u64,
                &cancel,
            ) {
                if let Some(stream) = stream.as_mut() {
                    stream.close();
                }
                return outcome;
            }
        }
        if let Some(control) = &control {
            let takeover = control.take_takeover();
            let pause = !takeover && control.take_pause();
            if takeover || pause {
                if let Some(stream_ref) = stream.as_mut() {
                    stream_ref.close();
                }
                return WaitOutcome {
                    wait_id: set.id,
                    reason: WakeReason::UserInput {
                        kind: if takeover {
                            "takeover".to_owned()
                        } else {
                            "pause".to_owned()
                        },
                    },
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
            }
        }
        let mut disconnected = false;
        if let Some(stream_ref) = stream.as_mut() {
            let batch = stream_ref.drain(Some(started.elapsed().as_millis() as u64));
            pending_events.extend(batch);
            if !stream_ref.is_connected() {
                disconnected = true;
            }
        }
        if disconnected {
            stream = None;
        }
        if let Some(queue) = &steer_queue
            && let Ok(mut queue) = queue.lock()
        {
            for text in queue.drain(..) {
                pending_user.push(text);
            }
        }
        let now = started.elapsed().as_millis() as u64;
        let event_driven = stream.is_some() && !engine.contains_periodic_condition();
        let due = !baseline_checked
            || !pending_events.is_empty()
            || !pending_user.is_empty()
            || !event_driven
                && (engine.has_pending_stability()
                    || now.saturating_sub(last_probe_ms) >= next_poll_ms
                    || now >= set.timeout_ms)
            || engine.has_pending_stability()
            || now >= set.timeout_ms;
        if due {
            let probe_backend = backend.clone();
            let target_clone = target.clone();
            let events_for_tick = std::mem::take(&mut pending_events);
            let user_for_tick = std::mem::take(&mut pending_user);
            let now_for_tick = now;
            let cancel_for_tick = cancel.clone();
            let engine_for_tick = engine;
            let (returned_engine, result) = tokio::task::spawn_blocking(move || {
                let mut engine = engine_for_tick;
                let mut probe =
                    EventBackendProbe::new(probe_backend, allow_screenshots, target_clone);
                probe.set_events(events_for_tick);
                probe.pending_user_input = user_for_tick;
                let outcome =
                    wait_tick_outcome(&mut engine, &mut probe, now_for_tick, &cancel_for_tick);
                (engine, outcome)
            })
            .await
            .unwrap_or_else(|err| {
                (
                    WaitEngine::new(set.clone()).expect("validated wait set"),
                    Some(WaitOutcome {
                        wait_id: set.id,
                        reason: WakeReason::BackendUnavailable {
                            detail: format!("wait probe task failed: {err}"),
                        },
                        elapsed_ms: now,
                    }),
                )
            });
            engine = returned_engine;
            baseline_checked = true;
            if let Some(outcome) = result {
                if let Some(stream) = stream.as_mut() {
                    stream.close();
                }
                return outcome;
            }
            last_probe_ms = now;
            if !event_driven {
                next_poll_ms = (next_poll_ms.saturating_mul(2)).clamp(set.poll_ms.max(20), 2000);
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(if event_driven { 25 } else { 25 })) => {}
        }
    }
}

/// Run a virtual-clock wait loop over a `MockDesktop` script. Tests use this
/// to advance time deterministically with zero real sleeps and observe how
/// many predicate ticks/probes were needed.
#[cfg(test)]
pub fn wait_virtual_for_tests(
    backend: Arc<dyn DesktopBackend>,
    mock: &alterc_gui::MockDesktop,
    set: &WaitSet,
    allow_screenshots: bool,
    advance_ms: u64,
    max_steps: usize,
    probe_ticks: &mut usize,
    observe_calls: &std::sync::atomic::AtomicUsize,
) -> WaitOutcome {
    let mut engine = WaitEngine::new(set.clone()).expect("valid wait set");
    let target = wait_set_target(set, &engine);
    let mut stream = backend
        .subscribe_events(
            target.as_ref().unwrap_or(&WindowTarget::app("")),
            EventInterest::all(),
        )
        .ok();
    let mut probe = EventBackendProbe::new(backend, allow_screenshots, target);
    let mut elapsed = 0u64;
    let mut last_probe = 0u64;
    let cancel = AtomicBool::new(false);
    // Establish present/target baselines with one initial probe tick; idle
    // event-driven steps afterward skip probing until an event arrives.
    probe.set_events(Vec::new());
    *probe_ticks += 1;
    if let Some(outcome) = wait_tick_outcome(&mut engine, &mut probe, 0, &cancel) {
        return outcome;
    }
    for _ in 0..max_steps {
        mock.advance_clock(advance_ms);
        elapsed += advance_ms;
        let events = stream
            .as_mut()
            .map(|s| s.drain(Some(elapsed)))
            .unwrap_or_default();
        let event_driven = stream.is_some() && !engine.contains_periodic_condition();
        let due = !events.is_empty()
            || !event_driven
                && (engine.has_pending_stability()
                    || elapsed.saturating_sub(last_probe) >= set.poll_ms
                    || elapsed >= set.timeout_ms)
            || engine.has_pending_stability()
            || elapsed >= set.timeout_ms;
        if due {
            probe.set_events(events);
            *probe_ticks += 1;
            let before = observe_calls.load(Ordering::SeqCst);
            let outcome = wait_tick_outcome(&mut engine, &mut probe, elapsed, &cancel);
            let _ = before;
            last_probe = elapsed;
            if let Some(outcome) = outcome {
                return outcome;
            }
        }
    }
    WaitOutcome {
        wait_id: set.id,
        reason: WakeReason::Timeout,
        elapsed_ms: elapsed,
    }
}

// --- session_wait tool JSON parsing (gui-v2 planner tool) -------------------

use serde_json::Value;

fn parse_wait_condition_value(
    condition: &Value,
    stable_for_ms: u64,
    debounce_ms: u64,
) -> Result<alterc_core::WaitExpr, String> {
    use alterc_core::watch::WatchRect;
    use alterc_core::{WaitCondition, WaitExpr};
    let kind = condition
        .get("type")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    let required_str = |key: &str| -> Result<String, String> {
        condition
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .ok_or_else(|| format!("condition requires `{key}`"))
    };
    let optional_str = |key: &str| -> Option<String> {
        condition
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
    };
    let parse_region = || -> Result<WatchRect, String> {
        let region = condition
            .get("region")
            .ok_or_else(|| "region condition requires region".to_owned())?;
        let number = |key: &str| -> Result<f64, String> {
            region
                .get(key)
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("region.{key} must be a number"))
        };
        Ok(WatchRect {
            x: number("x")?,
            y: number("y")?,
            w: number("w")?,
            h: number("h")?,
        })
    };
    let parsed = match kind.as_str() {
        "window_title_matches" => WaitCondition::WindowTitleMatches {
            app: required_str("app")?,
            window: optional_str("window").or_else(|| optional_str("window_id")),
            pattern: required_str("pattern")?,
        },
        "ax_element" => WaitCondition::AxElement {
            app: required_str("app")?,
            window: optional_str("window").or_else(|| optional_str("window_id")),
            role: optional_str("role"),
            label_contains: optional_str("label_contains"),
            state: optional_str("state"),
        },
        "app_frontmost" => WaitCondition::AppFrontmost {
            app: required_str("app")?,
        },
        "window_focused" => WaitCondition::WindowFocused {
            app: required_str("app")?,
            window: optional_str("window").or_else(|| optional_str("window_id")),
        },
        "window_appeared" => WaitCondition::WindowAppeared {
            app: required_str("app")?,
            title_contains: optional_str("title_contains"),
        },
        "window_disappeared" => WaitCondition::WindowDisappeared {
            app: required_str("app")?,
            window: optional_str("window").or_else(|| optional_str("window_id")),
            title_contains: optional_str("title_contains"),
        },
        "region_stable" => WaitCondition::RegionStable {
            app: required_str("app")?,
            region: parse_region()?,
            stable_ms: condition
                .get("stable_ms")
                .and_then(Value::as_u64)
                .unwrap_or(400),
            threshold: condition
                .get("threshold")
                .and_then(Value::as_f64)
                .unwrap_or(0.02) as f32,
        },
        "region_changed" => WaitCondition::RegionChanged {
            app: required_str("app")?,
            region: parse_region()?,
            threshold: condition
                .get("threshold")
                .and_then(Value::as_f64)
                .unwrap_or(0.1) as f32,
        },
        "timer" => WaitCondition::Timer {
            ms: condition.get("ms").and_then(Value::as_u64).unwrap_or(1000),
        },
        "hotkey" => WaitCondition::Hotkey {
            combo: required_str("combo")?,
        },
        "user_input" => WaitCondition::UserInput {
            kind: optional_str("kind"),
        },
        "external_change" => WaitCondition::ExternalChange {
            app: optional_str("app"),
        },
        other => return Err(format!("unknown session_wait condition `{other}`")),
    };
    Ok(WaitExpr::condition(parsed).with_stability(stable_for_ms, debounce_ms))
}

fn parse_wait_target_value(value: &Value) -> Result<WindowTarget, String> {
    let app = value
        .get("app")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "target requires app".to_owned())?
        .to_owned();
    Ok(WindowTarget {
        app,
        bundle_id: value
            .get("bundle_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        window_id: value
            .get("window_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        title_hint: value
            .get("title_hint")
            .and_then(Value::as_str)
            .map(str::to_owned),
        anchor_label: value
            .get("anchor_label")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn infer_target_from_wait_expr(expr: &alterc_core::WaitExpr) -> Option<WindowTarget> {
    use alterc_core::{WaitCondition, WaitExpr};
    match expr {
        WaitExpr::Condition { condition, .. } => match condition {
            WaitCondition::WindowTitleMatches { app, window, .. }
            | WaitCondition::AxElement { app, window, .. }
            | WaitCondition::WindowFocused { app, window } => Some(WindowTarget {
                app: app.clone(),
                window_id: window.clone(),
                ..Default::default()
            }),
            WaitCondition::AppFrontmost { app }
            | WaitCondition::WindowAppeared { app, .. }
            | WaitCondition::RegionStable { app, .. }
            | WaitCondition::RegionChanged { app, .. } => Some(WindowTarget {
                app: app.clone(),
                ..Default::default()
            }),
            WaitCondition::WindowDisappeared {
                app,
                window,
                title_contains,
            } => Some(WindowTarget {
                app: app.clone(),
                window_id: window.clone(),
                title_hint: title_contains.clone(),
                ..Default::default()
            }),
            WaitCondition::ExternalChange { app: Some(app) } => Some(WindowTarget {
                app: app.clone(),
                ..Default::default()
            }),
            _ => None,
        },
        WaitExpr::Any { conditions, .. } | WaitExpr::All { conditions, .. } => {
            conditions.iter().find_map(infer_target_from_wait_expr)
        }
    }
}

pub fn parse_wait_set(args: &Value) -> Result<WaitSet, String> {
    use alterc_core::WaitExpr;
    let stable = args
        .get("stable_for_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let debounce = args.get("debounce_ms").and_then(Value::as_u64).unwrap_or(0);
    let expr = if let Some(expr_value) = args.get("expr") {
        serde_json::from_value::<WaitExpr>(expr_value.clone())
            .map_err(|err| format!("invalid wait expression: {err}"))?
    } else if let Some(conditions) = args.get("conditions").and_then(Value::as_array) {
        if conditions.is_empty() {
            return Err("session_wait conditions must not be empty".to_owned());
        }
        let mut parsed = Vec::with_capacity(conditions.len());
        for condition in conditions {
            parsed.push(parse_wait_condition_value(condition, 0, 0)?);
        }
        let mode = args
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("any")
            .to_ascii_lowercase();
        let group = match mode.as_str() {
            "any" => WaitExpr::any(parsed),
            "all" => WaitExpr::all(parsed),
            other => return Err(format!("unknown wait mode `{other}` (expected any or all)")),
        };
        group.with_stability(stable, debounce)
    } else if let Some(condition) = args.get("condition") {
        parse_wait_condition_value(condition, stable, debounce)?
    } else {
        return Err("session_wait requires condition, conditions or expr".to_owned());
    };
    let target = match args.get("target") {
        Some(value) if !value.is_null() => Some(parse_wait_target_value(value)?),
        _ => infer_target_from_wait_expr(&expr),
    };
    let set = WaitSet {
        id: 1,
        expr,
        timeout_ms: args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(120_000),
        poll_ms: args.get("poll_ms").and_then(Value::as_u64).unwrap_or(250),
        reason: args
            .get("reason")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("waiting for the app to reach the desired state")
            .to_owned(),
        target,
    };
    set.validate()?;
    Ok(set)
}

pub fn begin_wait_from_args(
    args: &Value,
    interaction: &mut InteractionState,
    now_ms: u64,
) -> Result<(WaitSet, StateCard), String> {
    use alterc_core::interaction::{ControlOwner, ControlWaitOwner, InteractionPhase};
    let set = parse_wait_set(args)?;
    if interaction.phase == InteractionPhase::Idle {
        interaction.phase = InteractionPhase::Planning;
        interaction.owner = ControlOwner::Assistant;
    }
    let owner = if set.has_user_input() {
        ControlWaitOwner::User
    } else {
        ControlWaitOwner::External
    };
    interaction.begin_wait(set.clone(), owner, now_ms)?;
    let card = StateCard {
        version: interaction.revision,
        snapshot_id: None,
        app: set
            .target
            .as_ref()
            .map(|target| target.app.clone())
            .unwrap_or_default(),
        target: set.target.clone(),
        title: None,
        phase: interaction.phase,
        owner: interaction.owner,
        focused: None,
        actionable: Vec::new(),
        delta: None,
        wait: interaction.wait.clone(),
        last_wake: interaction.last_wake.clone(),
        active_elapsed_ms: interaction.active_elapsed_ms(),
        last_action: interaction.ledger.last_side_effect().cloned(),
        last_change: interaction.last_change,
    };
    Ok((set, card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alterc_core::interaction::{
        ActionLedger, ChangeClass, ControlOwner, ControlWaitOwner, InteractionPhase, LedgerStatus,
        WaitCondition, WaitExpr, WaitSet, WindowTarget, classify_change,
    };
    use alterc_gui::{
        Action, ActionPlan, DesktopBackend, ElementRef, EventInterest, GuiError, MockDesktop,
        MockEventTransport, MockMutation, ObserveRequest, SnapshotId, Step,
    };

    fn set_for(condition: WaitCondition, target: Option<WindowTarget>) -> WaitSet {
        let mut set = WaitSet::single(condition, 5000, 250, "test wait");
        set.target = target;
        set
    }

    fn run_virtual(
        mock: &MockDesktop,
        backend: Arc<dyn DesktopBackend>,
        set: &WaitSet,
        step_ms: u64,
        max_steps: usize,
    ) -> (WaitOutcome, usize) {
        let before = mock.observe_calls();
        let mut ticks = 0usize;
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let outcome = super::wait_virtual_for_tests(
            backend, mock, set, false, step_ms, max_steps, &mut ticks, &calls,
        );
        (outcome, mock.observe_calls().saturating_sub(before))
    }

    #[test]
    fn scenario_1_turn_based_external_change_wakes_and_old_snapshot_is_rejected() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let initial = backend.observe(&ObserveRequest::new("Notes")).unwrap();
        let old_snapshot = initial.snapshot;
        let note_ref = ElementRef::new(
            initial.snapshot,
            initial
                .elements
                .iter()
                .find(|e| e.label.as_deref() == Some("Note body"))
                .unwrap()
                .id,
        );
        mock.schedule_mutation(500, MockMutation::SetTitle("Notes — Your turn".to_owned()));
        let target = WindowTarget {
            app: "Notes".to_owned(),
            window_id: Some("notes-main".to_owned()),
            anchor_label: Some("Note body".to_owned()),
            ..Default::default()
        };
        let set = set_for(
            WaitCondition::WindowTitleMatches {
                app: "Notes".to_owned(),
                window: Some("notes-main".to_owned()),
                pattern: "Your turn".to_owned(),
            },
            Some(target.clone()),
        );
        let (outcome, observes) = run_virtual(&mock, backend.clone(), &set, 50, 40);
        match &outcome.reason {
            WakeReason::PredicateMet { detail, .. } => assert!(detail.contains("Your turn")),
            other => panic!("expected title wake, got {other:?}"),
        }
        assert_eq!(outcome.elapsed_ms, 500);
        assert!(
            observes <= 2,
            "event-driven wait should probe only on event, got {observes}"
        );
        // A fresh observe after wake re-anchors the target window.
        let fresh = resolve_target_observation(backend.as_ref(), &target).unwrap();
        assert!(fresh.snapshot > old_snapshot);
        // Acting on the pre-wake ref is rejected and does not mutate state.
        let stale = backend.act(
            ActionPlan::new(
                old_snapshot,
                vec![Step::new(
                    Some(note_ref),
                    Action::SetValue("stale".to_owned()),
                )],
            ),
            &AtomicBool::new(false),
        );
        assert!(matches!(stale, Err(GuiError::StaleSnapshot { .. })));
        // Action on the fresh snapshot succeeds and verifies.
        let fresh_ref = ElementRef::new(
            fresh.snapshot,
            fresh
                .elements
                .iter()
                .find(|e| e.label.as_deref() == Some("Note body"))
                .unwrap()
                .id,
        );
        let outcome_act = backend
            .act(
                ActionPlan::new(
                    fresh.snapshot,
                    vec![Step::new(
                        Some(fresh_ref),
                        Action::SetValue("e2e4".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            )
            .unwrap();
        assert!(outcome_act.results.iter().all(|r| r.ok));
        let after = outcome_act.observation.unwrap();
        assert!(
            after
                .elements
                .iter()
                .any(|e| e.value.as_deref() == Some("e2e4"))
        );
        // Run again keeps the session reusable.
        let mut state =
            InteractionState::with_phase(InteractionPhase::Planning, ControlOwner::Assistant);
        state
            .begin_wait(set, ControlWaitOwner::External, 0)
            .unwrap();
        state
            .record_wake(&outcome, InteractionPhase::Planning, 500)
            .unwrap();
        assert_eq!(state.phase, InteractionPhase::Planning);
    }

    #[test]
    fn scenario_2_chat_burst_coalesces_and_requires_only_one_wake() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let target = WindowTarget {
            app: "Notes".to_owned(),
            window_id: Some("notes-main".to_owned()),
            ..Default::default()
        };
        let set = set_for(
            WaitCondition::AxElement {
                app: "Notes".to_owned(),
                window: Some("notes-main".to_owned()),
                role: Some("AXStaticText".to_owned()),
                label_contains: Some("New message".to_owned()),
                state: None,
            },
            Some(target.clone()),
        );
        mock.schedule_mutation(
            200,
            MockMutation::AddElement {
                label: "New message".to_owned(),
                role: "AXStaticText".to_owned(),
                value: Some("Hi".to_owned()),
                actions: Vec::new(),
            },
        );
        mock.schedule_mutation(
            200,
            MockMutation::AddElement {
                label: "New message 2".to_owned(),
                role: "AXStaticText".to_owned(),
                value: Some("Again".to_owned()),
                actions: Vec::new(),
            },
        );
        let (outcome, _) = run_virtual(&mock, backend.clone(), &set, 50, 20);
        assert!(matches!(outcome.reason, WakeReason::PredicateMet { .. }));
        // Fresh state after wake contains both coalesced messages and allows one reply action.
        let fresh = resolve_target_observation(backend.as_ref(), &target).unwrap();
        assert!(
            fresh
                .elements
                .iter()
                .any(|e| e.label.as_deref() == Some("New message 2"))
        );
        let reply_ref = ElementRef::new(
            fresh.snapshot,
            fresh
                .elements
                .iter()
                .find(|e| e.label.as_deref() == Some("Note body"))
                .unwrap()
                .id,
        );
        let outcome_act = backend
            .act(
                ActionPlan::new(
                    fresh.snapshot,
                    vec![Step::new(
                        Some(reply_ref),
                        Action::SetValue("reply".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            )
            .unwrap();
        assert!(outcome_act.results.iter().all(|r| r.ok));
        assert!(mock.observe_calls() > 0);
        // A fresh event stream coalesces same-kind burst events 10ms apart.
        let coalesce = MockDesktop::new();
        let coalesce_backend: Arc<dyn DesktopBackend> = Arc::new(coalesce.clone());
        coalesce.schedule_mutation(
            200,
            MockMutation::AddElement {
                label: "New message".to_owned(),
                role: "AXStaticText".to_owned(),
                value: Some("Hi".to_owned()),
                actions: Vec::new(),
            },
        );
        coalesce.schedule_mutation(
            210,
            MockMutation::AddElement {
                label: "New message 2".to_owned(),
                role: "AXStaticText".to_owned(),
                value: Some("Again".to_owned()),
                actions: Vec::new(),
            },
        );
        let mut stream = coalesce_backend
            .subscribe_events(&target, EventInterest::all())
            .unwrap();
        coalesce.advance_clock(200);
        let batch1 = stream.drain(Some(200));
        coalesce.advance_clock(10);
        let batch2 = stream.drain(Some(210));
        assert_eq!(batch1.len(), 1, "same-kind burst coalesced");
        assert_eq!(batch2.len(), 0, "second event merged into first summary");
    }

    #[test]
    fn scenario_3_upload_progress_done_error_timeout_and_cancel() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let set = {
            let mut s = WaitSet::single(
                WaitCondition::WindowTitleMatches {
                    app: "Notes".to_owned(),
                    window: None,
                    pattern: "Done|Error".to_owned(),
                },
                2000,
                100,
                "waiting for upload result",
            );
            s.target = Some(WindowTarget {
                app: "Notes".to_owned(),
                window_id: Some("notes-main".to_owned()),
                ..Default::default()
            });
            s
        };
        for (at, title) in [
            (100, "Upload 10%"),
            (200, "Upload 50%"),
            (300, "Upload Done"),
        ] {
            mock.schedule_mutation(at, MockMutation::SetTitle(title.to_owned()));
        }
        let (outcome, observes) = run_virtual(&mock, backend.clone(), &set, 50, 30);
        assert!(matches!(outcome.reason, WakeReason::PredicateMet { .. }));
        assert_eq!(outcome.elapsed_ms, 300);
        assert!(observes <= 4, "observe={observes}");
        // Error title also wakes with a fresh state card rather than claiming done.
        let mock2 = MockDesktop::new();
        let backend2: Arc<dyn DesktopBackend> = Arc::new(mock2.clone());
        mock2.schedule_mutation(120, MockMutation::SetTitle("Upload Error".to_owned()));
        let (err_outcome, _) = run_virtual(&mock2, backend2, &set, 50, 20);
        assert!(matches!(
            err_outcome.reason,
            WakeReason::PredicateMet { .. }
        ));
        assert_eq!(mock2.window_title(), "Upload Error");
        // Timeout returns a distinct reason (no predicate wake).
        let mock3 = MockDesktop::new();
        let backend3: Arc<dyn DesktopBackend> = Arc::new(mock3.clone());
        let mut timeout_set = set.clone();
        timeout_set.timeout_ms = 500;
        let (timeout, _) = run_virtual(&mock3, backend3, &timeout_set, 100, 10);
        assert!(matches!(timeout.reason, WakeReason::Timeout));
        // Cancel is immediate and distinct.
        let mut engine = WaitEngine::new(set).unwrap();
        let mut probe = EventBackendProbe::new(backend, false, None);
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            wait_tick_outcome(&mut engine, &mut probe, 10, &cancel),
            Some(WaitOutcome {
                reason: WakeReason::Cancelled,
                ..
            })
        ));
    }

    #[test]
    fn scenario_4_login_2fa_external_change_then_continue_after_pause() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let initial = backend.observe(&ObserveRequest::new("Notes")).unwrap();
        let set = {
            let mut s = WaitSet::single(
                WaitCondition::ExternalChange {
                    app: Some("Notes".to_owned()),
                },
                3000,
                100,
                "waiting for the sign-in page to change",
            );
            s.target = Some(WindowTarget {
                app: "Notes".to_owned(),
                window_id: Some("notes-main".to_owned()),
                anchor_label: Some("Note body".to_owned()),
                ..Default::default()
            });
            s
        };
        mock.schedule_mutation(
            400,
            MockMutation::ExternalChange {
                detail: "user entered 2FA code on the page".to_owned(),
            },
        );
        let mut state =
            InteractionState::with_phase(InteractionPhase::Planning, ControlOwner::Assistant);
        state.advance_clock(0);
        state.advance_clock(1000);
        let active_before = state.active_elapsed_ms();
        state
            .begin_wait(set.clone(), ControlWaitOwner::External, 1000)
            .unwrap();
        let (outcome, _) = run_virtual(&mock, backend.clone(), &set, 50, 30);
        assert!(matches!(outcome.reason, WakeReason::ExternalChange { .. }));
        // Waiting time is recorded separately; active budget did not move.
        state
            .record_wake(&outcome, InteractionPhase::NeedsConfirmation, 4000)
            .unwrap();
        assert_eq!(state.active_elapsed_ms(), active_before);
        assert!(state.waiting_elapsed_ms() > 0);
        assert_eq!(state.phase, InteractionPhase::NeedsConfirmation);
        assert!(state.owner == ControlOwner::User);
        state.record_change(classify_change(
            true,
            false,
            &["user entered 2FA".to_owned()],
            false,
        ));
        assert!(matches!(state.last_change, Some(ChangeClass::External)));
        // Fresh observation invalidates pre-change snapshot and allows verified continuation.
        let fresh = resolve_target_observation(
            backend.as_ref(),
            &WindowTarget {
                app: "Notes".to_owned(),
                window_id: Some("notes-main".to_owned()),
                anchor_label: Some("Note body".to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(fresh.snapshot > initial.snapshot);
        state
            .record_wake(
                &WaitOutcome {
                    wait_id: 1,
                    reason: WakeReason::UserInput {
                        kind: "continue".to_owned(),
                    },
                    elapsed_ms: 0,
                },
                InteractionPhase::Planning,
                4100,
            )
            .unwrap();
        assert_eq!(state.phase, InteractionPhase::Planning);
        assert_eq!(state.owner, ControlOwner::Assistant);
    }

    #[test]
    fn scenario_5_shared_document_external_edit_prevents_overwrite_and_ledger_blocks_replay() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let initial = backend.observe(&ObserveRequest::new("Notes")).unwrap();
        let note_id = initial
            .elements
            .iter()
            .find(|e| e.label.as_deref() == Some("Note body"))
            .unwrap()
            .id;
        let stale_ref = ElementRef::new(initial.snapshot, note_id);
        mock.schedule_mutation(
            200,
            MockMutation::SetElementValue {
                label: "Note body".to_owned(),
                value: "Edited by user externally".to_owned(),
            },
        );
        let target = WindowTarget {
            app: "Notes".to_owned(),
            window_id: Some("notes-main".to_owned()),
            ..Default::default()
        };
        let set = set_for(
            WaitCondition::ExternalChange {
                app: Some("Notes".to_owned()),
            },
            Some(target.clone()),
        );
        let (outcome, _) = run_virtual(&mock, backend.clone(), &set, 50, 20);
        assert!(matches!(outcome.reason, WakeReason::ExternalChange { .. }));
        assert_eq!(
            mock.external_set_value("Note body", "Edited by user externally"),
            true
        );
        // Old snapshot cannot overwrite external content.
        let err = backend
            .act(
                ActionPlan::new(
                    initial.snapshot,
                    vec![Step::new(
                        Some(stale_ref),
                        Action::SetValue("stale overwrite".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert!(matches!(err, GuiError::StaleSnapshot { .. }));
        // Fresh action is recorded in ledger and cannot be replayed on Continue.
        let fresh = resolve_target_observation(backend.as_ref(), &target).unwrap();
        assert!(
            fresh
                .elements
                .iter()
                .any(|e| e.value.as_deref() == Some("Edited by user externally"))
        );
        let fresh_ref = ElementRef::new(
            fresh.snapshot,
            fresh
                .elements
                .iter()
                .find(|e| e.label.as_deref() == Some("Note body"))
                .unwrap()
                .id,
        );
        let act = backend
            .act(
                ActionPlan::new(
                    fresh.snapshot,
                    vec![Step::new(
                        Some(fresh_ref),
                        Action::SetValue("merged".to_owned()),
                    )],
                ),
                &AtomicBool::new(false),
            )
            .unwrap();
        assert!(act.results.iter().all(|r| r.ok));
        let mut ledger = ActionLedger::default();
        let id = ledger
            .begin(
                "act",
                "act:set Note body merged",
                "set Note body",
                Some(fresh.snapshot.0),
                true,
                1,
            )
            .unwrap();
        ledger.mark(id, LedgerStatus::Succeeded);
        assert!(
            ledger
                .begin(
                    "act",
                    "act:set Note body merged",
                    "set Note body",
                    Some(99),
                    true,
                    2
                )
                .is_err()
        );
        assert!(
            ledger
                .begin("observe", "observe:Notes", "observe", Some(99), false, 3)
                .is_ok()
        );
        assert_eq!(
            classify_change(true, true, &["explicit external signal".to_owned()], false),
            ChangeClass::Mixed
        );
    }

    #[test]
    fn scenario_6_user_pause_steer_takeover_do_not_replay_or_steal_focus() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let mut state =
            InteractionState::with_phase(InteractionPhase::Planning, ControlOwner::Assistant);
        state.advance_clock(0);
        let ledger_id = state
            .ledger
            .begin("send", "send:hello", "send message", Some(1), true, 10)
            .unwrap();
        state.ledger.mark(ledger_id, LedgerStatus::Succeeded);
        // UserInput wait wakes from steering without touching planner/tokens.
        let set = set_for(
            WaitCondition::UserInput {
                kind: Some("steer".to_owned()),
            },
            None,
        );
        let mut engine = WaitEngine::new(set.clone()).unwrap();
        let mut probe = EventBackendProbe::new(backend.clone(), false, None);
        probe.push_user_input("change the reply tone".to_owned());
        let outcome = wait_tick_outcome(&mut engine, &mut probe, 100, &AtomicBool::new(false))
            .expect("user input wakes wait");
        assert!(matches!(outcome.reason, WakeReason::UserInput { .. }));
        state.begin_wait(set, ControlWaitOwner::User, 0).unwrap();
        state
            .record_wake(&outcome, InteractionPhase::Planning, 6000)
            .unwrap();
        assert_eq!(
            state.active_elapsed_ms(),
            0,
            "waiting for user did not consume active budget"
        );
        // Side effect already succeeded is blocked on Continue/resume.
        assert!(
            state
                .ledger
                .begin("send", "send:hello", "send message", Some(2), true, 6100)
                .is_err()
        );
        // Takeover pauses control without stealing focus or running actions.
        let control = crate::agent::RunControl::new();
        control.request_takeover();
        assert!(control.take_takeover());
        state.set_phase(InteractionPhase::Paused, 6200).unwrap();
        state.owner = ControlOwner::User;
        assert!(!state.owner.assistant_can_act());
        assert_eq!(
            mock.frontmost_app(),
            "Notes",
            "runtime must not steal focus"
        );
        // Pause flag and Continue hand control back explicitly.
        control.request_pause();
        assert!(control.take_pause());
        control.request_continue();
        assert!(control.take_continue());
        state.set_phase(InteractionPhase::Planning, 6300).unwrap();
        state.owner = ControlOwner::Assistant;
        assert!(state.phase.is_active());
    }

    #[test]
    fn scenario_7_multi_window_popup_non_frontmost_and_target_lost() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let target = WindowTarget {
            app: "Notes".to_owned(),
            window_id: Some("notes-main".to_owned()),
            anchor_label: Some("Note body".to_owned()),
            ..Default::default()
        };
        // Popup appears and another app becomes frontmost; target id still resolves.
        mock.schedule_mutation(
            100,
            MockMutation::AddPopup {
                id: "notes-popup-1".to_owned(),
                title: "Share note".to_owned(),
                label: "Share dialog".to_owned(),
            },
        );
        mock.schedule_mutation(150, MockMutation::SetFrontmost("Finder".to_owned()));
        mock.advance_clock(200);
        let windows = backend.list_windows("Notes").unwrap();
        assert!(windows.iter().any(|w| w.id == "notes-main"));
        assert!(windows.iter().any(|w| w.id == "notes-popup-1"));
        let popup_req = {
            let mut req = ObserveRequest::new("Notes");
            req.window = Some("notes-popup-1".to_owned());
            req
        };
        let popup_obs = backend.observe(&popup_req).unwrap();
        assert_eq!(popup_obs.window.as_ref().unwrap().id, "notes-popup-1");
        let main_obs = resolve_target_observation(backend.as_ref(), &target).unwrap();
        assert_eq!(main_obs.window.as_ref().unwrap().id, "notes-main");
        // Primary window disappears: wait wakes on WindowDisappeared and resolve fails clearly.
        mock.schedule_mutation(300, MockMutation::SetPrimaryVisible(false));
        let set = set_for(
            WaitCondition::WindowDisappeared {
                app: "Notes".to_owned(),
                window: Some("notes-main".to_owned()),
                title_contains: None,
            },
            Some(target.clone()),
        );
        let (outcome, _) = run_virtual(&mock, backend.clone(), &set, 50, 20);
        assert!(matches!(outcome.reason, WakeReason::PredicateMet { .. }));
        let err = resolve_target_observation(backend.as_ref(), &target).unwrap_err();
        assert!(err.contains("target window unavailable") || err.contains("no longer"));
        // WindowAppeared condition detects the popup window when target is app-level.
        let mock2 = MockDesktop::new();
        let backend2: Arc<dyn DesktopBackend> = Arc::new(mock2.clone());
        mock2.schedule_mutation(
            100,
            MockMutation::AddPopup {
                id: "p1".to_owned(),
                title: "Confirm upload".to_owned(),
                label: "Upload dialog".to_owned(),
            },
        );
        let popup_set = set_for(
            WaitCondition::WindowAppeared {
                app: "Notes".to_owned(),
                title_contains: Some("Confirm".to_owned()),
            },
            Some(WindowTarget::app("Notes")),
        );
        let (popup_wake, _) = run_virtual(&mock2, backend2, &popup_set, 50, 20);
        assert!(matches!(popup_wake.reason, WakeReason::PredicateMet { .. }));
    }

    #[test]
    fn scenario_8_wait_timeout_budget_and_continue_no_duplicate_side_effect() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let mut interaction =
            InteractionState::with_phase(InteractionPhase::Planning, ControlOwner::Assistant);
        interaction.advance_clock(0);
        interaction.advance_clock(1500);
        assert_eq!(interaction.active_elapsed_ms(), 1500);
        let mut set = set_for(WaitCondition::Timer { ms: 2000 }, None);
        set.timeout_ms = 1000;
        interaction
            .begin_wait(set.clone(), ControlWaitOwner::External, 1500)
            .unwrap();
        // Virtual wait with real 2000ms timeout (step 100ms) does not consume active budget.
        let (timeout, _) = run_virtual(&mock, backend.clone(), &set, 100, 25);
        assert!(matches!(timeout.reason, WakeReason::Timeout));
        interaction
            .record_wake(&timeout, InteractionPhase::NeedsConfirmation, 5000)
            .unwrap();
        assert_eq!(interaction.active_elapsed_ms(), 1500);
        assert!(interaction.waiting_elapsed_ms() >= 1000);
        assert!(interaction.phase == InteractionPhase::NeedsConfirmation);
        assert_eq!(interaction.owner, ControlOwner::User);
        // Replay of a completed side effect remains blocked after Continue.
        let id = interaction
            .ledger
            .begin("send", "send:done", "send done", Some(1), true, 1600)
            .unwrap();
        interaction.ledger.mark(id, LedgerStatus::Succeeded);
        interaction
            .record_wake(
                &WaitOutcome {
                    wait_id: set.id,
                    reason: WakeReason::UserInput {
                        kind: "continue".to_owned(),
                    },
                    elapsed_ms: 0,
                },
                InteractionPhase::Planning,
                5100,
            )
            .unwrap();
        assert!(
            interaction
                .ledger
                .begin("send", "send:done", "send done", Some(2), true, 5200)
                .is_err()
        );
        // No-progress only counts active rounds; waiting rounds do not increment it.
        assert!(interaction.note_active_fingerprint(42));
        assert!(!interaction.note_active_fingerprint(42));
        assert_eq!(interaction.no_progress_active_rounds, 1);
        let before_wait_rounds = interaction.no_progress_active_rounds;
        interaction
            .begin_wait(set.clone(), ControlWaitOwner::External, 6000)
            .unwrap();
        interaction.advance_clock(8000);
        assert_eq!(interaction.no_progress_active_rounds, before_wait_rounds);
        assert!(
            !interaction.note_active_fingerprint(42),
            "waiting does not count progress rounds"
        );
        assert_eq!(interaction.no_progress_active_rounds, before_wait_rounds);
    }

    #[test]
    fn event_source_burst_backpressure_disconnect_permission_and_fallback() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        let target = WindowTarget::app("Notes");
        // Burst of 400 title changes coalesces by kind/time and stays bounded.
        for index in 0..400 {
            mock.schedule_mutation(index * 10, MockMutation::SetTitle(format!("Title {index}")));
        }
        let mut stream = backend
            .subscribe_events(&target, EventInterest::all())
            .unwrap();
        mock.advance_clock(5000);
        let events = stream.drain(Some(5000));
        assert!(!events.is_empty());
        assert!(
            events.len() < 400,
            "burst should be coalesced, got {}",
            events.len()
        );
        assert!(events.windows(2).all(|w| w[0].seq <= w[1].seq));
        // Unsupported/denied/disconnected transports produce fallback signals.
        mock.set_event_transport(MockEventTransport::Unsupported);
        assert!(
            backend
                .subscribe_events(&target, EventInterest::all())
                .is_err()
        );
        mock.set_event_transport(MockEventTransport::PermissionDenied);
        assert!(matches!(
            backend.subscribe_events(&target, EventInterest::all()),
            Err(GuiError::PermissionDenied)
        ));
        mock.set_event_transport(MockEventTransport::Disconnected);
        let mut disconnected = backend
            .subscribe_events(&target, EventInterest::all())
            .unwrap();
        assert!(!disconnected.is_connected());
        assert!(matches!(
            disconnected.recv_timeout(1),
            EventPoll::Disconnected
        ));
        // Fallback polling still wakes with no stream (virtual clock, no real sleep).
        mock.set_event_transport(MockEventTransport::Unsupported);
        mock.schedule_mutation(300, MockMutation::SetTitle("Fallback done".to_owned()));
        let set = set_for(
            WaitCondition::WindowTitleMatches {
                app: "Notes".to_owned(),
                window: None,
                pattern: "Fallback done".to_owned(),
            },
            Some(target),
        );
        let (outcome, observes) = run_virtual(&mock, backend, &set, 50, 20);
        assert!(matches!(outcome.reason, WakeReason::PredicateMet { .. }));
        assert!(observes >= 1);
    }
    #[test]
    fn long_wait_is_event_driven_not_polling_observe_loop() {
        let mock = MockDesktop::new();
        let backend: Arc<dyn DesktopBackend> = Arc::new(mock.clone());
        mock.schedule_mutation(9000, MockMutation::SetTitle("Reply ready".to_owned()));
        let mut set = set_for(
            WaitCondition::WindowTitleMatches {
                app: "Notes".to_owned(),
                window: Some("notes-main".to_owned()),
                pattern: "Reply ready".to_owned(),
            },
            Some(WindowTarget {
                app: "Notes".to_owned(),
                window_id: Some("notes-main".to_owned()),
                ..Default::default()
            }),
        );
        set.timeout_ms = 12_000;
        let (outcome, observes) = run_virtual(&mock, backend, &set, 50, 200);
        assert!(matches!(outcome.reason, WakeReason::PredicateMet { .. }));
        assert_eq!(outcome.elapsed_ms, 9000);
        // Baseline + wake = 2 observes; legacy 250ms polling across 9s is 37 ticks.
        assert!(observes <= 2, "expected <=2 observes, got {observes}");
        let legacy_poll_ticks = 9000 / 250 + 1;
        assert_eq!(legacy_poll_ticks, 37);
    }
}
