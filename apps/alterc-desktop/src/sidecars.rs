//! Thin platform layer for the initial macOS build.
//!
//! The app does not link any GPL code or bundle speech models. It shells out to
//! the four Swift sidecars from the original local-eyes 1.2.0 release when
//! they are available in the app bundle (`Contents/Resources/bin`), falling
//! back to `~/.local/bin` for `cargo run` during development.

use std::path::PathBuf;
use std::process::Command;

pub struct ScanOutcome {
    pub ok: bool,
    pub lines: Vec<String>,
}

/// Locate a sidecar in the app bundle first, then in `~/.local/bin`.
fn sidecar_path(name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(macos_dir) = exe.parent() {
            if let Some(contents) = macos_dir.parent() {
                let bundled = contents.join("Resources").join("bin").join(name);
                if bundled.is_file() {
                    return Some(bundled);
                }
            }
        }
    }
    let home = std::env::var_os("HOME")?;
    let installed = PathBuf::from(home).join(".local/bin").join(name);
    if installed.is_file() {
        Some(installed)
    } else {
        None
    }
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

/// Read a window using the bundled `ui-scan` helper and return compact lines.
pub fn scan_app(app: &str) -> Result<ScanOutcome, String> {
    let Some(bin) = sidecar_path("ui-scan") else {
        return Err(format!(
            "ui-scan was not found in the app bundle or ~/.local/bin.\nBuild the bundle with `apps/alterc-desktop/scripts/bundle_macos.sh` so the four sidecars and the 5.2 MB detector are included.\nYou can still use `help`, `recipe list`, and `mode` without it."
        ));
    };

    let mut cmd = Command::new(&bin);
    cmd.args(["--app", app, "--compact", "--limit", "14"]);
    if let Some(model) = bundled_model() {
        cmd.env("LOCAL_EYES_MODEL", model);
    }

    let output = cmd
        .output()
        .map_err(|err| format!("Could not start ui-scan ({}): {err}", bin.display()))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        let mut lines = vec![format!("ui-scan exited with {}.", output.status)];
        for line in stderr.lines().chain(stdout.lines()).take(8) {
            if !line.trim().is_empty() {
                lines.push(line.trim().to_owned());
            }
        }
        return Ok(ScanOutcome { ok: false, lines });
    }

    let mut lines: Vec<String> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(16)
        .map(|line| truncate(line.trim(), 110))
        .collect();

    if lines.is_empty() {
        lines.push(format!("No elements returned for `{app}`."));
    }

    Ok(ScanOutcome { ok: true, lines })
}

fn truncate(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_owned()
    } else {
        let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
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
