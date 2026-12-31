// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin macOS platform layer: bundled Swift sidecars, `alterc-system`, and
//! small `/usr/bin/open` helpers.
//!
//! Nothing here links legacy speech-recognition code or bundles speech models. The four `ui-*`
//! sidecars come from the original local-eyes 1.2.0 release; `alterc-system`
//! is the Swift speech/permission helper built by the macOS bundler.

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

/// Optional bundled Core ML detector for `ui-scan`.
fn bundled_model() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos_dir = exe.parent()?;
    let contents = macos_dir.parent()?;
    let resources = contents.join("Resources");
    for candidate in [
        resources.join("models").join("model.mlmodelc"),
        resources.join("models").join("model.mlpackage"),
    ] {
        if candidate.exists() {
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
    if let Some(model) = bundled_model() {
        cmd.env("LOCAL_EYES_MODEL", model);
    }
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
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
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

/// Ask macOS for Microphone access through the same signed helper that later
/// records, and return the resulting AVCaptureDevice authorization value
/// (3 = authorized, 2 = denied, 1 = restricted, 0 = not determined).
pub fn request_microphone() -> Result<i64, String> {
    #[cfg(target_os = "macos")]
    {
        let bin = sidecar_path("alterc-system")
            .ok_or_else(|| "Microphone helper is missing from this build.".to_owned())?;
        let output = Command::new(&bin)
            .arg("request-microphone")
            .output()
            .map_err(|err| format!("Could not run microphone request: {err}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(format!("Microphone request failed: {detail}"));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .rev()
            .find(|line| line.trim_start().starts_with('{'))
            .ok_or_else(|| "Microphone helper returned no status.".to_owned())?;
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|err| format!("Microphone helper JSON invalid: {err}"))?;
        value
            .get("microphone")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| "Microphone helper returned no microphone status field.".to_owned())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Microphone authorization is only implemented on macOS.".to_owned())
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
        "microphone": -1,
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
    }
    if let Some(bin) = sidecar_path("alterc-system") {
        if let Ok(output) = Command::new(bin).arg("status").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(line) = text.lines().rev().find(|l| l.trim_start().starts_with('{')) {
                    if let Ok(helper) = serde_json::from_str::<serde_json::Value>(line) {
                        if let Some(obj) = helper.as_object() {
                            for (k, v) in obj {
                                if k == "screen_capture" || k == "accessibility" {
                                    continue;
                                }
                                status[k] = v.clone();
                            }
                        }
                    }
                }
            }
        }
    } else {
        status["helper_missing"] = serde_json::Value::Bool(true);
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
