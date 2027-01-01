// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optional macOS adapter over `computer-use-rs` 0.3.3.
//!
//! The dependency is pinned exactly and kept behind [`DesktopBackend`]:
//! nothing else in AlterC names its types. Default behavior is accessibility
//! actions plus background event delivery. Private `SkyLight` synthetic focus
//! (`Delivery::FocusedBackground`) is opt-in through [`MacOptions`] or
//! `ALTERC_GUI_PRIVATE_SKYLIGHT=1`.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use alterc_core::appmap::MenuAction;

use computer_use::{
    CaptureOptions, ClickMethod, ClickOptions, ClickTarget, Computer, Delivery, ElementStates,
    Error as ComputerError, NativeBackend, Point, ScrollDirection, TextSelection, WindowSelector,
};

use crate::{
    ActOutcome, Action, ActionPlan, DesktopBackend, DesktopEvent, DesktopEventKind,
    DesktopEventStream, Element, ElementId, ElementRef, EventInterest, GuiError, GuiResult,
    MAX_TEXT_LEN, MAX_WALK_NODES, Observation, ObserveRequest, Predicate, Rect, Screenshot,
    SnapshotId, Step, StepResult, WindowInfo, diff_elements, select_page, truncate_text,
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
        let captured = match capture(
            &mut inner.computer,
            &options,
            &req.app,
            req.window.as_deref(),
            req.include_screenshot,
        ) {
            Ok(captured) => captured,
            // Never trust an old window id/title forever: if the selector is
            // no longer present, resolve the app's current AX main window.
            Err(GuiError::AppNotFound) if req.window.is_some() => capture(
                &mut inner.computer,
                &options,
                &req.app,
                None,
                req.include_screenshot,
            )
            .map_err(|err| match err {
                GuiError::AppNotFound => GuiError::Backend(format!(
                    "app or window `{}` was not found or is hidden/off the current Space; launch it or switch to its Space (accessibility window resolve failed)",
                    req.app
                )),
                other => other,
            })?,
            Err(err) => return Err(err),
        };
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

    fn launch_app(&self, target: &str, timeout_ms: u64) -> GuiResult<Observation> {
        launch_and_wait(self, target, timeout_ms)
    }

    fn mine_menu_actions(&self, app: &str) -> GuiResult<Vec<MenuAction>> {
        let root = mac_ax::mine_app_menu_tree(app).map_err(GuiError::Backend)?;
        Ok(alterc_core::appmap::mine_menu_actions(&root))
    }

    fn app_identity(&self, app: &str) -> Option<(String, alterc_core::appmap::AppSource)> {
        mac_ax::app_identity(app)
    }

    fn subscribe_events(
        &self,
        target: &alterc_core::interaction::WindowTarget,
        interests: EventInterest,
    ) -> GuiResult<Box<dyn DesktopEventStream>> {
        mac_events::subscribe(target, interests)
    }

    fn frontmost_app_name(&self) -> Option<String> {
        let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
        workspace
            .frontmostApplication()
            .and_then(|app| app.localizedName().map(|name| name.to_string()))
    }
}

/// Native event adapter: AXObserver on a dedicated CFRunLoop thread plus
/// NSWorkspace frontmost polling. The callback only enqueues a compact event
/// (never calls observe/AX), so it cannot deadlock MacDesktop's mutex.
mod mac_events {
    use super::*;
    use alterc_core::interaction::WindowTarget;
    use objc2_app_kit::NSWorkspace;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Arc;

    type CFStringRef = *const c_void;
    type CFTypeRef = *const c_void;
    type AXObserverRef = *const c_void;
    type AXUIElementRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            string: *const i8,
            encoding: u32,
        ) -> CFStringRef;
        fn CFRelease(value: CFTypeRef);
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXObserverCreate(
            application: i32,
            callback: unsafe extern "C" fn(AXObserverRef, AXUIElementRef, CFStringRef, *mut c_void),
            out_observer: *mut AXObserverRef,
        ) -> i32;
        fn AXObserverGetRunLoopSource(observer: AXObserverRef) -> CFTypeRef;
        fn AXObserverAddNotification(
            observer: AXObserverRef,
            element: AXUIElementRef,
            notification: CFStringRef,
            refcon: *mut c_void,
        ) -> i32;
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRunLoopGetCurrent() -> CFTypeRef;
        fn CFRunLoopAddSource(rl: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
        fn CFRunLoopRunInMode(mode: CFStringRef, seconds: f64, return_after_source: bool) -> i32;
    }

    const UTF8: u32 = 0x0800_0100;

    struct SenderBox {
        tx: mpsc::Sender<DesktopEvent>,
        app: String,
        window_id: Option<String>,
        next_seq: Arc<std::sync::atomic::AtomicU64>,
        started: Instant,
    }

    unsafe extern "C" fn observer_callback(
        _observer: AXObserverRef,
        _element: AXUIElementRef,
        notification: CFStringRef,
        refcon: *mut c_void,
    ) {
        if refcon.is_null() || notification.is_null() {
            return;
        }
        let sink = unsafe { &mut *(refcon as *mut SenderBox) };
        let kind = unsafe { cfstring_to_string(notification) }
            .map(|name| map_notification(&name))
            .unwrap_or(DesktopEventKind::ExternalChange);
        let event = DesktopEvent {
            seq: sink
                .next_seq
                .fetch_add(1, Ordering::SeqCst)
                .saturating_add(1),
            at_ms: sink.started.elapsed().as_millis() as u64,
            app: sink.app.clone(),
            window_id: sink.window_id.clone(),
            kind,
            summary: format!("native event: {kind:?}"),
        };
        let _ = sink.tx.send(event);
    }

    unsafe fn cfstring_to_string(value: CFStringRef) -> Option<String> {
        // CFStringGetCString via raw FFI to keep callback tiny; bounded buffer.
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFStringGetCString(
                string: CFStringRef,
                buffer: *mut i8,
                buffer_size: isize,
                encoding: u32,
            ) -> bool;
        }
        let mut buf = [0i8; 256];
        let ok = unsafe { CFStringGetCString(value, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
        if !ok {
            return None;
        }
        Some(
            unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        )
    }

    fn map_notification(name: &str) -> DesktopEventKind {
        match name {
            "AXWindowCreated" | "AXWindowMiniaturized" => DesktopEventKind::WindowAppeared,
            "AXUIElementDestroyed" => DesktopEventKind::ElementDisappeared,
            "AXTitleChanged" => DesktopEventKind::WindowTitleChanged,
            "AXFocusedWindowChanged" | "AXFocusedUIElementChanged" => {
                DesktopEventKind::FocusChanged
            }
            "AXValueChanged" | "AXSelectedTextChanged" => DesktopEventKind::ElementChanged,
            "AXApplicationActivated" => DesktopEventKind::AppActivated,
            "AXApplicationDeactivated" => DesktopEventKind::AppDeactivated,
            "AXWindowMoved" | "AXWindowResized" => DesktopEventKind::ExternalChange,
            _ => DesktopEventKind::ExternalChange,
        }
    }

    fn cf_string_raw(text: &str) -> Option<CFStringRef> {
        let c = std::ffi::CString::new(text).ok()?;
        let ptr = unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), UTF8) };
        (!ptr.is_null()).then_some(ptr)
    }

    struct MacEventStream {
        rx: mpsc::Receiver<DesktopEvent>,
        stop: Arc<AtomicBool>,
        join: Option<thread::JoinHandle<()>>,
        interests: EventInterest,
        closed: bool,
        connected: bool,
    }

    impl DesktopEventStream for MacEventStream {
        fn drain(&mut self, _now_ms: Option<u64>) -> Vec<DesktopEvent> {
            if self.closed {
                return Vec::new();
            }
            let mut out = Vec::new();
            while let Ok(event) = self.rx.try_recv() {
                if self.interests.includes(event.kind) {
                    out.push(event);
                }
            }
            out
        }
        fn recv_timeout(&mut self, timeout_ms: u64) -> crate::EventPoll {
            if self.closed || !self.connected {
                return crate::EventPoll::Disconnected;
            }
            let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
            loop {
                let mut out = Vec::new();
                while let Ok(event) = self.rx.try_recv() {
                    if self.interests.includes(event.kind) {
                        out.push(event);
                    }
                }
                if !out.is_empty() {
                    return crate::EventPoll::Events(out);
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return crate::EventPoll::Timeout;
                }
                match self
                    .rx
                    .recv_timeout(remaining.min(Duration::from_millis(50)))
                {
                    Ok(event) => {
                        if self.interests.includes(event.kind) {
                            out.push(event);
                        }
                        while let Ok(event) = self.rx.try_recv() {
                            if self.interests.includes(event.kind) {
                                out.push(event);
                            }
                        }
                        if !out.is_empty() {
                            return crate::EventPoll::Events(out);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return crate::EventPoll::Disconnected;
                    }
                }
            }
        }

        fn close(&mut self) {
            if self.closed {
                return;
            }
            self.closed = true;
            self.stop.store(true, Ordering::SeqCst);
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
        fn is_connected(&self) -> bool {
            !self.closed && self.connected
        }
    }
    impl Drop for MacEventStream {
        fn drop(&mut self) {
            self.close();
        }
    }

    pub fn subscribe(
        target: &WindowTarget,
        interests: EventInterest,
    ) -> GuiResult<Box<dyn DesktopEventStream>> {
        let pid = mac_ax::pid_for_app(target.app.trim())
            .or_else(|| target.bundle_id.as_deref().and_then(mac_ax::pid_for_app))
            .ok_or(GuiError::AppNotFound)?;
        // Accessibility trust check: AXIsProcessTrusted is false for an
        // unauthorized process; return a permission error so the runtime
        // falls back to polling with a clear notice.
        if !unsafe { ax_trusted() } {
            return Err(GuiError::PermissionDenied);
        }
        let (tx, rx) = mpsc::channel::<DesktopEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let app = target.app.clone();
        let window_id = target.window_id.clone();
        let join = thread::Builder::new()
            .name("alterc-ax-events".to_owned())
            .spawn(move || run_observer(pid, tx, app, window_id, stop_thread))
            .map_err(|err| GuiError::Backend(format!("could not start event thread: {err}")))?;
        Ok(Box::new(MacEventStream {
            rx,
            stop,
            join: Some(join),
            interests,
            closed: false,
            connected: true,
        }))
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    unsafe fn ax_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn run_observer(
        pid: i32,
        tx: mpsc::Sender<DesktopEvent>,
        app: String,
        window_id: Option<String>,
        stop: Arc<AtomicBool>,
    ) {
        let seq = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let sink = Box::new(SenderBox {
            tx: tx.clone(),
            app: app.clone(),
            window_id: window_id.clone(),
            next_seq: seq.clone(),
            started: Instant::now(),
        });
        let sink_ptr = Box::into_raw(sink);
        let mut observer: AXObserverRef = ptr::null();
        let err = unsafe { AXObserverCreate(pid, observer_callback, &mut observer) };
        let observer_ok = err == 0 && !observer.is_null();
        let mut source: CFTypeRef = ptr::null();
        let mut mode_ref: CFStringRef = ptr::null();
        if observer_ok {
            let app_element = unsafe { AXUIElementCreateApplication(pid) };
            if !app_element.is_null() {
                let notifications = [
                    "AXWindowCreated",
                    "AXFocusedWindowChanged",
                    "AXFocusedUIElementChanged",
                    "AXTitleChanged",
                    "AXValueChanged",
                    "AXUIElementDestroyed",
                    "AXApplicationActivated",
                    "AXApplicationDeactivated",
                    "AXWindowMoved",
                    "AXWindowResized",
                ];
                for name in notifications {
                    if let Some(cf) = cf_string_raw(name) {
                        unsafe {
                            let _ = AXObserverAddNotification(
                                observer,
                                app_element,
                                cf,
                                sink_ptr.cast(),
                            );
                            CFRelease(cf);
                        }
                    }
                }
                unsafe { CFRelease(app_element) };
            }
            source = unsafe { AXObserverGetRunLoopSource(observer) };
            if let Some(mode) = unsafe { k_cf_run_loop_default_mode() } {
                mode_ref = mode;
            } else if let Some(mode) = cf_string_raw("kCFRunLoopDefaultMode") {
                mode_ref = mode;
            }
            let run_loop = unsafe { CFRunLoopGetCurrent() };
            if !source.is_null() && !run_loop.is_null() && !mode_ref.is_null() {
                unsafe { CFRunLoopAddSource(run_loop, source, mode_ref) };
            }
        }
        // NSWorkspace activation polling is a coarse supplement; it emits only
        // on an actual frontmost app change and never calls AX/observe.
        let workspace = NSWorkspace::sharedWorkspace();
        let mut last_front = workspace
            .frontmostApplication()
            .and_then(|app| app.localizedName().map(|name| name.to_string()));
        let mut last_ns = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            if observer_ok && !source.is_null() && !mode_ref.is_null() {
                unsafe {
                    let _ = CFRunLoopRunInMode(mode_ref, 0.1, true);
                }
            } else {
                thread::sleep(Duration::from_millis(100));
            }
            if last_ns.elapsed() >= Duration::from_millis(250) {
                last_ns = Instant::now();
                let current = workspace
                    .frontmostApplication()
                    .and_then(|app| app.localizedName().map(|name| name.to_string()));
                if current != last_front {
                    if let Some(previous) = last_front.take() {
                        let _ = tx.send(DesktopEvent {
                            seq: seq.fetch_add(1, Ordering::SeqCst).saturating_add(1),
                            at_ms: sink_started_ms(),
                            app: previous,
                            window_id: None,
                            kind: DesktopEventKind::AppDeactivated,
                            summary: "frontmost app deactivated".to_owned(),
                        });
                    }
                    if let Some(current) = current.clone() {
                        let _ = tx.send(DesktopEvent {
                            seq: seq.fetch_add(1, Ordering::SeqCst).saturating_add(1),
                            at_ms: sink_started_ms(),
                            app: current,
                            window_id: window_id.clone(),
                            kind: DesktopEventKind::FocusChanged,
                            summary: "frontmost app changed".to_owned(),
                        });
                    }
                    last_front = current;
                }
            }
        }
        if observer_ok {
            unsafe { CFRelease(observer) };
        }
        // Reclaim the callback refcon box after the run loop has stopped and
        // the callback can no longer run.
        unsafe {
            drop(Box::from_raw(sink_ptr));
        }
    }

    fn sink_started_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    unsafe fn k_cf_run_loop_default_mode() -> Option<CFStringRef> {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            static kCFRunLoopDefaultMode: CFTypeRef;
        }
        let ptr = unsafe { kCFRunLoopDefaultMode };
        if ptr.is_null() { None } else { Some(ptr) }
    }
}

fn launch_and_wait(desktop: &MacDesktop, target: &str, timeout_ms: u64) -> GuiResult<Observation> {
    let target = target.trim();
    if target.is_empty() {
        return Err(GuiError::Backend(
            "app_launch requires a bundle id, app name or .app path".to_owned(),
        ));
    }
    let status = if target.ends_with(".app") && Path::new(target).exists() {
        Command::new("/usr/bin/open").args(["-a", target]).status()
    } else if target.contains('.') && !target.contains('/') && !target.contains(' ') {
        // LaunchServices bundle id (e.g. com.apple.Chess).
        Command::new("/usr/bin/open").args(["-b", target]).status()
    } else {
        Command::new("/usr/bin/open").args(["-a", target]).status()
    }
    .map_err(|err| GuiError::Backend(format!("could not launch {target}: {err}")))?;
    if !status.success() {
        return Err(GuiError::Backend(format!(
            "open failed for {target} with {status}"
        )));
    }
    let timeout = timeout_ms.clamp(250, 20_000);
    let started = Instant::now();
    let poll = Duration::from_millis(150);
    let mut last_error = GuiError::Timeout;
    loop {
        {
            let mut inner = desktop.lock();
            let options = inner.options.clone();
            match capture(&mut inner.computer, &options, target, None, false) {
                Ok(captured) => {
                    let ready = !captured.elements.is_empty()
                        || captured
                            .window
                            .as_ref()
                            .and_then(|window| window.title.as_deref())
                            .is_some_and(|title| !title.is_empty());
                    if ready {
                        inner.next_snapshot = inner.next_snapshot.saturating_add(1);
                        let snapshot = SnapshotId(inner.next_snapshot);
                        inner.snapshot = snapshot;
                        inner.last_elements = captured.elements.clone();
                        let observation = Observation {
                            snapshot,
                            app: captured.app.clone(),
                            window: captured.window.clone(),
                            elements: captured.elements.clone(),
                            screenshot: None,
                            truncated: captured.truncated,
                            total_elements: captured.total_elements,
                        };
                        inner.captured = Some(captured);
                        return Ok(observation);
                    }
                }
                Err(err) => last_error = err,
            }
        }
        if started.elapsed() >= Duration::from_millis(timeout) {
            return Err(match last_error {
                GuiError::AppNotFound => GuiError::Backend(format!(
                    "app `{target}` did not expose an accessibility tree within {timeout} ms"
                )),
                other => other,
            });
        }
        thread::sleep(poll);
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

/// AX press failures that are worth retrying with pointer delivery instead of
/// stopping the whole plan. Permission/app errors are not retryable here.
fn pointer_fallback_allowed(error: &GuiError) -> bool {
    match error {
        GuiError::Backend(message) => {
            let lower = message.to_ascii_lowercase();
            lower.contains("-25200")
                || lower.contains("axerror")
                || lower.contains("axpress")
                || lower.contains("app did not respond")
                || lower.contains("action failed")
        }
        _ => false,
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
        frame: Some(Rect::new(
            state.window.frame.origin.x,
            state.window.frame.origin.y,
            state.window.frame.size.width,
            state.window.frame.size.height,
        )),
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
            identifier: source.identifier.as_deref().map(|id| truncate_text(id)),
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
            Action::Menu { path } => {
                if path.is_empty()
                    || path.len() > 4
                    || path.iter().any(|part| part.trim().is_empty())
                {
                    return Err(GuiError::Backend(
                        "menu action needs a non-empty path (max 4 items)".to_owned(),
                    ));
                }
            }
            Action::WaitFor { predicate, .. } => match predicate {
                Predicate::ElementValueContains { target, .. }
                | Predicate::ElementValue { target, .. }
                | Predicate::ElementEnabled { target }
                | Predicate::ElementPresent { target } => {
                    validate_target(captured, current, target)?;
                }
                Predicate::ElementExists { .. }
                | Predicate::TextAppears { .. }
                | Predicate::WindowTitleMatches { .. } => {}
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
            let first = computer
                .click(
                    app,
                    ClickTarget::Element(index),
                    ClickOptions {
                        method: ClickMethod::Auto,
                        ..ClickOptions::default()
                    },
                )
                .map_err(map_error);
            match first {
                Ok(_) => Ok(MacStepStatus::Done),
                Err(first_error) if pointer_fallback_allowed(&first_error) => {
                    // AXError -25200 / CannotComplete (mapped to "the app did
                    // not respond") means AXPress failed despite the element
                    // advertising it. Fall back to real pointer delivery on
                    // the fresh element center, then keyboard activation.
                    let mut errors = vec![first_error.to_string()];
                    let attempts = [
                        (ClickMethod::Background, 1u32),
                        (ClickMethod::Global, 1),
                        (ClickMethod::Background, 2),
                    ];
                    for (method, count) in attempts {
                        match computer.click(
                            app,
                            ClickTarget::Element(index),
                            ClickOptions {
                                method,
                                count,
                                ..ClickOptions::default()
                            },
                        ) {
                            Ok(_) => return Ok(MacStepStatus::Done),
                            Err(err) => errors.push(map_error(err).to_string()),
                        }
                    }
                    for key in ["Return", "Space"] {
                        match computer.press_key(app, key) {
                            Ok(()) => return Ok(MacStepStatus::Done),
                            Err(err) => errors.push(map_error(err).to_string()),
                        }
                    }
                    Err(GuiError::Backend(format!(
                        "AX press failed and pointer/keyboard fallbacks failed: {}",
                        errors.join("; ")
                    )))
                }
                Err(err) => Err(err),
            }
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
        Action::Menu { path } => {
            mac_ax::press_menu_path(app, path).map_err(GuiError::Backend)?;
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
        Predicate::WindowTitleMatches { pattern } => captured
            .window
            .as_ref()
            .and_then(|window| window.title.as_deref())
            .map(|title| alterc_core::pattern::regex_lite_matches_lenient(pattern, title))
            .unwrap_or(false),
        Predicate::ElementValue {
            target,
            equals,
            contains,
        } => {
            if target.snapshot != snapshot {
                return false;
            }
            let Some(element) = captured
                .elements
                .iter()
                .find(|element| element.id == target.element)
                .filter(|element| !element.secure)
            else {
                return false;
            };
            let Some(value) = element.value.as_deref() else {
                return false;
            };
            let equals_ok = equals.as_deref().is_none_or(|expected| value == expected);
            let contains_ok = contains
                .as_deref()
                .is_none_or(|needle| value.contains(needle));
            equals_ok && contains_ok && (equals.is_some() || contains.is_some())
        }
        Predicate::ElementEnabled { target } => {
            target.snapshot == snapshot
                && captured
                    .elements
                    .iter()
                    .find(|element| element.id == target.element)
                    .map(|element| element.enabled)
                    .unwrap_or(false)
        }
        Predicate::ElementPresent { target } => {
            target.snapshot == snapshot
                && captured
                    .elements
                    .iter()
                    .any(|element| element.id == target.element)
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
    fn ax_press_25200_is_eligible_for_pointer_fallback() {
        assert!(pointer_fallback_allowed(&GuiError::Backend(
            "AXError -25200: AXPress failed".to_owned()
        )));
        assert!(pointer_fallback_allowed(&GuiError::Backend(
            "action failed: AXPress: the app did not respond".to_owned()
        )));
        assert!(!pointer_fallback_allowed(&GuiError::Backend(
            "element 3 not in snapshot".to_owned()
        )));
        assert!(!pointer_fallback_allowed(&GuiError::PermissionDenied));
        assert!(!pointer_fallback_allowed(&GuiError::Disabled));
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

/// Minimal in-process AX menu helpers for menu mining and `Action::Menu`.
/// This runs in the app process so TCC attributes Accessibility to AlterC.app
/// itself; no sidecar/helper is spawned. Calls are bounded by node/depth caps.
mod mac_ax {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::ptr;

    use objc2_app_kit::{NSRunningApplication, NSWorkspace};
    use objc2_foundation::NSString;

    use alterc_core::appmap::{MAX_MENU_NODES, RawMenuNode};

    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            string: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFGetTypeID(value: *const c_void) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(value: *const c_void) -> bool;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(number: *const c_void, kind: i32, value: *mut c_void) -> bool;
        fn CFRetain(value: *const c_void) -> *const c_void;
        fn CFRelease(value: *const c_void);
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
        fn AXUIElementCopyAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            value: *mut *const c_void,
        ) -> i32;
        fn AXUIElementPerformAction(element: *const c_void, action: *const c_void) -> i32;
    }

    struct Owned(*const c_void);

    impl Owned {
        fn from_retained(ptr: *const c_void) -> Option<Self> {
            if ptr.is_null() { None } else { Some(Self(ptr)) }
        }

        fn retain(ptr: *const c_void) -> Option<Self> {
            if ptr.is_null() {
                None
            } else {
                Some(Self(unsafe { CFRetain(ptr) }))
            }
        }

        fn ptr(&self) -> *const c_void {
            self.0
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    fn cf_string(text: &str) -> Option<Owned> {
        let c = CString::new(text).ok()?;
        let ptr = unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), UTF8) };
        Owned::from_retained(ptr)
    }

    fn attr(element: *const c_void, name: &str) -> Option<Owned> {
        let attribute = cf_string(name)?;
        let mut value: *const c_void = ptr::null();
        let err = unsafe { AXUIElementCopyAttributeValue(element, attribute.ptr(), &mut value) };
        if err == 0 && !value.is_null() {
            Owned::from_retained(value)
        } else {
            None
        }
    }

    fn type_id(value: *const c_void) -> usize {
        unsafe { CFGetTypeID(value) }
    }

    unsafe fn string_from_cf(value: *const c_void) -> Option<String> {
        if type_id(value) != unsafe { CFStringGetTypeID() } {
            return None;
        }
        let mut buffer = vec![0i8; 4096];
        let ok =
            unsafe { CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) };
        if !ok {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(buffer.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_owned(),
        )
    }

    unsafe fn bool_from_cf(value: *const c_void) -> Option<bool> {
        if type_id(value) == unsafe { CFBooleanGetTypeID() } {
            Some(unsafe { CFBooleanGetValue(value) })
        } else {
            None
        }
    }

    unsafe fn int_from_cf(value: *const c_void) -> Option<i32> {
        if type_id(value) != unsafe { CFNumberGetTypeID() } {
            return None;
        }
        let mut out: i32 = 0;
        let ok = unsafe {
            CFNumberGetValue(
                value,
                9, // kCFNumberIntType
                (&mut out as *mut i32).cast::<c_void>(),
            )
        };
        ok.then_some(out)
    }

    fn str_attr(element: *const c_void, name: &str) -> Option<String> {
        let value = attr(element, name)?;
        unsafe { string_from_cf(value.ptr()) }.filter(|s| !s.is_empty())
    }

    fn bool_attr(element: *const c_void, name: &str) -> Option<bool> {
        let value = attr(element, name)?;
        unsafe { bool_from_cf(value.ptr()) }
    }

    fn int_attr(element: *const c_void, name: &str) -> Option<i32> {
        let value = attr(element, name)?;
        unsafe { int_from_cf(value.ptr()) }
    }

    fn children(element: *const c_void) -> Vec<Owned> {
        let Some(array) = attr(element, "AXChildren") else {
            return Vec::new();
        };
        if type_id(array.ptr()) != unsafe { CFStringGetTypeID() }
            && unsafe { CFArrayGetCount(array.ptr()) } > 0
        {
            let count = unsafe { CFArrayGetCount(array.ptr()) }.clamp(0, 512) as isize;
            let mut out = Vec::new();
            for index in 0..count {
                let ptr = unsafe { CFArrayGetValueAtIndex(array.ptr(), index) };
                if let Some(owned) = Owned::retain(ptr) {
                    out.push(owned);
                }
            }
            out
        } else {
            Vec::new()
        }
    }

    pub(super) fn pid_for_app(app: &str) -> Option<i32> {
        let query = app.trim();
        if query.is_empty() {
            return None;
        }
        if query.contains('.') && !query.contains(' ') {
            let bundle = NSString::from_str(query);
            let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle);
            if let Some(app) = apps.iter().next() {
                return Some(app.processIdentifier());
            }
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let apps = workspace.runningApplications();
        for candidate in apps.iter() {
            let name = candidate.localizedName().map(|name| name.to_string());
            let bundle = candidate
                .bundleIdentifier()
                .map(|bundle| bundle.to_string());
            if name
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(query))
                || bundle
                    .as_deref()
                    .is_some_and(|bundle| bundle.eq_ignore_ascii_case(query))
            {
                return Some(candidate.processIdentifier());
            }
        }
        None
    }

    fn app_element(app: &str) -> Result<Owned, String> {
        let pid = pid_for_app(app).ok_or_else(|| format!("app `{app}` is not running"))?;
        let ptr = unsafe { AXUIElementCreateApplication(pid) };
        Owned::from_retained(ptr).ok_or_else(|| format!("could not create AX element for `{app}`"))
    }

    fn read_node(element: *const c_void, depth: usize, visited: &mut usize) -> RawMenuNode {
        *visited += 1;
        let role = str_attr(element, "AXRole");
        let title = str_attr(element, "AXTitle").or_else(|| str_attr(element, "AXDescription"));
        let shortcut_char = str_attr(element, "AXMenuItemCmdChar");
        let shortcut_modifiers = int_attr(element, "AXMenuItemCmdModifiers").map(|v| v.to_string());
        let enabled = bool_attr(element, "AXEnabled").unwrap_or(true);
        let mut out = RawMenuNode {
            title,
            role,
            shortcut_char,
            shortcut_modifiers,
            enabled,
            children: Vec::new(),
        };
        if depth < 10 {
            for child in children(element) {
                if *visited >= MAX_MENU_NODES {
                    break;
                }
                out.children
                    .push(read_node(child.ptr(), depth + 1, visited));
            }
        }
        out
    }

    pub fn app_identity(app: &str) -> Option<(String, alterc_core::appmap::AppSource)> {
        let query = app.trim();
        if query.is_empty() {
            return None;
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let apps = workspace.runningApplications();
        for candidate in apps.iter() {
            let name = candidate.localizedName().map(|name| name.to_string());
            let bundle = candidate
                .bundleIdentifier()
                .map(|bundle| bundle.to_string());
            let matches = name
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(query))
                || bundle
                    .as_deref()
                    .is_some_and(|bundle| bundle.eq_ignore_ascii_case(query));
            if !matches {
                continue;
            }
            let bundle_id = bundle.unwrap_or_else(|| query.to_owned());
            let url = candidate.bundleURL();
            let path = url
                .and_then(|url| url.path())
                .map(|path| path.to_string())
                .unwrap_or_else(|| query.to_owned());
            let modified_epoch = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            return Some((
                bundle_id,
                alterc_core::appmap::AppSource {
                    path,
                    bundle_version: String::new(),
                    modified_epoch,
                },
            ));
        }
        None
    }

    pub fn mine_app_menu_tree(app: &str) -> Result<RawMenuNode, String> {
        let app_el = app_element(app)?;
        let menu_bar = attr(app_el.ptr(), "AXMenuBar").ok_or_else(|| {
            "AXMenuBar is unavailable (grant Accessibility to AlterC or check the app window)"
                .to_owned()
        })?;
        let mut visited = 0usize;
        Ok(read_node(menu_bar.ptr(), 0, &mut visited))
    }

    fn search_menu_path(
        node: *const c_void,
        path: &[String],
        index: usize,
        visited: &mut usize,
    ) -> Option<Owned> {
        if index >= path.len() || *visited >= MAX_MENU_NODES {
            return None;
        }
        let wanted = path[index].trim();
        for child in children(node) {
            *visited += 1;
            if *visited >= MAX_MENU_NODES {
                return None;
            }
            let title =
                str_attr(child.ptr(), "AXTitle").or_else(|| str_attr(child.ptr(), "AXDescription"));
            let role = str_attr(child.ptr(), "AXRole").unwrap_or_default();
            if title.as_deref().is_some_and(|title| title == wanted) {
                if index + 1 == path.len() {
                    return Some(child);
                }
                if let Some(found) = search_menu_path(child.ptr(), path, index + 1, visited) {
                    return Some(found);
                }
            }
            // AXMenu containers often have no title; descend at same depth.
            if (title.is_none() || role == "AXMenu")
                && let Some(found) = search_menu_path(child.ptr(), path, index, visited)
            {
                return Some(found);
            }
        }
        None
    }

    pub fn press_menu_path(app: &str, path: &[String]) -> Result<(), String> {
        if path.is_empty() {
            return Err("menu path is empty".to_owned());
        }
        let app_el = app_element(app)?;
        let menu_bar = attr(app_el.ptr(), "AXMenuBar").ok_or_else(|| {
            "AXMenuBar is unavailable (grant Accessibility to AlterC or check the app window)"
                .to_owned()
        })?;
        let mut visited = 0usize;
        let item = search_menu_path(menu_bar.ptr(), path, 0, &mut visited)
            .ok_or_else(|| format!("menu item not found: {}", path.join(" > ")))?;
        if bool_attr(item.ptr(), "AXEnabled") == Some(false) {
            return Err(format!("menu item is disabled: {}", path.join(" > ")));
        }
        let press = cf_string("AXPress").ok_or_else(|| "AXPress unavailable".to_owned())?;
        let err = unsafe { AXUIElementPerformAction(item.ptr(), press.ptr()) };
        if err != 0 {
            return Err(format!(
                "AXPress failed for {} (AXError {err}); grant Accessibility to AlterC",
                path.join(" > ")
            ));
        }
        Ok(())
    }
}
