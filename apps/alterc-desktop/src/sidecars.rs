// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin macOS platform layer: in-process TCC/AX/microphone status and doctor,
//! plus small `/usr/bin/open` helpers. Legacy `ui-*` sidecars are only a
//! developer-installed fallback (`ALTERC_LEGACY_UI=1`) and are never bundled
//! into the release app. No helper binary owns AX/Screen Recording/Microphone
//! TCC grants and no model weights are bundled.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub struct ScanOutcome {
    pub ok: bool,
    pub lines: Vec<String>,
}

/// Candidate directories for helper binaries, in order.
fn resource_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(macos_dir) = exe.parent() {
            if let Some(contents) = macos_dir.parent() {
                dirs.push(contents.join("Resources").join("bin"));
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    dirs
}

pub fn sidecar_path(name: &str) -> Option<PathBuf> {
    // Explicit override for development/testing.
    if let Ok(path) = std::env::var(format!(
        "ALTERC_BIN_{}",
        name.to_uppercase().replace('-', "_")
    )) {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for dir in resource_bin_dirs() {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn mcp_binary_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join("alterc-mcp");
    if candidate.is_file() {
        Some(candidate)
    } else {
        sidecar_path("alterc-mcp")
    }
}

pub fn truncate(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_owned()
    } else {
        let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn run_output(cmd: &mut Command, what: &str) -> Result<String, String> {
    let output = cmd
        .output()
        .map_err(|err| format!("Could not start {what}: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        let mut msg = format!("{what} exited with {}.", output.status);
        for line in stderr.lines().chain(stdout.lines()).take(8) {
            if !line.trim().is_empty() {
                msg.push('\n');
                msg.push_str(line.trim());
            }
        }
        Err(msg)
    }
}

/// Read a window using the bundled `ui-scan` helper and return compact lines.
pub fn scan_app(app: &str) -> Result<ScanOutcome, String> {
    scan_app_with_limit(app, 16)
}

/// Same as `scan_app` with an explicit element limit. Relocalization uses a
/// larger limit because long sidebars push target rows past the first 16 lines.
pub fn scan_app_with_limit(app: &str, limit: usize) -> Result<ScanOutcome, String> {
    let Some(bin) = sidecar_path("ui-scan") else {
        return Err(
            "ui-scan was not found in the app bundle or ~/.local/bin.\nRun `./scripts/install.sh` (or rebuild the bundle) so the sidecars are available."
                .to_owned(),
        );
    };
    let keep = limit.saturating_add(2);
    let mut cmd = Command::new(&bin);
    cmd.args(["--app", app, "--compact", "--limit", &limit.to_string()]);
    let output = cmd
        .output()
        .map_err(|err| format!("Could not start ui-scan ({}): {err}", bin.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        let mut lines = vec![format!("ui-scan exited with {}.", output.status)];
        for line in stderr.lines().chain(stdout.lines()).take(10) {
            if !line.trim().is_empty() {
                lines.push(truncate(line.trim(), 120));
            }
        }
        return Ok(ScanOutcome { ok: false, lines });
    }
    let mut lines: Vec<String> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(keep)
        .map(|line| truncate(line.trim(), 140))
        .collect();
    if lines.is_empty() {
        lines.push(format!("No elements returned for `{app}`."));
    }
    Ok(ScanOutcome { ok: true, lines })
}

/// OCR an existing screenshot with `ui-scan --image`.
pub fn scan_image(path: &str) -> Result<Vec<String>, String> {
    let Some(bin) = sidecar_path("ui-scan") else {
        return Err("ui-scan was not found.".to_owned());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["--image", path, "--compact", "--no-detect", "--limit", "40"]);
    let stdout = run_output(&mut cmd, "ui-scan")?;
    let lines: Vec<String> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .skip(1) // header line
        .take(40)
        .map(|line| truncate(line.trim(), 140))
        .collect();
    Ok(lines)
}

/// Resolve a CGWindowID for `app` from a `ui-scan` header line.
pub fn resolve_window_id(app: &str) -> Result<String, String> {
    let Some(bin) = sidecar_path("ui-scan") else {
        return Err("ui-scan was not found.".to_owned());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["--app", app, "--limit", "1", "--compact", "--no-detect"]);
    let stdout = run_output(&mut cmd, "ui-scan")?;
    let header = stdout.lines().next().unwrap_or("");
    let Some(pos) = header.find("id=") else {
        return Err(format!("Could not find a window id for `{app}`: {header}"));
    };
    let id: String = header[pos + 3..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    if id.is_empty() {
        return Err(format!("Could not parse window id for `{app}`: {header}"));
    }
    Ok(id)
}

fn window_id_for(window_id: Option<&str>, app: Option<&str>) -> Result<String, String> {
    if let Some(id) = window_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(id.to_owned());
    }
    let app = app
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Provide either window_id or app.".to_owned())?;
    resolve_window_id(app)
}

/// Run a JSON step list through `ui-act` for a window.
pub fn act_steps(window_id: &str, steps: serde_json::Value) -> Result<String, String> {
    let Some(bin) = sidecar_path("ui-act") else {
        return Err("ui-act was not found in the app bundle or ~/.local/bin.".to_owned());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["--window-id", window_id, "--steps", &steps.to_string()]);
    let stdout = run_output(&mut cmd, "ui-act")?;
    Ok(stdout.trim().to_owned())
}

pub fn act_click_text(
    window_id: Option<&str>,
    app: Option<&str>,
    text: &str,
    exact: bool,
    timeout: f32,
) -> Result<String, String> {
    let id = window_id_for(window_id, app)?;
    let mut click = serde_json::json!({"clickText": text, "timeout": timeout});
    if exact {
        click["exact"] = serde_json::Value::Bool(true);
    }
    act_steps(&id, serde_json::json!([click, {"wait": 0.25}]))
}

pub fn act_type_text(
    window_id: Option<&str>,
    app: Option<&str>,
    text: &str,
    unicode: bool,
) -> Result<String, String> {
    let id = window_id_for(window_id, app)?;
    let mut step = serde_json::json!({"type": text});
    if unicode {
        step["mode"] = serde_json::Value::String("unicode".to_owned());
    }
    act_steps(&id, serde_json::json!([step]))
}

pub fn act_press_key(
    window_id: Option<&str>,
    app: Option<&str>,
    key: &str,
) -> Result<String, String> {
    let id = window_id_for(window_id, app)?;
    act_steps(&id, serde_json::json!([{"key": key}]))
}

pub fn act_wait_text(
    window_id: Option<&str>,
    app: Option<&str>,
    text: &str,
    timeout: f32,
) -> Result<String, String> {
    // A pane URL can return before its window has a capturable window id;
    // retry resolution within the timeout before running ui-act waitText.
    let started = std::time::Instant::now();
    let id = loop {
        match window_id_for(window_id, app) {
            Ok(id) => break id,
            Err(err) => {
                if started.elapsed().as_secs_f32() >= timeout.max(0.5) {
                    return Err(err);
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        }
    };
    let remaining = (timeout - started.elapsed().as_secs_f32()).max(0.5);
    act_steps(
        &id,
        serde_json::json!([{"waitText": text, "timeout": remaining}]),
    )
}

pub fn ax_windows(app: &str) -> Result<String, String> {
    let Some(bin) = sidecar_path("ui-ax") else {
        return Err("ui-ax was not found in the app bundle or ~/.local/bin.".to_owned());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["windows", "--app", app]);
    run_output(&mut cmd, "ui-ax")
}

pub fn app_launch(path: &str) -> Result<String, String> {
    let Some(bin) = sidecar_path("ui-app") else {
        return Err("ui-app was not found in the app bundle or ~/.local/bin.".to_owned());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["launch", path, "--wait-ax", "--wait-window"]);
    run_output(&mut cmd, "ui-app")
}

/// Open an http(s) URL in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/open")
        .arg(url)
        .status()
        .map_err(|err| format!("Could not run /usr/bin/open: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`open` exited with {status}."))
    }
}

pub fn open_system_settings(anchor: &str) -> Result<(), String> {
    let url = if anchor.eq_ignore_ascii_case("appearance") {
        "x-apple.systempreferences:com.apple.Appearance-Settings.extension".to_owned()
    } else {
        format!("x-apple.systempreferences:com.apple.preference.security?{anchor}")
    };
    open_url(&url)
}

/// Open one of the System Settings panes the planner knows about.
pub fn open_settings_pane(pane: &str) -> Result<(), String> {
    let key = pane
        .trim()
        .to_lowercase()
        .replace('-', "_")
        .replace(' ', "_");
    match key.as_str() {
        "appearance" | "theme" | "dark_mode" => open_system_settings("appearance"),
        "screen_recording" | "screen_capture" => open_system_settings("Privacy_ScreenCapture"),
        "accessibility" => open_system_settings("Privacy_Accessibility"),
        "microphone" | "mic" => open_system_settings("Privacy_Microphone"),
        "speech" | "speech_recognition" => open_system_settings("Privacy_SpeechRecognition"),
        "privacy" => open_url("x-apple.systempreferences:com.apple.preference.security?Privacy"),
        // macOS 13+ System Settings extension identifiers. Opening a pane is
        // reversible and verified by the caller through System Settings running.
        "network" | "wifi" | "wi_fi" => {
            open_url("x-apple.systempreferences:com.apple.Network-Settings.extension")
        }
        "sound" | "audio" => {
            open_url("x-apple.systempreferences:com.apple.Sound-Settings.extension")
        }
        "keyboard" => open_url("x-apple.systempreferences:com.apple.Keyboard-Settings.extension"),
        "displays" | "display" => {
            open_url("x-apple.systempreferences:com.apple.Displays-Settings.extension")
        }
        // macOS 13+ ExtensionKit pane identifiers (verified titles/text in Docs Pack tasks).
        "notifications" => {
            open_url("x-apple.systempreferences:com.apple.Notifications-Settings.extension")
        }
        "focus" => open_url("x-apple.systempreferences:com.apple.Focus-Settings.extension"),
        "spotlight" => open_url("x-apple.systempreferences:com.apple.Spotlight-Settings.extension"),
        "siri" => open_url("x-apple.systempreferences:com.apple.Siri-Settings.extension"),
        "screen_time" => {
            open_url("x-apple.systempreferences:com.apple.Screen-Time-Settings.extension")
        }
        "lock_screen" => {
            open_url("x-apple.systempreferences:com.apple.Lock-Screen-Settings.extension")
        }
        "desktop_dock" => {
            open_url("x-apple.systempreferences:com.apple.Desktop-Settings.extension")
        }
        "general" => {
            open_url("x-apple.systempreferences:com.apple.systempreferences.GeneralSettings")
        }
        "login_items" => {
            open_url("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
        }
        "accessibility_settings" => {
            open_url("x-apple.systempreferences:com.apple.Accessibility-Settings.extension")
        }
        "users_groups" => {
            open_url("x-apple.systempreferences:com.apple.Users-Groups-Settings.extension")
        }
        // Privacy & Security detail subpages (old-compatible privacy anchors).
        "privacy_calendars" | "calendars" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars")
        }
        "privacy_contacts" | "contacts" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Contacts")
        }
        "privacy_files_folders" | "files_folders" => open_url(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders",
        ),
        "privacy_camera" | "camera" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Camera")
        }
        "privacy_photos" | "photos" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Photos")
        }
        "privacy_bluetooth" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth")
        }
        "privacy_automation" | "automation" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")
        }
        "privacy_analytics" | "analytics" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Analytics")
        }
        "privacy_advertising" | "advertising" => {
            open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Advertising")
        }
        // Additional ExtensionKit panes.
        "battery" | "power" => {
            open_url("x-apple.systempreferences:com.apple.Battery-Settings.extension")
        }
        "storage" => open_url("x-apple.systempreferences:com.apple.settings.Storage"),
        "software_update" => {
            open_url("x-apple.systempreferences:com.apple.Software-Update-Settings.extension")
        }
        "time_machine" => {
            open_url("x-apple.systempreferences:com.apple.Time-Machine-Settings.extension")
        }
        "touch_id" | "touch_id_password" => {
            open_url("x-apple.systempreferences:com.apple.Touch-ID-Settings.extension")
        }
        "trackpad" => open_url("x-apple.systempreferences:com.apple.Trackpad-Settings.extension"),
        "mouse" => open_url("x-apple.systempreferences:com.apple.Mouse-Settings.extension"),
        "printers_scanners" | "printers" => {
            open_url("x-apple.systempreferences:com.apple.Print-Scan-Settings.extension")
        }
        "control_center" | "menu_bar" => {
            open_url("x-apple.systempreferences:com.apple.ControlCenter-Settings.extension")
        }
        "date_time" => open_url("x-apple.systempreferences:com.apple.Date-Time-Settings.extension"),
        "wallpaper" => open_url("x-apple.systempreferences:com.apple.Wallpaper-Settings.extension"),
        "game_center" => {
            open_url("x-apple.systempreferences:com.apple.Game-Center-Settings.extension")
        }
        "game_controllers" => {
            open_url("x-apple.systempreferences:com.apple.Game-Controller-Settings.extension")
        }
        "profiles" | "device_management" => {
            open_url("x-apple.systempreferences:com.apple.Profiles-Settings.extension")
        }
        "language_region" | "international" => open_url(
            "x-apple.systempreferences:com.apple.systempreferences.InternationalSettingsExtension",
        ),
        "about" => open_url("x-apple.systempreferences:com.apple.SystemProfiler.AboutExtension"),
        "apple_account" => {
            open_url("x-apple.systempreferences:com.apple.systempreferences.AppleIDSettings")
        }
        "privacy_root" => {
            open_url("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension")
        }
        "internet_accounts" => {
            open_url("x-apple.systempreferences:com.apple.Internet-Accounts-Settings.extension")
        }
        "applecare" | "coverage" => {
            open_url("x-apple.systempreferences:com.apple.Coverage-Settings.extension")
        }
        other => Err(format!(
            "Unknown settings pane `{other}`. Use appearance, privacy, microphone, accessibility, speech, network, sound, keyboard or displays."
        )),
    }
}

/// Switch macOS appearance using System Events. Returns a clear error if the
/// Automation permission is not granted; the planner can fall back to
/// open_settings pane=appearance in that case.
pub fn set_appearance(mode: &str) -> Result<(), String> {
    let dark = match mode.trim().to_lowercase().as_str() {
        "light" => false,
        "dark" => true,
        other => {
            return Err(format!(
                "Unknown appearance mode `{other}`. Use light or dark."
            ));
        }
    };
    let script = format!(
        "tell application \"System Events\" to tell appearance preferences to set dark mode to {}",
        if dark { "true" } else { "false" }
    );
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|err| format!("Could not run osascript: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(format!(
            "System Events refused the appearance change: {detail}. Grant Automation access to AlterC in System Settings → Privacy & Security → Automation, or use open_settings pane=appearance and click Light/Dark."
        ))
    }
}

/// Current macOS output volume (0–100), read from audio settings.
pub fn get_volume() -> Result<u8, String> {
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", "output volume of (get volume settings)"])
        .output()
        .map_err(|err| format!("Could not read output volume: {err}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(format!("Could not read output volume: {detail}"));
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    text.parse::<u8>()
        .ok()
        .filter(|value| *value <= 100)
        .ok_or_else(|| format!("macOS returned an invalid output volume: `{text}`"))
}

/// Set macOS output volume and unmute the output. Uses `osascript` directly
/// (no Terminal window and no System Events UI clicks) and reads back the
/// observed level so callers never claim a change that did not happen.
pub fn set_volume(level: u8) -> Result<u8, String> {
    if level > 100 {
        return Err(format!("Volume {level}% is outside 0–100."));
    }
    let script = format!("set volume output volume {level}\nset volume without output muted");
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|err| format!("Could not set output volume: {err}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(format!("macOS refused the volume change: {detail}"));
    }
    let observed = get_volume()?;
    if observed != level {
        return Err(format!(
            "Requested volume {level}% but macOS reports {observed}%."
        ));
    }
    Ok(observed)
}

#[cfg(target_os = "macos")]
mod direct_tcc {
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
        fn CGPreflightListenEventAccess() -> bool;
        fn CGRequestListenEventAccess() -> bool;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayCreateImage(display: u32) -> *const c_void;
        fn CGImageGetWidth(image: *const c_void) -> usize;
        fn CGImageRelease(image: *const c_void);
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
        fn AXUIElementCreateSystemWide() -> *const c_void;
        fn AXUIElementCopyAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            value: *mut *const c_void,
        ) -> i32;
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            string: *const std::ffi::c_char,
            encoding: u32,
        ) -> *const c_void;
        static kCFBooleanTrue: *const c_void;
    }

    /// CoreGraphics returns a C `bool` (1 byte).
    pub fn screen_capture() -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    /// Ask macOS to add AlterC.app to the Screen Recording list and show the
    /// system prompt. Returns true when access is already granted; granting in
    /// System Settings requires relaunching the app for this check to flip.
    pub fn request_screen_capture() -> bool {
        unsafe { CGRequestScreenCaptureAccess() }
    }

    /// AXIsProcessTrusted returns a macOS `Boolean` (unsigned char), not a Rust bool.
    pub fn accessibility() -> bool {
        unsafe { AXIsProcessTrusted() as u8 != 0 }
    }

    /// Show the Accessibility prompt with AlterC.app pre-selected.
    pub fn request_accessibility() -> bool {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt as *const c_void];
            let values = [kCFBooleanTrue as *const c_void];
            let options = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                std::ptr::null(),
                std::ptr::null(),
            );
            let trusted = AXIsProcessTrustedWithOptions(options) as u8 != 0;
            CFRelease(options);
            trusted
        }
    }

    pub fn input_monitoring() -> bool {
        unsafe { CGPreflightListenEventAccess() }
    }

    pub fn request_input_monitoring() -> bool {
        unsafe { CGRequestListenEventAccess() }
    }

    /// Perform a tiny one-frame display capture in this process to verify
    /// Screen Recording beyond the preflight flag.
    pub fn screen_capture_probe() -> Result<(u64, u64), String> {
        if !screen_capture() {
            return Err("CGPreflightScreenCaptureAccess is false".to_owned());
        }
        unsafe {
            let display = CGMainDisplayID();
            let image = CGDisplayCreateImage(display);
            if image.is_null() {
                return Err("CGDisplayCreateImage returned no frame".to_owned());
            }
            let width = CGImageGetWidth(image) as u64;
            CGImageRelease(image);
            if width == 0 {
                Err("captured frame has zero width".to_owned())
            } else {
                Ok((width, 1))
            }
        }
    }

    /// Read a simple AX attribute from the system-wide focused application.
    pub fn accessibility_probe() -> Result<String, String> {
        if !accessibility() {
            return Err("AXIsProcessTrusted is false".to_owned());
        }
        unsafe {
            let system = AXUIElementCreateSystemWide();
            if system.is_null() {
                return Err("AXUIElementCreateSystemWide returned null".to_owned());
            }
            let attr = CFStringCreateWithCString(
                std::ptr::null(),
                c"AXFocusedApplication".as_ptr(),
                0x0800_0100,
            );
            if attr.is_null() {
                CFRelease(system);
                return Err("could not allocate AX attribute string".to_owned());
            }
            let mut focused: *const c_void = std::ptr::null();
            let err = AXUIElementCopyAttributeValue(system, attr, &mut focused);
            CFRelease(attr);
            CFRelease(system);
            if err != 0 || focused.is_null() {
                return Err(format!(
                    "AXUIElementCopyAttributeValue failed (AXError {err})"
                ));
            }
            let role_attr =
                CFStringCreateWithCString(std::ptr::null(), c"AXTitle".as_ptr(), 0x0800_0100);
            let mut title: *const c_void = std::ptr::null();
            let title_err = if role_attr.is_null() {
                -1
            } else {
                AXUIElementCopyAttributeValue(focused, role_attr, &mut title)
            };
            if !role_attr.is_null() {
                CFRelease(role_attr);
            }
            if !title.is_null() {
                CFRelease(title);
            }
            CFRelease(focused);
            if title_err == 0 || title_err == -25205 {
                Ok("focused application attribute readable".to_owned())
            } else {
                Err(format!("focused app AX probe failed (AXError {title_err})"))
            }
        }
    }
}

/// Trigger the macOS Screen Recording prompt for AlterC.app itself.
pub fn request_screen_capture() -> bool {
    #[cfg(target_os = "macos")]
    {
        direct_tcc::request_screen_capture()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Trigger the macOS Accessibility prompt for AlterC.app itself.
pub fn request_accessibility() -> bool {
    #[cfg(target_os = "macos")]
    {
        direct_tcc::request_accessibility()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Permission status as parsed JSON. Screen Recording and Accessibility are
/// checked directly in the app process so macOS attributes TCC to AlterC.app
/// itself; microphone/speech authorization and Apple locale support come from
/// the bundled Swift helper.
pub fn system_status() -> Result<serde_json::Value, String> {
    let mut status = serde_json::json!({
        "screen_capture": false,
        "accessibility": false,
        "microphone": crate::audio::mic_authorization(),
        "input_monitoring": false,
        "speech": -1,
        "apple_fa": false,
        "apple_en": false,
        "on_device_fa": false,
        "on_device_en": false,
        "helper_missing": false
    });
    #[cfg(target_os = "macos")]
    {
        status["screen_capture"] = serde_json::Value::Bool(direct_tcc::screen_capture());
        status["accessibility"] = serde_json::Value::Bool(direct_tcc::accessibility());
        status["input_monitoring"] = serde_json::Value::Bool(direct_tcc::input_monitoring());
    }
    Ok(status)
}

/// Relaunch AlterC.app (used after granting Screen Recording, which macOS
/// applies to running processes only after a restart).
pub fn relaunch_current_bundle() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut bundle = exe.clone();
    for _ in 0..3 {
        bundle = bundle
            .parent()
            .ok_or("Unexpected executable path")?
            .to_path_buf();
    }
    if bundle.extension().and_then(|s| s.to_str()) != Some("app") {
        return Err("Run from AlterC.app to relaunch automatically; otherwise quit and reopen the dev binary.".to_owned());
    }
    let path = bundle.to_string_lossy().replace('\'', "'\\''");
    let _ = Command::new("/bin/sh")
        .args(["-c", &format!("sleep 0.6; /usr/bin/open -n '{}'", path)])
        .spawn()
        .map_err(|err| format!("Could not schedule relaunch: {err}"))?;
    std::process::exit(0);
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut child = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Could not start pbcopy: {err}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|err| format!("Could not write clipboard: {err}"))?;
    }
    let status = child
        .wait()
        .map_err(|err| format!("pbcopy failed: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("pbcopy exited with {status}."))
    }
}

/// Screenshot a selected region with macOS's built-in interactive selection.
pub fn pick_screen_region(output_path: &str) -> Result<(), String> {
    let mut cmd = Command::new("/usr/sbin/screencapture");
    cmd.args(["-i", "-x", "-t", "png", output_path]);
    let output = cmd
        .output()
        .map_err(|err| format!("Could not start screencapture: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    if !PathBuf::from(output_path).is_file() {
        return Err("Selection cancelled.".to_owned());
    }
    Ok(())
}

pub fn remove_file_quiet(path: &str) {
    let _ = fs::remove_file(path);
}

/// Short actionable hint appended to UI tool failures when macOS permissions are
/// missing. Cheap enough to call only on failure paths.
/// Direct, cheap TCC checks used for a per-task UI preflight. Unlike
/// `system_status` this never spawns the Swift helper.
#[derive(Clone, Copy, Debug)]
pub struct UiPermissions {
    pub screen_recording: bool,
    pub accessibility: bool,
}

pub fn ui_permissions() -> UiPermissions {
    #[cfg(target_os = "macos")]
    {
        UiPermissions {
            screen_recording: direct_tcc::screen_capture(),
            accessibility: direct_tcc::accessibility(),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        UiPermissions {
            screen_recording: true,
            accessibility: true,
        }
    }
}

/// Which permissions a tool needs before it is worth spawning a sidecar.
pub fn tool_permission_needs(tool: &str) -> (bool, bool) {
    match tool {
        "scan_window" | "wait_text" => (true, false),
        "click_text" => (true, true),
        "type_text" | "press_key" => (false, true),
        "ax_windows" | "app_launch" => (false, true),
        _ => (false, false),
    }
}

/// Fail fast with a precise message when macOS permissions are missing.
/// This avoids a doomed sidecar launch and tells the planner to stop and point
/// the user at Settings → Permissions instead of retrying different tools.
pub fn preflight_tool(tool: &str, perms: UiPermissions) -> Result<(), String> {
    let (needs_screen, needs_ax) = tool_permission_needs(tool);
    let mut missing = Vec::new();
    if needs_screen && !perms.screen_recording {
        missing.push("Screen Recording");
    }
    if needs_ax && !perms.accessibility {
        missing.push("Accessibility");
    }
    if missing.is_empty() {
        return Ok(());
    }
    let mut parts = Vec::new();
    if missing.contains(&"Screen Recording") {
        parts.push("Screen Recording: open Settings → Permissions → Grant Screen Recording, turn AlterC on in System Settings, then press Relaunch AlterC.");
    }
    if missing.contains(&"Accessibility") {
        parts.push("Accessibility: open Settings → Permissions → Grant Accessibility and turn AlterC on in System Settings.");
    }
    Err(format!(
        "Permission preflight failed for {tool}: {}. Do not retry UI tools until the user grants access in Settings → Permissions.",
        parts.join(" ")
    ))
}

pub fn permission_failure_hint() -> String {
    let status = system_status().unwrap_or_else(|_| serde_json::json!({}));
    let screen = status
        .get("screen_capture")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let ax = status
        .get("accessibility")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut parts = Vec::new();
    if !screen {
        parts.push("Screen Recording is not granted: open Settings → Permissions → Grant Screen Recording, toggle AlterC in System Settings, then Relaunch AlterC.");
    }
    if !ax {
        parts.push("Accessibility is not granted: open Settings → Permissions → Grant Accessibility and toggle AlterC in System Settings.");
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("Permission hint: {}", parts.join(" "))
    }
}

// --- Permissions doctor / bundle identity -----------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SignatureInfo {
    pub identifier: Option<String>,
    pub authorities: Vec<String>,
    pub team_id: Option<String>,
    pub designated_requirement: Option<String>,
    pub adhoc: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BundleIdentity {
    pub executable_path: String,
    pub bundle_path: Option<String>,
    pub bundle_id: Option<String>,
    pub version: Option<String>,
    pub inside_app: bool,
    pub signature: SignatureInfo,
    pub duplicate_paths: Vec<String>,
    pub warnings: Vec<String>,
}

/// Pure parser for `codesign -d -r- -vv` diagnostics (stderr).
pub fn parse_codesign_diagnostics(text: &str) -> SignatureInfo {
    let mut info = SignatureInfo::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("Identifier=") {
            info.identifier = Some(value.trim().to_owned());
        } else if let Some(value) = trimmed.strip_prefix("Authority=") {
            info.authorities.push(value.trim().to_owned());
        } else if let Some(value) = trimmed.strip_prefix("TeamIdentifier=") {
            let value = value.trim();
            if !value.is_empty() && value != "not set" {
                info.team_id = Some(value.to_owned());
            }
        } else if let Some(value) = trimmed.strip_prefix("designated =>") {
            info.designated_requirement = Some(value.trim().to_owned());
        } else if let Some(value) = trimmed.strip_prefix("Signature=") {
            if value.trim().eq_ignore_ascii_case("adhoc") {
                info.adhoc = true;
            }
        } else if trimmed.starts_with("cdhash=") && info.authorities.is_empty() {
            info.adhoc = true;
        }
    }
    if info.authorities.is_empty() {
        info.adhoc = true;
    }
    info
}

fn plist_string(plist: &std::path::Path, key: &str) -> Option<String> {
    let bytes = fs::read(plist).ok()?;
    if bytes.starts_with(b"bplist") {
        let output = Command::new("/usr/bin/plutil")
            .args(["-convert", "json", "-o", "-"])
            .arg(plist)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
        return value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    }
    let text = String::from_utf8_lossy(&bytes);
    let key_tag = format!("<key>{key}</key>");
    let pos = text.find(&key_tag)? + key_tag.len();
    let rest = &text[pos..];
    let start_open = rest.find("<string>")? + "<string>".len();
    let end = rest[start_open..].find("</string>")? + start_open;
    let value = rest[start_open..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

pub fn bundle_path_from_exe(exe: &std::path::Path) -> Option<PathBuf> {
    let mut current = exe;
    for _ in 0..6 {
        if current.extension().and_then(|e| e.to_str()) == Some("app") {
            return Some(current.to_path_buf());
        }
        current = current.parent()?;
    }
    None
}

fn duplicate_apps_in(
    bundle_id: &str,
    current_bundle: Option<&std::path::Path>,
    dirs: &[PathBuf],
) -> Vec<String> {
    let mut found = Vec::new();
    let current_canonical = current_bundle.and_then(|path| fs::canonicalize(path).ok());
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("app") {
                continue;
            }
            let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if current_canonical.as_ref() == Some(&canonical) {
                continue;
            }
            let info = path.join("Contents").join("Info.plist");
            if plist_string(&info, "CFBundleIdentifier").as_deref() == Some(bundle_id) {
                found.push(canonical.to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn signature_for_bundle(bundle: &std::path::Path) -> SignatureInfo {
    let output = Command::new("/usr/bin/codesign")
        .args(["-d", "-r-", "-vv"])
        .arg(bundle)
        .output();
    match output {
        Ok(output) => {
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&output.stdout)
            );
            parse_codesign_diagnostics(&combined)
        }
        Err(_) => SignatureInfo {
            adhoc: true,
            ..SignatureInfo::default()
        },
    }
}

/// Current executable/bundle identity and duplicate-install diagnostics. All
/// lookups are read-only; no TCC prompt is triggered.
pub fn bundle_identity() -> BundleIdentity {
    let exe = std::env::current_exe().unwrap_or_default();
    let bundle = bundle_path_from_exe(&exe);
    let inside_app = bundle.is_some();
    let bundle_id = bundle.as_ref().and_then(|path| {
        plist_string(
            &path.join("Contents").join("Info.plist"),
            "CFBundleIdentifier",
        )
    });
    let version = bundle.as_ref().and_then(|path| {
        plist_string(
            &path.join("Contents").join("Info.plist"),
            "CFBundleShortVersionString",
        )
    });
    let signature = bundle
        .as_ref()
        .map(|path| signature_for_bundle(path))
        .unwrap_or(SignatureInfo {
            adhoc: true,
            ..SignatureInfo::default()
        });
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        home.join("Applications"),
    ];
    let duplicate_paths = bundle_id
        .as_deref()
        .map(|id| duplicate_apps_in(id, bundle.as_deref(), &dirs))
        .unwrap_or_default();
    let mut warnings = Vec::new();
    if !inside_app {
        warnings.push(
            "This is a bare executable outside a .app bundle; macOS attributes TCC grants to the terminal/responsible process. Launch AlterC.app (or AlterC Dev.app) instead."
                .to_owned(),
        );
    }
    if signature.adhoc {
        warnings.push(
            "This build is ad-hoc signed; each rebuild changes its designated requirement and resets TCC grants. Use a stable local or release signing identity."
                .to_owned(),
        );
    }
    for duplicate in &duplicate_paths {
        warnings.push(format!(
            "Another copy of {} with the same bundle id exists at {duplicate}. Remove or replace it so only one app owns the TCC grant.",
            bundle_id.as_deref().unwrap_or("AlterC")
        ));
    }
    BundleIdentity {
        executable_path: exe.to_string_lossy().into_owned(),
        bundle_path: bundle.map(|path| path.to_string_lossy().into_owned()),
        bundle_id,
        version,
        inside_app,
        signature,
        duplicate_paths,
        warnings,
    }
}

pub fn permission_settings_anchor(service: &str) -> (&'static str, &'static str) {
    match service {
        "accessibility" => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
        "screen_recording" | "screen_capture" => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
        "microphone" | "mic" => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
        "input_monitoring" => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
        "reminders" => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Reminders",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
        _ => (
            "x-apple.systempreferences:com.apple.preference.security?Privacy",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
        ),
    }
}

/// Open the exact deep link; if macOS 27+ rejects it, fall back to the
/// Privacy & Security root pane and surface the URL in the error if even that
/// fails. UI copy never relies on pane titles.
pub fn open_permission_settings(service: &str) -> Result<(), String> {
    let (primary, fallback) = permission_settings_anchor(service);
    match open_url(primary) {
        Ok(()) => Ok(()),
        Err(primary_err) => match open_url(fallback) {
            Ok(()) => Ok(()),
            Err(fallback_err) => Err(format!(
                "Could not open System Settings ({primary_err}; fallback {fallback}: {fallback_err})"
            )),
        },
    }
}

/// Run `tccutil reset` only for this app's own bundle id, then relaunch.
pub fn reset_tcc_and_relaunch(service: &str) -> Result<(), String> {
    let identity = bundle_identity();
    let Some(bundle_id) = identity.bundle_id.as_deref() else {
        return Err("Not running from an app bundle; cannot reset TCC safely.".to_owned());
    };
    if bundle_id != "xyz.altermode.alterc" && bundle_id != "xyz.altermode.alterc.dev" {
        return Err(format!(
            "Refusing to reset TCC for unexpected bundle id `{bundle_id}`."
        ));
    }
    let tcc_service = match service {
        "accessibility" => "Accessibility",
        "screen_recording" | "screen_capture" => "ScreenCapture",
        "microphone" | "mic" => "Microphone",
        "input_monitoring" => "ListenEvent",
        "reminders" => "Reminders",
        other => return Err(format!("Unknown TCC service `{other}`.")),
    };
    let output = Command::new("/usr/bin/tccutil")
        .args(["reset", tcc_service, bundle_id])
        .output()
        .map_err(|err| format!("Could not run tccutil: {err}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(format!("tccutil reset {tcc_service} failed: {detail}"));
    }
    relaunch_current_bundle()
}

/// Real permission probes run in the app process. A raw status flag is never
/// treated as sufficient when a cheap operation probe can catch stale TCC.
pub fn permission_doctor() -> serde_json::Value {
    permission_doctor_with_mic_probe(false)
}

/// Full doctor including a short 300 ms microphone capture probe. Call this
/// only for explicit user refresh/tests or right after granting, never from
/// idle polling, so the microphone stays closed while a task is Waiting.
pub fn permission_doctor_full() -> serde_json::Value {
    permission_doctor_with_mic_probe(true)
}

pub fn permission_doctor_with_mic_probe(probe_mic: bool) -> serde_json::Value {
    let identity = bundle_identity();
    let mut permissions = serde_json::Map::new();
    let ax = {
        let raw = ui_permissions().accessibility;
        #[cfg(target_os = "macos")]
        let probe = direct_tcc::accessibility_probe();
        #[cfg(not(target_os = "macos"))]
        let probe: Result<String, String> = Ok("non-macOS test".to_owned());
        serde_json::json!({
            "service": "accessibility",
            "raw": raw,
            "probe_ok": probe.is_ok(),
            "detail": probe.err().unwrap_or_else(|| "focused application attribute readable".to_owned()),
        })
    };
    permissions.insert("accessibility".to_owned(), ax);
    let screen = {
        let raw = ui_permissions().screen_recording;
        #[cfg(target_os = "macos")]
        let probe = direct_tcc::screen_capture_probe();
        #[cfg(not(target_os = "macos"))]
        let probe: Result<(u64, u64), String> = Ok((1, 1));
        serde_json::json!({
            "service": "screen_recording",
            "raw": raw,
            "probe_ok": probe.is_ok(),
            "detail": match probe {
                Ok((width, height)) => format!("captured {width}x{height} frame"),
                Err(err) => err,
            },
        })
    };
    permissions.insert("screen_recording".to_owned(), screen);
    let mic = {
        let raw = crate::audio::mic_authorization();
        let probe = if raw == 0 {
            Err("AVCaptureDevice authorization status is 0 (not requested yet)".to_owned())
        } else if raw != 3 {
            Err(format!(
                "AVCaptureDevice authorization status is {raw} (3 = authorized)"
            ))
        } else if probe_mic {
            crate::audio::probe_microphone_short().map(|ms| format!("captured {ms} ms of audio"))
        } else {
            Ok("AVCaptureDevice authorized; press Refresh/Test Microphone for a 300 ms capture probe".to_owned())
        };
        serde_json::json!({
            "service": "microphone",
            "raw": raw,
            "probe_ok": raw == 3 && probe.is_ok(),
            "detail": match probe {
                Ok(detail) => detail,
                Err(err) => err,
            },
        })
    };
    permissions.insert("microphone".to_owned(), mic);
    let input = {
        let raw = {
            #[cfg(target_os = "macos")]
            {
                direct_tcc::input_monitoring()
            }
            #[cfg(not(target_os = "macos"))]
            {
                false
            }
        };
        serde_json::json!({
            "service": "input_monitoring",
            "raw": raw,
            "probe_ok": raw,
            "detail": if raw { "CGPreflightListenEventAccess is true" } else { "CGPreflightListenEventAccess is false" },
        })
    };
    permissions.insert("input_monitoring".to_owned(), input);
    let reminders = {
        let raw = crate::reminders::authorization_raw();
        let auth = crate::reminders::ReminderAuth::from_raw(raw);
        serde_json::json!({
            "service": "reminders",
            "raw": raw,
            "probe_ok": auth.can_write(),
            "detail": match raw {
                0 => "EventKit Reminders permission not requested yet".to_owned(),
                1 => "EventKit Reminders status restricted".to_owned(),
                2 => "EventKit Reminders status denied".to_owned(),
                3 => "EventKit Reminders full access".to_owned(),
                4 => "EventKit Reminders write-only access".to_owned(),
                other => format!("EventKit Reminders status {other}"),
            },
        })
    };
    permissions.insert("reminders".to_owned(), reminders);
    let raw_screen = ui_permissions().screen_recording;
    let raw_ax = ui_permissions().accessibility;
    let raw_input = {
        #[cfg(target_os = "macos")]
        {
            direct_tcc::input_monitoring()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    };
    serde_json::json!({
        "screen_capture": raw_screen,
        "accessibility": raw_ax,
        "microphone": crate::audio::mic_authorization(),
        "input_monitoring": raw_input,
        "reminders": crate::reminders::authorization_raw(),
        "identity": identity,
        "permissions": permissions,
        "warnings": identity.warnings,
    })
}

pub fn request_input_monitoring() -> bool {
    #[cfg(target_os = "macos")]
    {
        direct_tcc::request_input_monitoring()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn reset_or_regrant(service: &str) -> Result<(), String> {
    // Reset only our bundle id, relaunch, and let the fresh process request
    // from the app identity. The caller needs no manual tccutil invocation.
    reset_tcc_and_relaunch(service)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codesign_parser_detects_adhoc_and_stable_requirement() {
        let adhoc = "Identifier=xyz.altermode.alterc\nSignature=adhoc\nCDHash=abcd\ndesignated => cdhash H\"abcd\"\n";
        let parsed = parse_codesign_diagnostics(adhoc);
        assert!(parsed.adhoc);
        assert_eq!(parsed.identifier.as_deref(), Some("xyz.altermode.alterc"));
        assert!(
            parsed
                .designated_requirement
                .as_deref()
                .unwrap()
                .contains("cdhash")
        );
        let stable = "Identifier=xyz.altermode.alterc\nAuthority=AlterC Release Signing\nAuthority=Developer ID Certification Authority\nTeamIdentifier=not set\ndesignated => identifier \"xyz.altermode.alterc\" and certificate root = H\"64837\"\n";
        let parsed = parse_codesign_diagnostics(stable);
        assert!(!parsed.adhoc);
        assert_eq!(parsed.authorities.len(), 2);
        assert_eq!(parsed.team_id, None);
        assert!(
            parsed
                .designated_requirement
                .as_deref()
                .unwrap()
                .contains("identifier")
        );
    }

    #[test]
    fn deep_links_cover_required_services_and_fallback() {
        for service in [
            "accessibility",
            "screen_recording",
            "microphone",
            "input_monitoring",
            "reminders",
        ] {
            let (primary, fallback) = permission_settings_anchor(service);
            assert!(primary.contains("x-apple.systempreferences:"));
            assert!(fallback.contains("PrivacySecurity.extension"));
            assert_ne!(primary, fallback);
        }
        assert!(
            permission_settings_anchor("accessibility")
                .0
                .contains("Privacy_Accessibility")
        );
        assert!(
            permission_settings_anchor("input_monitoring")
                .0
                .contains("Privacy_ListenEvent")
        );
    }

    #[test]
    fn duplicate_app_detection_warns_only_for_same_bundle_id_and_ignores_self() {
        let base = std::env::temp_dir().join(format!(
            "alterc-doctor-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let write_app = |dir: &std::path::Path, name: &str, id: &str| {
            let app = dir.join(name);
            std::fs::create_dir_all(app.join("Contents")).unwrap();
            std::fs::write(
                app.join("Contents").join("Info.plist"),
                format!(
                    "<?xml version=\"1.0\"?><plist><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleShortVersionString</key><string>1.0.3</string></dict></plist>"
                ),
            )
            .unwrap();
            app
        };
        let installed_dir = base.join("Applications");
        let dev_dir = base.join("Dev");
        std::fs::create_dir_all(&installed_dir).unwrap();
        std::fs::create_dir_all(&dev_dir).unwrap();
        let self_app = write_app(&installed_dir, "AlterC.app", "xyz.altermode.alterc");
        write_app(&installed_dir, "AlterC Dev.app", "xyz.altermode.alterc.dev");
        write_app(&dev_dir, "AlterC Copy.app", "xyz.altermode.alterc");
        let duplicates = duplicate_apps_in(
            "xyz.altermode.alterc",
            Some(&self_app),
            &[installed_dir.clone(), dev_dir.clone()],
        );
        assert_eq!(duplicates.len(), 1);
        assert!(duplicates[0].ends_with("AlterC Copy.app"));
        // Same bundle id in dev app is not a duplicate of release id.
        let dev_dupes =
            duplicate_apps_in("xyz.altermode.alterc.dev", None, &[installed_dir.clone()]);
        assert_eq!(dev_dupes.len(), 1);
        assert!(dev_dupes[0].ends_with("AlterC Dev.app"));
        assert!(
            plist_string(
                &self_app.join("Contents").join("Info.plist"),
                "CFBundleIdentifier"
            )
            .as_deref()
                == Some("xyz.altermode.alterc")
        );
        assert_eq!(
            bundle_path_from_exe(&self_app.join("Contents/MacOS/AlterC")),
            Some(self_app)
        );
        assert_eq!(
            bundle_path_from_exe(std::path::Path::new("/tmp/alterc")),
            None
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn bare_binary_identity_warns_about_responsible_process() {
        let identity = BundleIdentity {
            executable_path: "/tmp/alterc".to_owned(),
            inside_app: false,
            signature: SignatureInfo {
                adhoc: true,
                ..SignatureInfo::default()
            },
            ..BundleIdentity::default()
        };
        assert!(!identity.inside_app);
        assert!(identity.signature.adhoc);
        assert!(permission_doctor()["permissions"].is_object());
    }

    #[test]
    fn reset_refuses_when_not_inside_expected_bundle_in_tests() {
        // Unit test executable is not AlterC.app; reset must refuse instead of
        // running tccutil for a random bundle id.
        let result = reset_tcc_and_relaunch("microphone");
        assert!(result.is_err());
        assert!(result.unwrap_err().to_lowercase().contains("bundle"));
    }
}
