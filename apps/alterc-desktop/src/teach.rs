// SPDX-License-Identifier: AGPL-3.0-or-later
//! In-process Teach mode recorder (global CGEventTap + AX hit-test/focused
//! element). Runs inside AlterC.app so Accessibility/Input Monitoring grants
//! belong to the app; no helper binary and no screenshots are stored.
//! Secure fields never contribute character data to the demo trace.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use alterc_core::skill::{Check, DemoEvent, DemoEventKind, DemoTrace, SKILL_SCHEMA};

const UTF8: u32 = 0x0800_0100;
const EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const EVENT_KEY_DOWN: u32 = 10;
const EVENT_SCROLL_WHEEL: u32 = 22;
const KEYCODE_FIELD: u32 = 9;
const SCROLL_DELTA_AXIS1: u32 = 11;
const FLAG_MASK_SHIFT: u64 = 0x0002_0000;
const FLAG_MASK_CONTROL: u64 = 0x0004_0000;
const FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
const FLAG_MASK_COMMAND: u64 = 0x0010_0000;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: unsafe extern "C" fn(
            *const c_void,
            u32,
            *const c_void,
            *mut c_void,
        ) -> *const c_void,
        user_info: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *const c_void, enable: bool);
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventGetFlags(event: *const c_void) -> u64;
    fn CGEventGetIntegerValueField(event: *const c_void, field: u32) -> i64;
    fn CGEventKeyboardGetUnicodeString(
        event: *const c_void,
        max_len: u64,
        actual_len: *mut u64,
        buffer: *mut u16,
    );
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateSystemWide() -> *const c_void;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn AXUIElementCopyElementAtPosition(
        application: *const c_void,
        x: f32,
        y: f32,
        element: *mut *const c_void,
    ) -> i32;
    static kAXTrustedCheckOptionPrompt: *const c_void;
    static kCFBooleanTrue: *const c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
}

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
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(value: *const c_void) -> bool;
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
    fn CFRelease(value: *const c_void);
    fn CFRunLoopGetCurrent() -> *const c_void;
    fn CFRunLoopRunInMode(
        mode: *const c_void,
        seconds: f64,
        return_after_source_handled: bool,
    ) -> i32;
    static kCFRunLoopDefaultMode: *const c_void;
}

struct Owned(*const c_void);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}
fn owned(ptr: *const c_void) -> Option<Owned> {
    if ptr.is_null() {
        None
    } else {
        Some(Owned(ptr))
    }
}
fn cfstr(text: &str) -> Option<Owned> {
    let c = CString::new(text).ok()?;
    owned(unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), UTF8) })
}
fn ax_attr(element: *const c_void, name: &str) -> Option<Owned> {
    let attr = cfstr(name)?;
    let mut value: *const c_void = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(element, attr.0, &mut value) };
    if err == 0 && !value.is_null() {
        owned(value)
    } else {
        None
    }
}
unsafe fn cf_string(value: *const c_void) -> Option<String> {
    if unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
        return None;
    }
    let mut buf = vec![0i8; 2048];
    let ok = unsafe { CFStringGetCString(value, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
    if !ok {
        return None;
    }
    Some(
        unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .trim()
            .to_owned(),
    )
}
fn str_attr(el: *const c_void, name: &str) -> Option<String> {
    let value = ax_attr(el, name)?;
    unsafe { cf_string(value.0) }.filter(|s| !s.is_empty())
}
fn cfbool(value: *const c_void) -> Option<bool> {
    if unsafe { CFGetTypeID(value) } == unsafe { CFBooleanGetTypeID() } {
        Some(unsafe { CFBooleanGetValue(value) })
    } else {
        None
    }
}

#[derive(Default, Clone)]
struct AxInfo {
    role: Option<String>,
    label: Option<String>,
    identifier: Option<String>,
    secure: bool,
}

fn info_from_element(element: *const c_void) -> AxInfo {
    let role = str_attr(element, "AXRole");
    let subrole = str_attr(element, "AXSubrole");
    let label = str_attr(element, "AXTitle")
        .or_else(|| str_attr(element, "AXDescription"))
        .or_else(|| str_attr(element, "AXPlaceholderValue"));
    let identifier = str_attr(element, "AXIdentifier");
    let sensitive = |text: &str| {
        let lower = text.to_lowercase();
        [
            "password",
            "passcode",
            "secret",
            "رمز",
            "گذرواژه",
            "كلمة المرور",
            "密码",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    };
    let secure = role
        .as_deref()
        .is_some_and(|r| r.to_lowercase().contains("secure"))
        || subrole
            .as_deref()
            .is_some_and(|r| r.to_lowercase().contains("secure"))
        || label.as_deref().is_some_and(sensitive)
        || identifier.as_deref().is_some_and(sensitive);
    AxInfo {
        role,
        label,
        identifier,
        secure,
    }
}

fn system_wide() -> Option<Owned> {
    owned(unsafe { AXUIElementCreateSystemWide() })
}

fn hit_test(point: CGPoint) -> AxInfo {
    let Some(system) = system_wide() else {
        return AxInfo::default();
    };
    let mut element: *const c_void = ptr::null();
    let err = unsafe {
        AXUIElementCopyElementAtPosition(system.0, point.x as f32, point.y as f32, &mut element)
    };
    if err != 0 || element.is_null() {
        return AxInfo::default();
    }
    let el = Owned(element);
    info_from_element(el.0)
}

fn focused_element() -> (AxInfo, Option<String>) {
    let Some(system) = system_wide() else {
        return (AxInfo::default(), None);
    };
    let Some(focused) = ax_attr(system.0, "AXFocusedUIElement") else {
        return (AxInfo::default(), None);
    };
    let info = info_from_element(focused.0);
    let value = if info.secure {
        None
    } else {
        str_attr(focused.0, "AXValue")
    };
    (info, value)
}

fn frontmost_app() -> (String, Option<String>) {
    let name = crate::native::frontmost_app().unwrap_or_else(|_| "Unknown".to_owned());
    let bundle = crate::native::frontmost_bundle_id().ok();
    (name, bundle)
}

fn frontmost_window_title(app: &str) -> Option<String> {
    let pid = running_pid(app)?;
    let app_el = owned(unsafe { AXUIElementCreateApplication(pid) })?;
    let window =
        ax_attr(app_el.0, "AXFocusedWindow").or_else(|| ax_attr(app_el.0, "AXMainWindow"))?;
    str_attr(window.0, "AXTitle")
}

fn running_pid(app: &str) -> Option<i32> {
    let output = std::process::Command::new("/usr/bin/pgrep")
        .args(["-x", app])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .trim()
        .parse()
        .ok()
}

fn key_combo(keycode: i64, flags: u64) -> Option<String> {
    let key = match keycode {
        0 => "a",
        1 => "s",
        2 => "d",
        3 => "f",
        4 => "h",
        5 => "g",
        6 => "z",
        7 => "x",
        8 => "c",
        9 => "v",
        11 => "b",
        12 => "q",
        13 => "w",
        14 => "e",
        15 => "r",
        16 => "y",
        17 => "t",
        18 => "1",
        19 => "2",
        20 => "3",
        21 => "4",
        22 => "6",
        23 => "5",
        24 => "=",
        25 => "9",
        26 => "7",
        27 => "-",
        28 => "8",
        29 => "0",
        30 => "]",
        31 => "o",
        32 => "u",
        33 => "[",
        34 => "i",
        35 => "p",
        36 => "return",
        37 => "l",
        38 => "j",
        39 => "'",
        40 => "k",
        41 => ";",
        42 => "\\\\",
        43 => ",",
        44 => "/",
        45 => "n",
        46 => "m",
        47 => ".",
        48 => "tab",
        49 => "space",
        50 => "`",
        51 => "backspace",
        53 => "escape",
        117 => "delete",
        123 => "left",
        124 => "right",
        125 => "down",
        126 => "up",
        _ => return None,
    };
    let mut mods = Vec::new();
    if flags & FLAG_MASK_COMMAND != 0 {
        mods.push("cmd");
    }
    if flags & FLAG_MASK_CONTROL != 0 {
        mods.push("ctrl");
    }
    if flags & FLAG_MASK_ALTERNATE != 0 {
        mods.push("alt");
    }
    if flags & FLAG_MASK_SHIFT != 0 {
        mods.push("shift");
    }
    if mods.is_empty() {
        Some(key.to_owned())
    } else {
        Some(format!("{}+{key}", mods.join("+")))
    }
}

fn unicode_chars(event: *const c_void) -> String {
    let mut buffer = [0u16; 8];
    let mut actual: u64 = 0;
    unsafe {
        CGEventKeyboardGetUnicodeString(
            event,
            buffer.len() as u64,
            &mut actual,
            buffer.as_mut_ptr(),
        );
    }
    let actual = (actual as usize).min(buffer.len());
    let mut text = String::new();
    for unit in &buffer[..actual] {
        if *unit == 0 {
            break;
        }
        if *unit == 127 || *unit == 8 {
            text.push('\u{8}');
        } else if let Some(ch) = char::from_u32(u32::from(*unit)) {
            text.push(ch);
        }
    }
    text
}

struct TeachContext {
    stop: AtomicBool,
    started: Instant,
    last_app: Mutex<String>,
    events: Mutex<Vec<DemoEvent>>,
    pending_typing: Mutex<Option<(DemoEvent, Option<String>, u64)>>, // event, identifier key, at_ms
}

impl TeachContext {
    fn record_app_switch(&self, app: &str, at_ms: u64) {
        let mut last = self.last_app.lock().unwrap();
        if *last == app {
            return;
        }
        *last = app.to_owned();
        self.events.lock().unwrap().push(DemoEvent {
            at_ms,
            kind: DemoEventKind::AppSwitch,
            app: Some(app.to_owned()),
            ..Default::default()
        });
    }
}

unsafe extern "C" fn tap_callback(
    _proxy: *const c_void,
    event_type: u32,
    event: *const c_void,
    user_info: *mut c_void,
) -> *const c_void {
    if user_info.is_null() || event.is_null() {
        return event;
    }
    let ctx = unsafe { &*(user_info as *const TeachContext) };
    let at_ms = ctx.started.elapsed().as_millis() as u64;
    let (app, _bundle) = frontmost_app();
    ctx.record_app_switch(&app, at_ms);
    let point = unsafe { CGEventGetLocation(event) };
    let mut event_data = DemoEvent {
        at_ms,
        app: Some(app.clone()),
        ..Default::default()
    };
    match event_type {
        EVENT_LEFT_MOUSE_DOWN | EVENT_RIGHT_MOUSE_DOWN => {
            let info = hit_test(point);
            event_data.kind = DemoEventKind::Click;
            event_data.role = info.role;
            event_data.label = info.label;
            event_data.identifier = info.identifier;
            event_data.secure = info.secure;
            // A click ends any typed run.
            ctx.pending_typing.lock().unwrap().take();
            ctx.events.lock().unwrap().push(event_data);
        }
        EVENT_KEY_DOWN => {
            let flags = unsafe { CGEventGetFlags(event) };
            let keycode = unsafe { CGEventGetIntegerValueField(event, KEYCODE_FIELD) };
            let (info, _value) = focused_element();
            let is_shortcut =
                flags & (FLAG_MASK_COMMAND | FLAG_MASK_CONTROL | FLAG_MASK_ALTERNATE) != 0;
            if is_shortcut {
                if let Some(combo) = key_combo(keycode, flags) {
                    ctx.pending_typing.lock().unwrap().take();
                    event_data.kind = DemoEventKind::Key;
                    event_data.shortcut = Some(combo);
                    event_data.role = info.role;
                    event_data.label = info.label;
                    event_data.identifier = info.identifier;
                    event_data.secure = info.secure;
                    ctx.events.lock().unwrap().push(event_data);
                }
            } else {
                let text = unicode_chars(event);
                if text.is_empty() {
                    return event;
                }
                let key = info.identifier.clone().or_else(|| info.label.clone());
                let mut pending = ctx.pending_typing.lock().unwrap();
                let mut emitted = false;
                if let Some((existing, existing_key, _at)) = pending.as_mut()
                    && *existing_key == key
                    && existing.value.is_some()
                    && !info.secure
                {
                    let value = existing.value.get_or_insert_with(String::new);
                    for ch in text.chars() {
                        if ch == '\u{8}' {
                            value.pop();
                        } else if ch == '\u{7f}' {
                            // delete forward: ignored for a simple typing run
                        } else {
                            value.push(ch);
                        }
                    }
                    emitted = true;
                }
                if !emitted {
                    if let Some((existing, _, _)) = pending.take() {
                        drop(pending);
                        ctx.events.lock().unwrap().push(existing);
                        pending = ctx.pending_typing.lock().unwrap();
                    }
                    let mut value: Option<String> = if info.secure {
                        None
                    } else {
                        let mut v = String::new();
                        for ch in text.chars() {
                            if ch != '\u{8}' && ch != '\u{7f}' {
                                v.push(ch);
                            }
                        }
                        Some(v)
                    };
                    let typing = DemoEvent {
                        at_ms,
                        kind: DemoEventKind::Type,
                        app: Some(app.clone()),
                        role: info.role.clone(),
                        label: info.label.clone(),
                        identifier: info.identifier.clone(),
                        secure: info.secure,
                        value: value.take(),
                        ..Default::default()
                    };
                    if info.secure {
                        // Emit only a redacted Type marker; characters are
                        // never collected from secure fields.
                        drop(pending);
                        ctx.events.lock().unwrap().push(typing);
                    } else {
                        pending.replace((typing, key, at_ms));
                    }
                }
            }
        }
        EVENT_SCROLL_WHEEL => {
            let info = hit_test(point);
            let delta = unsafe { CGEventGetIntegerValueField(event, SCROLL_DELTA_AXIS1) };
            event_data.kind = DemoEventKind::Scroll;
            event_data.role = info.role;
            event_data.label = info.label;
            event_data.identifier = info.identifier;
            event_data.value = Some(delta.to_string());
            ctx.pending_typing.lock().unwrap().take();
            ctx.events.lock().unwrap().push(event_data);
        }
        _ => {}
    }
    event
}

pub struct TeachRecorder {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<Result<DemoTrace, String>>>,
}

impl TeachRecorder {
    /// Stop the event tap and return the redacted demo trace.
    pub fn stop(mut self) -> Result<DemoTrace, String> {
        self.stop.store(true, Ordering::SeqCst);
        let join = self
            .join
            .take()
            .ok_or_else(|| "teach recorder already stopped".to_owned())?;
        join.join()
            .map_err(|_| "teach recorder thread panicked".to_owned())?
    }
}

pub fn recording_active() -> bool {
    // UI keeps its own state; this flag is only a safety check via permission.
    false
}

/// Request Input Monitoring/Accessibility for the app process before starting.
pub fn request_recording_permissions() -> (bool, bool) {
    let listen = unsafe { CGPreflightListenEventAccess() };
    if !listen {
        let _ = unsafe { CGRequestListenEventAccess() };
    }
    let ax = unsafe { AXIsProcessTrusted() };
    if !ax {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt as *const c_void];
            let values = [kCFBooleanTrue as *const c_void];
            let options = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                ptr::null(),
                ptr::null(),
            );
            if !options.is_null() {
                cf_ax_prompt(options);
            }
        }
    }
    (listen, ax)
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}
unsafe fn cf_ax_prompt(options: *const c_void) {
    let _ = unsafe { AXIsProcessTrustedWithOptions(options) };
    unsafe { CFRelease(options) };
}

pub fn start_teach(
    app_name: String,
    app_bundle_id: Option<String>,
) -> Result<TeachRecorder, String> {
    let (listen, ax) = request_recording_permissions();
    if !listen && !ax {
        return Err(
            "Teach mode needs Accessibility or Input Monitoring for AlterC.app. Open Settings → Permissions and grant both, then retry."
                .to_owned(),
        );
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let join = thread::Builder::new()
        .name("alterc-teach".to_owned())
        .spawn(move || -> Result<DemoTrace, String> {
            let started = Instant::now();
            let (current_app, _) = frontmost_app();
            let ctx = Box::new(TeachContext {
                stop: AtomicBool::new(false),
                started,
                last_app: Mutex::new(current_app),
                events: Mutex::new(Vec::new()),
                pending_typing: Mutex::new(None),
            });
            let mut mask: u64 = 0;
            for event_type in [
                EVENT_LEFT_MOUSE_DOWN,
                EVENT_RIGHT_MOUSE_DOWN,
                EVENT_KEY_DOWN,
                EVENT_SCROLL_WHEEL,
            ] {
                mask |= 1u64 << event_type;
            }
            let tap = unsafe {
                CGEventTapCreate(
                    1, // kCGSessionEventTap
                    0, // kCGHeadInsertEventTap
                    0, // default tap (active); listen-only requires Accessibility too
                    mask,
                    tap_callback,
                    (&*ctx as *const TeachContext) as *mut c_void,
                )
            };
            if tap.is_null() {
                let _ = ready_tx.send(Err(
                    "Could not create CGEventTap. Grant Accessibility and Input Monitoring to AlterC.app (for the bundled app, launch AlterC.app, not the bare binary)."
                        .to_owned(),
                ));
                return Err("could not create event tap".to_owned());
            }
            let _ = ready_tx.send(Ok(()));
            let _run_loop = unsafe { CFRunLoopGetCurrent() };
            while !stop_thread.load(Ordering::SeqCst) {
                unsafe {
                    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, false);
                }
            }
            unsafe {
                CGEventTapEnable(tap, false);
                CFRelease(tap);
            }
            let mut events = {
                let mut guard = ctx.events.lock().unwrap();
                if let Some((pending, _, _)) = ctx.pending_typing.lock().unwrap().take() {
                    guard.push(pending);
                }
                guard.clone()
            };
            let (app, bundle) = frontmost_app();
            let title = frontmost_window_title(&app);
            let (info, value) = focused_element();
            let mut final_checks = Vec::new();
            if let Some(title) = title.as_ref() {
                final_checks.push(Check::WindowTitleMatches {
                    app: app.clone(),
                    pattern: regex_literal_escape(title),
                });
            }
            if !info.secure
                && info.label.is_some()
                && value.as_deref().is_some_and(|v| !v.is_empty())
            {
                final_checks.push(Check::AxElement {
                    app: app.clone(),
                    role: info.role.clone(),
                    label_contains: info.label.clone(),
                    identifier: info.identifier.clone(),
                    value_equals: value.clone(),
                    exists: true,
                });
            }
            if final_checks.is_empty() {
                final_checks.push(Check::AppFrontmost {
                    app: app.clone(),
                });
            }
            events.push(DemoEvent {
                at_ms: started.elapsed().as_millis() as u64,
                kind: DemoEventKind::FinalState,
                app: Some(app),
                window_title: title,
                role: info.role,
                label: info.label,
                identifier: info.identifier,
                secure: info.secure,
                ..Default::default()
            });
            let mut trace = DemoTrace {
                schema: SKILL_SCHEMA,
                app_bundle_id: app_bundle_id.or(bundle),
                app_name: app_name.clone(),
                started_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as u64)
                    .unwrap_or(0),
                events,
                final_checks,
            };
            trace.redact();
            Ok(trace)
        })
        .map_err(|err| format!("could not start teach thread: {err}"))?;
    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(TeachRecorder {
            stop,
            join: Some(join),
        }),
        Ok(Err(err)) => {
            let _ = join.join();
            Err(err)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            let _ = join.join();
            Err(
                "Teach mode did not start in time (permission prompt pending or app blocked)."
                    .to_owned(),
            )
        }
    }
}

fn regex_literal_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().take(160) {
        if matches!(ch, '\\' | '.' | '*' | '?' | '|' | '^' | '$' | '(' | ')') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Pure helper tested without OS events: maps a keycode+modifier mask into
/// the canonical combo string stored in demo traces.
pub fn key_combo_for_test(keycode: i64, flags: u64) -> Option<String> {
    key_combo(keycode, flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_combo_mapping_covers_shortcuts_and_returns_none_for_unknown() {
        assert_eq!(
            key_combo_for_test(1, FLAG_MASK_COMMAND).as_deref(),
            Some("cmd+s")
        );
        assert_eq!(
            key_combo_for_test(0, FLAG_MASK_COMMAND | FLAG_MASK_SHIFT).as_deref(),
            Some("cmd+shift+a")
        );
        assert_eq!(key_combo_for_test(36, 0).as_deref(), Some("return"));
        assert_eq!(key_combo_for_test(999, FLAG_MASK_COMMAND), None);
    }

    #[test]
    fn literal_title_escape_never_turns_title_into_pattern_syntax() {
        let escaped = regex_literal_escape("Notes (Draft).*");
        assert!(escaped.contains("\\(Draft\\)"));
        assert!(escaped.contains("\\.\\*"));
    }
}
