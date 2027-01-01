// SPDX-License-Identifier: AGPL-3.0-or-later
//! AlterC v0.2.7 — the living dial host: dock, recorder, flight, puck,
//! peek, live panel and report share one ink window and one state machine.

mod agent;
mod audio;
mod bench;
mod catalog;
mod config_store;
mod host;
mod hotkey;
mod i18n;
mod icons;
#[cfg(feature = "gui-v2")]
mod interaction_runtime;
mod mark;
mod motion;
mod native;
mod onboarding;
mod orchestrator;
mod palette;
mod progress_ui;
mod reminders;
mod router;
#[cfg(feature = "gui-v2")]
mod session_runtime;
mod settings;
mod sidecars;
mod teach;
mod tinyasr_worker;
mod voice_models;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use agent::{AgentEvent, ProviderRuntime};
use alterc_core::{
    Command, MiniCorner, MiniPosition, OutcomeStatus, ProviderConfig, RunEvent, TaskOutcome,
    TextDirection, Tier, Workflow, about_lines, find_recipe, help_lines, normalize_open_target,
    parse_command, recipe_lines, recipe_list_lines, summarize,
};
use alterc_llm::Turn;
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use freya::winit::dpi::{LogicalPosition, LogicalSize};
use freya::winit::window::{Window, WindowLevel};
use host::{Rect as HRect, Screen};
use i18n::{
    Lang, Script, content_dir, copy_capture_text, copy_close, copy_done, copy_menu_tooltip,
    copy_multiline_hint, copy_report_title, copy_screen_chip, copy_settings, copy_step_meta,
    copy_stop, copy_stopped, copy_stopped_error, copy_transcribing, copy_working, dir_rtl,
    dominant_report_lang, format_clock, is_rtl, isolate_ltr, line_height_for_text,
    placeholder_lang, placeholder_sequence, report_card_lang, resolve, script_of_text, start_align,
    text_font, tr, ui_dir, ui_font,
};
use keyboard_types::{Key, Modifiers, NamedKey};
use palette::{Palette, alpha, palette};
use serde_json::Value;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--bench-docs") {
        std::process::exit(bench::run_bench(&args));
    }
    if args.iter().any(|arg| arg == "--bench-t2") {
        std::process::exit(bench::run_bench_t2(&args));
    }
    if args.iter().any(|arg| arg == "--bench-preopen") {
        std::process::exit(bench::run_bench_preopen(&args));
    }
    if args.iter().any(|arg| arg == "--bench-learn-replay") {
        std::process::exit(bench::run_bench_learn_replay(&args));
    }
    if let Some(index) = args.iter().position(|arg| arg == "--t0") {
        let prompt = args.get(index + 1).cloned().unwrap_or_default();
        std::process::exit(bench::run_t0(&prompt));
    }
    if let Some(index) = args.iter().position(|arg| arg == "--tinyasr-worker") {
        let wav = args.get(index + 1).cloned().unwrap_or_default();
        let models_dir = args
            .iter()
            .position(|arg| arg == "--models-dir")
            .and_then(|i| args.get(i + 1))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(tinyasr_worker::default_models_dir);
        std::process::exit(tinyasr_worker::run_cli(&wav, &models_dir));
    }
    if let Some(index) = args.iter().position(|arg| arg == "--calibrate-chess") {
        let values: Vec<f64> = args
            .iter()
            .skip(index + 1)
            .take(4)
            .filter_map(|arg| arg.parse::<f64>().ok())
            .collect();
        if values.len() != 4 {
            eprintln!(
                "usage: alterc-desktop --calibrate-chess <x> <y> <w> <h>  (normalized 0..1 window-relative board rect)"
            );
            std::process::exit(2);
        }
        let rect = alterc_core::watch::WatchRect {
            x: values[0],
            y: values[1],
            w: values[2],
            h: values[3],
        };
        let (profile, warning) = config_store::load_chess_profile();
        if let Some(warning) = warning {
            eprintln!("warning: {warning}");
        }
        match profile.with_board_region(rect).and_then(|profile| {
            config_store::save_chess_profile(&profile).map(|path| (profile, path))
        }) {
            Ok((profile, path)) => {
                println!(
                    "calibrated Chess board region {:.3},{:.3},{:.3},{:.3} for {} -> {}",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    profile.bundle_id,
                    path.display()
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("error: {err}");
                std::process::exit(1);
            }
        }
    }
    if args.iter().any(|arg| arg == "--permission-doctor") {
        match sidecars::permission_doctor_with_mic_probe(false) {
            value => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                );
                std::process::exit(0);
            }
        }
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    let startup_config = config_store::init();
    // Register the shortcut before any window is shown/hidden by onboarding,
    // and keep it synced through config_store independently of window redraws.
    let _ = hotkey::apply_global_hotkey(&startup_config.hotkey);
    hotkey::watch_config(config_store::subscribe());

    launch(
        LaunchConfig::new()
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Medium.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-SemiBold.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Regular.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Medium.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!(
                    "../assets/fonts/InstrumentSans-SemiBold.ttf"
                )),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Bold.ttf")),
            )
            .with_fallback_font("Vazirmatn")
            .with_fallback_font("PingFang SC")
            .with_window(
                WindowConfig::new(app)
                    .with_title("AlterC")
                    .with_size(host::DOCK_W_IDLE as f64, host::DOCK_H_SINGLE as f64)
                    .with_decorations(false)
                    .with_transparency(true)
                    .with_background(Color::TRANSPARENT)
                    .with_window_attributes(|attrs, _| {
                        attrs.with_window_level(WindowLevel::AlwaysOnTop)
                    })
                    .with_window_handle(|window| {
                        let screen = cursor_screen();
                        let dock = host::dock_rect(screen, host::DOCK_W_IDLE, host::DOCK_H_SINGLE);
                        window
                            .set_outer_position(LogicalPosition::new(dock.x as f64, dock.y as f64));
                        native::configure_overlay_window(window);
                    }),
            ),
    );
}

// --- State ------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Notice {
    ok: bool,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
enum LogEntry {
    User(String),
    /// Final answer or a failure report shown in the dock.
    Assistant(String),
    /// Interim model narration that accompanied tool calls. Log-only.
    Plan(String),
    /// One planner round-trip timing line. Log-only.
    Step {
        step: usize,
        elapsed_ms: u64,
    },
    Tool {
        name: String,
        args: String,
        started_at: Option<Instant>,
        duration_ms: Option<u64>,
        result: Option<(bool, Vec<String>)>,
    },
    /// Workflow IR step, verification or evidence line (log-only).
    Workflow(String),
}

#[derive(Clone, Debug, PartialEq)]
struct ConversationTurn {
    user: String,
    assistant: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum HostPhase {
    Dock,
    Collapsing {
        start: Instant,
        dock: HRect,
        /// 48 px tile centred on the dock mark at the moment of collapse.
        from: HRect,
        target: HRect,
    },
    Flying {
        start: Instant,
        from: HRect,
        target: HRect,
        /// When set, the flight is returning to the dock and expands into it
        /// after landing on the mark.
        dock: Option<HRect>,
    },
    Expanding {
        start: Instant,
        tile: HRect,
        dock: HRect,
    },
    Puck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeAction {
    Voice,
    Models,
    Permissions,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Overlay {
    None,
    Menu,
    Peek { opened: Instant },
    Live { opened: Instant },
    Report { opened: Instant, from_dock: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    None,
    Working,
    Done,
    Stopped,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Needle {
    Orbit {
        origin: Instant,
    },
    Tween {
        from: f32,
        to: f32,
        start: Instant,
        duration_ms: u64,
    },
    Snap {
        from: f32,
        to: f32,
        start: Instant,
    },
}

fn needle_angle(needle: Needle, now: Instant, reduced: bool) -> f32 {
    match needle {
        Needle::Orbit { origin } => {
            if reduced {
                0.0
            } else {
                motion::orbit(0.0, ms_since(origin, now), motion::ORBIT_PUCK_MS)
            }
        }
        Needle::Tween {
            from,
            to,
            start,
            duration_ms,
        } => {
            if reduced {
                to
            } else {
                motion::tween_angle(from, to, ms_since(start, now), duration_ms)
            }
        }
        Needle::Snap { from, to, start } => {
            if reduced {
                to
            } else {
                motion::snap_angle(from, to, ms_since(start, now), motion::D_SNAP_MS)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
struct VuState {
    /// Most recent raw RMS samples (for the 60 ms moving average).
    raw: Vec<f32>,
    /// Smoothed levels feeding the five bars, oldest first.
    bars: Vec<f32>,
    /// True once the helper has actually emitted a real level.
    live: bool,
}

impl VuState {
    fn push(&mut self, level: f32) {
        self.live = true;
        self.raw.push(level.clamp(0.0, 1.0));
        if self.raw.len() > 3 {
            self.raw.remove(0);
        }
        let smoothed = motion::average_level(&self.raw);
        self.bars.push(smoothed);
        if self.bars.len() > motion::VU_BARS {
            self.bars.remove(0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DimsAnim {
    from_w: f32,
    to_w: f32,
    from_h: f32,
    to_h: f32,
    start: Instant,
}

#[derive(Clone, PartialEq)]
struct PendingConfirmation {
    prompt: String,
    workflow: Workflow,
    params: std::collections::BTreeMap<String, String>,
    tier: Tier,
}

#[derive(Clone, Copy)]
struct Handles {
    command: State<String>,
    entries: State<Vec<LogEntry>>,
    phase: State<HostPhase>,
    overlay: State<Overlay>,
    closing: State<Option<Instant>>,
    outcome: State<Outcome>,
    outcome_at: State<Option<Instant>>,
    task_started: State<Option<Instant>>,
    step_k: State<usize>,
    needle: State<Needle>,
    /// Latest raw planner Progress line (normalised at draw time).
    progress: State<Option<String>>,
    running: State<bool>,
    cancel: State<Arc<AtomicBool>>,
    notice: State<Option<Notice>>,
    /// Exact notice text with a Settings action button (Voice or Models).
    notice_action: State<Option<(String, NoticeAction)>>,
    pending_confirmation: State<Option<PendingConfirmation>>,
    context: State<Option<String>>,
    recording: State<bool>,
    transcribing: State<bool>,
    picking: State<bool>,
    mic_busy: State<bool>,
    rec_started: State<Option<Instant>>,
    vu: State<VuState>,
    hover_due: State<Option<Instant>>,
    hold_due: State<Option<Instant>>,
    peek_close_due: State<Option<Instant>>,
    hold_opened: State<bool>,
    final_peek_ready: State<bool>,
    dock_anchor: State<Option<(f32, f32)>>,
    dock_rect: State<HRect>,
    dock_screen: State<Screen>,
    puck_screen: State<Option<Screen>>,
    dims: State<Option<DimsAnim>>,
    last_target: State<Option<(f32, f32)>>,
    kick: State<Arc<tokio::sync::Notify>>,
    appeared: State<Instant>,
    menu_index: State<usize>,
    conversation: State<Vec<ConversationTurn>>,
    steer: State<Arc<Mutex<Vec<String>>>>,
    auto_send: State<bool>,
    run_control: State<Option<Arc<agent::RunControl>>>,
    interaction_card: State<Option<alterc_core::StateCard>>,
}

fn kick(handles: Handles) {
    handles.kick.read().notify_one();
}

static RUN_REQUESTS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static RESUME_REQUESTS: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
static PENDING_RESUME_STATE: OnceLock<Mutex<Option<alterc_core::InteractionState>>> =
    OnceLock::new();
static RUN_NOTIFY: OnceLock<tokio::sync::Notify> = OnceLock::new();

fn run_requests() -> &'static Mutex<Vec<String>> {
    RUN_REQUESTS.get_or_init(|| Mutex::new(Vec::new()))
}
fn run_notify() -> &'static tokio::sync::Notify {
    RUN_NOTIFY.get_or_init(tokio::sync::Notify::new)
}
/// Called by Settings → History "Run again": queues a fresh task with the same
/// prompt and wakes the host window.
pub(crate) fn request_run_again(prompt: String) {
    if let Ok(mut queue) = run_requests().lock() {
        queue.push(prompt);
    }
    run_notify().notify_one();
}

fn resume_requests() -> &'static Mutex<Vec<(String, String)>> {
    RESUME_REQUESTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn pending_resume_state() -> &'static Mutex<Option<alterc_core::InteractionState>> {
    PENDING_RESUME_STATE.get_or_init(|| Mutex::new(None))
}

/// Called by History → Resume for paused/waiting/needs-input sessions. It
/// queues the original prompt with a resume state-card note; the UI keeps a
/// separate Run again path for terminal sessions.
pub(crate) fn request_resume_session(id: String, prompt: String) {
    if let Ok(mut queue) = resume_requests().lock() {
        queue.push((id, prompt));
    }
    run_notify().notify_one();
}

fn ms_since(start: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(start).as_millis() as u64
}

fn secs_since(start: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(start).as_secs()
}

fn elapsed_at(start: Instant, now: Instant) -> u64 {
    ms_since(start, now)
}

fn flight_ms(reduced: bool) -> u64 {
    if reduced {
        motion::D_MICRO_MS
    } else {
        motion::D_FLIGHT_MS
    }
}

fn final_wait_ms(outcome: Outcome) -> u64 {
    match outcome {
        Outcome::Done => motion::D_SNAP_MS + motion::REPORT_WAIT_MS,
        Outcome::Stopped => motion::D_STOP_MS + motion::REPORT_WAIT_MS,
        Outcome::Failed => motion::D_FAIL_MS + motion::REPORT_WAIT_MS,
        _ => 0,
    }
}

/// Reduce Motion comes from the OS accessibility preference, read once.
fn reduce_motion() -> bool {
    static VALUE: OnceLock<bool> = OnceLock::new();
    *VALUE.get_or_init(|| {
        std::process::Command::new("/usr/bin/defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
            .unwrap_or(false)
    })
}

// --- macOS work area ---------------------------------------------------------

#[cfg(target_os = "macos")]
fn mac_screens() -> Vec<(Screen, (f32, f32, f32, f32))> {
    use objc2_app_kit::NSScreen;
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let list = NSScreen::screens(mtm);
    let count = list.count();
    if count == 0 {
        return Vec::new();
    }
    // NSScreen coordinates are in points, bottom-left origin, relative to the
    // primary display. Winit window positions are top-left points.
    let primary_h = list.objectAtIndex(0).frame().size.height as f32;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let s = list.objectAtIndex(i);
        let f = s.frame();
        let v = s.visibleFrame();
        let fx = f.origin.x as f32;
        let fy = primary_h - (f.origin.y + f.size.height) as f32;
        let fw = f.size.width as f32;
        let fh = f.size.height as f32;
        let vx = v.origin.x as f32;
        let vy = primary_h - (v.origin.y + v.size.height) as f32;
        let screen = Screen {
            x: vx,
            y: vy,
            w: v.size.width as f32,
            h: v.size.height as f32,
            scale: s.backingScaleFactor() as f32,
        };
        out.push((screen, (fx, fy, fw, fh)));
    }
    out
}

#[cfg(not(target_os = "macos"))]
fn mac_screens() -> Vec<(Screen, (f32, f32, f32, f32))> {
    vec![(
        Screen {
            x: 0.0,
            y: 0.0,
            w: 1440.0,
            h: 900.0,
            scale: 1.0,
        },
        (0.0, 0.0, 1440.0, 900.0),
    )]
}

fn fallback_screen() -> Screen {
    mac_screens()
        .into_iter()
        .next()
        .map(|(s, _)| s)
        .unwrap_or(Screen {
            x: 0.0,
            y: 26.0,
            w: 1440.0,
            h: 874.0,
            scale: 1.0,
        })
}

/// Screen whose full frame contains the global logical point.
fn screen_at(x: f32, y: f32) -> Option<Screen> {
    let screens = mac_screens();
    for (s, (fx, fy, fw, fh)) in &screens {
        if x >= *fx && x <= *fx + *fw && y >= *fy && y <= *fy + *fh {
            return Some(*s);
        }
    }
    screens.first().map(|(s, _)| *s)
}

/// Monitor containing the cursor (launch default / corner presets).
fn cursor_screen() -> Screen {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSEvent, NSScreen};
        use objc2_foundation::MainThreadMarker;
        if let Some(mtm) = MainThreadMarker::new() {
            let list = NSScreen::screens(mtm);
            if list.count() > 0 {
                let primary_h = list.objectAtIndex(0).frame().size.height as f32;
                let p = NSEvent::mouseLocation();
                let cx = p.x as f32;
                let cy = primary_h - p.y as f32;
                return screen_at(cx, cy).unwrap_or_else(fallback_screen);
            }
        }
    }
    fallback_screen()
}

/// Convert a saved physical puck position to logical coordinates on the screen
/// whose frame contains it. Winit reports logical points × monitor scale.
fn saved_on_screen(pos: MiniPosition) -> Option<(Screen, (f32, f32))> {
    for (s, (fx, fy, fw, fh)) in mac_screens() {
        let scale = s.scale.max(1.0);
        let lx = pos.x as f32 / scale;
        let ly = pos.y as f32 / scale;
        if lx >= fx && lx <= fx + fw && ly >= fy && ly <= fy + fh {
            return Some((s, (lx, ly)));
        }
    }
    None
}

/// Resolve the puck tile: saved position wins when it still intersects the
/// work area, otherwise the chosen corner preset on the fallback screen.
fn puck_rect_for(config: &alterc_core::AppConfig, fallback: Screen) -> (Screen, HRect) {
    if let Some(pos) = config.mini.position {
        if let Some((screen, logical)) = saved_on_screen(pos) {
            return (
                screen,
                host::resolve_puck(screen, config.mini.corner, Some(logical)),
            );
        }
    }
    (
        fallback,
        host::resolve_puck(fallback, config.mini.corner, None),
    )
}

/// Apply a logical window rectangle through winit. Everything inside the app
/// stays in logical pixels; this is the only place that touches the OS window.
fn apply_window_rect(target: HRect) {
    Platform::get().with_window(Platform::window_id(), move |window| {
        let scale = window.scale_factor() as f32;
        let current = window.inner_size();
        let cur_w = current.width as f32 / scale.max(0.001);
        let cur_h = current.height as f32 / scale.max(0.001);
        if (cur_w - target.w).abs() > 0.5 || (cur_h - target.h).abs() > 0.5 {
            let _ = window.request_inner_size(LogicalSize::new(
                target.w.max(1.0) as f64,
                target.h.max(1.0) as f64,
            ));
        }
        match window.outer_position() {
            Ok(pos) => {
                let lx = pos.x as f32 / scale.max(0.001);
                let ly = pos.y as f32 / scale.max(0.001);
                if (lx - target.x).abs() > 0.5 || (ly - target.y).abs() > 0.5 {
                    window
                        .set_outer_position(LogicalPosition::new(target.x as f64, target.y as f64));
                }
            }
            Err(_) => {
                window.set_outer_position(LogicalPosition::new(target.x as f64, target.y as f64));
            }
        }
    });
}

fn reset_outcome(handles: &mut Handles) {
    handles.outcome.set(Outcome::None);
    handles.outcome_at.set(None);
    handles.task_started.set(None);
    handles.step_k.set(0);
    handles.needle.set(Needle::Orbit {
        origin: Instant::now(),
    });
    handles.progress.set(None);
    handles.final_peek_ready.set(false);
    handles.hover_due.set(None);
    handles.hold_due.set(None);
    handles.peek_close_due.set(None);
    handles.hold_opened.set(false);
}

fn ticker_active(handles: &Handles, now: Instant) -> bool {
    let reduced = reduce_motion();
    match *handles.phase.read() {
        HostPhase::Collapsing { start, .. } => {
            if elapsed_at(start, now) < motion::D_COLLAPSE_MS + 4 {
                return true;
            }
        }
        HostPhase::Flying { start, .. } => {
            if elapsed_at(start, now) < flight_ms(reduced) + 4 {
                return true;
            }
        }
        HostPhase::Expanding { start, .. } => {
            if elapsed_at(start, now) < motion::D_COLLAPSE_MS + 4 {
                return true;
            }
        }
        HostPhase::Dock | HostPhase::Puck => {}
    }
    let phase_now = *handles.phase.read();
    if matches!(phase_now, HostPhase::Dock)
        && elapsed_at(*handles.appeared.read(), now) < motion::D_MICRO_MS + 4
    {
        return true;
    }
    if let Some(anim) = *handles.dims.read() {
        if elapsed_at(anim.start, now) < motion::D_LINE_MS + 4 {
            return true;
        }
    }
    if *handles.recording.read() {
        return true;
    }
    if *handles.transcribing.read() && !reduced {
        return true;
    }
    if let Some(due) = *handles.hover_due.read() {
        if now <= due + Duration::from_millis(4) {
            return true;
        }
    }
    if let Some(due) = *handles.hold_due.read() {
        if now <= due + Duration::from_millis(4) {
            return true;
        }
    }
    if let Some(due) = *handles.peek_close_due.read() {
        if now <= due + Duration::from_millis(4) {
            return true;
        }
    }
    if let Some(start) = *handles.closing.read() {
        if elapsed_at(start, now) < motion::D_MICRO_MS + 4 {
            return true;
        }
    }
    match *handles.overlay.read() {
        Overlay::Peek { opened } => {
            if elapsed_at(opened, now) < motion::D_MICRO_MS + 4 {
                return true;
            }
        }
        Overlay::Live { opened } | Overlay::Report { opened, .. } => {
            if elapsed_at(opened, now) < motion::D_BLOOM_MS + 4 {
                return true;
            }
        }
        Overlay::None | Overlay::Menu => {}
    }
    match *handles.needle.read() {
        Needle::Tween {
            start, duration_ms, ..
        } => {
            if elapsed_at(start, now) < duration_ms + 4 {
                return true;
            }
        }
        Needle::Snap { start, .. } => {
            if elapsed_at(start, now) < motion::D_SNAP_MS + 4 {
                return true;
            }
        }
        Needle::Orbit { origin } => {
            let outcome = *handles.outcome.read();
            let phase = *handles.phase.read();
            if outcome == Outcome::Working
                && *handles.step_k.read() == 0
                && matches!(phase, HostPhase::Flying { .. } | HostPhase::Puck)
                && !reduced
            {
                // Orbit runs continuously while k = 0.
                let _ = origin;
                return true;
            }
        }
    }
    let outcome = *handles.outcome.read();
    let phase = *handles.phase.read();
    if matches!(outcome, Outcome::Done | Outcome::Stopped | Outcome::Failed)
        && matches!(phase, HostPhase::Puck)
        && handles.closing.read().is_none()
        && !*handles.final_peek_ready.read()
    {
        if let Some(at) = *handles.outcome_at.read() {
            if elapsed_at(at, now) < final_wait_ms(outcome) + 4 {
                return true;
            }
        }
    }
    false
}

fn can_open_peek(handles: &Handles, phase: HostPhase, overlay: Overlay, outcome: Outcome) -> bool {
    matches!(phase, HostPhase::Puck)
        && matches!(overlay, Overlay::None)
        && handles.closing.read().is_none()
        && (outcome == Outcome::Working
            || (matches!(outcome, Outcome::Done | Outcome::Stopped | Outcome::Failed)
                && *handles.final_peek_ready.read()))
}

/// One controller runs on the window runtime. It only wakes when kicked, and
/// sleeps at 16 ms while something is actually animating (33 ms while merely
/// recording the VU/timer). Idle = zero ticks.
fn advance(mut handles: Handles, now: Instant) {
    let reduced = reduce_motion();

    // Collapse → flight → puck.
    let phase = *handles.phase.read();
    match phase {
        HostPhase::Collapsing {
            start,
            from,
            target,
            ..
        } => {
            if elapsed_at(start, now) >= motion::D_COLLAPSE_MS {
                // Carry the real tile position into flight; starting from the
                // target made the window teleport to the saved mini spot.
                handles.phase.set(HostPhase::Flying {
                    start: now,
                    from,
                    target,
                    dock: None,
                });
            }
        }
        HostPhase::Flying {
            start,
            target,
            dock,
            ..
        } => {
            if elapsed_at(start, now) >= flight_ms(reduced) {
                if let Some(dock) = dock {
                    handles.phase.set(HostPhase::Expanding {
                        start: now,
                        tile: target,
                        dock,
                    });
                } else {
                    handles.phase.set(HostPhase::Puck);
                }
            }
        }
        HostPhase::Expanding { start, .. } => {
            if elapsed_at(start, now) >= motion::D_COLLAPSE_MS {
                handles.phase.set(HostPhase::Dock);
                handles.appeared.set(now);
            }
        }
        HostPhase::Dock | HostPhase::Puck => {}
    }

    // Card close: 120 ms shrink back to the anchor, then drop the overlay.
    let closing_start = *handles.closing.read();
    if let Some(start) = closing_start {
        if elapsed_at(start, now) >= motion::D_CLOSE_MS {
            handles.closing.set(None);
            let overlay = *handles.overlay.read();
            match overlay {
                Overlay::Report { from_dock, .. } => {
                    handles.overlay.set(Overlay::None);
                    if from_dock {
                        let mut h = handles;
                        reset_outcome(&mut h);
                    } else {
                        handles.final_peek_ready.set(true);
                    }
                }
                Overlay::Live { .. } => {
                    handles.overlay.set(Overlay::None);
                }
                _ => {}
            }
        }
    }

    let phase = *handles.phase.read();
    let overlay = *handles.overlay.read();
    let outcome = *handles.outcome.read();

    // Hover / hold dwell opens the peek.
    let hover_start = *handles.hover_due.read();
    if let Some(due) = hover_start {
        if now >= due {
            handles.hover_due.set(None);
            if can_open_peek(&handles, phase, overlay, outcome) {
                handles.overlay.set(Overlay::Peek { opened: now });
                handles.peek_close_due.set(None);
            }
        }
    }
    let hold_start = *handles.hold_due.read();
    if let Some(due) = hold_start {
        if now >= due {
            handles.hold_due.set(None);
            if can_open_peek(&handles, phase, overlay, outcome) {
                handles.hold_opened.set(true);
                handles.overlay.set(Overlay::Peek { opened: now });
                handles.peek_close_due.set(None);
            }
        }
    }
    let peek_due_start = *handles.peek_close_due.read();
    if let Some(due) = peek_due_start {
        if now >= due {
            handles.peek_close_due.set(None);
            if matches!(*handles.overlay.read(), Overlay::Peek { .. }) {
                handles.overlay.set(Overlay::None);
                handles.hold_opened.set(false);
            }
        }
    }

    // Finished / Stopped / Failed: wait, then open the report automatically.
    let phase = *handles.phase.read();
    let overlay = *handles.overlay.read();
    let outcome = *handles.outcome.read();
    let closing = *handles.closing.read();
    if matches!(phase, HostPhase::Puck)
        && closing.is_none()
        && matches!(overlay, Overlay::None | Overlay::Peek { .. })
        && matches!(outcome, Outcome::Done | Outcome::Stopped | Outcome::Failed)
        && !*handles.final_peek_ready.read()
    {
        if let Some(at) = *handles.outcome_at.read() {
            if elapsed_at(at, now) >= final_wait_ms(outcome) {
                let has_report = report_text(&handles.entries.read()).is_some();
                if has_report {
                    handles.overlay.set(Overlay::Report {
                        opened: now,
                        from_dock: false,
                    });
                    handles.hover_due.set(None);
                    handles.hold_due.set(None);
                    handles.peek_close_due.set(None);
                    handles.hold_opened.set(false);
                } else {
                    handles.final_peek_ready.set(true);
                }
            }
        }
    }
}

fn request_close_overlay(mut handles: Handles) {
    let overlay = *handles.overlay.read();
    match overlay {
        Overlay::Report { .. } | Overlay::Live { .. } => {
            if handles.closing.read().is_none() {
                if matches!(overlay, Overlay::Report { .. }) {
                    handles.pending_confirmation.set(None);
                }
                handles.closing.set(Some(Instant::now()));
                handles.hover_due.set(None);
                handles.hold_due.set(None);
                handles.peek_close_due.set(None);
                handles.hold_opened.set(false);
                kick(handles);
            }
        }
        Overlay::Peek { .. } | Overlay::Menu => {
            handles.overlay.set(Overlay::None);
            handles.hover_due.set(None);
            handles.peek_close_due.set(None);
            handles.hold_opened.set(false);
            kick(handles);
        }
        Overlay::None => {}
    }
}

fn return_to_dock(mut handles: Handles, now: Instant) {
    let phase = *handles.phase.read();
    let config = config_store::snapshot();
    let lang = resolve(config.language);
    let rtl = is_rtl(lang);
    let screen = handles
        .puck_screen
        .read()
        .unwrap_or(*handles.dock_screen.read());
    let (screen, puck) = puck_rect_for(&config, screen);
    let dock = host::dock_rect(screen, host::DOCK_W_IDLE, host::DOCK_H_SINGLE);
    let (cx, cy) = host::dock_mark_center(dock, rtl);
    let tile = HRect::new(
        cx - host::PUCK_SIZE / 2.0,
        cy - host::PUCK_SIZE / 2.0,
        host::PUCK_SIZE,
        host::PUCK_SIZE,
    );
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    reset_outcome(&mut handles);
    handles.running.set(false);
    handles.command.set(String::new());
    handles.notice.set(None);
    handles.notice_action.set(None);
    handles.context.set(None);
    handles.dock_anchor.set(None);
    handles.hold_opened.set(false);
    handles.dock_screen.set(screen);
    if matches!(phase, HostPhase::Puck) && !reduce_motion() {
        handles.phase.set(HostPhase::Flying {
            start: now,
            from: puck,
            target: tile,
            dock: Some(dock),
        });
    } else {
        handles.phase.set(HostPhase::Dock);
        handles.appeared.set(now);
    }
    kick(handles);
}

#[derive(Default)]
struct PressState {
    /// Pointer-down origin on the dock mark (logical window coordinates).
    mark_down: Option<(f32, f32)>,
    /// Pointer-down origin on the puck.
    puck_down: Option<(f32, f32)>,
    dragging: bool,
    last_esc: Option<Instant>,
    last_puck_click: Option<Instant>,
}

fn press_dedupe_escape(press: &Arc<Mutex<PressState>>) -> bool {
    let mut guard = press.lock().unwrap();
    let now = Instant::now();
    if let Some(last) = guard.last_esc {
        guard.last_esc = Some(now);
        if now.saturating_duration_since(last).as_millis() < 40 {
            return false;
        }
    } else {
        guard.last_esc = Some(now);
    }
    true
}

/// Esc priority: IME → cancelling recording → menu → peek → live/report →
/// final puck (back to the dock). Only called while the host window has focus.
fn handle_escape(handles: Handles, press: &Arc<Mutex<PressState>>) {
    if !press_dedupe_escape(press) {
        return;
    }
    let mut handles = handles;
    if *handles.recording.read() {
        cancel_voice(handles);
        return;
    }
    let overlay = *handles.overlay.read();
    match overlay {
        Overlay::Menu => {
            handles.overlay.set(Overlay::None);
            kick(handles);
        }
        Overlay::Peek { .. } => {
            handles.overlay.set(Overlay::None);
            handles.hover_due.set(None);
            handles.peek_close_due.set(None);
            handles.hold_opened.set(false);
            kick(handles);
        }
        Overlay::Live { .. } | Overlay::Report { .. } => {
            request_close_overlay(handles);
        }
        Overlay::None => {
            if matches!(*handles.phase.read(), HostPhase::Puck)
                && matches!(
                    *handles.outcome.read(),
                    Outcome::Done | Outcome::Stopped | Outcome::Failed
                )
            {
                return_to_dock(handles, Instant::now());
            }
        }
    }
}

fn cancel_running(mut handles: Handles, _lang: Lang) {
    if *handles.running.read() {
        handles.cancel.read().store(true, Ordering::SeqCst);
        kick(handles);
    }
}

/// Text wrapping state for width/height tweens. Width changes once per
/// empty/non-empty transition; height changes when line count or rows change.
fn current_dims(handles: &Handles, now: Instant) -> (f32, f32) {
    if let Some(anim) = *handles.dims.read() {
        let p = motion::progress(elapsed_at(anim.start, now), motion::D_LINE_MS);
        (
            motion::lerp(anim.from_w, anim.to_w, p),
            motion::lerp(anim.from_h, anim.to_h, p),
        )
    } else {
        (*handles.last_target.read()).unwrap_or((host::DOCK_W_IDLE, host::DOCK_H_SINGLE))
    }
}

fn tool_lines(result: &str) -> Vec<String> {
    let lines: Vec<String> = result
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .map(|l| sidecars::truncate(l.trim(), 140))
        .collect();
    if lines.is_empty() {
        vec!["(no output)".to_owned()]
    } else {
        lines
    }
}

/// Session cache for cloud provider keys. Only the T2 provider path calls
/// this; T0/T1 never touch Keychain. A successful read lives for this process,
/// so repeated prompts do not re-prompt macOS.
static KEY_SESSION_CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> =
    OnceLock::new();

fn keychain_get_cached(account: &str) -> Result<Option<String>, String> {
    let cache = KEY_SESSION_CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(key) = cache
        .lock()
        .ok()
        .and_then(|guard| guard.get(account).cloned())
    {
        return Ok(Some(key));
    }
    let value = config_store::keychain_get_account(account)?;
    if let Some(key) = &value {
        if let Ok(mut guard) = cache.lock() {
            guard.insert(account.to_owned(), key.clone());
        }
    }
    Ok(value)
}

#[derive(Clone, Default)]
struct TraceCapture {
    pending: Vec<(String, std::collections::BTreeMap<String, Value>)>,
    steps: Vec<alterc_core::TraceStep>,
    success: bool,
    summary: String,
}

fn start_native_reminder(
    prompt: String,
    request: alterc_core::reminder::ReminderRequest,
    mut handles: Handles,
    lang: Lang,
) {
    handles.command.set(String::new());
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.notice_action.set(None);
    handles.outcome.set(Outcome::Working);
    handles.outcome_at.set(None);
    handles.task_started.set(Some(Instant::now()));
    handles.progress.set(None);
    handles.final_peek_ready.set(false);
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
        entries.push(LogEntry::Workflow(format!(
            "ROUTE intent=reminders_native source=rule planner_calls=0 due_in_minutes={}",
            request.due_in_minutes
        )));
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag);
    handles.running.set(true);
    kick(handles);

    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut overlay = handles.overlay;
    let mut closing = handles.closing;
    let mut notice = handles.notice;
    let mut notice_action = handles.notice_action;
    let mut outcome_state = handles.outcome;
    let mut outcome_at = handles.outcome_at;
    let mut kick_state = handles.kick;
    let mut final_peek = handles.final_peek_ready;
    let prompt_for_history = prompt.clone();
    let title = request.title.clone();
    let due = request.due_in_minutes;
    spawn_in_window(async move {
        let result = tokio::task::spawn_blocking(move || {
            let mut store = reminders::MacReminderStore;
            reminders::execute_reminder_request(&request, &mut store)
        })
        .await;
        let started = Instant::now();
        let (ok, message, permission_error) = match result {
            Ok(Ok(created)) => (
                true,
                tr(
                    lang,
                    "Created reminder",
                    "یادآور ساخته شد",
                    "تم إنشاء التذكير",
                    "已创建提醒",
                )
                .to_owned()
                    + &format!(
                        ": \"{}\" — due in {} min (id {})",
                        created.title, created.due_in_minutes, created.identifier
                    ),
                false,
            ),
            Ok(Err(err)) => (false, err.user_message(), err.is_permission_error()),
            Err(join_err) => (false, format!("Reminders task failed: {join_err}"), false),
        };
        {
            let mut list = entries.write();
            list.push(LogEntry::Tool {
                name: "native.reminders".to_owned(),
                args: format!("title=\"{title}\" due_in_minutes={due}"),
                started_at: Some(started),
                duration_ms: Some(0),
                result: Some((ok, vec![message.clone()])),
            });
            list.push(LogEntry::Assistant(message.clone()));
        }
        running.set(false);
        closing.set(None);
        overlay.set(Overlay::None);
        final_peek.set(false);
        outcome_state.set(if ok { Outcome::Done } else { Outcome::Failed });
        outcome_at.set(Some(Instant::now()));
        if permission_error {
            notice.set(Some(Notice {
                ok: false,
                text: message.clone(),
            }));
            notice_action.set(Some((message.clone(), NoticeAction::Permissions)));
        } else if ok {
            notice_action.set(None);
        } else {
            notice.set(Some(Notice {
                ok: false,
                text: message.clone(),
            }));
            notice_action.set(None);
        }
        kick_state.read().notify_one();
        let lines = entries_to_history_lines(&entries.read());
        let summary = summarize(&message, 160);
        config_store::append_history(&prompt_for_history, &summary, lines, 0);
    });
}

fn show_chess_typed_help(prompt: String, message: String, handles: Handles) {
    let mut handles = handles;
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt));
        entries.push(LogEntry::Workflow(
            "ROUTE intent=chess_skill source=typed planner_calls=0".to_owned(),
        ));
        entries.push(LogEntry::Assistant(message));
    }
    handles.outcome.set(Outcome::None);
    handles.outcome_at.set(None);
    handles.task_started.set(None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.running.set(false);
    show_local_report(handles);
}

#[cfg(feature = "gui-v2")]
fn start_chess_typed_move(
    prompt: String,
    movement: alterc_core::chess::ChessMove,
    mut handles: Handles,
    config: alterc_core::AppConfig,
    lang: Lang,
) {
    let now = Instant::now();
    handles.command.set(String::new());
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.notice_action.set(None);
    handles.outcome.set(Outcome::Working);
    handles.outcome_at.set(None);
    handles.task_started.set(Some(now));
    handles.progress.set(None);
    handles.final_peek_ready.set(false);
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
        entries.push(LogEntry::Workflow(format!(
            "ROUTE intent=chess_move source=typed planner_calls=0 move={}",
            movement.compact()
        )));
    }
    let Some(backend) = agent::standalone_gui_backend() else {
        let message = "GUI backend unavailable for the typed Chess skill. Rebuild with --features gui-v2-native or use ALTERC_GUI_BACKEND=mock for tests.".to_owned();
        handles
            .entries
            .write()
            .push(LogEntry::Assistant(message.clone()));
        handles.notice.set(Some(Notice {
            ok: false,
            text: message,
        }));
        handles.outcome.set(Outcome::Failed);
        handles.running.set(false);
        kick(handles);
        return;
    };
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag);
    handles.running.set(true);
    kick(handles);
    let allow_region = config.privacy.share_screenshots
        && config
            .active_provider()
            .map(|provider| provider.vision)
            .unwrap_or(false);
    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut outcome_state = handles.outcome;
    let mut outcome_at = handles.outcome_at;
    let mut notice = handles.notice;
    let mut kick_state = handles.kick;
    let mut final_peek = handles.final_peek_ready;
    let prompt_for_history = prompt.clone();
    let started_at = Instant::now();
    spawn_in_window(async move {
        let result = tokio::task::spawn_blocking(move || {
            let launched = backend.launch_app("com.apple.Chess", 8000);
            if let Err(err) = launched {
                return Err(format!("Could not open Chess: {err}"));
            }
            session_runtime::execute_chess_move_once(backend, movement, None, allow_region)
        })
        .await;
        let (ok, message) = match result {
            Ok(Ok(message)) => (true, message),
            Ok(Err(err)) => (false, err),
            Err(join_err) => (false, format!("Chess skill task failed: {join_err}")),
        };
        {
            let mut list = entries.write();
            list.push(LogEntry::Tool {
                name: "skill.chess".to_owned(),
                args: format!("move={}", movement.compact()),
                started_at: Some(started_at),
                duration_ms: Some(started_at.elapsed().as_millis() as u64),
                result: Some((ok, vec![message.clone()])),
            });
            list.push(LogEntry::Assistant(message.clone()));
        }
        running.set(false);
        outcome_state.set(if ok { Outcome::Done } else { Outcome::Failed });
        outcome_at.set(Some(Instant::now()));
        notice.set(if ok {
            None
        } else {
            Some(Notice {
                ok: false,
                text: message.clone(),
            })
        });
        final_peek.set(false);
        kick_state.read().notify_one();
        let lines = entries_to_history_lines(&entries.read());
        let summary = summarize(&message, 160);
        config_store::append_history(&prompt_for_history, &summary, lines, 0);
        let _ = lang;
    });
}

#[cfg(feature = "gui-v2")]
fn start_chess_session(
    prompt: String,
    mut handles: Handles,
    config: alterc_core::AppConfig,
    lang: Lang,
) {
    let now = Instant::now();
    let (profile, warning) = config_store::load_chess_profile();
    if let Some(warning) = warning {
        eprintln!("chess profile warning: {warning}");
    }
    if !profile.calibrated() {
        handles.command.set(String::new());
        let message = tr(
            lang,
            "Hands-free Chess needs a one-time board calibration: run `AlterC --calibrate-chess <x> <y> <w> <h>` with the board's normalized window rect. No guessed coordinates are used.",
            "شطرنج دست‌آزاد به یک کالیبراسیون یک‌بارهٔ صفحه نیاز دارد: دستور `AlterC --calibrate-chess <x> <y> <w> <h>` را با مختصات نرمال‌شدهٔ صفحه اجرا کن. هیچ مختصات حدسی استفاده نمی‌شود.",
            "يحتاج الشطرنج بدون يدين إلى معايرة لوحة لمرة واحدة: شغّل `AlterC --calibrate-chess <x> <y> <w> <h>` بمستطيل اللوحة النسبي للنافذة. لا تُستخدم إحداثيات تخمينية.",
            "免手国际象棋需要一次性棋盘校准：用棋盘在窗口内的归一化矩形运行 `AlterC --calibrate-chess <x> <y> <w> <h>`。不会使用猜测的坐标。",
        )
        .to_owned();
        handles.notice.set(Some(Notice {
            ok: false,
            text: message.clone(),
        }));
        handles
            .notice_action
            .set(Some((message, NoticeAction::Models)));
        kick(handles);
        return;
    }
    let Some(backend) = agent::standalone_gui_backend() else {
        handles.notice.set(Some(Notice {
            ok: false,
            text: "GUI backend unavailable in this build. Rebuild with --features gui-v2-native or use ALTERC_GUI_BACKEND=mock for tests.".to_owned(),
        }));
        kick(handles);
        return;
    };
    handles.command.set(String::new());
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: tr(
            lang,
            "Hands-free Chess started. Speak a move like “e2 to e4”; while the opponent thinks the microphone stays closed.",
            "شطرنج دست‌آزاد شروع شد. حرکتی مثل «e2 به e4» بگو؛ وقتی حریف فکر می‌کند میکروفون کاملاً بسته می‌ماند.",
            "بدأ الشطرنج بدون يدين. قل حركة مثل «e2 إلى e4»؛ أثناء تفكير الخصم يبقى الميكروفون مغلقًا.",
            "免手国际象棋已开始。说出类似“e2 到 e4”的走法；对手思考时麦克风保持关闭。",
        )
        .to_owned(),
    }));
    handles.notice_action.set(None);
    handles.outcome.set(Outcome::Working);
    handles.outcome_at.set(None);
    handles.task_started.set(Some(now));
    handles.progress.set(None);
    handles.final_peek_ready.set(false);
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag.clone());
    handles.running.set(true);
    kick(handles);

    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut outcome_state = handles.outcome;
    let mut outcome_at = handles.outcome_at;
    let mut notice = handles.notice;
    let mut notice_action = handles.notice_action;
    let mut progress = handles.progress;
    let mut overlay = handles.overlay;
    let mut kick_state = handles.kick;
    let mut cancel_state = handles.cancel;
    let mut final_peek = handles.final_peek_ready;
    let speak_turns = config.voice.speak_replies;
    let allow_region = config.privacy.share_screenshots
        && config
            .active_provider()
            .map(|provider| provider.vision)
            .unwrap_or(false);
    let prompt_for_run = prompt.clone();
    let prompt_for_history = prompt.clone();
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u64)
        .unwrap_or(0);

    spawn_in_window(async move {
        match audio::request_microphone_async().await {
            Ok(3) => {}
            Ok(code) => {
                running.set(false);
                notice.set(Some(Notice {
                    ok: false,
                    text: format!(
                        "Microphone permission status is {code} (3 = authorized). Open Settings → Permissions and grant Microphone."
                    ),
                }));
                notice_action.set(None);
                outcome_state.set(Outcome::Failed);
                kick_state.read().notify_one();
                return;
            }
            Err(err) => {
                running.set(false);
                notice.set(Some(Notice {
                    ok: false,
                    text: err,
                }));
                notice_action.set(None);
                outcome_state.set(Outcome::Failed);
                kick_state.read().notify_one();
                return;
            }
        }
        let backend_for_launch = backend.clone();
        let launch = tokio::task::spawn_blocking(move || {
            backend_for_launch.launch_app("com.apple.Chess", 8000)
        })
        .await;
        match launch {
            Ok(Ok(_)) => {}
            Ok(Err(err)) => {
                running.set(false);
                notice.set(Some(Notice {
                    ok: false,
                    text: format!("Could not open Chess: {err}"),
                }));
                notice_action.set(None);
                outcome_state.set(Outcome::Failed);
                kick_state.read().notify_one();
                return;
            }
            Err(err) => {
                running.set(false);
                notice.set(Some(Notice {
                    ok: false,
                    text: format!("Chess launch task failed: {err}"),
                }));
                notice_action.set(None);
                outcome_state.set(Outcome::Failed);
                kick_state.read().notify_one();
                return;
            }
        }
        let Some(skill) = alterc_core::skill::builtin_skill("chess-play") else {
            running.set(false);
            notice.set(Some(Notice {
                ok: false,
                text: "Built-in chess-play skill is missing or invalid.".to_owned(),
            }));
            outcome_state.set(Outcome::Failed);
            kick_state.read().notify_one();
            return;
        };
        let cancel_for_task = cancel_flag.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut io = session_runtime::RealSessionIo {
                backend: session_runtime::BackendSkillBackend {
                    backend,
                    app: "Chess".to_owned(),
                    allow_screenshots: allow_region,
                    frontmost_override: None,
                    profile_override: None,
                },
                speak_turns,
                allow_region_screenshots: allow_region,
            };
            let (session, outcome) = session_runtime::run_skill_session(
                skill,
                std::collections::BTreeMap::new(),
                &prompt_for_run,
                &mut io,
                &cancel_for_task,
                now_epoch,
                |_| {},
            );
            (session, outcome)
        })
        .await;
        let (session, outcome) = match result {
            Ok(pair) => pair,
            Err(err) => {
                running.set(false);
                progress.set(None);
                entries.write().push(LogEntry::Assistant(format!(
                    "Hands-free session task failed: {err}"
                )));
                outcome_state.set(Outcome::Failed);
                outcome_at.set(Some(Instant::now()));
                kick_state.read().notify_one();
                return;
            }
        };
        let lines: Vec<String> = session
            .turns
            .iter()
            .map(|turn| format!("{}: {}", turn.role.to_uppercase(), turn.text))
            .collect();
        {
            let mut list = entries.write();
            list.clear();
            list.push(LogEntry::User(prompt_for_history.clone()));
            list.push(LogEntry::Assistant(outcome.report.clone()));
        }
        config_store::upsert_task_session(&session, &outcome.report, lines);
        running.set(false);
        progress.set(None);
        overlay.set(Overlay::None);
        notice.set(None);
        notice_action.set(None);
        final_peek.set(false);
        outcome_state.set(match outcome.status {
            OutcomeStatus::VerifiedSuccess => Outcome::Done,
            OutcomeStatus::Cancelled => Outcome::Stopped,
            _ => Outcome::Failed,
        });
        outcome_at.set(Some(Instant::now()));
        kick_state.read().notify_one();
        let fresh = Arc::new(AtomicBool::new(false));
        cancel_state.set(fresh);
    });
}

#[cfg(not(feature = "gui-v2"))]
fn start_chess_session(
    _prompt: String,
    mut handles: Handles,
    _config: alterc_core::AppConfig,
    _lang: Lang,
) {
    handles.notice.set(Some(Notice {
        ok: false,
        text: "Hands-free Chess needs a build with --features gui-v2-native.".to_owned(),
    }));
    kick(handles);
}

fn submit_prompt(raw: String, mut handles: Handles, config: alterc_core::AppConfig, lang: Lang) {
    let prompt = raw.trim().to_owned();
    if prompt.is_empty() {
        return;
    }
    if *handles.running.read() {
        let steer_queue = handles.steer.read().clone();
        if let Ok(mut queue) = steer_queue.lock() {
            queue.push(prompt);
        }
        handles.command.set(String::new());
        handles.notice.set(Some(Notice {
            ok: true,
            text: tr(
                lang,
                "Steering the running task at the next step.",
                "پیام شما در گام بعدی به کار در حال اجرا اضافه می‌شود.",
                "ستُضاف ملاحظتك إلى المهمة الجارية في الخطوة التالية.",
                "您的补充指示会在下一步加入当前任务。",
            )
            .to_owned(),
        }));
        handles.notice_action.set(None);
        kick(handles);
        return;
    }
    handles.pending_confirmation.set(None);
    let ui_lang = resolve(config.language);

    // Chess is routed deterministically regardless of voice.hands_free:
    // a concrete move uses the calibrated typed skill (no mic/planner), a
    // play intent starts the mic-optional hands-free session only when enabled
    // or explains calibration/skill usage without burning planner steps.
    match alterc_core::chess::classify_chess_prompt(&prompt) {
        alterc_core::chess::ChessPrompt::Move(movement) => {
            #[cfg(feature = "gui-v2")]
            {
                start_chess_typed_move(prompt, movement, handles, config, lang);
                return;
            }
            #[cfg(not(feature = "gui-v2"))]
            {
                handles.command.set(String::new());
                let _ = lang;
                show_local_message(
                    prompt,
                    "Typed Chess skill moves need the gui-v2-native build (cargo build --features gui-v2-native).".to_owned(),
                    handles,
                );
                return;
            }
        }
        alterc_core::chess::ChessPrompt::SkillWithoutMove => {
            if config.voice.hands_free {
                #[cfg(feature = "gui-v2")]
                {
                    start_chess_session(prompt, handles, config, lang);
                    return;
                }
                #[cfg(not(feature = "gui-v2"))]
                {
                    handles.command.set(String::new());
                    let _ = lang;
                    show_local_message(
                        prompt,
                        "Hands-free Chess needs the gui-v2-native build (cargo build --features gui-v2-native)."
                            .to_owned(),
                        handles,
                    );
                    return;
                }
            } else {
                let (profile, warning) = config_store::load_chess_profile();
                if let Some(warning) = warning {
                    eprintln!("chess profile warning: {warning}");
                }
                let message = if profile.calibrated() {
                    tr(
                        lang,
                        "Chess skill is calibrated. Type a move like \"e2 to e4\" (no microphone or planner call needed).",
                        "مهارت شطرنج کالیبره است. حرکتی مثل «e2 به e4» را تایپ کن (بدون نیاز به میکروفون یا مدل برنامه‌ریز).",
                        "مهارة الشطرنج مُعايرة. اكتب حركة مثل \"e2 إلى e4\" (بدون ميكروفون أو استدعاء المخطط).",
                        "国际象棋技能已校准。直接输入走法，例如“e2 到 e4”（不需要麦克风或规划器）。",
                    )
                    .to_owned()
                } else {
                    tr(
                        lang,
                        "Chess skill needs a one-time board calibration: run `AlterC --calibrate-chess <x> <y> <w> <h>` with the board's normalized window rect, then type a move like \"e2 to e4\".",
                        "مهارت شطرنج به یک کالیبراسیون یک‌بارهٔ صفحه نیاز دارد: دستور `AlterC --calibrate-chess <x> <y> <w> <h>` را با مختصات نرمال‌شدهٔ صفحه اجرا کن، سپس حرکتی مثل «e2 به e4» را تایپ کن.",
                        "تحتاج مهارة الشطرنج إلى معايرة لوحة لمرة واحدة: شغّل `AlterC --calibrate-chess <x> <y> <w> <h>` بمستطيل اللوحة النسبي للنافذة، ثم اكتب حركة مثل \"e2 إلى e4\".",
                        "国际象棋技能需要一次性棋盘校准：用棋盘在窗口内的归一化矩形运行 `AlterC --calibrate-chess <x> <y> <w> <h>`，然后输入走法，例如“e2 到 e4”。",
                    )
                    .to_owned()
                };
                if !profile.calibrated() {
                    eprintln!(
                        "ROUTE intent=chess_skill source=typed planner_calls=0 calibrated=false"
                    );
                } else {
                    eprintln!(
                        "ROUTE intent=chess_skill source=typed planner_calls=0 calibrated=true"
                    );
                }
                show_chess_typed_help(prompt, message, handles);
                return;
            }
        }
        alterc_core::chess::ChessPrompt::NotChess => {}
    }

    let target = config.planner_target();
    let provider_ready = target.is_some();

    // Local-first: deterministic T0 workflows and legacy local commands run
    // before any provider is consulted, so they never touch Keychain or the
    // network. Only unmatched prompts reach the optional planner below.
    match orchestrator::route_local(&prompt, provider_ready) {
        orchestrator::LocalRoute::Legacy(_) => {
            handles.command.set(String::new());
            handles.overlay.set(Overlay::None);
            handles.closing.set(None);
            handles.notice.set(None);
            run_local_command(prompt, handles, ui_lang);
            kick(handles);
            return;
        }
        orchestrator::LocalRoute::Workflow {
            workflow,
            params,
            tier,
        } => {
            handles.command.set(String::new());
            handles.overlay.set(Overlay::None);
            handles.closing.set(None);
            handles.notice.set(None);
            if workflow.policy.requires_confirmation
                && workflow.status.as_deref() != Some("confirmed")
            {
                let workflow_id = workflow.id.clone();
                handles.pending_confirmation.set(Some(PendingConfirmation {
                    prompt: prompt.clone(),
                    workflow: *workflow,
                    params,
                    tier,
                }));
                let message = match ui_lang {
                    Lang::Fa => format!(
                        "دستور «{workflow_id}» پیش از اجرا نیاز به تأیید شما دارد. برای اجرای همین یک‌بار «تأیید و اجرا» را بزنید یا Cancel کنید. تأیید دائمی در Settings → Recipes است."
                    ),
                    Lang::Ar => format!(
                        "الوصفة «{workflow_id}» تحتاج إلى تأكيدك قبل التشغيل. اضغط «تأكيد وتشغيل» لتنفيذها الآن مرة واحدة أو إلغاء. التأكيد الدائم من Settings ← Recipes."
                    ),
                    Lang::Zh => format!(
                        "配方「{workflow_id}」运行前需要你的确认。按“确认并运行”立即执行一次，或按“取消”。永久确认在 Settings → Recipes。"
                    ),
                    Lang::En => format!(
                        "Recipe `{workflow_id}` needs your confirmation before it runs. Press Confirm & run to run it once now, or Cancel. Permanent confirmation is in Settings → Recipes."
                    ),
                };
                show_local_message(prompt, message, handles);
                return;
            }
            start_local_workflow(prompt, *workflow, params, tier, handles, lang, config);
            return;
        }
        orchestrator::LocalRoute::Reminder { request } => {
            handles.command.set(String::new());
            handles.overlay.set(Overlay::None);
            handles.closing.set(None);
            handles.notice.set(None);
            start_native_reminder(prompt, request, handles, lang);
            return;
        }
        orchestrator::LocalRoute::NeedsClarification { message } => {
            handles.command.set(String::new());
            handles.overlay.set(Overlay::None);
            handles.closing.set(None);
            handles.notice.set(None);
            show_local_message(prompt, message, handles);
            return;
        }
        orchestrator::LocalRoute::NeedsConfirmation { candidates } => {
            handles.command.set(String::new());
            handles.overlay.set(Overlay::None);
            handles.closing.set(None);
            handles.notice.set(None);
            let names = candidates.join(", ");
            let message = match ui_lang {
                Lang::Fa => format!(
                    "چند گردش‌کار با این ورودی تطبیق داشت ({names}). دقیق‌تر بگو کدام را می‌خواهی؛ چیزی اجرا نشد."
                ),
                Lang::Ar => format!(
                    "طابقت عدة مسارات عمل هذا الإدخال ({names}). وضّح أكثر أيها تريد؛ لم يُنفَّذ شيء."
                ),
                Lang::Zh => {
                    format!("此输入匹配到多个工作流（{names}）。请说明要哪一个；没有执行任何操作。")
                }
                Lang::En => format!(
                    "More than one workflow matched ({names}). Say which one you mean; nothing was run."
                ),
            };
            show_local_message(prompt, message, handles);
            return;
        }
        orchestrator::LocalRoute::None => {}
    }

    if !provider_ready {
        let provider = config.active_provider().cloned();
        let text = match provider {
            None => crate::catalog::t("notice.no_planner", lang).to_owned(),
            Some(p) => crate::catalog::t("notice.no_key", lang).replace("{provider}", &p.label),
        };
        handles.command.set(prompt);
        handles.notice.set(Some(Notice {
            ok: false,
            text: text.clone(),
        }));
        handles
            .notice_action
            .set(Some((text, NoticeAction::Models)));
        kick(handles);
        return;
    }

    let planner = target.expect("provider ready");
    let provider_base = planner.provider.clone();
    let runtime_provider = ProviderConfig {
        id: provider_base.id.clone(),
        label: provider_base.label.clone(),
        protocol: provider_base.protocol,
        base_url: planner.base_url.clone(),
        model: planner.model.clone(),
        keys: Vec::new(),
        local: provider_base.local,
        vision: provider_base.vision,
        tuning: provider_base.tuning.clone(),
    };
    let api_key = if provider_base.local {
        // Ollama and other local runtimes do not use API keys.
        String::new()
    } else {
        let key_entry = planner.key.as_ref().expect("cloud target has key metadata");
        let account = config_store::keychain_account(&provider_base.id, &key_entry.id);
        match keychain_get_cached(&account) {
            Ok(Some(key)) => key,
            Ok(None) => {
                handles.command.set(prompt);
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!(
                        "{} · {}: {}",
                        provider_base.label,
                        key_entry.title,
                        tr(
                            lang,
                            "key not found in Keychain. Open Settings → Models.",
                            "کلید در Keychain پیدا نشد. تنظیمات → مدل‌ها را باز کن.",
                            "المفتاح غير موجود في Keychain. افتح الإعدادات ← النماذج.",
                            "Keychain 里找不到这个密钥，请到设置 → 模型处理。"
                        )
                    ),
                }));
                return;
            }
            Err(err) => {
                handles.command.set(prompt);
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("Keychain: {err}"),
                }));
                return;
            }
        }
    };

    let now = Instant::now();
    let context = handles.context.read().clone();
    handles.context.set(None);
    handles.command.set(String::new());
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.hover_due.set(None);
    handles.hold_due.set(None);
    handles.peek_close_due.set(None);
    handles.hold_opened.set(false);
    handles.final_peek_ready.set(false);
    handles.progress.set(None);
    handles.step_k.set(0);
    handles.needle.set(Needle::Orbit { origin: now });
    handles.outcome.set(Outcome::Working);
    handles.outcome_at.set(None);
    handles.task_started.set(Some(now));

    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag.clone());
    handles.running.set(true);

    // Destination puck: saved mini position or corner preset on the monitor
    // containing the cursor. The dock mark centre is the flight origin.
    let screen = cursor_screen();
    handles.puck_screen.set(Some(screen));
    let (_, target_rect) = puck_rect_for(&config, screen);
    let dock = *handles.dock_rect.read();
    let (cx, cy) = host::dock_mark_center(dock, is_rtl(lang));
    let from = HRect::new(
        cx - host::PUCK_SIZE / 2.0,
        cy - host::PUCK_SIZE / 2.0,
        host::PUCK_SIZE,
        host::PUCK_SIZE,
    );
    if reduce_motion() {
        handles.phase.set(HostPhase::Flying {
            start: now,
            from: target_rect,
            target: target_rect,
            dock: None,
        });
    } else {
        handles.phase.set(HostPhase::Collapsing {
            start: now,
            dock,
            from,
            target: target_rect,
        });
    }
    kick(handles);

    let history_turns: Vec<Turn> = {
        let conv = handles.conversation.read();
        let start = conv.len().saturating_sub(6);
        conv[start..]
            .iter()
            .flat_map(|exchange| {
                [
                    Turn::User(exchange.user.clone()),
                    Turn::Assistant {
                        text: exchange.assistant.clone(),
                        tool_calls: Vec::new(),
                    },
                ]
            })
            .collect()
    };
    let steer_queue = handles.steer.read().clone();
    let run_control = Arc::new(agent::RunControl::new());
    handles.run_control.set(Some(run_control.clone()));
    let resume_interaction = pending_resume_state()
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let runtime = ProviderRuntime::new(runtime_provider, api_key)
        .with_budget(config.planner_budget.clone())
        .with_control(Some(run_control.clone()))
        .with_initial_interaction(resume_interaction);
    #[cfg(feature = "gui-v2")]
    let runtime = runtime.with_gui(config.privacy.share_screenshots, None);
    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut cancel_state = handles.cancel;
    let mut notice_state = handles.notice;
    let mut notice_action_state = handles.notice_action;
    let mut outcome_state = handles.outcome;
    let mut outcome_at_state = handles.outcome_at;
    let mut needle_state = handles.needle;
    let mut step_state = handles.step_k;
    let mut overlay_state = handles.overlay;
    let mut closing_state = handles.closing;
    let mut progress_state = handles.progress;
    let mut hover_due = handles.hover_due;
    let mut hold_due = handles.hold_due;
    let mut peek_close_due = handles.peek_close_due;
    let mut hold_opened = handles.hold_opened;
    let mut final_peek_ready = handles.final_peek_ready;
    let mut kick_state = handles.kick;
    let tts_model = config.voice.tts_model.trim().to_owned();
    let speak_replies = config.voice.speak_replies;
    let prompt_for_task = prompt.clone();
    let prompt_for_conversation = prompt.clone();
    let mut conversation_state = handles.conversation;
    let mut run_control_state = handles.run_control;
    let mut interaction_card_state = handles.interaction_card;
    let task_started = now;
    let trace_capture = Arc::new(Mutex::new(TraceCapture::default()));
    let trace_events = trace_capture.clone();

    spawn_in_window(async move {
        agent::run_task_with_history(
            &runtime,
            &prompt_for_task,
            context.as_deref(),
            cancel_flag.clone(),
            move |event| match event {
                AgentEvent::Progress(text) => {
                    if text.trim().is_empty() {
                        progress_state.set(None);
                    } else {
                        progress_state.set(Some(text));
                    }
                    kick_state.read().notify_one();
                    let _ = &mut hover_due;
                    let _ = &mut hold_due;
                    let _ = &mut peek_close_due;
                    let _ = &mut hold_opened;
                    let _ = &mut final_peek_ready;
                }
                AgentEvent::Plan(text) => {
                    progress_state.set(None);
                    if !text.trim().is_empty() {
                        entries.write().push(LogEntry::Plan(text));
                    }
                }
                AgentEvent::Step { step, elapsed_ms } => {
                    let now = Instant::now();
                    let old = *needle_state.read();
                    let from = needle_angle(old, now, reduce_motion());
                    let k = step.min(mark::TICK_COUNT);
                    step_state.set(k);
                    needle_state.set(Needle::Tween {
                        from,
                        to: mark::step_angle(k),
                        start: now,
                        duration_ms: motion::D_STATE_MS,
                    });
                    entries.write().push(LogEntry::Step { step, elapsed_ms });
                    kick_state.read().notify_one();
                }
                AgentEvent::AssistantText(text) => {
                    let duplicate = matches!(entries.read().last(), Some(LogEntry::Assistant(prev)) if prev.trim() == text.trim());
                    if !duplicate && !text.trim().is_empty() {
                        entries.write().push(LogEntry::Assistant(text));
                    }
                }
                AgentEvent::ToolStarted { name, args } => {
                    let parsed = serde_json::from_str::<Value>(&args)
                        .ok()
                        .and_then(|v| v.as_object().cloned())
                        .map(|map| map.into_iter().collect())
                        .unwrap_or_default();
                    trace_events.lock().unwrap().pending.push((name.clone(), parsed));
                    entries.write().push(LogEntry::Tool {
                        name,
                        args,
                        started_at: Some(Instant::now()),
                        duration_ms: None,
                        result: None,
                    });
                }
                AgentEvent::ToolFinished { name, ok, result } => {
                    let captured_args = {
                        let mut trace = trace_events.lock().unwrap();
                        trace
                            .pending
                            .iter()
                            .rposition(|(pending_name, _)| pending_name == &name)
                            .map(|index| trace.pending.remove(index).1)
                            .unwrap_or_default()
                    };
                    if ok {
                        trace_events.lock().unwrap().steps.push(alterc_core::TraceStep {
                            uses: name.clone(),
                            args: captured_args,
                        });
                    }
                    let lines = tool_lines(&result);
                    let mut list = entries.write();
                    let target = list.iter_mut().rev().find(|entry| {
                        matches!(entry, LogEntry::Tool { name: n, result: None, .. } if *n == name)
                    });
                    if let Some(LogEntry::Tool {
                        result: slot,
                        duration_ms,
                        started_at,
                        ..
                    }) = target
                    {
                        *slot = Some((ok, lines));
                        *duration_ms = started_at.map(|at| at.elapsed().as_millis() as u64);
                    } else if name != "planner" || !ok {
                        list.push(LogEntry::Tool {
                            name,
                            args: String::new(),
                            started_at: None,
                            duration_ms: None,
                            result: Some((ok, lines)),
                        });
                    }
                }
                AgentEvent::Usage {
                    usage,
                    ttft_ms,
                    elapsed_ms,
                } => {
                    let line = format!(
                        "USAGE prompt_tokens={:?} completion_tokens={:?} total_tokens={:?} reasoning_tokens={:?} cached_tokens={:?} ttft_ms={:?} elapsed_ms={:?}",
                        usage.prompt_tokens,
                        usage.completion_tokens,
                        usage.total_tokens,
                        usage.reasoning_tokens,
                        usage.cached_tokens,
                        ttft_ms,
                        elapsed_ms
                    );
                    entries.write().push(LogEntry::Workflow(line));
                }
                AgentEvent::Paused { summary, .. } => {
                    progress_state.set(None);
                    entries.write().push(LogEntry::Workflow(format!("PAUSED {summary}")));
                    notice_state.set(Some(Notice {
                        ok: true,
                        text: summary.clone(),
                    }));
                    notice_action_state.set(Some((summary, NoticeAction::Continue)));
                    kick_state.read().notify_one();
                }
                AgentEvent::Interaction(card) => {
                    let previous = interaction_card_state.read().clone();
                    let new_wait = card.wait.is_some()
                        && previous
                            .as_ref()
                            .and_then(|old| old.wait.as_ref())
                            .map(|wait| wait.wait_id)
                            != card.wait.as_ref().map(|wait| wait.wait_id);
                    let new_wake = card.last_wake.is_some()
                        && previous
                            .as_ref()
                            .and_then(|old| old.last_wake.as_ref())
                            .map(|wake| (wake.at_ms, wake.reason.label()))
                            != card
                                .last_wake
                                .as_ref()
                                .map(|wake| (wake.at_ms, wake.reason.label()));
                    {
                        let mut list = entries.write();
                        if new_wait && let Some(wait) = &card.wait {
                            list.push(LogEntry::Workflow(format!(
                                "WAIT started phase={} owner={:?} reason=\"{}\" target={}",
                                card.phase.label(),
                                card.owner,
                                wait.reason,
                                wait.target
                                    .as_ref()
                                    .map(|target| target.app.as_str())
                                    .unwrap_or("app")
                            )));
                        }
                        if new_wake && let Some(wake) = &card.last_wake {
                            list.push(LogEntry::Workflow(format!(
                                "WAKE reason=\"{}\" phase={} owner={:?}",
                                wake.reason.label(),
                                card.phase.label(),
                                card.owner
                            )));
                        }
                        if let Some(change) = card.last_change
                            && previous
                                .as_ref()
                                .and_then(|old| old.last_change)
                                != Some(change)
                        {
                            list.push(LogEntry::Workflow(format!(
                                "CHANGE class={:?} phase={}",
                                change,
                                card.phase.label()
                            )));
                        }
                    }
                    interaction_card_state.set(Some(card));
                    kick_state.read().notify_one();
                }
                AgentEvent::Finished(summary) => {
                    {
                        let mut trace = trace_events.lock().unwrap();
                        trace.success = true;
                        trace.summary = summary.clone();
                    }
                    {
                        let mut conv = conversation_state.write();
                        conv.push(ConversationTurn {
                            user: prompt_for_conversation.clone(),
                            assistant: summary.clone(),
                        });
                        let excess = conv.len().saturating_sub(6);
                        if excess > 0 {
                            conv.drain(0..excess);
                        }
                    }
                    let last_same = matches!(entries.read().last(), Some(LogEntry::Assistant(text)) if text.trim() == summary.trim());
                    if !last_same && !summary.trim().is_empty() {
                        entries.write().push(LogEntry::Assistant(summary.clone()));
                    }
                    let now = Instant::now();
                    let reduced = reduce_motion();
                    let from = needle_angle(*needle_state.read(), now, reduced);
                    needle_state.set(Needle::Snap {
                        from,
                        to: mark::ANGLE_REST,
                        start: now,
                    });
                    progress_state.set(None);
                    let fresh = Arc::new(AtomicBool::new(false));
                    cancel_state.set(fresh);
                    running.set(false);
                    outcome_state.set(Outcome::Done);
                    run_control_state.set(None);
                    interaction_card_state.set(None);
                    outcome_at_state.set(Some(now));
                    overlay_state.set(Overlay::None);
                    closing_state.set(None);
                    hover_due.set(None);
                    hold_due.set(None);
                    peek_close_due.set(None);
                    hold_opened.set(false);
                    final_peek_ready.set(false);
                    notice_state.set(None);
                    kick_state.read().notify_one();
                    if voice_models::should_speak_final_report(
                        speak_replies,
                        &tts_model,
                        voice_models::is_tts_installed(&tts_model),
                    ) {
                        let model_id = tts_model.clone();
                        let speech = summary.clone();
                        spawn_in_window(async move {
                            let _ = voice_models::speak_text(&model_id, &speech).await;
                        });
                    }
                }
                AgentEvent::Stopped => {
                    trace_events.lock().unwrap().success = false;
                    let now = Instant::now();
                    let from = needle_angle(*needle_state.read(), now, reduce_motion());
                    needle_state.set(Needle::Tween {
                        from,
                        to: mark::ANGLE_REST,
                        start: now,
                        duration_ms: motion::D_STOP_MS,
                    });
                    progress_state.set(None);
                    entries.write().push(LogEntry::Assistant(
                        tr(lang, "Stopped.", "متوقف شد.", "تم الإيقاف.", "已停止。").to_owned(),
                    ));
                    let fresh = Arc::new(AtomicBool::new(false));
                    cancel_state.set(fresh);
                    running.set(false);
                    outcome_state.set(Outcome::Stopped);
                    run_control_state.set(None);
                    interaction_card_state.set(None);
                    outcome_at_state.set(Some(now));
                    overlay_state.set(Overlay::None);
                    closing_state.set(None);
                    hover_due.set(None);
                    hold_due.set(None);
                    peek_close_due.set(None);
                    hold_opened.set(false);
                    final_peek_ready.set(false);
                    notice_state.set(None);
                    kick_state.read().notify_one();
                }
                AgentEvent::Failed(error) => {
                    trace_events.lock().unwrap().success = false;
                    let now = Instant::now();
                    let from = needle_angle(*needle_state.read(), now, reduce_motion());
                    needle_state.set(Needle::Tween {
                        from,
                        to: mark::ANGLE_ERROR,
                        start: now,
                        duration_ms: motion::D_FAIL_MS,
                    });
                    progress_state.set(None);
                    let message = format!(
                        "{}\n\n{}",
                        tr(
                            lang,
                            "Task failed before it could finish.",
                            "کار قبل از اتمام متوقف شد.",
                            "فشلت المهمة قبل أن تكتمل.",
                            "任务未能完成。",
                        ),
                        error
                    );
                    entries.write().push(LogEntry::Assistant(message));
                    let fresh = Arc::new(AtomicBool::new(false));
                    cancel_state.set(fresh);
                    running.set(false);
                    outcome_state.set(Outcome::Failed);
                    run_control_state.set(None);
                    interaction_card_state.set(None);
                    outcome_at_state.set(Some(now));
                    overlay_state.set(Overlay::None);
                    closing_state.set(None);
                    hover_due.set(None);
                    hold_due.set(None);
                    peek_close_due.set(None);
                    hold_opened.set(false);
                    final_peek_ready.set(false);
                    notice_state.set(None);
                    kick_state.read().notify_one();
                }
            },
            history_turns,
            Some(steer_queue),
        )
        .await;
        progress_state.set(None);
        let captured = trace_capture.lock().unwrap().clone();
        if captured.success && !captured.steps.is_empty() {
            match orchestrator::learn_from_trace(
                &prompt_for_task,
                captured.steps,
                &captured.summary,
            ) {
                Ok(Some(workflow)) => {
                    entries.write().push(LogEntry::Workflow(format!(
                        "LEARNED pending {} — confirm in Settings → Recipes",
                        workflow.id
                    )));
                }
                Ok(None) => {}
                Err(err) => {
                    eprintln!("learned recipe skipped: {err}");
                }
            }
        }
        if *running.read() {
            let now = Instant::now();
            let from = needle_angle(*needle_state.read(), now, reduce_motion());
            needle_state.set(Needle::Snap {
                from,
                to: mark::ANGLE_REST,
                start: now,
            });
            running.set(false);
            outcome_state.set(Outcome::Done);
            outcome_at_state.set(Some(now));
            overlay_state.set(Overlay::None);
            closing_state.set(None);
            final_peek_ready.set(false);
            notice_state.set(None);
            kick_state.read().notify_one();
        }
        let lines = entries_to_history_lines(&entries.read());
        let summary = history_summary(&entries.read());
        let elapsed_ms = task_started.elapsed().as_millis() as u64;
        config_store::append_history(&prompt_for_task, &summary, lines, elapsed_ms);
    });
}

fn entries_to_history_lines(entries: &[LogEntry]) -> Vec<String> {
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            LogEntry::User(text) => lines.push(format!("YOU: {text}")),
            LogEntry::Assistant(text) => lines.push(format!("ALTERC: {text}")),
            LogEntry::Plan(text) => lines.push(format!("PLAN: {text}")),
            LogEntry::Step { step, elapsed_ms } => lines.push(format!(
                "STEP planner #{step}: {:.2}s",
                *elapsed_ms as f64 / 1000.0
            )),
            LogEntry::Tool {
                name,
                args,
                duration_ms,
                result,
                ..
            } => {
                let timing = duration_ms
                    .map(|ms| format!(" ({:.2}s)", ms as f64 / 1000.0))
                    .unwrap_or_default();
                let state = match result {
                    None => "pending".to_owned(),
                    Some((true, out)) => format!("ok{timing}: {}", out.join(" | ")),
                    Some((false, out)) => format!("error{timing}: {}", out.join(" | ")),
                };
                lines.push(format!("TOOL {name} {args} -> {state}"));
            }
            LogEntry::Workflow(text) => lines.push(text.clone()),
        }
    }
    lines
}

fn history_summary(entries: &[LogEntry]) -> String {
    entries
        .iter()
        .rev()
        .find_map(|entry| match entry {
            LogEntry::Assistant(text) => Some(summarize(text, 160)),
            _ => None,
        })
        .unwrap_or_else(|| "Completed".to_owned())
}

/// The assistant text of the current task (everything after the last user turn).
fn report_text(entries: &[LogEntry]) -> Option<String> {
    let last_user = entries
        .iter()
        .rposition(|e| matches!(e, LogEntry::User(_)))?;
    let parts: Vec<&str> = entries[last_user + 1..]
        .iter()
        .filter_map(|entry| match entry {
            LogEntry::Assistant(text) if !text.trim().is_empty() => Some(text.trim()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn show_local_report(mut handles: Handles) {
    if report_text(&handles.entries.read()).is_some() {
        handles.outcome.set(Outcome::None);
        handles.outcome_at.set(None);
        handles.task_started.set(None);
        handles.closing.set(None);
        handles.overlay.set(Overlay::Report {
            opened: Instant::now(),
            from_dock: true,
        });
        handles.final_peek_ready.set(false);
        kick(handles);
    }
}

fn show_local_message(prompt: String, message: String, mut handles: Handles) {
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt));
        entries.push(LogEntry::Assistant(message));
    }
    handles.outcome.set(Outcome::None);
    handles.outcome_at.set(None);
    handles.task_started.set(None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.running.set(false);
    show_local_report(handles);
}

/// Run a deterministic T0 workflow on the local command path: the host stays
/// in dock, no collapse/flight/puck, and the verified report opens above it.
fn start_local_workflow(
    prompt: String,
    workflow: Workflow,
    params: std::collections::BTreeMap<String, String>,
    tier: Tier,
    mut handles: Handles,
    lang: Lang,
    _config: alterc_core::AppConfig,
) {
    handles.pending_confirmation.set(None);
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    let now = Instant::now();
    handles.overlay.set(Overlay::None);
    handles.closing.set(None);
    handles.notice.set(None);
    handles.final_peek_ready.set(false);
    handles.outcome.set(Outcome::None);
    handles.outcome_at.set(None);
    handles.task_started.set(Some(now));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag);
    handles.running.set(true);
    kick(handles);

    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut overlay = handles.overlay;
    let mut closing = handles.closing;
    let mut notice = handles.notice;
    let mut final_peek = handles.final_peek_ready;
    let mut kick_state = handles.kick;
    let lang_code = match lang {
        Lang::Fa => "fa",
        Lang::Ar => "ar",
        Lang::Zh => "zh",
        Lang::En => "en",
    };
    spawn_in_window(async move {
        let workflow_id = workflow.id.clone();
        let joined = tokio::task::spawn_blocking(move || {
            orchestrator::run_local(&workflow, &params, lang_code, tier)
        })
        .await;
        let (outcome, events) = match joined {
            Ok(pair) => pair,
            Err(err) => (
                TaskOutcome {
                    workflow_id: workflow_id.clone(),
                    status: OutcomeStatus::Failed,
                    tier: Tier::T0,
                    report: format!("Local workflow task failed: {err}"),
                    changes: Vec::new(),
                    evidence: Vec::new(),
                    duration_ms: 0,
                    token_estimate: 0,
                    retries: 0,
                    fallbacks: 0,
                },
                Vec::<RunEvent>::new(),
            ),
        };
        {
            let mut list = entries.write();
            list.push(LogEntry::Workflow(format!(
                "WORKFLOW {} tier={:?} status={:?} duration_ms={} token_estimate={} retries={} fallbacks={}",
                outcome.workflow_id,
                outcome.tier,
                outcome.status,
                outcome.duration_ms,
                outcome.token_estimate,
                outcome.retries,
                outcome.fallbacks
            )));
            for event in &events {
                match event {
                    RunEvent::Progress { text } => {
                        list.push(LogEntry::Workflow(format!("PROGRESS {text}")));
                    }
                    RunEvent::StepStarted {
                        step,
                        total,
                        id,
                        uses,
                    } => {
                        list.push(LogEntry::Workflow(format!(
                            "STEP_START {step}/{total} {id} uses={uses}"
                        )));
                    }
                    RunEvent::StepFinished {
                        step,
                        id,
                        ok,
                        detail,
                    } => {
                        list.push(LogEntry::Workflow(format!(
                            "STEP_FINISH {step} {id} ok={ok} {detail}"
                        )));
                    }
                    RunEvent::Verify {
                        predicate,
                        ok,
                        detail,
                    } => {
                        list.push(LogEntry::Workflow(format!(
                            "VERIFY {predicate} ok={ok} {detail}"
                        )));
                    }
                }
            }
            for evidence in &outcome.evidence {
                list.push(LogEntry::Workflow(format!(
                    "EVIDENCE {} ok={} {}",
                    evidence.check, evidence.ok, evidence.detail
                )));
            }
            for change in &outcome.changes {
                list.push(LogEntry::Workflow(format!(
                    "CHANGE {} {:?} -> {:?}",
                    change.target, change.from, change.to
                )));
            }
            list.push(LogEntry::Assistant(outcome.report.clone()));
        }
        running.set(false);
        overlay.set(Overlay::None);
        closing.set(None);
        notice.set(None);
        final_peek.set(false);
        overlay.set(Overlay::Report {
            opened: Instant::now(),
            from_dock: true,
        });
        kick_state.read().notify_one();
        let lines = entries_to_history_lines(&entries.read());
        let summary = summarize(&outcome.report, 160);
        config_store::append_history(&prompt, &summary, lines, outcome.duration_ms);
    });
}

fn run_local_command(prompt: String, mut handles: Handles, ui_lang: Lang) {
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    handles.closing.set(None);
    handles.overlay.set(Overlay::None);
    let mut scanned = false;
    match parse_command(&prompt) {
        Command::Help => {
            for line in help_lines() {
                handles.entries.write().push(LogEntry::Assistant(line));
            }
        }
        Command::About => {
            for line in about_lines() {
                handles.entries.write().push(LogEntry::Assistant(line));
            }
        }
        Command::Recipe { name } => match name {
            None => {
                for line in recipe_list_lines() {
                    handles.entries.write().push(LogEntry::Assistant(line));
                }
            }
            Some(name) => match find_recipe(&name) {
                Some(recipe) => {
                    for line in recipe_lines(recipe) {
                        handles.entries.write().push(LogEntry::Assistant(line));
                    }
                }
                None => handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("No built-in recipe named `{name}`."),
                })),
            },
        },
        Command::Open { target } => match normalize_open_target(&target) {
            Some(url) => match sidecars::open_url(&url) {
                Ok(()) => handles
                    .entries
                    .write()
                    .push(LogEntry::Assistant(format!("Opened {url}."))),
                Err(err) => handles.notice.set(Some(Notice {
                    ok: false,
                    text: err,
                })),
            },
            None => handles.notice.set(Some(Notice {
                ok: false,
                text: format!(
                    "{target} {}",
                    tr(
                        ui_lang,
                        "is not an http(s) URL.",
                        "یک URL معتبر http(s) نیست.",
                        "ليس رابط http(s) صالحًا.",
                        "不是有效的 http(s) 地址。",
                    )
                ),
            })),
        },
        Command::Scan { app } => {
            scanned = true;
            handles.running.set(true);
            handles.entries.write().push(LogEntry::Tool {
                name: "ui-scan".to_owned(),
                args: app.clone(),
                started_at: Some(Instant::now()),
                duration_ms: None,
                result: None,
            });
            let mut all = handles;
            spawn_in_window(async move {
                let result = tokio::task::spawn_blocking(move || sidecars::scan_app(&app))
                    .await
                    .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
                let (ok, text) = match result {
                    Ok(outcome) => (outcome.ok, outcome.lines.join("\n")),
                    Err(err) => (false, err),
                };
                {
                    let mut list = all.entries.write();
                    if let Some(LogEntry::Tool {
                        result: slot,
                        duration_ms,
                        started_at,
                        ..
                    }) = list.last_mut()
                    {
                        *slot = Some((ok, tool_lines(&text)));
                        *duration_ms = started_at.map(|at| at.elapsed().as_millis() as u64);
                    }
                }
                if !ok {
                    all.notice.set(Some(Notice {
                        ok: false,
                        text: tr(
                            ui_lang,
                            "Scan failed — grant Screen Recording to AlterC or open the log.",
                            "اسکن نشد — دسترسی Screen Recording را به AlterC بده یا لاگ را باز کن.",
                            "فشل المسح — امنح AlterC تسجيل الشاشة أو افتح السجل.",
                            "扫描失败 — 请给 AlterC 屏幕录制权限，或查看日志。",
                        )
                        .to_owned(),
                    }));
                }
                all.running.set(false);
                // A scan with no assistant text has no report body; a real
                // notice/log entry stays in the dock.
                if report_text(&all.entries.read()).is_some() {
                    show_local_report(all);
                } else {
                    kick(all);
                }
                let lines = entries_to_history_lines(&all.entries.read());
                let summary = history_summary(&all.entries.read());
                let elapsed_ms = all
                    .entries
                    .read()
                    .iter()
                    .filter_map(|entry| match entry {
                        LogEntry::Tool { duration_ms, .. } => *duration_ms,
                        _ => None,
                    })
                    .sum();
                config_store::append_history(&prompt, &summary, lines, elapsed_ms);
            });
        }
        _ => {
            handles.entries.write().push(LogEntry::Assistant(
                tr(
                    ui_lang,
                    "Configure a planner in Settings to run natural language.",
                    "برای اجرای دستورهای طبیعی یک پلنر در تنظیمات بساز.",
                    "أضف مخططًا في الإعدادات لتشغيل الأوامر الطبيعية.",
                    "请先在设置里配置规划模型。",
                )
                .to_owned(),
            ));
        }
    }
    if !scanned {
        show_local_report(handles);
    }
}

// --- Pointer pick --------------------------------------------------------------

fn start_pointer_pick(mut handles: Handles, lang: Lang) {
    if *handles.picking.read() || *handles.running.read() {
        return;
    }
    handles.picking.set(true);
    if matches!(*handles.overlay.read(), Overlay::Menu) {
        handles.overlay.set(Overlay::None);
    }
    handles.notice.set(Some(Notice {
        ok: true,
        text: tr(
            lang,
            "Drag over a screen region…",
            "یک ناحیه از صفحه را بکش…",
            "اسحب فوق منطقة من الشاشة…",
            "在屏幕上拖选一个区域…",
        )
        .to_owned(),
    }));
    let mut picking = handles.picking;
    let mut context = handles.context;
    let mut notice = handles.notice;
    let image_path = std::env::temp_dir().join(format!("alterc-pick-{}.png", std::process::id()));
    let path_string = image_path.to_string_lossy().into_owned();
    spawn_in_window(async move {
        let p1 = path_string.clone();
        let picked = tokio::task::spawn_blocking(move || sidecars::pick_screen_region(&p1))
            .await
            .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
        match picked {
            Ok(()) => {
                let p2 = path_string.clone();
                let scan = tokio::task::spawn_blocking(move || sidecars::scan_image(&p2))
                    .await
                    .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
                sidecars::remove_file_quiet(&path_string);
                match scan {
                    Ok(lines) if !lines.is_empty() => {
                        let context_text: String = lines
                            .iter()
                            .take(36)
                            .map(|l| sidecars::truncate(l, 110))
                            .collect::<Vec<_>>()
                            .join("\n");
                        context.set(Some(context_text));
                        notice.set(Some(Notice {
                            ok: true,
                            text: format!(
                                "{} ({}).",
                                tr(
                                    lang,
                                    "Screen context attached",
                                    "زمینهٔ صفحه پیوست شد",
                                    "أُرفق سياق الشاشة",
                                    "已附上屏幕内容",
                                ),
                                lines.len().min(36)
                            ),
                        }));
                    }
                    Ok(_) => notice.set(Some(Notice {
                        ok: false,
                        text: tr(
                            lang,
                            "No text recognized in that region.",
                            "متنی در آن ناحیه تشخیص داده نشد.",
                            "لم يتم التعرف على نص في تلك المنطقة.",
                            "这个区域里没有识别到文字。",
                        )
                        .to_owned(),
                    })),
                    Err(err) => notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    })),
                }
            }
            Err(err) => {
                sidecars::remove_file_quiet(&path_string);
                if err == "Selection cancelled." || err.is_empty() {
                    notice.set(None);
                } else {
                    notice.set(Some(Notice {
                        ok: false,
                        text: format!(
                            "{}: {err}",
                            tr(
                                lang,
                                "Screen selection failed",
                                "انتخاب صفحه شکست خورد",
                                "فشل اختيار الشاشة",
                                "屏幕选区失败",
                            )
                        ),
                    }));
                }
            }
        }
        picking.set(false);
    });
}

// --- Voice ---------------------------------------------------------------------

static VOICE_CANCEL: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

fn voice_cancel_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    VOICE_CANCEL.get_or_init(|| Mutex::new(None))
}

fn voice_notice(_lang: Lang, text: String) -> Notice {
    Notice { ok: false, text }
}

fn start_voice(mut handles: Handles, _config: alterc_core::AppConfig, lang: Lang) {
    let mut auto_send_state = handles.auto_send;
    if *handles.recording.read() {
        cancel_voice(handles);
        return;
    }
    if *handles.running.read() || *handles.mic_busy.read() {
        return;
    }
    if !voice_models::tinyasr_ready() {
        let message = crate::catalog::t("notice.voice_missing_kit", lang).to_owned();
        handles
            .notice
            .set(Some(voice_notice(lang, message.clone())));
        handles
            .notice_action
            .set(Some((message, NoticeAction::Voice)));
        kick(handles);
        return;
    }

    let now = Instant::now();
    handles.recording.set(true);
    handles.transcribing.set(false);
    handles.rec_started.set(Some(now));
    handles.vu.set(VuState::default());
    handles.notice_action.set(None);
    if matches!(*handles.overlay.read(), Overlay::Menu) {
        handles.overlay.set(Overlay::None);
    }
    handles.closing.set(None);
    handles.notice.set(None);
    kick(handles);

    let mut recording = handles.recording;
    let mut transcribing = handles.transcribing;
    let mut mic_busy = handles.mic_busy;
    let mut command = handles.command;
    let mut notice = handles.notice;
    let mut notice_action = handles.notice_action;
    let mut vu = handles.vu;
    let mut rec_started = handles.rec_started;
    let mut kick_state = handles.kick;
    let wav_path = std::env::temp_dir().join(format!(
        "alterc-voice-{}-{}.wav",
        std::process::id(),
        now.elapsed().as_nanos()
    ));
    let wav_string = wav_path.to_string_lossy().into_owned();

    mic_busy.set(true);
    spawn_in_window(async move {
        // Microphone authorization happens in the app process itself (main
        // queue prompt). The same process owns the capture stream, so TCC
        // attributes the grant to AlterC.app, not a bare helper.
        let auth = match audio::request_microphone_async().await {
            Ok(code) => code,
            Err(err) => {
                recording.set(false);
                rec_started.set(None);
                mic_busy.set(false);
                notice.set(Some(voice_notice(
                    lang,
                    format!(
                        "{} {err}",
                        tr(
                            lang,
                            "Microphone permission:",
                            "دسترسی میکروفون:",
                            "إذن الميكروفون:",
                            "麦克风权限：",
                        )
                    ),
                )));
                notice_action.set(None);
                kick_state.read().notify_one();
                return;
            }
        };
        if auth != 3 {
            recording.set(false);
            rec_started.set(None);
            mic_busy.set(false);
            notice.set(Some(voice_notice(
                lang,
                tr(
                    lang,
                    "Microphone permission is not granted. Open Settings → Permissions and grant Microphone.",
                    "دسترسی میکروفون داده نشده. تنظیمات → دسترسی‌ها را باز کن و Microphone را بده.",
                    "لم يُمنح إذن الميكروفون. افتح الإعدادات ← الأذونات وامنح الميكروفون.",
                    "未授予麦克风权限。请打开设置 → 权限并授权麦克风。",
                )
                .to_owned(),
            )));
            notice_action.set(None);
            kick_state.read().notify_one();
            return;
        }

        let (level_tx, mut level_rx) = tokio::sync::mpsc::unbounded_channel::<f32>();
        let levels_cb: Arc<dyn Fn(f32) + Send + Sync> = Arc::new(move |level: f32| {
            let _ = level_tx.send(level);
        });
        let handle = match audio::start_recording(15, wav_path.clone(), Some(levels_cb)) {
            Ok(handle) => handle,
            Err(err) => {
                recording.set(false);
                rec_started.set(None);
                mic_busy.set(false);
                notice.set(Some(voice_notice(
                    lang,
                    format!(
                        "{} {err}",
                        tr(
                            lang,
                            "Could not start recording:",
                            "شروع ضبط صدا ممکن نشد:",
                            "تعذّر بدء التسجيل:",
                            "无法开始录音：",
                        )
                    ),
                )));
                notice_action.set(None);
                kick_state.read().notify_one();
                return;
            }
        };
        let cancel_flag = handle.cancel_flag();
        if let Ok(mut slot) = voice_cancel_slot().lock() {
            *slot = Some(cancel_flag.clone());
        }
        let mut wait = tokio::task::spawn_blocking(move || handle.wait());
        let wait_result = loop {
            tokio::select! {
                joined = &mut wait => {
                    break joined.unwrap_or_else(|err| Err(format!("Microphone task failed: {err}")));
                }
                maybe = level_rx.recv() => {
                    if let Some(level) = maybe {
                        let mut state = vu.read().clone();
                        state.push(level.clamp(0.0, 1.0));
                        vu.set(state);
                    }
                }
            }
        };
        while let Ok(level) = level_rx.try_recv() {
            let mut state = vu.read().clone();
            state.push(level.clamp(0.0, 1.0));
            vu.set(state);
        }
        if let Ok(mut slot) = voice_cancel_slot().lock() {
            *slot = None;
        }
        let was_cancelled = cancel_flag.load(Ordering::SeqCst) || !*recording.read();
        recording.set(false);
        if was_cancelled {
            audio::remove_file_quiet(&wav_string);
            transcribing.set(false);
            mic_busy.set(false);
            notice.set(None);
            notice_action.set(None);
            kick_state.read().notify_one();
            return;
        }
        let outcome = match wait_result {
            Ok(outcome) => outcome,
            Err(err) => {
                audio::remove_file_quiet(&wav_string);
                transcribing.set(false);
                mic_busy.set(false);
                notice.set(Some(voice_notice(
                    lang,
                    format!(
                        "{} {err}",
                        tr(
                            lang,
                            "Voice recording failed:",
                            "ضبط صدا خطا داد:",
                            "فشل تسجيل الصوت:",
                            "录音失败：",
                        )
                    ),
                )));
                notice_action.set(None);
                kick_state.read().notify_one();
                return;
            }
        };
        if !outcome.speech_detected {
            audio::remove_file_quiet(&wav_string);
            transcribing.set(false);
            mic_busy.set(false);
            let message = outcome
                .error_message()
                .map(str::to_owned)
                .unwrap_or_else(|| "No speech was detected.".to_owned());
            notice.set(Some(voice_notice(lang, message)));
            notice_action.set(None);
            kick_state.read().notify_one();
            return;
        }

        // Capture finished: from here until the transcript is ready the dock
        // shows the honest "Transcribing…" orbit. No fake partial text.
        transcribing.set(true);
        kick_state.read().notify_one();
        let wav_for_worker = wav_string.clone();
        let models_dir = voice_models::tinyasr_dir();
        let worker_result = tokio::task::spawn_blocking(move || {
            tinyasr_worker::transcribe_wav(std::path::Path::new(&wav_for_worker), &models_dir)
        })
        .await;
        audio::remove_file_quiet(&wav_string);
        transcribing.set(false);
        mic_busy.set(false);

        let outcome = match worker_result {
            Ok(outcome) => outcome,
            Err(err) => {
                let message = format!(
                    "{} {err}",
                    tr(
                        lang,
                        "TinyASR worker failed:",
                        "worker ‏TinyASR خطا داد:",
                        "فشل عامل TinyASR:",
                        "TinyASR worker 失败：",
                    )
                );
                notice.set(Some(voice_notice(lang, message)));
                notice_action.set(None);
                kick_state.read().notify_one();
                return;
            }
        };
        match outcome {
            tinyasr_worker::WorkerOutcome::Success { text, .. } => {
                let transcript = text.trim().to_owned();
                if transcript.is_empty() {
                    notice.set(Some(voice_notice(
                        lang,
                        crate::catalog::t("notice.no_speech", lang).to_owned(),
                    )));
                    notice_action.set(None);
                } else {
                    let existing = command.read().clone();
                    let was_empty = existing.trim().is_empty();
                    let joined = if was_empty {
                        transcript
                    } else {
                        format!("{} {}", existing.trim_end(), transcript)
                    };
                    command.set(joined);
                    if was_empty {
                        // A fresh voice command runs without a second Send press.
                        notice.set(None);
                        notice_action.set(None);
                        auto_send_state.set(true);
                    } else {
                        notice.set(Some(Notice {
                            ok: true,
                            text: crate::catalog::t("notice.transcript_added", lang).to_owned(),
                        }));
                        notice_action.set(None);
                    }
                }
            }
            tinyasr_worker::WorkerOutcome::Error { error, .. } => {
                let message = match error.code.as_str() {
                    tinyasr_worker::CODE_MISSING_KIT => {
                        crate::catalog::t("notice.voice_missing_kit", lang).to_owned()
                    }
                    tinyasr_worker::CODE_MISSING_PACK => {
                        crate::catalog::t("notice.voice_missing_pack", lang).to_owned()
                    }
                    tinyasr_worker::CODE_UNSUPPORTED_LANGUAGE => {
                        let detected = error
                            .language
                            .as_deref()
                            .map(crate::i18n::language_display)
                            .unwrap_or_default();
                        crate::catalog::t("notice.voice_unsupported", lang)
                            .replace("{language}", &detected)
                    }
                    tinyasr_worker::CODE_NO_SPEECH => {
                        crate::catalog::t("notice.no_speech", lang).to_owned()
                    }
                    _ => format!(
                        "{} {}",
                        tr(
                            lang,
                            "TinyASR error:",
                            "خطای TinyASR:",
                            "خطأ TinyASR:",
                            "TinyASR 错误：",
                        ),
                        error.message
                    ),
                };
                notice.set(Some(voice_notice(lang, message.clone())));
                if matches!(
                    error.code.as_str(),
                    tinyasr_worker::CODE_MISSING_KIT
                        | tinyasr_worker::CODE_MISSING_PACK
                        | tinyasr_worker::CODE_UNSUPPORTED_LANGUAGE
                ) {
                    notice_action.set(Some((message, NoticeAction::Voice)));
                } else {
                    notice_action.set(None);
                }
            }
        }
        kick_state.read().notify_one();
    });
}

fn cancel_voice(mut handles: Handles) {
    if !*handles.recording.read() {
        return;
    }
    handles.recording.set(false);
    handles.rec_started.set(None);
    if let Ok(slot) = voice_cancel_slot().lock()
        && let Some(flag) = slot.as_ref()
    {
        flag.store(true, Ordering::SeqCst);
    }
    handles.notice.set(None);
    kick(handles);
}

fn remove_file_quiet(path: &str) {
    let _ = std::fs::remove_file(path);
}

// --- Shared UI helpers ---------------------------------------------------------

fn at(r: HRect, origin_x: f32, origin_y: f32) -> Rect {
    rect()
        .position(
            Position::new_absolute()
                .left(r.x - origin_x)
                .top(r.y - origin_y),
        )
        .width(Size::px(r.w))
        .height(Size::px(r.h))
}

fn lerp_rect(a: HRect, b: HRect, t: f32) -> HRect {
    HRect::new(
        motion::lerp(a.x, b.x, t),
        motion::lerp(a.y, b.y, t),
        motion::lerp(a.w, b.w, t),
        motion::lerp(a.h, b.h, t),
    )
}

fn eased(t: f32) -> f32 {
    motion::ease_standard(t.clamp(0.0, 1.0))
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '/' | ':' | '.' | '_' | '-' | '@' | '?' | '&' | '=' | '#' | '%' | '+' | '\\' | '~'
        )
}

/// Wrap Latin technical tokens inside an RTL sentence in LRI…PDI. Trailing
/// sentence punctuation stays outside the isolate.
fn isolate_latin_runs(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.is_empty() {
            return;
        }
        let chars: Vec<char> = run.chars().collect();
        let mut cut = chars.len();
        while cut > 0 && matches!(chars[cut - 1], '.' | ',' | ';' | ':' | '!' | '?') {
            cut -= 1;
        }
        if cut > 0 {
            let head: String = chars[..cut].iter().collect();
            let tail: String = chars[cut..].iter().collect();
            out.push('\u{2066}');
            out.push_str(&head);
            out.push('\u{2069}');
            out.push_str(&tail);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for ch in text.chars() {
        if is_token_char(ch) {
            run.push(ch);
        } else {
            flush(&mut run, &mut out);
            out.push(ch);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn has_strong_letter(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_alphabetic() || i18n::is_rtl_char(c))
}

/// Text for content blocks (typed input, status, report paragraphs): direction
/// from the first strong character, fallback to the UI language. Explicit base
/// mark for the no-strong-character fallback; Latin tokens isolated in RTL.
fn content_text(text: &str, lang: Lang) -> String {
    let dir = content_dir(text, lang);
    if dir_rtl(dir) {
        isolate_latin_runs(text)
    } else {
        text.to_owned()
    }
}

/// Text for UI chrome (titles, labels, notices, menu, buttons): always the
/// interface base direction; Latin technical tokens isolated in RTL.
fn ui_text(text: &str, lang: Lang) -> String {
    if is_rtl(lang) {
        isolate_latin_runs(text)
    } else {
        text.to_owned()
    }
}

fn plain_ui(text: &str, lang: Lang) -> String {
    if is_rtl(lang) {
        isolate_latin_runs(text)
    } else {
        text.to_owned()
    }
}

fn content_align(text: &str, lang: Lang) -> TextAlign {
    start_align(content_dir(text, lang))
}

fn ui_align(lang: Lang) -> TextAlign {
    start_align(ui_dir(lang))
}

fn square_button(
    p: Palette,
    size: f32,
    corner: f32,
    icon_bytes: &'static [u8],
    icon_size: f32,
    icon_color: (u8, u8, u8),
    on_press: impl FnMut(Event<PressEventData>) + 'static,
    a11y_label: impl Into<String>,
) -> Button {
    Button::new()
        .flat()
        .background(alpha(p.ink, 0))
        .hover_background(alpha(p.host_hover, 255))
        .border_fill(alpha(p.ink, 0))
        .corner_radius(CornerRadius::new_all(corner))
        .width(Size::px(size))
        .height(Size::px(size))
        .padding(Gaps::new_all(0.))
        .a11y_alt(a11y_label)
        .on_press(on_press)
        .child(icons::icon(icon_bytes, icon_size, icon_color))
}

fn close_button(
    p: Palette,
    size: f32,
    icon_size: f32,
    lang: Lang,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    square_button(
        p,
        size,
        6.0,
        icons::CLOSE,
        icon_size,
        p.dim,
        on_press,
        copy_close(lang),
    )
}

fn text_button(
    p: Palette,
    width: f32,
    height: f32,
    label_text: String,
    primary: bool,
    lang: Lang,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg, border) = if primary {
        (
            alpha(p.host_signal, 255),
            alpha(p.host_signal, 255),
            alpha(p.host_on_signal, 255),
            alpha(p.ink, 0),
        )
    } else {
        (
            alpha(p.ink, 0),
            alpha(p.bone, 38),
            alpha(p.bone, 255),
            alpha(p.bone, 51),
        )
    };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(hover)
        .border_fill(border)
        .corner_radius(CornerRadius::new_all(8.0))
        .width(Size::px(width))
        .height(Size::px(height))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(
            label()
                .text(ui_text(&label_text, lang))
                .font_family(ui_font(lang))
                .font_size(13.)
                .line_height(20.0 / 13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .color(fg)
                .text_align(TextAlign::Center),
        )
}

fn label_ui(
    text: impl Into<String>,
    lang: Lang,
    size: f32,
    line_height: f32,
    weight: FontWeight,
    color: (u8, u8, u8, u8),
    align: TextAlign,
) -> Label {
    label()
        .text(ui_text(&text.into(), lang))
        .font_family(ui_font(lang))
        .font_size(size)
        .line_height(line_height / size)
        .font_weight(weight)
        .color(color)
        .text_align(align)
}

fn label_content(
    text: &str,
    lang: Lang,
    size: f32,
    line_height: f32,
    weight: FontWeight,
    color: (u8, u8, u8, u8),
) -> Label {
    label()
        .text(content_text(text, lang))
        .font_family(text_font(text, lang))
        .font_size(size)
        .line_height(line_height / size)
        .font_weight(weight)
        .color(color)
        .text_align(content_align(text, lang))
}

fn button_width(text: &str, lang: Lang, pad: f32, min: f32) -> f32 {
    let w = host::estimate_width(text, 13.0) * if is_rtl(lang) { 1.0 } else { 1.1 } + pad;
    w.max(min)
}

// --- Dock ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum DockMode {
    Normal,
    Recording,
    Transcribing,
}

struct DockGeometry {
    win: HRect,
    dock: HRect,
    text_x: f32,
    text_w: f32,
    line_h: f32,
    raw_lines: usize,
    rows: usize,
    base_h: f32,
    multiline: bool,
    shown_lines: usize,
}

impl DockGeometry {
    fn new(win: HRect, dock: HRect, text: &str, lang: Lang, rows: usize, mode: DockMode) -> Self {
        let text_w = host::composer_text_width(dock.w);
        let line_h = line_height_for_text(text, lang);
        let raw_lines = if text.is_empty() {
            1
        } else {
            host::composer_line_count(text, dock.w)
        };
        let shown_lines = raw_lines.min(host::MAX_COMPOSER_LINES);
        let multiline = raw_lines >= 2 && mode == DockMode::Normal;
        let base_h = if mode != DockMode::Normal {
            host::DOCK_H_SINGLE
        } else if multiline {
            host::dock_height(raw_lines, line_h, 0)
        } else {
            host::DOCK_H_SINGLE
        };
        let text_x = if is_rtl(lang) {
            dock.right() - host::DOCK_PAD_X - host::DOCK_MARK - host::DOCK_GAP - text_w
        } else {
            dock.x + host::DOCK_PAD_X + host::DOCK_MARK + host::DOCK_GAP
        };
        Self {
            win,
            dock,
            text_x,
            text_w,
            line_h,
            raw_lines,
            rows,
            base_h,
            multiline,
            shown_lines,
        }
    }
}

fn chip_row(
    p: Palette,
    g: &DockGeometry,
    text_x: f32,
    y: f32,
    lang: Lang,
    count: usize,
    on_clear: impl FnMut(Event<PressEventData>) + 'static,
) -> Rect {
    let label_text = copy_screen_chip(lang, count);
    let chip_text = estimate_width_bidi(&label_text, lang, 11.0);
    let chip_w = chip_text + 16.0 + 16.0 + 4.0;
    let rtl = is_rtl(lang);
    let mut chip = rect()
        .height(Size::px(host::ROW_H))
        .width(Size::px(chip_w))
        .padding(Gaps::new(0., 8., 0., 8.))
        .spacing(4.)
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .background(alpha(p.bone, 26))
        .corner_radius(CornerRadius::new_all(6.));
    let text = label()
        .text(ui_text(&label_text, lang))
        .font_family(ui_font(lang))
        .font_size(11.)
        .line_height(16.0 / 11.0)
        .color(alpha(p.bone, 255))
        .text_align(if rtl {
            TextAlign::Right
        } else {
            TextAlign::Left
        });
    let x = square_button(
        p,
        16.0,
        4.0,
        icons::CLOSE,
        8.0,
        p.dim,
        on_clear,
        copy_close(lang),
    );
    if rtl {
        chip = chip.child(x).child(text);
    } else {
        chip = chip.child(text).child(x);
    }
    let mut row = at(
        HRect::new(text_x, y, g.text_w, host::ROW_H),
        g.win.x,
        g.win.y,
    )
    .horizontal()
    .content(Content::Flex)
    .cross_align(Alignment::Center);
    if rtl {
        row = row.child(rect().width(Size::flex(1.))).child(chip);
    } else {
        row = row.child(chip);
    }
    row
}

fn estimate_width_bidi(text: &str, lang: Lang, size: f32) -> f32 {
    let base = host::estimate_width(text, size);
    if is_rtl(lang) { base * 1.02 } else { base }
}

fn notice_row(
    p: Palette,
    g: &DockGeometry,
    text_x: f32,
    y: f32,
    lang: Lang,
    notice: &Notice,
    on_clear: impl FnMut(Event<PressEventData>) + 'static,
    action: Option<(String, Box<dyn Fn(Event<PressEventData>) + 'static>)>,
) -> Rect {
    let rtl = is_rtl(lang);
    let dot = rect()
        .width(Size::px(6.))
        .height(Size::px(6.))
        .corner_radius(3.)
        .background(if notice.ok { p.bone } else { p.host_signal });
    let text = label()
        .text(ui_text(&notice.text, lang))
        .font_family(text_font(&notice.text, lang))
        .font_size(11.)
        .line_height(16.0 / 11.0)
        .color(alpha(p.bone, 255))
        .text_align(if rtl {
            TextAlign::Right
        } else {
            TextAlign::Left
        })
        .width(Size::flex(1.))
        .max_lines(1);
    let x = square_button(
        p,
        16.0,
        4.0,
        icons::CLOSE,
        8.0,
        p.dim,
        on_clear,
        copy_close(lang),
    );
    let action_button = action.map(|(action_label, callback)| {
        Button::new()
            .flat()
            .background(alpha(p.host_signal, 255))
            .hover_background(alpha(p.host_signal, 255))
            .border_fill(alpha(p.ink, 0))
            .corner_radius(CornerRadius::new_all(4.))
            .height(Size::px(20.))
            .padding(Gaps::new(0., 7., 0., 7.))
            .on_press(move |event| callback(event))
            .child(
                label()
                    .text(ui_text(&action_label, lang))
                    .font_family(ui_font(lang))
                    .font_size(10.5)
                    .line_height(16.0 / 10.5)
                    .color(alpha(p.host_on_signal, 255)),
            )
            .into_element()
    });
    let mut row = at(
        HRect::new(text_x, y, g.text_w, host::ROW_H),
        g.win.x,
        g.win.y,
    )
    .horizontal()
    .content(Content::Flex)
    .cross_align(Alignment::Center)
    .spacing(6.);
    if rtl {
        row = row.child(x);
        if let Some(button) = action_button {
            row = row.child(button);
        }
        row = row.child(text).child(dot);
    } else {
        row = row.child(dot).child(text);
        if let Some(button) = action_button {
            row = row.child(button);
        }
        row = row.child(x);
    }
    row
}

/// Add 12 px top/bottom edge fades as stacked flat ink strips (no gradients).
fn edge_fades(
    parent: Rect,
    p: Palette,
    area: HRect,
    origin_x: f32,
    origin_y: f32,
    top: bool,
    bottom: bool,
) -> Rect {
    const ALPHAS: [u8; 4] = [210, 140, 75, 25];
    let mut out = parent;
    for i in 0..4 {
        let band = 3.0;
        if top {
            out = out.child(
                at(
                    HRect::new(area.x, area.y + i as f32 * band, area.w, band),
                    origin_x,
                    origin_y,
                )
                .background(alpha(p.ink, ALPHAS[i])),
            );
        }
        if bottom {
            out = out.child(
                at(
                    HRect::new(
                        area.x,
                        area.y + area.h - (i + 1) as f32 * band,
                        area.w,
                        band,
                    ),
                    origin_x,
                    origin_y,
                )
                .background(alpha(p.ink, ALPHAS[i])),
            );
        }
    }
    out
}

fn input_widget(
    handles: Handles,
    press: Arc<Mutex<PressState>>,
    config: alterc_core::AppConfig,
    lang: Lang,
    placeholder: String,
    text: &str,
    line_h: f32,
) -> Input {
    let rtl = is_rtl(lang);
    let align = if text.is_empty() {
        ui_align(lang)
    } else {
        content_align(text, lang)
    };
    let ph = placeholder.to_owned();
    let menu_open = matches!(*handles.overlay.read(), Overlay::Menu);
    let submit_handles = handles;
    let esc_handles = handles;
    let esc_press = press;
    let config_submit = config;
    Input::new(handles.command)
        .enabled(!menu_open)
        .multiline(true)
        .auto_focus(true)
        .flat()
        .width(Size::fill())
        .height(Size::fill())
        .background(alpha(palette_ink(), 255))
        .focus_background(alpha(palette_ink(), 255))
        .border_fill(alpha(palette_ink(), 0))
        .focus_border_fill(alpha(palette_ink(), 0))
        .color(alpha(palette_bone(), 255))
        .placeholder(ph)
        .placeholder_color(alpha(palette_bone(), palette::HINT_ALPHA))
        .corner_radius(CornerRadius::new_all(0.))
        .padding(Gaps::new(0., 0., 0., 0.))
        .line_height(Some(line_h / 15.0))
        .show_scrollbar(false)
        .text_align(align)
        .on_pre_key_down(move |e: Event<KeyboardEventData>| -> bool {
            match &e.key {
                Key::Named(NamedKey::Escape) => {
                    handle_escape(esc_handles, &esc_press);
                    false
                }
                Key::Named(NamedKey::Enter) if !e.modifiers.contains(Modifiers::SHIFT) => {
                    let raw = submit_handles.command.read().clone();
                    submit_prompt(raw, submit_handles, config_submit.clone(), lang);
                    false
                }
                _ => true,
            }
        })
}

fn palette_ink() -> (u8, u8, u8) {
    palette::INK
}

fn palette_bone() -> (u8, u8, u8) {
    palette::BONE
}

fn build_dock_card(
    handles: Handles,
    press: Arc<Mutex<PressState>>,
    config: alterc_core::AppConfig,
    lang: Lang,
    p: Palette,
    win: HRect,
    dock: HRect,
    gap: DockGeometry,
    mode: DockMode,
    now: Instant,
    content_opacity: f32,
    content_scale: f32,
    placeholder: &str,
    text: &str,
    vu: &VuState,
    rec_elapsed: u64,
    draw_background: bool,
) -> Rect {
    let rtl = is_rtl(lang);
    let root_font = ui_font(lang);
    let ox = win.x;
    let oy = win.y;

    let mut card = at(dock, ox, oy);
    if draw_background {
        card = card
            .background(alpha(p.ink, 255))
            .corner_radius(CornerRadius::new_all(20.))
            .overflow(Overflow::Clip);
    }

    if mode == DockMode::Normal {
        let mut content = rect()
            .position(Position::new_absolute().left(0.).top(0.))
            .width(Size::fill())
            .height(Size::fill())
            .opacity(content_opacity.clamp(0.0, 1.0))
            .scale(content_scale);

        // Mark: drag handle + menu trigger. Never mirrored, only its slot moves.
        let mark_rect = if gap.multiline {
            let x = if rtl {
                dock.right() - host::DOCK_PAD_X - host::DOCK_MARK
            } else {
                dock.x + host::DOCK_PAD_X
            };
            HRect::new(x, dock.y + 11.0, host::DOCK_MARK, host::DOCK_MARK)
        } else {
            host::dock_mark_rect(dock, rtl)
        };
        let mark_press = press.clone();
        let mark_down = move |e: Event<PointerEventData>| {
            if e.button() == Some(MouseButton::Left) {
                let g = e.global_location();
                mark_press.lock().unwrap().mark_down = Some((g.x as f32, g.y as f32));
            }
        };
        let mark_view = mark::MarkView::static_at(host::DOCK_MARK, mark::ANGLE_REST);
        content = content.child(
            at(mark_rect, ox, oy)
                .content(Content::Flex)
                .center()
                .on_pointer_down(mark_down)
                .child(mark::mark(mark_view, p)),
        );

        // Composer text.
        let input_font = if text.is_empty() {
            text_font(placeholder, lang)
        } else {
            text_font(text, lang)
        };
        let (input_x, input_y, input_h) = if gap.multiline {
            let y = dock.y + 12.0;
            (gap.text_x, y, gap.line_h * gap.shown_lines as f32)
        } else {
            let y = dock.y + (host::DOCK_H_SINGLE - gap.line_h) / 2.0;
            (gap.text_x, y, gap.line_h)
        };
        let input = input_widget(
            handles,
            press.clone(),
            config.clone(),
            lang,
            placeholder.to_owned(),
            text,
            gap.line_h,
        );
        let input_wrap = at(HRect::new(input_x, input_y, gap.text_w, input_h), ox, oy)
            .font_family(input_font)
            .font_size(15.)
            .font_weight(FontWeight::MEDIUM)
            .child(input);
        content = content.child(input_wrap);

        if gap.multiline && gap.raw_lines > host::MAX_COMPOSER_LINES {
            let area = HRect::new(input_x, input_y, gap.text_w, input_h);
            content = edge_fades(content, p, area, ox, oy, true, true);
        }

        // Multiline hint at the bottom-start of the text column.
        if gap.multiline {
            let hint_y = dock.y + gap.base_h - 12.0 - host::DOCK_HINT_H;
            let hint = at(
                HRect::new(gap.text_x, hint_y, gap.text_w, host::DOCK_HINT_H),
                ox,
                oy,
            )
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .child(
                label()
                    .text(ui_text(copy_multiline_hint(lang), lang))
                    .font_family(root_font)
                    .font_size(11.)
                    .line_height(16.0 / 11.0)
                    .color(alpha(p.bone, palette::HINT_ALPHA))
                    .text_align(ui_align(lang))
                    .width(Size::fill()),
            );
            content = content.child(hint);
        }

        // Action button: mic → record, text → send. Recording is handled below.
        let typing = !text.trim().is_empty();
        let button_x = if rtl {
            dock.x + host::DOCK_PAD_X
        } else {
            dock.right() - host::DOCK_PAD_X - host::DOCK_BUTTON
        };
        let button_y = if gap.multiline {
            dock.y + gap.base_h - 12.0 - host::DOCK_BUTTON
        } else {
            dock.y + (host::DOCK_H_SINGLE - host::DOCK_BUTTON) / 2.0
        };
        let action_handles = handles;
        let action_config = config.clone();
        let action = move |_: Event<PressEventData>| {
            let mut h = action_handles;
            if !h.command.read().trim().is_empty() {
                let raw = h.command.read().clone();
                submit_prompt(raw, h, action_config.clone(), lang);
            } else {
                start_voice(h, action_config.clone(), lang);
            }
        };
        let (icon_bytes, icon_color, bg, hover) = if typing {
            (
                icons::SEND,
                p.host_on_signal,
                alpha(p.host_signal, 255),
                alpha(p.host_signal, 255),
            )
        } else {
            (
                icons::MIC,
                p.bone,
                alpha(p.bone, 16),
                alpha(p.host_hover, 255),
            )
        };
        let action_button = Button::new()
            .flat()
            .background(bg)
            .hover_background(hover)
            .border_fill(alpha(p.ink, 0))
            .corner_radius(CornerRadius::new_all(host::DOCK_BUTTON / 2.0))
            .width(Size::px(host::DOCK_BUTTON))
            .height(Size::px(host::DOCK_BUTTON))
            .padding(Gaps::new_all(0.))
            .a11y_alt(if typing {
                tr(lang, "Send", "ارسال", "إرسال", "发送")
            } else {
                tr(lang, "Record voice", "ضبط صدا", "تسجيل الصوت", "录音")
            })
            .on_press(action)
            .child(icons::icon(icon_bytes, 18., icon_color));
        content = content.child(
            at(
                HRect::new(button_x, button_y, host::DOCK_BUTTON, host::DOCK_BUTTON),
                ox,
                oy,
            )
            .child(action_button),
        );

        // Optional rows: chip then notice, aligned to the text column.
        let mut row_index = 0usize;
        if let Some(ctx) = handles.context.read().clone() {
            if gap.rows > 0 {
                let y =
                    dock.bottom() - (gap.rows - row_index) as f32 * host::ROW_TOTAL + host::ROW_GAP;
                let clear_handles = handles;
                let clear = move |_: Event<PressEventData>| {
                    let mut h = clear_handles;
                    h.context.set(None);
                    kick(h);
                };
                content = content.child(chip_row(
                    p,
                    &gap,
                    gap.text_x,
                    y,
                    lang,
                    ctx.lines().count(),
                    clear,
                ));
                row_index += 1;
            }
        }
        if let Some(notice) = handles.notice.read().clone() {
            if gap.rows > row_index {
                let y =
                    dock.bottom() - (gap.rows - row_index) as f32 * host::ROW_TOTAL + host::ROW_GAP;
                let clear_handles = handles;
                let clear = move |_: Event<PressEventData>| {
                    let mut h = clear_handles;
                    h.notice.set(None);
                    h.notice_action.set(None);
                    kick(h);
                };
                let pending_action = handles.notice_action.read().clone();
                let action = match pending_action {
                    Some((text, kind)) if text == notice.text => {
                        let action_handles = handles;
                        let action_config = config.clone();
                        let label = match kind {
                            NoticeAction::Voice => {
                                crate::catalog::t("action.settings_voice", lang).to_owned()
                            }
                            NoticeAction::Models => {
                                crate::catalog::t("action.open_settings", lang).to_owned()
                            }
                            NoticeAction::Permissions => tr(
                                lang,
                                "Open Permissions",
                                "باز کردن دسترسی‌ها",
                                "فتح الأذونات",
                                "打开权限",
                            )
                            .to_owned(),
                            NoticeAction::Continue => {
                                tr(lang, "Continue", "ادامه", "متابعة", "继续").to_owned()
                            }
                        };
                        Some((
                            label,
                            Box::new(move |_: Event<PressEventData>| {
                                let mut h = action_handles;
                                if let Some(control) = h.run_control.read().clone() {
                                    control.request_continue();
                                }
                                h.notice.set(None);
                                h.notice_action.set(None);
                                kick(h);
                                match kind {
                                    NoticeAction::Voice => settings::open_voice_settings(
                                        Platform::window_id(),
                                        action_config.clone(),
                                    ),
                                    NoticeAction::Models => settings::open_models_settings(
                                        Platform::window_id(),
                                        action_config.clone(),
                                    ),
                                    NoticeAction::Permissions => {
                                        let _ = sidecars::open_permission_settings("reminders");
                                    }
                                    NoticeAction::Continue => {}
                                }
                            })
                                as Box<dyn Fn(Event<PressEventData>) + 'static>,
                        ))
                    }
                    _ => None,
                };
                content = content.child(notice_row(
                    p, &gap, gap.text_x, y, lang, &notice, clear, action,
                ));
            }
        }
        card = card.child(content);
    } else if mode == DockMode::Recording {
        // 28 px mark with the real VU angle. Honest static fallback: 90° and
        // empty bars when no LV samples have arrived.
        let level = if vu.live {
            motion::average_level(&vu.bars)
        } else {
            0.0
        };
        let angle = if vu.live {
            motion::vu_angle(level)
        } else {
            mark::ANGLE_RECORDING
        };
        let mark_x = if rtl {
            dock.right() - host::DOCK_PAD_X - 28.0
        } else {
            dock.x + host::DOCK_PAD_X
        };
        let mark_y = dock.y + (host::DOCK_H_SINGLE - 28.0) / 2.0;
        card = card.child(
            at(HRect::new(mark_x, mark_y, 28.0, 28.0), ox, oy)
                .content(Content::Flex)
                .center()
                .child(mark::mark(mark::MarkView::static_at(28.0, angle), p)),
        );

        // Bars + tabular timer in the text column.
        let bars_h = 24.0;
        let bars_w = 5.0 * 2.0 + 4.0 * 4.0;
        let timer_w = host::estimate_width("0:00", 13.0).max(34.0) + 4.0;
        let inner_w = (gap.text_w - timer_w).max(bars_w);
        let bars_x = if rtl {
            gap.text_x + timer_w
        } else {
            gap.text_x
        };
        let timer_x = if rtl {
            gap.text_x
        } else {
            gap.text_x + gap.text_w - timer_w
        };
        let row_y = dock.y + (host::DOCK_H_SINGLE - bars_h) / 2.0;
        let heights = if vu.live {
            motion::bar_heights(&vu.bars)
        } else {
            [4.0; motion::VU_BARS]
        };
        let mut bars = at(HRect::new(bars_x, row_y, bars_w, bars_h), ox, oy)
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::End)
            .spacing(4.);
        for h in heights {
            bars = bars.child(
                rect()
                    .width(Size::px(2.))
                    .height(Size::px(h.max(4.0)))
                    .corner_radius(CornerRadius::new_all(1.))
                    .background(alpha(p.host_signal, 255)),
            );
        }
        let _ = inner_w;
        card = card.child(bars);
        card = card.child(
            at(HRect::new(timer_x, row_y, timer_w, bars_h), ox, oy)
                .content(Content::Flex)
                .center()
                .child(
                    label()
                        .text(format_clock(rec_elapsed / 1000))
                        .font_family("Instrument Sans")
                        .font_size(13.)
                        .line_height(18.0 / 13.0)
                        .color(alpha(p.bone, 255))
                        .text_align(TextAlign::Center)
                        .width(Size::fill()),
                ),
        );

        // Cancel button in the action-button slot.
        let cancel_handles = handles;
        let cancel = move |_: Event<PressEventData>| {
            let mut h = cancel_handles;
            cancel_voice(h);
            kick(h);
        };
        let button_x = if rtl {
            dock.x + host::DOCK_PAD_X
        } else {
            dock.right() - host::DOCK_PAD_X - host::DOCK_BUTTON
        };
        let button_y = dock.y + (host::DOCK_H_SINGLE - host::DOCK_BUTTON) / 2.0;
        let cancel_button = Button::new()
            .flat()
            .background(alpha(p.bone, 16))
            .hover_background(alpha(p.host_hover, 255))
            .border_fill(alpha(p.ink, 0))
            .corner_radius(CornerRadius::new_all(host::DOCK_BUTTON / 2.0))
            .width(Size::px(host::DOCK_BUTTON))
            .height(Size::px(host::DOCK_BUTTON))
            .padding(Gaps::new_all(0.))
            .a11y_alt(tr(
                lang,
                "Cancel recording",
                "لغو ضبط صدا",
                "إلغاء التسجيل",
                "取消录音",
            ))
            .on_press(cancel)
            .child(
                rect()
                    .width(Size::px(10.))
                    .height(Size::px(10.))
                    .corner_radius(CornerRadius::new_all(2.))
                    .background(alpha(p.bone, 255)),
            );
        card = card.child(
            at(
                HRect::new(button_x, button_y, host::DOCK_BUTTON, host::DOCK_BUTTON),
                ox,
                oy,
            )
            .child(cancel_button),
        );
    } else {
        // Transcribing: 24 px orbiting mark, text, button slot reserved empty.
        let reduced = reduce_motion();
        let angle = if reduced {
            mark::ANGLE_TOP
        } else {
            // Orbit origin is passed through `rec_elapsed` (ms since start).
            motion::orbit(0.0, rec_elapsed, motion::ORBIT_TRANSCRIBE_MS)
        };
        let mark_rect = host::dock_mark_rect(dock, rtl);
        card = card.child(
            at(mark_rect, ox, oy)
                .content(Content::Flex)
                .center()
                .child(mark::mark(mark::MarkView::static_at(24.0, angle), p)),
        );
        let text_y = dock.y + (host::DOCK_H_SINGLE - 22.0) / 2.0;
        card = card.child(
            at(HRect::new(gap.text_x, text_y, gap.text_w, 22.0), ox, oy)
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(ui_text(copy_transcribing(lang), lang))
                        .font_family(root_font)
                        .font_size(15.)
                        .line_height(22.0 / 15.0)
                        .font_weight(FontWeight::MEDIUM)
                        .color(alpha(p.bone, 255))
                        .text_align(ui_align(lang))
                        .width(Size::fill()),
                ),
        );
    }
    card
}

fn dock_mark_collapse(
    handles: Handles,
    lang: Lang,
    p: Palette,
    win: HRect,
    dock: HRect,
    from: HRect,
    progress: f32,
    now: Instant,
) -> Rect {
    let _ = (handles, lang, now);
    let from_dock = HRect::new(dock.x, dock.y, dock.w, dock.h);
    let visual = lerp_rect(from_dock, from, eased(progress));
    let radius = motion::lerp(20.0, host::PUCK_RADIUS, eased(progress));
    let ox = win.x;
    let oy = win.y;
    // End angle must match the orbit phase at flight start (task start + 0 ms
    // because the orbit origin is the submit instant; 180 ms into 2.4 s = 27°).
    let angle = 45.0 + 342.0 * eased(progress);
    let mark_size = motion::lerp(24.0, 48.0, eased(progress));
    let ticks = (progress > 0.65).then_some(0usize);
    let view = mark::MarkView {
        size: mark_size,
        angle,
        ring_alpha: 1.0,
        success: 0.0,
        pulse: 1.0,
        ticks,
    };
    at(visual, ox, oy)
        .background(alpha(p.ink, 255))
        .corner_radius(CornerRadius::new_all(radius))
        .content(Content::Flex)
        .center()
        .child(mark::mark(view, p))
}

fn activate_puck(mut handles: Handles) {
    let now = Instant::now();
    if handles.closing.read().is_some() {
        return;
    }
    if !matches!(*handles.phase.read(), HostPhase::Puck) {
        return;
    }
    let outcome = *handles.outcome.read();
    let overlay = *handles.overlay.read();
    match outcome {
        Outcome::Working => {
            if matches!(overlay, Overlay::None | Overlay::Peek { .. }) {
                handles.overlay.set(Overlay::Live { opened: now });
                handles.hover_due.set(None);
                handles.hold_due.set(None);
                handles.peek_close_due.set(None);
                handles.hold_opened.set(false);
                kick(handles);
            }
        }
        Outcome::Done | Outcome::Stopped | Outcome::Failed => {
            if matches!(overlay, Overlay::None | Overlay::Peek { .. }) {
                handles.overlay.set(Overlay::Report {
                    opened: now,
                    from_dock: false,
                });
                handles.final_peek_ready.set(false);
                handles.hover_due.set(None);
                handles.hold_due.set(None);
                handles.peek_close_due.set(None);
                handles.hold_opened.set(false);
                kick(handles);
            }
        }
        Outcome::None => {}
    }
}

fn build_puck(
    handles: Handles,
    press: Arc<Mutex<PressState>>,
    win: HRect,
    puck: HRect,
    view: mark::MarkView,
    opacity: f32,
) -> Rect {
    let p = palette::palette(alterc_core::ThemeMode::Dark);
    let enter_handles = handles;
    let enter = move |_: Event<PointerEventData>| {
        let mut h = enter_handles;
        if h.peek_close_due.read().is_some() {
            h.peek_close_due.set(None);
        }
        let now = Instant::now();
        let phase = *h.phase.read();
        let overlay = *h.overlay.read();
        if matches!(phase, HostPhase::Puck)
            && matches!(overlay, Overlay::None)
            && h.closing.read().is_none()
        {
            h.hover_due
                .set(Some(now + Duration::from_millis(motion::PEEK_HOVER_MS)));
            kick(h);
        }
    };
    let leave_handles = handles;
    let leave = move |_: Event<PointerEventData>| {
        let mut h = leave_handles;
        h.hover_due.set(None);
        if matches!(*h.overlay.read(), Overlay::Peek { .. }) && h.peek_close_due.read().is_none() {
            h.peek_close_due.set(Some(
                Instant::now() + Duration::from_millis(motion::PEEK_CLOSE_MS),
            ));
        }
        kick(h);
    };
    let down_handles = handles;
    let down_press = press;
    let down = move |e: Event<PointerEventData>| {
        if e.button() != Some(MouseButton::Left) {
            return;
        }
        let g = e.global_location();
        let mut h = down_handles;
        let phase = *h.phase.read();
        let overlay = *h.overlay.read();
        if !matches!(phase, HostPhase::Puck) || h.closing.read().is_some() {
            return;
        }
        match overlay {
            Overlay::None => {
                {
                    let mut st = down_press.lock().unwrap();
                    st.puck_down = Some((g.x as f32, g.y as f32));
                    st.dragging = false;
                }
                h.hold_due.set(Some(
                    Instant::now() + Duration::from_millis(motion::PEEK_HOLD_MS),
                ));
                h.hold_opened.set(false);
                h.hover_due.set(None);
                h.peek_close_due.set(None);
                kick(h);
            }
            Overlay::Peek { .. } | Overlay::Report { .. } => {
                let mut st = down_press.lock().unwrap();
                st.puck_down = Some((g.x as f32, g.y as f32));
                st.dragging = false;
            }
            _ => {}
        }
    };
    at(puck, win.x, win.y)
        .background(alpha(p.ink, 255))
        .corner_radius(CornerRadius::new_all(host::PUCK_RADIUS))
        .opacity(opacity.clamp(0.0, 1.0))
        .overflow(Overflow::Clip)
        .on_pointer_over(enter)
        .on_pointer_out(leave)
        .on_pointer_down(down)
        .child(
            rect()
                .position(Position::new_absolute().left(0.).top(0.))
                .width(Size::px(host::PUCK_SIZE))
                .height(Size::px(host::PUCK_SIZE))
                .child(mark::mark(view, p)),
        )
}

fn inner_box(card: HRect, visual: HRect, opacity: f32) -> Rect {
    rect()
        .position(
            Position::new_absolute()
                .left(card.x - visual.x)
                .top(card.y - visual.y),
        )
        .width(Size::px(card.w))
        .height(Size::px(card.h))
        .opacity(opacity.clamp(0.0, 1.0))
}

fn build_peek_inner(
    card: HRect,
    visual: HRect,
    opacity: f32,
    handles: Handles,
    lang: Lang,
    p: Palette,
    status: &str,
    meta: &str,
    working: bool,
) -> Rect {
    let rtl = is_rtl(lang);
    let two = host::peek_two_lines(status);
    let status_h = if two { 36.0 } else { 18.0 };
    let meta_h = if meta.is_empty() { 0.0 } else { 16.0 };
    let col_w = card.w - host::PEEK_PAD_X * 2.0 - if working { host::PEEK_STOP + 8.0 } else { 0.0 };
    let start_x = if rtl {
        card.right() - host::PEEK_PAD_X - col_w
    } else {
        card.x + host::PEEK_PAD_X
    };
    let total = status_h + meta_h;
    let y0 = card.y + (card.h - total) / 2.0;
    let mut inner = inner_box(card, visual, opacity);

    // Clicking the text column opens the live panel while working, or
    // reopens the report on the final puck.
    let click_handles = handles;
    let click = move |_: Event<PressEventData>| activate_puck(click_handles);
    inner = inner.child(
        at(
            HRect::new(
                card.x + host::PEEK_PAD_X,
                card.y + host::PEEK_PAD_Y,
                col_w,
                card.h - host::PEEK_PAD_Y * 2.0,
            ),
            card.x,
            card.y,
        )
        .on_press(click),
    );

    inner = inner.child(
        at(HRect::new(start_x, y0, col_w, status_h), card.x, card.y)
            .on_press(move |_: Event<PressEventData>| activate_puck(handles))
            .child(
                label_content(
                    status,
                    lang,
                    13.,
                    18.,
                    FontWeight::NORMAL,
                    alpha(p.bone, 255),
                )
                .max_lines(2)
                .width(Size::fill()),
            ),
    );
    if !meta.is_empty() {
        inner = inner.child(
            at(
                HRect::new(start_x, y0 + status_h, col_w, meta_h),
                card.x,
                card.y,
            )
            .child(
                label_ui(
                    meta,
                    lang,
                    11.,
                    16.,
                    FontWeight::NORMAL,
                    alpha(p.dim, 255),
                    ui_align(lang),
                )
                .max_lines(1)
                .width(Size::fill()),
            ),
        );
    }
    if working {
        let stop_handles = handles;
        let stop = move |_: Event<PressEventData>| cancel_running(stop_handles, lang);
        let stop_x = if rtl {
            card.x + host::PEEK_PAD_X
        } else {
            card.right() - host::PEEK_PAD_X - host::PEEK_STOP
        };
        let stop_y = card.center_y() - host::PEEK_STOP / 2.0;
        let stop_button = Button::new()
            .flat()
            .background(alpha(p.host_signal, 255))
            .hover_background(alpha(p.host_signal, 255))
            .border_fill(alpha(p.ink, 0))
            .corner_radius(CornerRadius::new_all(6.))
            .width(Size::px(host::PEEK_STOP))
            .height(Size::px(host::PEEK_STOP))
            .padding(Gaps::new_all(0.))
            .a11y_alt(copy_stop(lang))
            .on_press(stop)
            .child(
                rect()
                    .width(Size::px(9.))
                    .height(Size::px(9.))
                    .corner_radius(CornerRadius::new_all(1.5))
                    .background(alpha(p.host_on_signal, 255)),
            );
        inner = inner.child(
            at(
                HRect::new(stop_x, stop_y, host::PEEK_STOP, host::PEEK_STOP),
                card.x,
                card.y,
            )
            .child(stop_button),
        );
    }
    inner
}

fn build_live_inner(
    card: HRect,
    visual: HRect,
    opacity: f32,
    handles: Handles,
    lang: Lang,
    p: Palette,
    status: &str,
    meta: &str,
    needle: Needle,
    reduced: bool,
) -> Rect {
    let rtl = is_rtl(lang);
    let now = Instant::now();
    let two = host::live_two_lines(status);
    let status_h = if two { 36.0 } else { 18.0 };
    let inner_x = card.x + host::CARD_PAD;
    let inner_right = card.right() - host::CARD_PAD;
    let inner_w = card.w - host::CARD_PAD * 2.0;
    let header_y = card.y + host::CARD_PAD;

    let mut inner = inner_box(card, visual, opacity);
    // Header: mark 24, title Working… 16/24 600, close 28 at end.
    let (mark_x, title_x, close_x) = if rtl {
        (inner_right - 24.0, inner_x + 28.0 + 8.0, inner_x)
    } else {
        (inner_x, inner_x + 24.0 + 8.0, inner_right - 28.0)
    };
    let title_w = inner_w - 24.0 - 8.0 - 28.0 - 8.0;
    let view = mark::MarkView {
        size: 24.0,
        angle: needle_angle(needle, now, reduced),
        ring_alpha: 1.0,
        success: 0.0,
        pulse: 1.0,
        ticks: None,
    };
    inner = inner.child(
        at(
            HRect::new(mark_x, header_y + 2.0, 24.0, 24.0),
            card.x,
            card.y,
        )
        .content(Content::Flex)
        .center()
        .child(mark::mark(view, p)),
    );
    inner = inner.child(
        at(
            HRect::new(title_x, header_y + 2.0, title_w, 24.0),
            card.x,
            card.y,
        )
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .child(
            label_ui(
                copy_working(lang),
                lang,
                16.,
                24.,
                FontWeight::SEMI_BOLD,
                alpha(p.bone, 255),
                ui_align(lang),
            )
            .max_lines(1)
            .width(Size::fill()),
        ),
    );
    let close_handles = handles;
    let close = move |_: Event<PressEventData>| request_close_overlay(close_handles);
    inner = inner.child(
        at(HRect::new(close_x, header_y, 28.0, 28.0), card.x, card.y)
            .child(close_button(p, 28.0, 12.0, lang, close)),
    );

    let status_y = header_y + 28.0 + 2.0;
    inner = inner.child(
        at(
            HRect::new(inner_x, status_y, inner_w, status_h),
            card.x,
            card.y,
        )
        .child(
            label_content(
                status,
                lang,
                13.,
                18.,
                FontWeight::NORMAL,
                alpha(p.bone, 255),
            )
            .max_lines(2)
            .width(Size::fill()),
        ),
    );
    if !meta.is_empty() {
        inner = inner.child(
            at(
                HRect::new(inner_x, status_y + status_h + 2.0, inner_w, 16.0),
                card.x,
                card.y,
            )
            .child(
                label_ui(
                    meta,
                    lang,
                    11.,
                    16.,
                    FontWeight::NORMAL,
                    alpha(p.dim, 255),
                    ui_align(lang),
                )
                .max_lines(1)
                .width(Size::fill()),
            ),
        );
    }

    // Footer controls: session Pause/Continue, Takeover, and Stop. All are
    // ordinary focusable text buttons with localized labels; nothing overlaps
    // the 32 px footer row.
    let control = handles.run_control.read().clone();
    let paused = handles
        .interaction_card
        .read()
        .as_ref()
        .is_some_and(|card| {
            matches!(
                card.phase,
                alterc_core::InteractionPhase::Paused
                    | alterc_core::InteractionPhase::NeedsConfirmation
            )
        });
    let stop_label = copy_stop(lang).to_owned();
    let gap = 8.0;
    let stop_w = button_width(&stop_label, lang, 32.0, 68.0);
    let stop_x = if rtl { inner_x } else { inner_right - stop_w };
    let stop_y = card.bottom() - host::CARD_PAD - 32.0;
    let stop_handles = handles;
    let stop = move |_: Event<PressEventData>| cancel_running(stop_handles, lang);
    inner = inner.child(
        at(HRect::new(stop_x, stop_y, stop_w, 32.0), card.x, card.y)
            .child(text_button(p, stop_w, 32.0, stop_label, true, lang, stop)),
    );
    let mut cursor = if rtl {
        stop_x + stop_w + gap
    } else {
        stop_x - gap
    };
    if control.is_some() {
        let pause_label = if paused {
            tr(lang, "Continue", "ادامه", "متابعة", "继续").to_owned()
        } else {
            tr(lang, "Pause", "توقف", "إيقاف مؤقت", "暂停").to_owned()
        };
        let w = button_width(&pause_label, lang, 32.0, 64.0);
        let x = if rtl { cursor } else { cursor - w };
        cursor = if rtl {
            cursor + w + gap
        } else {
            cursor - w - gap
        };
        let pause_handles = handles;
        let pause_cb = move |_: Event<PressEventData>| {
            let mut h = pause_handles;
            if let Some(control) = h.run_control.read().clone() {
                if paused {
                    control.request_continue();
                    h.notice.set(None);
                    h.notice_action.set(None);
                } else {
                    control.request_pause();
                }
            }
            kick(h);
        };
        inner = inner.child(
            at(HRect::new(x, stop_y, w, 32.0), card.x, card.y).child(text_button(
                p,
                w,
                32.0,
                pause_label,
                paused,
                lang,
                pause_cb,
            )),
        );
        if !paused {
            let takeover_label =
                tr(lang, "Take over", "کنترل را بگیر", "تولَّ التحكم", "接管").to_owned();
            let w = button_width(&takeover_label, lang, 32.0, 72.0);
            let x = if rtl { cursor } else { cursor - w };
            let takeover_handles = handles;
            let takeover = move |_: Event<PressEventData>| {
                let mut h = takeover_handles;
                if let Some(control) = h.run_control.read().clone() {
                    control.request_takeover();
                }
                kick(h);
            };
            inner = inner.child(at(HRect::new(x, stop_y, w, 32.0), card.x, card.y).child(
                text_button(p, w, 32.0, takeover_label, false, lang, takeover),
            ));
        }
    }
    inner
}

fn paragraph_text(line: &str, lang: Lang) -> String {
    if line.is_empty() {
        return " ".to_owned();
    }
    content_text(line, lang)
}

/// Remove presentation-only Markdown markers from plain report lines. The
/// card renders one text run per paragraph, so raw `**bold**` syntax looked
/// broken in Persian and English reports.
fn clean_report_line(line: &str) -> String {
    let mut cleaned = line.replace("**", "").replace("__", "").replace('`', "");
    let trimmed = cleaned.trim_start();
    if trimmed.starts_with('#') {
        let rest = trimmed.trim_start_matches('#').trim_start();
        if !rest.is_empty() {
            cleaned = rest.to_owned();
        }
    }
    cleaned
}

fn build_report_inner(
    card: HRect,
    visual: HRect,
    opacity: f32,
    handles: Handles,
    lang: Lang,
    p: Palette,
    report: &str,
) -> Rect {
    // Report cards take the report's dominant language and direction; dock,
    // menu and Settings keep ui_dir. No strong character falls back to UI.
    let card_lang = report_card_lang(report, lang);
    let rtl = is_rtl(card_lang);
    let inner_x = card.x + host::CARD_PAD;
    let inner_right = card.right() - host::CARD_PAD;
    let inner_w = card.w - host::CARD_PAD * 2.0;
    let header_y = card.y + host::CARD_PAD;
    let mut inner = inner_box(card, visual, opacity);

    let close_handles = handles;
    let close = move |_: Event<PressEventData>| request_close_overlay(close_handles);
    let title = copy_report_title(card_lang);
    let (close_x, title_x) = if rtl {
        (inner_x, inner_x + 32.0 + 8.0)
    } else {
        (inner_right - 32.0, inner_x)
    };
    let title_w = inner_w - 32.0 - 8.0;
    inner = inner.child(
        at(HRect::new(title_x, header_y, title_w, 24.0), card.x, card.y)
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .child(
                label_ui(
                    title,
                    card_lang,
                    16.,
                    24.,
                    FontWeight::SEMI_BOLD,
                    alpha(p.bone, 255),
                    ui_align(card_lang),
                )
                .max_lines(1)
                .width(Size::fill()),
            ),
    );
    // One 32 × 32 X at the end edge of the header (right in LTR, left in RTL),
    // 15 px icon, localized aria-label; Esc also closes.
    inner = inner.child(
        at(
            HRect::new(close_x, header_y - 4.0, 32.0, 32.0),
            card.x,
            card.y,
        )
        .content(Content::Flex)
        .center()
        .child(close_button(p, 32.0, 15.0, card_lang, close)),
    );

    let body_y = card.y + host::CARD_PAD + 24.0 + 8.0;
    let body_h = host::report_body_height(card.h);
    let body_area = HRect::new(inner_x, body_y, inner_w, body_h);

    let mut column = rect()
        .width(Size::fill())
        .vertical()
        .content(Content::Flex)
        .spacing(0.);
    for line in report.split('\n') {
        let dir = content_dir(line, card_lang);
        let paragraph = if line.is_empty() {
            label()
                .text(" ")
                .font_family(ui_font(card_lang))
                .font_size(14.)
                .line_height(22.0 / 14.0)
                .color(alpha(p.bone, 255))
                .height(Size::px(22.))
                .width(Size::fill())
        } else {
            let visible = clean_report_line(line);
            label()
                .text(paragraph_text(&visible, card_lang))
                .font_family(text_font(&visible, card_lang))
                .font_size(14.)
                .line_height(22.0 / 14.0)
                .color(alpha(p.bone, 255))
                .text_align(start_align(dir))
                .width(Size::fill())
        };
        column = column.child(paragraph);
    }
    let scroll = ScrollView::new()
        .width(Size::fill())
        .height(Size::fill())
        .show_scrollbar(false)
        .direction(Direction::Vertical)
        .child(column);
    inner = inner.child(at(body_area, card.x, card.y).child(scroll));

    // Long reports scroll; 12 px edge fades at top and bottom, no scrollbar.
    if card.h >= host::REPORT_MAX_H - 0.5 {
        inner = edge_fades(inner, p, body_area, card.x, card.y, true, true);
    }

    // Footer exists only for pending confirmation: Confirm & run / Cancel.
    // No duplicate Close button; the header X and Esc are the only close path.
    let footer_y = card.bottom() - host::CARD_PAD - 32.0;
    if let Some(pending) = handles.pending_confirmation.read().clone() {
        let confirm_label = crate::catalog::t("confirm.confirm_run", card_lang).to_owned();
        let cancel_label = crate::catalog::t("confirm.cancel", card_lang).to_owned();
        let confirm_w = button_width(&confirm_label, card_lang, 32.0, 96.0);
        let cancel_w = button_width(&cancel_label, card_lang, 32.0, 68.0);
        let (confirm_x, cancel_x) = if rtl {
            (inner_x, inner_x + confirm_w + 8.0)
        } else {
            (
                inner_right - confirm_w,
                inner_right - confirm_w - 8.0 - cancel_w,
            )
        };
        let mut confirm_handles = handles;
        let confirm = move |_: Event<PressEventData>| {
            let pending_now = confirm_handles.pending_confirmation.read().clone();
            if let Some(pending) = pending_now {
                confirm_handles.pending_confirmation.set(None);
                start_local_workflow(
                    pending.prompt,
                    pending.workflow.authorize_once(),
                    pending.params,
                    pending.tier,
                    confirm_handles,
                    lang,
                    alterc_core::AppConfig::default(),
                );
            }
        };
        let mut cancel_handles = handles;
        let cancel = move |_: Event<PressEventData>| {
            cancel_handles.pending_confirmation.set(None);
            request_close_overlay(cancel_handles);
        };
        inner = inner.child(
            at(
                HRect::new(confirm_x, footer_y, confirm_w, 32.0),
                card.x,
                card.y,
            )
            .child(text_button(
                p,
                confirm_w,
                32.0,
                confirm_label,
                true,
                card_lang,
                confirm,
            )),
        );
        inner = inner.child(
            at(
                HRect::new(cancel_x, footer_y, cancel_w, 32.0),
                card.x,
                card.y,
            )
            .child(text_button(
                p,
                cancel_w,
                32.0,
                cancel_label,
                false,
                card_lang,
                cancel,
            )),
        );
    }
    inner
}

fn build_menu(
    menu: HRect,
    win: HRect,
    handles: Handles,
    config: &alterc_core::AppConfig,
    lang: Lang,
    p: Palette,
    main_window_id: freya::winit::window::WindowId,
    picking: bool,
) -> Rect {
    let rtl = is_rtl(lang);
    let confirm = |config: &alterc_core::AppConfig| config.clone();
    let mut card = at(menu, win.x, win.y)
        .background(alpha(p.surface_2, 255))
        .corner_radius(CornerRadius::new_all(16.))
        .border(Border::new().fill(alpha(p.border, 255)).width(1.0))
        .overflow(Overflow::Clip);
    let row_x = menu.x + host::MENU_PAD_X;
    let row_w = menu.w - host::MENU_PAD_X * 2.0;
    let row_y = menu.y + host::MENU_PAD_Y;
    let selected_index = *handles.menu_index.read();
    let row_bg = |selected: bool| {
        if selected {
            alpha(p.bone, 18)
        } else {
            alpha(p.surface_2, 0)
        }
    };

    let pick_busy = picking || *handles.running.read();
    let mut pick_handles = handles;
    let pick = move |_: Event<PressEventData>| {
        if *pick_handles.picking.read() || *pick_handles.running.read() {
            return;
        }
        pick_handles.menu_index.set(0);
        pick_handles.overlay.set(Overlay::None);
        kick(pick_handles);
        start_pointer_pick(pick_handles, lang);
    };
    let pick_label = copy_capture_text(lang);
    let pick_alpha = if pick_busy { 102u8 } else { 255u8 };
    let mut pick_children = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(11.);
    let pick_text = rect().width(Size::flex(1.)).min_width(Size::px(0.)).child(
        label()
            .text(ui_text(pick_label, lang))
            .font_family(ui_font(lang))
            .font_size(13.5)
            .line_height(20.0 / 13.5)
            .font_weight(FontWeight::MEDIUM)
            .color(alpha(p.bone, pick_alpha))
            .text_align(ui_align(lang))
            .width(Size::fill()),
    );
    let pick_icon = icons::icon(icons::CROP, 16., p.dim);
    if rtl {
        pick_children = pick_children.child(pick_text).child(pick_icon);
    } else {
        pick_children = pick_children.child(pick_icon).child(pick_text);
    }
    let pick_row = at(
        HRect::new(row_x, row_y, row_w, host::MENU_ROW_H),
        menu.x,
        menu.y,
    )
    .child(
        Button::new()
            .flat()
            .background(row_bg(selected_index == 0))
            .hover_background(alpha(p.bone, 18))
            .border_fill(alpha(p.surface_2, 0))
            .corner_radius(CornerRadius::new_all(10.))
            .width(Size::px(row_w))
            .height(Size::px(host::MENU_ROW_H))
            .padding(Gaps::new(0., 12., 0., 12.))
            .a11y_alt(copy_capture_text(lang))
            .on_press(pick)
            .child(pick_children),
    );
    card = card.child(pick_row);

    let sep_y = row_y + host::MENU_ROW_H;
    card = card.child(
        at(
            HRect::new(menu.x + host::MENU_PAD_X, sep_y, row_w, host::MENU_SEP_H),
            menu.x,
            menu.y,
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(host::MENU_SEP_H))
                .background(alpha(p.border, 255)),
        ),
    );

    let settings_handles = handles;
    let config_settings = confirm(config);
    let settings = move |_: Event<PressEventData>| {
        let mut h = settings_handles;
        h.menu_index.set(0);
        h.overlay.set(Overlay::None);
        kick(h);
        settings::open_settings_window(main_window_id, config_settings.clone());
    };
    let settings_label = copy_settings(lang);
    let settings_text = rect().width(Size::flex(1.)).min_width(Size::px(0.)).child(
        label()
            .text(ui_text(settings_label, lang))
            .font_family(ui_font(lang))
            .font_size(13.5)
            .line_height(20.0 / 13.5)
            .font_weight(FontWeight::MEDIUM)
            .color(alpha(p.bone, 255))
            .text_align(ui_align(lang))
            .width(Size::fill()),
    );
    let settings_icon = icons::icon(icons::SETTINGS, 16., p.dim);
    let mut settings_children = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(11.);
    if rtl {
        settings_children = settings_children.child(settings_text).child(settings_icon);
    } else {
        settings_children = settings_children.child(settings_icon).child(settings_text);
    }
    let settings_y = sep_y + host::MENU_SEP_H;
    let settings_row = at(
        HRect::new(row_x, settings_y, row_w, host::MENU_ROW_H),
        menu.x,
        menu.y,
    )
    .child(
        Button::new()
            .flat()
            .background(row_bg(selected_index == 1))
            .hover_background(alpha(p.bone, 18))
            .border_fill(alpha(p.surface_2, 0))
            .corner_radius(CornerRadius::new_all(10.))
            .width(Size::px(row_w))
            .height(Size::px(host::MENU_ROW_H))
            .padding(Gaps::new(0., 12., 0., 12.))
            .a11y_alt(copy_settings(lang))
            .on_press(settings)
            .child(settings_children),
    );
    card = card.child(settings_row);

    let hint_y = settings_y + host::MENU_ROW_H + host::MENU_HINT_GAP;
    card = card.child(
        at(
            HRect::new(menu.x + 14.0, hint_y, menu.w - 28.0, host::MENU_HINT_H),
            menu.x,
            menu.y,
        )
        .child(
            label()
                .text(ui_text(copy_menu_tooltip(lang), lang))
                .font_family(ui_font(lang))
                .font_size(11.5)
                .line_height(16.0 / 11.5)
                .color(alpha(p.dim, 255))
                .text_align(ui_align(lang))
                .max_lines(2)
                .width(Size::fill()),
        ),
    );
    card
}

fn session_status_meta(handles: &Handles, lang: Lang) -> Option<(String, String)> {
    use alterc_core::{ControlOwner, InteractionPhase};
    let card = handles.interaction_card.read().clone()?;
    let active_s = card.active_elapsed_ms / 1000;
    let waiting_s = card
        .wait
        .as_ref()
        .map(|wait| {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(wait.started_at_ms);
            now_ms.saturating_sub(wait.started_at_ms) / 1000
        })
        .unwrap_or(0);
    let target_app = card
        .wait
        .as_ref()
        .and_then(|wait| wait.target.as_ref())
        .or(card.target.as_ref())
        .map(|target| target.app.clone())
        .filter(|app| !app.trim().is_empty())
        .unwrap_or_else(|| card.app.clone());
    let wait_reason = card
        .wait
        .as_ref()
        .map(|wait| sidecars::truncate(&wait.reason, 90))
        .unwrap_or_default();
    let phase_text = match card.phase {
        InteractionPhase::WaitingExternal => tr(
            lang,
            "Waiting for change in {app}…",
            "در انتظار تغییر در {app}…",
            "بانتظار تغيير في {app}…",
            "正在等待 {app} 的变化…",
        )
        .replace(
            "{app}",
            if target_app.trim().is_empty() {
                "app"
            } else {
                &target_app
            },
        ),
        InteractionPhase::WaitingUser => tr(
            lang,
            "Waiting for you…",
            "در انتظار شما…",
            "بانتظارك…",
            "正在等待你…",
        )
        .to_owned(),
        InteractionPhase::Paused => tr(
            lang,
            "Paused — press Continue",
            "متوقف شد — ادامه را بزن",
            "متوقف — اضغط متابعة",
            "已暂停 — 按继续",
        )
        .to_owned(),
        InteractionPhase::NeedsConfirmation => tr(
            lang,
            "Needs input — press Continue",
            "نیاز به ورودی — ادامه را بزن",
            "يحتاج إدخالًا — اضغط متابعة",
            "需要输入 — 按继续",
        )
        .to_owned(),
        _ => return None,
    };
    let mut meta = format!(
        "{} · {}",
        tr(
            lang,
            "active {n}s",
            "فعال {n} ثانیه",
            "نشط {n} ث",
            "活跃 {n} 秒",
        )
        .replace("{n}", &active_s.to_string()),
        tr(
            lang,
            "waiting {n}s · no planner call",
            "انتظار {n} ثانیه · بدون فراخوانی پلنر",
            "انتظار {n} ث · بدون استدعاء المخطط",
            "等待 {n} 秒 · 未调用规划器",
        )
        .replace("{n}", &waiting_s.to_string()),
    );
    if !wait_reason.is_empty()
        && !matches!(
            card.phase,
            InteractionPhase::WaitingExternal | InteractionPhase::WaitingUser
        )
    {
        meta.push_str(" · ");
        meta.push_str(&wait_reason);
    }
    if let Some(wake) = &card.last_wake {
        meta.push_str(" · ");
        meta.push_str(
            &tr(
                lang,
                "woke: {reason}",
                "بیدار شد: {reason}",
                "استيقظ: {reason}",
                "已唤醒：{reason}",
            )
            .replace("{reason}", &sidecars::truncate(&wake.reason.label(), 48)),
        );
    }
    if let Some(change) = card.last_change
        && change.is_external()
    {
        meta.push_str(" · ");
        meta.push_str(tr(
            lang,
            "external change seen; re-reading",
            "تغییر بیرونی دیده شد؛ خواندن دوباره",
            "تغییر خارجي مرئي؛ إعادة القراءة",
            "检测到外部变化；重新读取",
        ));
    }
    let _ = ControlOwner::Assistant;
    Some((phase_text, meta))
}

fn status_and_meta(
    handles: &Handles,
    outcome: Outcome,
    outcome_at: Option<Instant>,
    task_started: Option<Instant>,
    step_k: usize,
    lang: Lang,
    now: Instant,
) -> (String, String, bool) {
    let status = match outcome {
        Outcome::Working => {
            if let Some((session_status, _)) = session_status_meta(handles, lang) {
                session_status
            } else {
                let raw = handles.progress.read().clone();
                host::normalize_status(raw.as_deref(), copy_working(lang))
            }
        }
        Outcome::Done => copy_done(lang).to_owned(),
        Outcome::Stopped => copy_stopped(lang).to_owned(),
        Outcome::Failed => copy_stopped_error(lang).to_owned(),
        Outcome::None => String::new(),
    };
    let started = task_started.unwrap_or(now);
    let meta = match outcome {
        Outcome::Working => {
            let session = session_status_meta(handles, lang);
            if let Some((_, session_meta)) = session {
                session_meta
            } else {
                let secs = secs_since(started, now);
                let base = if secs < 3 {
                    String::new()
                } else if secs >= 10 && step_k >= 1 {
                    copy_step_meta(step_k, secs, lang)
                } else {
                    format_clock(secs)
                };
                if handles.interaction_card.read().is_some() {
                    let active_s = handles
                        .interaction_card
                        .read()
                        .as_ref()
                        .map(|card| card.active_elapsed_ms / 1000)
                        .unwrap_or(0);
                    let active_label = tr(
                        lang,
                        "active {n}s",
                        "فعال {n} ثانیه",
                        "نشط {n} ث",
                        "活跃 {n} 秒",
                    )
                    .replace("{n}", &active_s.to_string());
                    let steer_hint = tr(
                        lang,
                        "send a message to steer",
                        "پیام بده تا هدایت شود",
                        "أرسل رسالة للتوجيه",
                        "发送消息以引导",
                    );
                    if base.is_empty() {
                        format!("{active_label} · {steer_hint}")
                    } else {
                        format!("{base} · {active_label} · {steer_hint}")
                    }
                } else {
                    base
                }
            }
        }
        Outcome::Done => {
            let secs = secs_since(started, outcome_at.unwrap_or(now));
            if step_k >= 1 {
                copy_step_meta(step_k, secs, lang)
            } else {
                format_clock(secs)
            }
        }
        _ => String::new(),
    };
    let working = outcome == Outcome::Working;
    (status, meta, working)
}
// --- Main UI -------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct CardPlacement {
    card: HRect,
    anchor: HRect,
    opened: Instant,
    overlay: Overlay,
}

fn puck_mark_view(
    outcome: Outcome,
    outcome_at: Option<Instant>,
    needle: Needle,
    step_k: usize,
    now: Instant,
    reduced: bool,
) -> mark::MarkView {
    match outcome {
        Outcome::Done => {
            let at = outcome_at.unwrap_or(now);
            let p = if reduced {
                1.0
            } else {
                motion::progress(elapsed_at(at, now), motion::D_SNAP_MS)
            };
            mark::MarkView {
                size: host::PUCK_SIZE,
                angle: needle_angle(needle, now, reduced),
                ring_alpha: 1.0,
                success: if reduced { 1.0 } else { eased(p) },
                pulse: if reduced {
                    1.0
                } else {
                    motion::success_pulse(p)
                },
                ticks: Some(step_k.min(mark::TICK_COUNT)),
            }
        }
        Outcome::Failed => mark::MarkView {
            size: host::PUCK_SIZE,
            angle: needle_angle(needle, now, reduced),
            ring_alpha: mark::FAILED_RING_ALPHA,
            success: 0.0,
            pulse: 1.0,
            ticks: Some(step_k.min(mark::TICK_COUNT)),
        },
        _ => mark::MarkView {
            size: host::PUCK_SIZE,
            angle: needle_angle(needle, now, reduced),
            ring_alpha: 1.0,
            success: 0.0,
            pulse: 1.0,
            ticks: Some(step_k.min(mark::TICK_COUNT)),
        },
    }
}

fn app() -> impl IntoElement {
    use_init_theme(light_theme);

    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    // The floating host always uses ink tokens, never the Settings theme.
    let p = palette(alterc_core::ThemeMode::Dark);
    let lang = resolve(config.language);
    let rtl = is_rtl(lang);
    let root_font = ui_font(lang);
    let main_window_id = Platform::window_id();
    let handles = Handles {
        command: use_state(String::new),
        entries: use_state(Vec::<LogEntry>::new),
        phase: use_state(|| HostPhase::Dock),
        overlay: use_state(|| Overlay::None),
        closing: use_state(|| None::<Instant>),
        outcome: use_state(|| Outcome::None),
        outcome_at: use_state(|| None::<Instant>),
        task_started: use_state(|| None::<Instant>),
        step_k: use_state(|| 0usize),
        needle: use_state(|| Needle::Orbit {
            origin: Instant::now(),
        }),
        progress: use_state(|| None::<String>),
        running: use_state(|| false),
        cancel: use_state(|| Arc::new(AtomicBool::new(false))),
        notice: use_state(|| None::<Notice>),
        notice_action: use_state(|| None::<(String, NoticeAction)>),
        pending_confirmation: use_state(|| None::<PendingConfirmation>),
        context: use_state(|| None::<String>),
        recording: use_state(|| false),
        transcribing: use_state(|| false),
        picking: use_state(|| false),
        mic_busy: use_state(|| false),
        rec_started: use_state(|| None::<Instant>),
        vu: use_state(VuState::default),
        hover_due: use_state(|| None::<Instant>),
        hold_due: use_state(|| None::<Instant>),
        peek_close_due: use_state(|| None::<Instant>),
        hold_opened: use_state(|| false),
        final_peek_ready: use_state(|| false),
        dock_anchor: use_state(|| None::<(f32, f32)>),
        dock_rect: use_state(|| {
            host::dock_rect(cursor_screen(), host::DOCK_W_IDLE, host::DOCK_H_SINGLE)
        }),
        dock_screen: use_state(cursor_screen),
        puck_screen: use_state(|| None::<Screen>),
        dims: use_state(|| None::<DimsAnim>),
        last_target: use_state(|| None::<(f32, f32)>),
        kick: use_state(|| Arc::new(tokio::sync::Notify::new())),
        appeared: use_state(Instant::now),
        menu_index: use_state(|| 0usize),
        conversation: use_state(Vec::<ConversationTurn>::new),
        steer: use_state(|| Arc::new(Mutex::new(Vec::<String>::new()))),
        auto_send: use_state(|| false),
        run_control: use_state(|| None::<Arc<agent::RunControl>>),
        interaction_card: use_state(|| None::<alterc_core::StateCard>),
    };
    // First-run onboarding is launched once at startup; bench/test modes skip it.
    let _ = use_hook({
        let startup_config = config.clone();
        move || onboarding::maybe_open_onboarding(main_window_id, &startup_config)
    });
    // Hotkey presses summon and focus the host with source=hotkey envelope.
    use_hook({
        let h = handles;
        move || {
            spawn(async move {
                loop {
                    hotkey::hotkey_notify().notified().await;
                    let cfg = config_store::snapshot();
                    let lang = resolve(cfg.language);
                    let _envelope = hotkey::note_hotkey_summon(&cfg, lang);
                    let mut hh = h;
                    hh.overlay.set(Overlay::None);
                    kick(hh);
                    Platform::get().with_window(main_window_id, |window| {
                        native::reveal_app();
                        native::configure_overlay_window(window);
                        window.set_minimized(false);
                        window.set_visible(true);
                        window.focus_window();
                    });
                }
            });
        }
    });
    // Welcome notice after onboarding Done.
    use_hook({
        let h = handles;
        move || {
            spawn(async move {
                loop {
                    onboarding::welcome_notify().notified().await;
                    let cfg = config_store::snapshot();
                    let lang = resolve(cfg.language);
                    let msg = onboarding::welcome_message(&cfg, lang);
                    let mut hh = h;
                    hh.notice.set(Some(Notice {
                        ok: true,
                        text: msg,
                    }));
                    hh.notice_action.set(None);
                    kick(hh);
                }
            });
        }
    });
    // Settings → History "Run again" queues a fresh task with the same prompt.
    use_hook({
        let h = handles;
        move || {
            spawn(async move {
                loop {
                    run_notify().notified().await;
                    loop {
                        let resume = resume_requests()
                            .lock()
                            .ok()
                            .and_then(|mut q| q.drain(..).next());
                        if let Some((id, prompt)) = resume {
                            let cfg = config_store::snapshot();
                            let l = resolve(cfg.language);
                            let mut hh = h;
                            if let Some(task) = config_store::find_task_session(&id)
                                && task.state.can_resume()
                            {
                                let wait_label = task
                                    .interaction
                                    .wait
                                    .as_ref()
                                    .map(|wait| wait.reason.clone())
                                    .or_else(|| {
                                        task.wait
                                            .as_ref()
                                            .map(|wait| format!("{:?}", wait.condition))
                                    })
                                    .unwrap_or_default();
                                let wake_label = task
                                    .interaction
                                    .last_wake
                                    .as_ref()
                                    .map(|wake| wake.reason.label())
                                    .unwrap_or_default();
                                let note = format!(
                                    "[Resumed paused session {id}: state={} wait={wait_label} last_wake={wake_label} active_ms={}; take a fresh state card first, verify unresolved side effects, and do not replay completed actions]",
                                    task.state.label(),
                                    task.interaction.active_elapsed_ms()
                                );
                                if let Ok(mut queue) = hh.steer.read().lock() {
                                    queue.push(note);
                                }
                                if let Ok(mut slot) = pending_resume_state().lock() {
                                    *slot = Some(task.interaction.clone());
                                }
                                submit_prompt(task.prompt, hh, cfg, l);
                            } else {
                                submit_prompt(prompt, hh, cfg, l);
                            }
                            continue;
                        }
                        let next = run_requests()
                            .lock()
                            .ok()
                            .and_then(|mut q| q.drain(..).next());
                        let Some(prompt) = next else {
                            break;
                        };
                        let cfg = config_store::snapshot();
                        let l = resolve(cfg.language);
                        let mut hh = h;
                        submit_prompt(prompt, hh, cfg, l);
                    }
                }
            });
        }
    });
    // A fresh voice command is submitted automatically once the transcript is
    // placed in an empty composer; text already in the composer stays an edit.
    let auto_send_now = *handles.auto_send.read();
    use_side_effect_with_deps(&auto_send_now, move |send| {
        if *send {
            let mut h = handles;
            h.auto_send.set(false);
            let raw = h.command.read().clone();
            if !raw.trim().is_empty() {
                let cfg = config_store::snapshot();
                let l = resolve(cfg.language);
                submit_prompt(raw, h, cfg, l);
            }
        }
    });
    let press = use_hook(|| Arc::new(Mutex::new(PressState::default())));
    let frame = use_state(|| 0u64);
    // Reading the tick is what makes every animation frame repaint.
    let _frame_tick = *frame.read();
    let mut placeholder_idx = use_state(|| 0usize);

    // One animation controller. It waits on the kick notify when idle and
    // sleeps only while an animation, the VU/timer or a live meta clock runs.
    use_hook({
        let h = handles;
        let notify = (*handles.kick.read()).clone();
        let mut frame_state = frame;
        move || {
            spawn(async move {
                loop {
                    loop {
                        let now = Instant::now();
                        advance(h, now);
                        let now = Instant::now();
                        if !ticker_active(&h, now) {
                            break;
                        }
                        let reduced = reduce_motion();
                        let dims_active = (*h.dims.read())
                            .map(|a| elapsed_at(a.start, now) < motion::D_LINE_MS)
                            .unwrap_or(false);
                        let rec_only = *h.recording.read()
                            && matches!(*h.phase.read(), HostPhase::Dock)
                            && !dims_active;
                        let clock_only = working_meta_only(&h, now, reduced, dims_active);
                        let interval = if clock_only {
                            250
                        } else if rec_only {
                            motion::VU_INTERVAL_MS
                        } else {
                            16
                        };
                        tokio::time::sleep(Duration::from_millis(interval)).await;
                        let n = *frame_state.read();
                        frame_state.set(n.wrapping_add(1));
                    }
                    notify.notified().await;
                }
            });
        }
    });

    // Prompt rotation: one 4200 ms sleep, instant swap, only when the app is
    // focused, the composer is empty and the host is idle in the dock.
    use_hook({
        let ph = handles;
        let mut idx = placeholder_idx;
        move || {
            spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(motion::PROMPT_ROTATE_MS)).await;
                    if !app_is_active() {
                        continue;
                    }
                    let idle = matches!(*ph.phase.read(), HostPhase::Dock)
                        && *ph.outcome.read() == Outcome::None
                        && ph.command.read().trim().is_empty()
                        && matches!(*ph.overlay.read(), Overlay::None)
                        && !*ph.recording.read()
                        && !*ph.transcribing.read()
                        && !*ph.picking.read()
                        && !*ph.running.read();
                    if idle {
                        let next = idx.read().wrapping_add(1);
                        idx.set(next);
                    }
                }
            });
        }
    });

    let ph_sequence = placeholder_sequence(config.language);
    let ph_count = ph_sequence.len().max(1);
    let ph_phrase = ph_sequence
        .get((*placeholder_idx.read()) % ph_count)
        .copied()
        .unwrap_or("Ask a question…");

    let now = Instant::now();
    let reduced = reduce_motion();
    let text_now = handles.command.read().clone();
    let phase = *handles.phase.read();
    let overlay = *handles.overlay.read();
    let closing = *handles.closing.read();
    let outcome = *handles.outcome.read();
    let outcome_at = *handles.outcome_at.read();
    let task_started = *handles.task_started.read();
    let step_k = *handles.step_k.read();
    let needle = *handles.needle.read();
    let progress_now = handles.progress.read().clone();
    let recording = *handles.recording.read();
    let transcribing = *handles.transcribing.read();
    let picking = *handles.picking.read();
    let notice_now = handles.notice.read().clone();
    let context_now = handles.context.read().clone();
    let vu = handles.vu.read().clone();
    let entries_now = handles.entries.read().clone();
    let anchor = *handles.dock_anchor.read();
    let dock_screen = *handles.dock_screen.read();
    let puck_screen = handles.puck_screen.read().unwrap_or(dock_screen);
    let appeared = *handles.appeared.read();
    let rec_started = *handles.rec_started.read();
    let final_peek_ready = *handles.final_peek_ready.read();
    let report = report_text(&entries_now);

    let fixed_listening = recording || transcribing;
    let typing = !text_now.trim().is_empty();
    let target_w = if phase == HostPhase::Dock && typing && !fixed_listening {
        host::DOCK_W_ACTIVE
    } else {
        host::DOCK_W_IDLE
    };
    let line_h = line_height_for_text(&text_now, lang);
    let raw_lines = if text_now.is_empty() {
        1
    } else {
        host::composer_line_count(&text_now, target_w)
    };
    let effective_rows = if phase == HostPhase::Dock && !fixed_listening {
        (context_now.is_some() as usize) + (notice_now.is_some() as usize)
    } else {
        0
    };
    let target_h = if fixed_listening {
        host::DOCK_H_SINGLE
    } else {
        host::dock_height(raw_lines, line_h, effective_rows)
    };

    // Width/height tween (D_LINE 180 ms), once per target change.
    {
        let mut dims = handles.dims;
        let mut last = handles.last_target;
        let kick_state = handles.kick;
        use_side_effect_with_deps(&(target_w, target_h), move |(tw, th)| {
            let (tw, th) = (*tw, *th);
            let prev = *last.read();
            if prev == Some((tw, th)) {
                return;
            }
            let now = Instant::now();
            if prev.is_none() {
                last.set(Some((tw, th)));
                dims.set(None);
                return;
            }
            let from = if let Some(anim) = *dims.read() {
                let prog = motion::progress(elapsed_at(anim.start, now), motion::D_LINE_MS);
                (
                    motion::lerp(anim.from_w, anim.to_w, prog),
                    motion::lerp(anim.from_h, anim.to_h, prog),
                )
            } else {
                prev.unwrap_or((tw, th))
            };
            last.set(Some((tw, th)));
            if reduce_motion() {
                dims.set(None);
            } else {
                dims.set(Some(DimsAnim {
                    from_w: from.0,
                    to_w: tw,
                    from_h: from.1,
                    to_h: th,
                    start: now,
                }));
            }
            kick_state.read().notify_one();
        });
    }

    let (dock_w, dock_h) = current_dims(&handles, now);
    let dock = if let Some((cx, ty)) = anchor {
        let min_x = dock_screen.x;
        let max_x = (dock_screen.right() - dock_w).max(min_x);
        let x = (cx - dock_w / 2.0).clamp(min_x, max_x);
        HRect::new(x, ty, dock_w, dock_h)
    } else {
        host::dock_rect(dock_screen, dock_w, dock_h)
    };
    {
        let mut last_dock = handles.dock_rect;
        use_side_effect_with_deps(&dock, move |d| {
            let changed = *last_dock.read() != *d;
            if changed {
                last_dock.set(*d);
            }
        });
    }

    // --- Geometry for this frame ------------------------------------------------
    let mut win = dock;
    let mut card_placement: Option<CardPlacement> = None;
    let mut menu_rect: Option<HRect> = None;
    let mut puck_draw: Option<(HRect, mark::MarkView, f32)> = None;
    let mut collapse_draw: Option<(HRect, HRect, f32)> = None;
    let mut expanding_draw: Option<(HRect, HRect, f32)> = None;

    match phase {
        HostPhase::Dock => {
            let screen_for_dock =
                screen_at(dock.center_x(), dock.center_y()).unwrap_or(dock_screen);
            match overlay {
                Overlay::Menu => {
                    let items = [
                        copy_capture_text(lang),
                        copy_settings(lang),
                        copy_menu_tooltip(lang),
                    ];
                    let mw = host::menu_width(&items);
                    let (w2, m) = host::menu_layout(dock, screen_for_dock, rtl, mw);
                    win = w2;
                    menu_rect = Some(m);
                }
                Overlay::Report { opened, .. } => {
                    let rep = report.clone().unwrap_or_default();
                    let ch = host::report_card_height(&rep);
                    let (w2, c) = host::dock_panel_layout(dock, screen_for_dock, host::CARD_W, ch);
                    win = w2;
                    card_placement = Some(CardPlacement {
                        card: c,
                        anchor: dock,
                        opened,
                        overlay,
                    });
                }
                _ => {}
            }
        }
        HostPhase::Collapsing {
            start,
            dock: stored,
            from,
            ..
        } => {
            win = stored;
            let prog = motion::progress(elapsed_at(start, now), motion::D_COLLAPSE_MS);
            collapse_draw = Some((stored, from, prog));
        }
        HostPhase::Expanding {
            start,
            tile,
            dock: target_dock,
        } => {
            win = target_dock;
            let prog = motion::progress(elapsed_at(start, now), motion::D_COLLAPSE_MS);
            expanding_draw = Some((tile, target_dock, prog));
        }
        HostPhase::Flying {
            start,
            from,
            target,
            ..
        } => {
            let elapsed = elapsed_at(start, now);
            let (x, y) = motion::spring_flight(
                (from.x as f64, from.y as f64),
                (target.x as f64, target.y as f64),
                elapsed,
                reduced,
            );
            let r = HRect::new(x as f32, y as f32, host::PUCK_SIZE, host::PUCK_SIZE);
            let view = puck_mark_view(outcome, outcome_at, needle, step_k, now, reduced);
            let opacity = if reduced {
                eased(motion::progress(elapsed, motion::D_MICRO_MS))
            } else {
                1.0
            };
            win = r;
            puck_draw = Some((r, view, opacity));
        }
        HostPhase::Puck => {
            let (scr, puck) = puck_rect_for(&config, puck_screen);
            win = puck;
            let view = puck_mark_view(outcome, outcome_at, needle, step_k, now, reduced);
            puck_draw = Some((puck, view, 1.0));
            let (status, _, _) = status_and_meta(
                &handles,
                outcome,
                outcome_at,
                task_started,
                step_k,
                lang,
                now,
            );
            match overlay {
                Overlay::Peek { opened } => {
                    let two = host::peek_two_lines(&status);
                    let ch = host::peek_card_height(two);
                    let (w2, c) = host::peek_layout(puck, scr, ch);
                    win = w2;
                    card_placement = Some(CardPlacement {
                        card: c,
                        anchor: puck,
                        opened,
                        overlay,
                    });
                }
                Overlay::Live { opened } => {
                    let two = host::live_two_lines(&status);
                    let ch = host::live_card_height(two);
                    let (w2, c) = host::panel_layout(puck, scr, host::CARD_W, ch);
                    win = w2;
                    card_placement = Some(CardPlacement {
                        card: c,
                        anchor: puck,
                        opened,
                        overlay,
                    });
                }
                Overlay::Report { opened, .. } => {
                    let rep = report.clone().unwrap_or_default();
                    let ch = host::report_card_height(&rep);
                    let (w2, c) = host::panel_layout(puck, scr, host::CARD_W, ch);
                    win = w2;
                    card_placement = Some(CardPlacement {
                        card: c,
                        anchor: puck,
                        opened,
                        overlay,
                    });
                }
                _ => {}
            }
        }
    }

    // One side effect drives the actual OS window rectangle (logical pixels).
    use_side_effect_with_deps(&(win.x, win.y, win.w, win.h), move |(x, y, w, h)| {
        apply_window_rect(HRect::new(*x, *y, *w, *h));
    });
    // The window-handle callback runs before macOS finishes ordering the
    // window and is occasionally ignored at launch, leaving the dock at the
    // OS default bottom-left position. Re-apply the initial dock rectangle
    // once after the window exists.
    let startup_rect = win;
    use_hook(move || {
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(140)).await;
            Platform::get().with_window(Platform::window_id(), |window| {
                native::configure_overlay_window(window);
            });
            apply_window_rect(startup_rect);
        });
    });

    // --- Interaction callbacks --------------------------------------------------
    let outside_handles = handles;
    let outside_mark = host::dock_mark_rect(dock, rtl);
    let outside_menu = menu_rect;
    let root_pointer_down = move |e: Event<PointerEventData>| {
        if !matches!(*outside_handles.overlay.read(), Overlay::Menu) {
            return;
        }
        let g = e.global_location();
        // Pointer global_location is window-local logical pixels; menu/mark
        // rects are in monitor-global logical pixels.
        let (x, y) = (g.x as f32 + win.x, g.y as f32 + win.y);
        if outside_menu.map(|m| m.contains(x, y)).unwrap_or(false) || outside_mark.contains(x, y) {
            return;
        }
        let mut h = outside_handles;
        h.overlay.set(Overlay::None);
        kick(h);
    };

    let mut key_handles = handles;
    let key_press = press.clone();
    let key_config = config.clone();
    let root_key_down = move |e: Event<KeyboardEventData>| {
        if matches!(*key_handles.overlay.read(), Overlay::Menu) {
            match e.key {
                Key::Named(NamedKey::ArrowDown) => {
                    let next = (*key_handles.menu_index.read() + 1) % 2;
                    key_handles.menu_index.set(next);
                    kick(key_handles);
                    return;
                }
                Key::Named(NamedKey::ArrowUp) => {
                    let current = *key_handles.menu_index.read();
                    let next = (current + 1) % 2;
                    key_handles.menu_index.set(next);
                    kick(key_handles);
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    let index = *key_handles.menu_index.read();
                    let mut h = key_handles;
                    h.menu_index.set(0);
                    h.overlay.set(Overlay::None);
                    kick(h);
                    if index == 0 {
                        if !*h.picking.read() && !*h.running.read() {
                            start_pointer_pick(h, lang);
                        }
                    } else {
                        settings::open_settings_window(main_window_id, key_config.clone());
                    }
                    return;
                }
                Key::Named(NamedKey::Escape) => {
                    handle_escape(key_handles, &key_press);
                    return;
                }
                _ => {}
            }
        }
        if matches!(e.key, Key::Named(NamedKey::Escape)) {
            handle_escape(key_handles, &key_press);
        }
    };

    // 4 px threshold between a mark/puck click and an OS window drag.
    let move_handles = handles;
    let move_press = press.clone();
    let root_global_move = move |e: Event<PointerEventData>| {
        let g = e.global_location();
        let (x, y) = (g.x as f32, g.y as f32);
        let mut start_mark = false;
        let mut start_puck = false;
        {
            let mut st = move_press.lock().unwrap();
            if st.dragging {
                return;
            }
            if let Some((sx, sy)) = st.mark_down {
                if (x - sx).hypot(y - sy) > 4.0 {
                    let phase = *move_handles.phase.read();
                    let overlay = *move_handles.overlay.read();
                    let busy = *move_handles.recording.read()
                        || *move_handles.transcribing.read()
                        || *move_handles.picking.read();
                    if matches!(phase, HostPhase::Dock) && matches!(overlay, Overlay::None) && !busy
                    {
                        st.mark_down = None;
                        st.dragging = true;
                        start_mark = true;
                    } else {
                        st.mark_down = None;
                    }
                }
            } else if let Some((sx, sy)) = st.puck_down {
                if (x - sx).hypot(y - sy) > 4.0 {
                    let phase = *move_handles.phase.read();
                    let overlay = *move_handles.overlay.read();
                    if matches!(phase, HostPhase::Puck)
                        && matches!(overlay, Overlay::None)
                        && move_handles.closing.read().is_none()
                    {
                        st.puck_down = None;
                        st.dragging = true;
                        start_puck = true;
                    } else {
                        st.puck_down = None;
                    }
                }
            }
        }
        if start_mark {
            let mut h = move_handles;
            let pr = move_press.clone();
            Platform::get().with_window(Platform::window_id(), move |window| {
                let _ = window.drag_window();
                let scale = window.scale_factor() as f32;
                if let Ok(pos) = window.outer_position() {
                    let lx = pos.x as f32 / scale.max(0.001);
                    let ly = pos.y as f32 / scale.max(0.001);
                    let ww = window.inner_size().width as f32 / scale.max(0.001);
                    h.dock_anchor.set(Some((lx + ww / 2.0, ly)));
                }
                pr.lock().unwrap().dragging = false;
                h.hover_due.set(None);
                h.hold_due.set(None);
                kick(h);
            });
        }
        if start_puck {
            let mut h = move_handles;
            let pr = move_press.clone();
            Platform::get().with_window(Platform::window_id(), move |window| {
                let _ = window.drag_window();
                if let Ok(pos) = window.outer_position() {
                    config_store::set_mini_position(Some(MiniPosition { x: pos.x, y: pos.y }));
                }
                {
                    let mut st = pr.lock().unwrap();
                    st.dragging = false;
                    st.puck_down = None;
                }
                h.hover_due.set(None);
                h.hold_due.set(None);
                h.peek_close_due.set(None);
                h.hold_opened.set(false);
                if matches!(*h.overlay.read(), Overlay::Peek { .. }) {
                    h.overlay.set(Overlay::None);
                }
                kick(h);
            });
        }
    };

    let up_handles = handles;
    let up_press = press.clone();
    let root_global_up = move |_: Event<PointerEventData>| {
        let now = Instant::now();
        let (mark_down, puck_down, dragging) = {
            let mut st = up_press.lock().unwrap();
            (st.mark_down.take(), st.puck_down.take(), st.dragging)
        };
        if dragging {
            return;
        }
        let mut h = up_handles;
        if mark_down.is_some() {
            let phase = *h.phase.read();
            let busy = *h.recording.read() || *h.transcribing.read() || *h.picking.read();
            if matches!(phase, HostPhase::Dock) && !busy {
                let ov = *h.overlay.read();
                match ov {
                    Overlay::Menu => h.overlay.set(Overlay::None),
                    Overlay::None => {
                        h.menu_index.set(0);
                        h.overlay.set(Overlay::Menu);
                    }
                    _ => {}
                }
                kick(h);
            }
            return;
        }
        if puck_down.is_some() {
            h.hold_due.set(None);
            h.hover_due.set(None);
            let ov = *h.overlay.read();
            if *h.hold_opened.read() {
                h.hold_opened.set(false);
                if matches!(ov, Overlay::Peek { .. }) {
                    h.peek_close_due
                        .set(Some(now + Duration::from_millis(motion::PEEK_CLOSE_MS)));
                }
                kick(h);
                return;
            }
            if !matches!(*h.phase.read(), HostPhase::Puck) || h.closing.read().is_some() {
                kick(h);
                return;
            }
            match ov {
                Overlay::Report { .. } => {
                    if matches!(
                        *h.outcome.read(),
                        Outcome::Done | Outcome::Stopped | Outcome::Failed
                    ) {
                        let double = {
                            let st = up_press.lock().unwrap();
                            matches!(st.last_puck_click, Some(t) if now.saturating_duration_since(t).as_millis() < 450)
                        };
                        if double {
                            return_to_dock(h, now);
                        }
                    }
                }
                Overlay::None | Overlay::Peek { .. } => {
                    if matches!(
                        *h.outcome.read(),
                        Outcome::Done | Outcome::Stopped | Outcome::Failed
                    ) {
                        up_press.lock().unwrap().last_puck_click = Some(now);
                    }
                    activate_puck(h);
                }
                _ => {
                    kick(h);
                }
            }
        }
    };

    // --- Root ------------------------------------------------------------------
    let mut root = rect()
        .width(Size::fill())
        .height(Size::fill())
        .background(Color::TRANSPARENT)
        .font_family(root_font)
        .font_size(13.)
        .color(alpha(p.bone, 255))
        .content(Content::Flex)
        .overflow(Overflow::Clip)
        .on_global_pointer_down(root_pointer_down)
        .on_global_pointer_move(root_global_move)
        .on_global_pointer_up(root_global_up)
        .on_global_key_down(root_key_down);

    let appear_p = if reduced {
        1.0
    } else {
        eased(motion::progress(
            elapsed_at(appeared, now),
            motion::D_MICRO_MS,
        ))
    };
    let appear_scale = if reduced {
        1.0
    } else {
        motion::lerp(0.98, 1.0, appear_p)
    };

    // Dock (normal, recording or transcribing).
    if phase == HostPhase::Dock {
        let mode = if recording {
            DockMode::Recording
        } else if transcribing {
            DockMode::Transcribing
        } else {
            DockMode::Normal
        };
        let gap = DockGeometry::new(win, dock, &text_now, lang, effective_rows, mode);
        let rec_elapsed = rec_started.map(|s| ms_since(s, now)).unwrap_or(0);
        let card = build_dock_card(
            handles,
            press.clone(),
            config.clone(),
            lang,
            p,
            win,
            dock,
            gap,
            mode,
            now,
            if mode == DockMode::Normal {
                appear_p
            } else {
                1.0
            },
            if mode == DockMode::Normal {
                appear_scale
            } else {
                1.0
            },
            ph_phrase,
            &text_now,
            &vu,
            rec_elapsed,
            true,
        );
        root = root.child(card);
    }

    // Collapsing: content fades/scales into the mark while the ink card shrinks
    // to the 48 px tile. The window itself stays the dock rect for 180 ms.
    if let Some((stored, from, prog)) = collapse_draw {
        let eased_t = eased(prog);
        let gap = DockGeometry::new(win, stored, &text_now, lang, 0, DockMode::Normal);
        let fading = build_dock_card(
            handles,
            press.clone(),
            config.clone(),
            lang,
            p,
            win,
            stored,
            gap,
            DockMode::Normal,
            now,
            (1.0 - eased_t) * appear_p,
            motion::lerp(1.0, 0.92, eased_t),
            ph_phrase,
            &text_now,
            &vu,
            0,
            false,
        );
        root = root.child(fading);
        root = root.child(dock_mark_collapse(
            handles, lang, p, win, stored, from, prog, now,
        ));
    }

    if let Some((tile, target_dock, prog)) = expanding_draw {
        // Reverse morph: the puck tile grows into the dock card while the
        // composer fades/scales in, matching the collapse + flight motion.
        root = root.child(dock_mark_collapse(
            handles,
            lang,
            p,
            win,
            target_dock,
            tile,
            1.0 - prog,
            now,
        ));
        let eased_p = eased(prog);
        let gap = DockGeometry::new(win, target_dock, &text_now, lang, 0, DockMode::Normal);
        let card = build_dock_card(
            handles,
            press.clone(),
            config.clone(),
            lang,
            p,
            win,
            target_dock,
            gap,
            DockMode::Normal,
            now,
            eased_p,
            motion::lerp(0.96, 1.0, eased_p),
            ph_phrase,
            "",
            &vu,
            0,
            true,
        );
        root = root.child(card);
    }

    // Puck tile (flying or settled).
    if let Some((r, view, opacity)) = puck_draw {
        let tile = build_puck(handles, press.clone(), win, r, view, opacity);
        root = root.child(tile);
    }

    // Menu.
    if let Some(m) = menu_rect {
        let menu = build_menu(m, win, handles, &config, lang, p, main_window_id, picking);
        root = root.child(menu);
    }

    // Peek / live panel / report card (with bloom from the anchor).
    if let Some(pl) = card_placement {
        match pl.overlay {
            Overlay::Peek { .. } => {
                let (status, meta, working) = status_and_meta(
                    &handles,
                    outcome,
                    outcome_at,
                    task_started,
                    step_k,
                    lang,
                    now,
                );
                let fade = eased(motion::progress(
                    elapsed_at(pl.opened, now),
                    motion::D_MICRO_MS,
                ));
                let inner = build_peek_inner(
                    pl.card, pl.card, 1.0, handles, lang, p, &status, &meta, working,
                );
                let enter_handles = handles;
                let enter = move |_: Event<PointerEventData>| {
                    let mut h = enter_handles;
                    h.peek_close_due.set(None);
                    h.hover_due.set(None);
                    kick(h);
                };
                let leave_handles = handles;
                let leave = move |_: Event<PointerEventData>| {
                    let mut h = leave_handles;
                    let phase = *h.phase.read();
                    if matches!(phase, HostPhase::Puck)
                        && matches!(*h.overlay.read(), Overlay::Peek { .. })
                        && h.peek_close_due.read().is_none()
                    {
                        h.peek_close_due.set(Some(
                            Instant::now() + Duration::from_millis(motion::PEEK_CLOSE_MS),
                        ));
                    }
                    kick(h);
                };
                let outer = at(pl.card, win.x, win.y)
                    .background(alpha(p.ink, 255))
                    .corner_radius(CornerRadius::new_all(16.))
                    .overflow(Overflow::Clip)
                    .opacity(fade.clamp(0.0, 1.0))
                    .on_pointer_over(enter)
                    .on_pointer_out(leave)
                    .child(inner);
                root = root.child(outer);
            }
            Overlay::Live { .. } | Overlay::Report { .. } => {
                let open_p = if reduced {
                    eased(motion::progress(
                        elapsed_at(pl.opened, now),
                        motion::D_MICRO_MS,
                    ))
                } else {
                    eased(motion::progress(
                        elapsed_at(pl.opened, now),
                        motion::D_BLOOM_MS,
                    ))
                };
                let close_p = closing
                    .map(|st| eased(motion::progress(elapsed_at(st, now), motion::D_CLOSE_MS)))
                    .unwrap_or(0.0);
                let t = (if reduced { 1.0 } else { open_p }) * (1.0 - close_p);
                let visual = lerp_rect(pl.anchor, pl.card, t.clamp(0.0, 1.0));
                let anchor_radius = if pl.anchor.w <= 60.0 {
                    host::PUCK_RADIUS
                } else {
                    host::CARD_RADIUS
                };
                let radius = motion::lerp(anchor_radius, host::CARD_RADIUS, t.clamp(0.0, 1.0));
                let content_opacity = open_p * (1.0 - close_p);
                let inner = if matches!(pl.overlay, Overlay::Live { .. }) {
                    let (status, meta, _) = status_and_meta(
                        &handles,
                        outcome,
                        outcome_at,
                        task_started,
                        step_k,
                        lang,
                        now,
                    );
                    build_live_inner(
                        pl.card,
                        visual,
                        content_opacity,
                        handles,
                        lang,
                        p,
                        &status,
                        &meta,
                        needle,
                        reduced,
                    )
                } else {
                    let rep = report.clone().unwrap_or_default();
                    build_report_inner(pl.card, visual, content_opacity, handles, lang, p, &rep)
                };
                let outer = at(visual, win.x, win.y)
                    .background(alpha(p.ink, 255))
                    .corner_radius(CornerRadius::new_all(radius))
                    .overflow(Overflow::Clip)
                    .child(inner);
                root = root.child(outer);
            }
            _ => {}
        }
    }

    // Keep these values live for the state machine's time-based decisions.
    let _ = (progress_now, final_peek_ready, task_started);

    root
}

fn app_is_active() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSApplication;
        use objc2_foundation::MainThreadMarker;
        if let Some(mtm) = MainThreadMarker::new() {
            return NSApplication::sharedApplication(mtm).isActive();
        }
    }
    false
}

/// True when the only reason to keep the controller awake is the live m:ss
/// clock in peek/live (4 Hz), not a visual animation.
fn working_meta_only(handles: &Handles, now: Instant, reduced: bool, dims_active: bool) -> bool {
    if *handles.outcome.read() != Outcome::Working
        || !matches!(
            *handles.overlay.read(),
            Overlay::Peek { .. } | Overlay::Live { .. }
        )
    {
        return false;
    }
    if !matches!(*handles.phase.read(), HostPhase::Puck) {
        return false;
    }
    if dims_active
        || *handles.recording.read()
        || *handles.transcribing.read()
        || handles.closing.read().is_some()
    {
        return false;
    }
    if *handles.step_k.read() == 0 && !reduced {
        return false;
    }
    match *handles.needle.read() {
        Needle::Tween {
            start, duration_ms, ..
        } => {
            if elapsed_at(start, now) < duration_ms + 4 {
                return false;
            }
        }
        Needle::Snap { start, .. } => {
            if elapsed_at(start, now) < motion::D_SNAP_MS + 4 {
                return false;
            }
        }
        Needle::Orbit { .. } => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_display_strips_inline_markdown_markers() {
        assert_eq!(
            clean_report_line("**Top Gun** in **1986**"),
            "Top Gun in 1986"
        );
        assert_eq!(clean_report_line("# Heading"), "Heading");
        assert_eq!(clean_report_line("`code` and __bold__"), "code and bold");
    }

    #[test]
    fn conversation_history_caps_to_recent_exchanges() {
        let mut conv = Vec::new();
        for i in 0..9 {
            conv.push(ConversationTurn {
                user: format!("u{i}"),
                assistant: format!("a{i}"),
            });
        }
        let excess = conv.len().saturating_sub(6);
        if excess > 0 {
            conv.drain(0..excess);
        }
        assert_eq!(conv.len(), 6);
        assert_eq!(conv[0].user, "u3");
        assert_eq!(conv[5].assistant, "a8");
    }
}
