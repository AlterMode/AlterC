//! Thin macOS platform layer: bundled Swift sidecars, `alterc-system`, and
//! small `/usr/bin/open` helpers.
//!
//! Nothing here links GPL code or bundles speech models. The four `ui-*`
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
    let Some(bin) = sidecar_path("ui-scan") else {
        return Err(
            "ui-scan was not found in the app bundle or ~/.local/bin.\nRun `./scripts/install.sh` (or rebuild the bundle) so the sidecars are available."
                .to_owned(),
        );
    };
    let mut cmd = Command::new(&bin);
    cmd.args(["--app", app, "--compact", "--limit", "16"]);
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
        .take(18)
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
    let id = window_id_for(window_id, app)?;
    act_steps(
        &id,
        serde_json::json!([{"waitText": text, "timeout": timeout}]),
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
    cmd.args(["launch", path, "--wait-ax"]);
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
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{anchor}");
    open_url(&url)
}

/// `alterc-system status` as parsed JSON.
pub fn system_status() -> Result<serde_json::Value, String> {
    let Some(bin) = sidecar_path("alterc-system") else {
        return Err(
            "alterc-system helper was not found in the app bundle or ~/.local/bin.".to_owned(),
        );
    };
    let output = Command::new(bin)
        .arg("status")
        .output()
        .map_err(|err| format!("Could not start alterc-system: {err}"))?;
    if !output.status.success() {
        return Err(format!("alterc-system exited with {}.", output.status));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .unwrap_or("");
    serde_json::from_str(line).map_err(|err| format!("Bad status JSON: {err}"))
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
