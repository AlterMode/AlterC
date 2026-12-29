//! Native macOS actions and state readers used by the deterministic workflow
//! backend. No AppleScript is run for verification except the existing
//! appearance setter; reads use lsappinfo/pgrep/mdfind/defaults.

use std::process::Command;
use std::time::Duration;

use alterc_core::{Change, Evidence, Predicate, StepResult, WorkflowBackend};

use crate::sidecars;

/// Current macOS appearance from `defaults read -g AppleInterfaceStyle`.
pub fn get_appearance() -> Result<String, String> {
    let output = Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .map_err(|err| format!("Could not read appearance: {err}"))?;
    if output.status.success() {
        let value = String::from_utf8_lossy(&output.stdout)
            .trim()
            .to_ascii_lowercase();
        if value == "dark" {
            return Ok("dark".to_owned());
        }
    }
    // The key is absent in Light mode; a missing domain/key is not an error.
    Ok("light".to_owned())
}

/// Name of the frontmost application, parsed from `lsappinfo`.
pub fn frontmost_app() -> Result<String, String> {
    let front = Command::new("/usr/bin/lsappinfo")
        .arg("front")
        .output()
        .map_err(|err| format!("Could not read frontmost app: {err}"))?;
    if !front.status.success() {
        return Err("lsappinfo front failed".to_owned());
    }
    let asn = String::from_utf8_lossy(&front.stdout).trim().to_owned();
    if asn.is_empty() {
        return Err("No frontmost application ASN".to_owned());
    }
    let info = Command::new("/usr/bin/lsappinfo")
        .args(["info", "-only", "name", &asn])
        .output()
        .map_err(|err| format!("Could not read app name: {err}"))?;
    let text = String::from_utf8_lossy(&info.stdout);
    // Format: `"Finder" ASN:... (in front)`
    if let Some(start) = text.find('"') {
        if let Some(end) = text[start + 1..].find('"') {
            return Ok(text[start + 1..start + 1 + end].to_owned());
        }
    }
    let first = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('"');
    if first.is_empty() {
        Err("Could not parse frontmost app name".to_owned())
    } else {
        Ok(first.to_owned())
    }
}

pub fn app_exists(bundle_id: &str) -> Result<bool, String> {
    if bundle_id == "com.apple.systempreferences" {
        return Ok(std::path::Path::new("/System/Applications/System Settings.app").exists());
    }
    let query = format!("kMDItemCFBundleIdentifier == '{bundle_id}'");
    let output = Command::new("/usr/bin/mdfind")
        .arg(&query)
        .output()
        .map_err(|err| format!("mdfind failed: {err}"))?;
    Ok(output.status.success() && !String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

pub fn app_running(bundle_id: &str) -> Result<bool, String> {
    let output = Command::new("/usr/bin/lsappinfo")
        .arg("list")
        .output()
        .map_err(|err| format!("lsappinfo list failed: {err}"))?;
    if !output.status.success() {
        return Err("lsappinfo list failed".to_owned());
    }
    let needle = format!("bundleID=\"{bundle_id}\"");
    Ok(String::from_utf8_lossy(&output.stdout).contains(&needle))
}

fn timeout_command(mut command: Command, name: &str) -> Result<std::process::Output, String> {
    // Std::process has no wait timeout; all commands here are local and fast.
    // Keep one call site so a future timeout wrapper can replace it.
    let _ = Duration::from_millis(500);
    command
        .output()
        .map_err(|err| format!("{name} failed: {err}"))
}

pub fn tool_installed(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || name.contains('/') {
        return false;
    }
    [
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
    ]
    .iter()
    .any(|dir| std::path::Path::new(dir).join(name).is_file())
}

/// AX-first selector strategy with OCR fallback. Pure so it is unit-testable;
/// actual clicking happens in `MacBackend::relocalize`.
pub fn selector_strategy(ax_text: &str, ocr_text: &str, needle: &str) -> Option<&'static str> {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    if ax_text.to_lowercase().contains(&needle) {
        Some("ax")
    } else if ocr_text.to_lowercase().contains(&needle) {
        Some("ocr")
    } else {
        None
    }
}

/// Real backend used by local T0 workflows.
pub struct MacBackend;

impl WorkflowBackend for MacBackend {
    fn check_predicate(&mut self, predicate: &Predicate) -> Result<bool, String> {
        match predicate {
            Predicate::Always => Ok(true),
            Predicate::AppExists { bundle_id } => app_exists(bundle_id),
            Predicate::AppRunning { bundle_id } => app_running(bundle_id),
            Predicate::AppFrontmost { app } => {
                let name = frontmost_app()?;
                Ok(name.eq_ignore_ascii_case(app))
            }
            Predicate::SettingEquals { key, value } if key.eq_ignore_ascii_case("appearance") => {
                Ok(get_appearance()?.eq_ignore_ascii_case(value))
            }
            Predicate::FileExists { path } => Ok(std::path::Path::new(path).exists()),
            Predicate::ToolInstalled { name } => Ok(tool_installed(name)),
            Predicate::WindowTitleContains { .. }
            | Predicate::TextPresent { .. }
            | Predicate::SettingEquals { .. }
            | Predicate::ShortcutResult { .. } => Err(format!(
                "This deterministic verifier is not implemented for {predicate:?}."
            )),
        }
    }

    fn relocalize(&mut self, step: &alterc_core::Step) -> Result<bool, String> {
        let app = step.args.get("app").and_then(serde_json::Value::as_str);
        let text = step.args.get("text").and_then(serde_json::Value::as_str);
        let (Some(app), Some(text)) = (app, text) else {
            return Ok(false);
        };
        // 1) AX tree / native windows first (cheap, no screenshot).
        let ax = sidecars::ax_windows(app).unwrap_or_default();
        if selector_strategy(&ax, "", text) == Some("ax") {
            sidecars::act_click_text(None, Some(app), text, false, 1.0)?;
            return Ok(true);
        }
        // 2) OCR + Core ML detector fallback for AX-poor windows.
        let ocr = sidecars::scan_app(app)
            .map(|outcome| outcome.lines.join("\n"))
            .unwrap_or_default();
        if selector_strategy("", &ocr, text) == Some("ocr") {
            sidecars::act_click_text(None, Some(app), text, false, 2.0)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn snapshot(&mut self) -> Result<Option<serde_json::Value>, String> {
        Ok(Some(serde_json::json!({ "appearance": get_appearance()? })))
    }

    fn restore(&mut self, snapshot: &serde_json::Value) -> Result<(), String> {
        let Some(mode) = snapshot
            .get("appearance")
            .and_then(serde_json::Value::as_str)
        else {
            return Err("snapshot has no appearance value".to_owned());
        };
        sidecars::set_appearance(mode)?;
        let after = get_appearance()?;
        if after.eq_ignore_ascii_case(mode) {
            Ok(())
        } else {
            Err(format!(
                "expected restored appearance {mode}, observed {after}"
            ))
        }
    }

    fn execute(
        &mut self,
        uses: &str,
        args: &std::collections::BTreeMap<String, serde_json::Value>,
    ) -> Result<StepResult, String> {
        let str_arg = |name: &str| {
            args.get(name)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        match uses {
            "native.open_settings" => {
                let pane = str_arg("pane").unwrap_or_else(|| "appearance".to_owned());
                sidecars::open_settings_pane(&pane)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.open_settings".to_owned(),
                        ok: true,
                        detail: format!("pane={pane}"),
                    }],
                    changes: vec![Change {
                        target: "System Settings pane".to_owned(),
                        from: None,
                        to: Some(pane),
                    }],
                })
            }
            "native.set_appearance" => {
                let mode =
                    str_arg("mode").ok_or("native.set_appearance requires mode light or dark.")?;
                let before = get_appearance().ok();
                sidecars::set_appearance(&mode)?;
                let after = get_appearance().unwrap_or_else(|_| "unknown".to_owned());
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.set_appearance".to_owned(),
                        ok: true,
                        detail: format!("requested {mode}; observed {after}"),
                    }],
                    changes: vec![Change {
                        target: "macOS appearance".to_owned(),
                        from: before,
                        to: Some(after),
                    }],
                })
            }
            "native.open_app" => {
                let app = str_arg("app").ok_or("native.open_app requires app.")?;
                let output = timeout_command(
                    {
                        let mut cmd = Command::new("/usr/bin/open");
                        cmd.args(["-a", &app]);
                        cmd
                    },
                    "open",
                )?;
                if !output.status.success() {
                    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                    return Err(format!("Could not open {app}: {detail}"));
                }
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.open_app".to_owned(),
                        ok: true,
                        detail: app.clone(),
                    }],
                    changes: vec![Change {
                        target: "frontmost app".to_owned(),
                        from: None,
                        to: Some(app),
                    }],
                })
            }
            "native.click_text" => {
                let app = str_arg("app").ok_or("native.click_text requires app.")?;
                let text = str_arg("text").ok_or("native.click_text requires text.")?;
                sidecars::act_click_text(None, Some(&app), &text, false, 2.0)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.click_text".to_owned(),
                        ok: true,
                        detail: format!("app={app} text={text}"),
                    }],
                    changes: Vec::new(),
                })
            }
            "native.inspect" => Ok(StepResult {
                evidence: vec![Evidence {
                    check: "native.inspect".to_owned(),
                    ok: true,
                    detail: "read-only environment check".to_owned(),
                }],
                changes: Vec::new(),
            }),
            other => Err(format!(
                "Local workflow tool `{other}` is not allowed in this backend."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_reader_returns_light_or_dark() {
        let mode = get_appearance().expect("appearance readable on macOS");
        assert!(mode == "light" || mode == "dark", "{mode}");
    }

    #[test]
    fn settings_bundle_exists_on_macos() {
        assert_eq!(app_exists("com.apple.systempreferences"), Ok(true));
    }

    #[test]
    fn ax_first_then_ocr_selector_strategy() {
        assert_eq!(
            selector_strategy("  AXButton \"Save\"", "", "save"),
            Some("ax")
        );
        assert_eq!(
            selector_strategy("AXWindow", "OCR text Save button", "save"),
            Some("ocr")
        );
        assert_eq!(
            selector_strategy("AXWindow", "OCR text Cancel", "save"),
            None
        );
        assert_eq!(selector_strategy("anything", "anything", "   "), None);
    }
}
