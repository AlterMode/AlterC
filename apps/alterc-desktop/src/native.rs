// SPDX-License-Identifier: AGPL-3.0-or-later
//! Native macOS actions and state readers used by the deterministic workflow
//! backend. No AppleScript is run for verification except the existing
//! appearance setter; reads use lsappinfo/pgrep/mdfind/defaults.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use alterc_core::{Change, Evidence, Predicate, StepResult, WorkflowBackend};

use crate::config_store;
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

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelectorStore {
    #[serde(default)]
    pub selectors: BTreeMap<String, String>,
}
impl SelectorStore {
    pub fn path() -> PathBuf {
        config_store::data_dir().join("selectors.json")
    }
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
    fn key(app: &str, text: &str) -> String {
        format!(
            "{}::{}",
            app.trim().to_lowercase(),
            text.trim().to_lowercase()
        )
    }
    pub fn get(&self, app: &str, text: &str) -> Option<&str> {
        self.selectors
            .get(&Self::key(app, text))
            .map(String::as_str)
    }
    pub fn insert(&mut self, app: &str, text: &str, strategy: &str) -> Result<(), String> {
        self.selectors
            .insert(Self::key(app, text), strategy.to_owned());
        self.save(&Self::path())
    }
}
fn read_check(args: &BTreeMap<String, serde_json::Value>) -> Result<StepResult, String> {
    let detail = if let Some(path) = args.get("path").and_then(serde_json::Value::as_str) {
        format!("file {path} exists={}", Path::new(path).exists())
    } else if let Some(tool) = args.get("tool").and_then(serde_json::Value::as_str) {
        format!("tool {tool} installed={}", tool_installed(tool))
    } else if let Some(app) = args.get("app").and_then(serde_json::Value::as_str) {
        format!("app {app} exists={}", app_exists(app).unwrap_or(false))
    } else {
        "read-only environment check".to_owned()
    };
    Ok(StepResult {
        evidence: vec![Evidence {
            check: "native.inspect".to_owned(),
            ok: true,
            detail: format!("{detail} [worker {:?}]", std::thread::current().id()),
        }],
        changes: Vec::new(),
    })
}

/// Window id from a `ui-scan` compact header (`# window ... id=13958 ...`).
fn scan_window_id(lines: &[String]) -> Option<String> {
    let header = lines
        .iter()
        .find(|line| line.trim_start().starts_with('#'))?;
    let pos = header.find("id=")?;
    let digits: String = header[pos + 3..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    (!digits.is_empty()).then_some(digits)
}

fn quoted_label(line: &str) -> Option<&str> {
    let start = line.find('"')? + 1;
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Click center (`c=x,y`) of the OCR/control line whose quoted label matches.
/// Exact matching compares the quoted label; otherwise substring. Used to
/// click directly from the same `ui-scan` pass for relocalization instead of
/// re-scanning inside ui-act clickText (which misses rows lower in long lists).
fn scan_target_center(
    lines: &[String],
    needle: &str,
    exact: bool,
    prefer_left: bool,
) -> Option<(f32, f32)> {
    let needle = needle.trim();
    if needle.is_empty() {
        return None;
    }
    let needle_lower = needle.to_lowercase();
    let mut best_left: Option<(f32, f32)> = None;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(label) = quoted_label(trimmed) else {
            continue;
        };
        // OCR sometimes includes a leading bullet/selection glyph in the
        // quoted label (for example `"• Desktop & Dock"`); strip decorative
        // leading bullets and whitespace before exact matching.
        let cleaned = label
            .trim()
            .trim_start_matches(|ch: char| {
                ch.is_whitespace() || matches!(ch, '•' | '·' | '●' | '○' | '◦' | '▪' | '▫')
            })
            .trim();
        let matches = if exact {
            cleaned.eq_ignore_ascii_case(needle)
        } else {
            cleaned.to_lowercase().contains(&needle_lower)
        };
        if !matches {
            continue;
        }
        let Some(pos) = trimmed.find(" c=") else {
            continue;
        };
        let center = trimmed[pos + 3..].split([' ', '|']).next().unwrap_or("");
        let Some((x_raw, y_raw)) = center.split_once(',') else {
            continue;
        };
        let (Ok(x), Ok(y)) = (x_raw.trim().parse::<f32>(), y_raw.trim().parse::<f32>()) else {
            continue;
        };
        if prefer_left {
            if best_left.map(|(bx, _)| x < bx).unwrap_or(true) {
                best_left = Some((x, y));
            }
        } else {
            return Some((x, y));
        }
    }
    best_left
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

/// Default https handler bundle id from the LaunchServices plist JSON.
fn default_https_handler_from_json(value: &serde_json::Value) -> Option<String> {
    value
        .get("LSHandlers")?
        .as_array()?
        .iter()
        .find_map(|handler| {
            if handler
                .get("LSHandlerURLScheme")
                .and_then(serde_json::Value::as_str)
                != Some("https")
            {
                return None;
            }
            handler
                .get("LSHandlerRoleAll")
                .or_else(|| handler.get("LSHandlerRoleViewer"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
}

fn default_https_handler() -> Result<String, String> {
    let export = Command::new("/usr/bin/defaults")
        .args([
            "export",
            "com.apple.LaunchServices/com.apple.launchservices.secure",
            "-",
        ])
        .output()
        .map_err(|err| format!("defaults export LaunchServices failed: {err}"))?;
    if !export.status.success() {
        return Err("defaults export LaunchServices failed".to_owned());
    }
    let mut child = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-", "--", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("plutil failed to start: {err}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&export.stdout)
            .map_err(|err| format!("plutil stdin: {err}"))?;
    }
    let converted = child
        .wait_with_output()
        .map_err(|err| format!("plutil failed: {err}"))?;
    if !converted.status.success() {
        return Err("plutil could not decode LaunchServices preferences".to_owned());
    }
    let value: serde_json::Value = serde_json::from_slice(&converted.stdout)
        .map_err(|err| format!("LaunchServices plist JSON invalid: {err}"))?;
    default_https_handler_from_json(&value)
        .ok_or_else(|| "no default https handler found".to_owned())
}

fn frontmost_bundle_id_from_lsappinfo(text: &str) -> Option<String> {
    let start = text.find("bundleID=\"")? + "bundleID=\"".len();
    let rest = &text[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

pub fn frontmost_bundle_id() -> Result<String, String> {
    let front = Command::new("/usr/bin/lsappinfo")
        .arg("front")
        .output()
        .map_err(|err| format!("Could not read frontmost ASN: {err}"))?;
    let asn = String::from_utf8_lossy(&front.stdout).trim().to_owned();
    if asn.is_empty() {
        return Err("No frontmost application ASN".to_owned());
    }
    let info = Command::new("/usr/bin/lsappinfo")
        .args(["info", "-only", "bundleID", &asn])
        .output()
        .map_err(|err| format!("Could not read frontmost bundle id: {err}"))?;
    frontmost_bundle_id_from_lsappinfo(&String::from_utf8_lossy(&info.stdout))
        .ok_or_else(|| "Could not parse frontmost bundle id".to_owned())
}

/// Real backend used by local T0 workflows.
pub struct MacBackend;

impl MacBackend {
    /// AX-first click relocalization with OCR fallback and persisted strategy
    /// memory. Returns which strategy matched, or None when neither saw the text.
    fn relocalize_click(
        &mut self,
        app: &str,
        text: &str,
        exact: bool,
        prefer_left: bool,
    ) -> Result<Option<&'static str>, String> {
        let mut store = SelectorStore::load(&SelectorStore::path());
        let remembered = store.get(app, text).map(str::to_owned);
        let order: [&str; 2] = if remembered.as_deref() == Some("ocr") {
            ["ocr", "ax"]
        } else {
            ["ax", "ocr"]
        };
        for strategy in order {
            if strategy == "ax" {
                // prefer_left exists because a title and a sidebar row share the
                // same label; AX clickText cannot pick the leftmost row, so go
                // straight to OCR coordinate matching in that case.
                if prefer_left {
                    continue;
                }
                let ax = sidecars::ax_windows(app).unwrap_or_default();
                if selector_strategy(&ax, "", text) == Some("ax") {
                    sidecars::act_click_text(None, Some(app), text, exact, 1.0)?;
                    store.insert(app, text, "ax")?;
                    return Ok(Some("ax"));
                }
            } else {
                // Short retry loop: a just-opened pane can still be mid-paint
                // for the first capture even after its window title is set.
                for attempt in 0..3 {
                    let Ok(outcome) = sidecars::scan_app_with_limit(app, 160) else {
                        std::thread::sleep(Duration::from_millis(150));
                        continue;
                    };
                    let ocr = outcome.lines.join("\n");
                    if selector_strategy("", &ocr, text) == Some("ocr") {
                        let mut clicked = false;
                        let mut direct_error: Option<String> = None;
                        if let (Some(id), Some((x, y))) = (
                            scan_window_id(&outcome.lines),
                            scan_target_center(&outcome.lines, text, exact, prefer_left),
                        ) {
                            match sidecars::act_steps(
                                &id,
                                serde_json::json!([{"click": [x, y]}, {"wait": 0.25}]),
                            ) {
                                Ok(_) => clicked = true,
                                Err(err) => direct_error = Some(err),
                            }
                        }
                        if !clicked
                            && let Err(err) =
                                sidecars::act_click_text(None, Some(app), text, exact, 4.0)
                        {
                            let needle = text.to_lowercase();
                            let matching: Vec<String> = outcome
                                .lines
                                .iter()
                                .filter(|line| line.to_lowercase().contains(&needle))
                                .take(3)
                                .cloned()
                                .collect();
                            return Err(format!(
                                "{err} (direct click: {:?}; id={:?}; matching={:?})",
                                direct_error,
                                scan_window_id(&outcome.lines),
                                matching
                            ));
                        }
                        store.insert(app, text, "ocr")?;
                        return Ok(Some("ocr"));
                    }
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }
        Ok(None)
    }
}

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
            Predicate::SettingEquals { key, value } if key.eq_ignore_ascii_case("volume") => {
                let observed = sidecars::get_volume()?;
                Ok(observed.to_string() == value.trim().trim_end_matches('%'))
            }
            Predicate::FileExists { path } => Ok(std::path::Path::new(path).exists()),
            Predicate::ToolInstalled { name } => Ok(tool_installed(name)),
            Predicate::WindowTitleContains { text, app } => {
                let app = match app {
                    Some(app) => app.clone(),
                    None => frontmost_app()?,
                };
                let needle = text.to_lowercase();
                // AX window titles first, then the ui-scan window header which
                // also carries the title for AX-poor windows (System Settings).
                if let Ok(ax) = sidecars::ax_windows(&app)
                    && ax.lines().any(|line| {
                        let line = line.to_lowercase();
                        line.contains("title=") && line.contains(&needle)
                    })
                {
                    return Ok(true);
                }
                if let Ok(outcome) = sidecars::scan_app(&app)
                    && outcome.ok
                    && outcome.lines.iter().any(|line| {
                        line.trim_start().starts_with('#') && line.to_lowercase().contains(&needle)
                    })
                {
                    return Ok(true);
                }
                Ok(false)
            }
            Predicate::TextPresent { text, app } => {
                // AX first, then local Vision OCR through ui-scan.
                let app = match app {
                    Some(app) => app.clone(),
                    None => frontmost_app()?,
                };
                let needle = text.to_lowercase();
                if let Ok(ax) = sidecars::ax_windows(&app)
                    && ax.to_lowercase().contains(&needle)
                {
                    return Ok(true);
                }
                if let Ok(outcome) = sidecars::scan_app_with_limit(&app, 48)
                    && outcome.ok
                    && outcome.lines.join("\n").to_lowercase().contains(&needle)
                {
                    return Ok(true);
                }
                Ok(false)
            }
            Predicate::DefaultBrowserFrontmost => {
                let default_browser = default_https_handler()?;
                let frontmost = frontmost_bundle_id()?;
                Ok(frontmost.eq_ignore_ascii_case(&default_browser))
            }
            Predicate::SettingEquals { .. } | Predicate::ShortcutResult { .. } => Err(format!(
                "This deterministic verifier is not implemented for {predicate:?}."
            )),
        }
    }

    fn execute_parallel(
        &mut self,
        steps: Vec<(String, BTreeMap<String, serde_json::Value>)>,
    ) -> Vec<Result<StepResult, String>> {
        let mut results: Vec<Option<Result<StepResult, String>>> =
            (0..steps.len()).map(|_| None).collect();
        let parallel_indices: Vec<usize> = steps
            .iter()
            .enumerate()
            .filter_map(|(i, (uses, _))| (uses == "native.inspect").then_some(i))
            .collect();
        let parallel_results: Vec<(usize, Result<StepResult, String>)> =
            if parallel_indices.len() > 1 {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = parallel_indices
                        .iter()
                        .map(|&index| {
                            let args = steps[index].1.clone();
                            scope.spawn(move || (index, read_check(&args)))
                        })
                        .collect();
                    handles.into_iter().filter_map(|h| h.join().ok()).collect()
                })
            } else {
                Vec::new()
            };
        for (index, result) in parallel_results {
            results[index] = Some(result);
        }
        for (index, (uses, args)) in steps.into_iter().enumerate() {
            if results[index].is_none() {
                results[index] = Some(self.execute(&uses, &args));
            }
        }
        results
            .into_iter()
            .map(|r| r.unwrap_or_else(|| Err("parallel result missing".to_owned())))
            .collect()
    }

    fn relocalize(&mut self, step: &alterc_core::Step) -> Result<bool, String> {
        let app = step.args.get("app").and_then(serde_json::Value::as_str);
        let text = step.args.get("text").and_then(serde_json::Value::as_str);
        let exact = step
            .args
            .get("exact")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let prefer_left = step
            .args
            .get("prefer_left")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let (Some(app), Some(text)) = (app, text) else {
            return Ok(false);
        };
        Ok(self
            .relocalize_click(app, text, exact, prefer_left)?
            .is_some())
    }

    fn snapshot(&mut self) -> Result<Option<serde_json::Value>, String> {
        Ok(Some(serde_json::json!({
            "appearance": get_appearance()?,
            "volume": sidecars::get_volume()?,
        })))
    }

    fn restore(&mut self, snapshot: &serde_json::Value) -> Result<(), String> {
        let mut restored_any = false;
        if let Some(mode) = snapshot
            .get("appearance")
            .and_then(serde_json::Value::as_str)
        {
            sidecars::set_appearance(mode)?;
            let after = get_appearance()?;
            if !after.eq_ignore_ascii_case(mode) {
                return Err(format!(
                    "expected restored appearance {mode}, observed {after}"
                ));
            }
            restored_any = true;
        }
        if let Some(level) = snapshot.get("volume").and_then(serde_json::Value::as_u64) {
            let level = u8::try_from(level)
                .map_err(|_| format!("snapshot volume out of range: {level}"))?;
            let after = sidecars::set_volume(level)?;
            if after != level {
                return Err(format!(
                    "expected restored volume {level}%, observed {after}%"
                ));
            }
            restored_any = true;
        }
        if restored_any {
            Ok(())
        } else {
            Err("snapshot has neither appearance nor volume".to_owned())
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
            "native.set_volume" => {
                let raw = args
                    .get("level")
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_str().map(str::to_owned))
                    })
                    .ok_or("native.set_volume requires level 0..100.")?;
                let level = raw
                    .trim()
                    .trim_end_matches('%')
                    .parse::<u8>()
                    .ok()
                    .filter(|v| *v <= 100)
                    .ok_or_else(|| format!("native.set_volume invalid level `{raw}`"))?;
                let before = sidecars::get_volume().ok();
                let after = sidecars::set_volume(level)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.set_volume".to_owned(),
                        ok: true,
                        detail: format!("requested {level}%; observed {after}%"),
                    }],
                    changes: vec![Change {
                        target: "macOS output volume".to_owned(),
                        from: before.map(|v| format!("{v}%")),
                        to: Some(format!("{after}%")),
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
            "native.relocalize_click" => {
                let app = str_arg("app").ok_or("native.relocalize_click requires app.")?;
                let text = str_arg("text").ok_or("native.relocalize_click requires text.")?;
                let exact = args
                    .get("exact")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let prefer_left = args
                    .get("prefer_left")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                match self.relocalize_click(&app, &text, exact, prefer_left)? {
                    Some(strategy) => Ok(StepResult {
                        evidence: vec![Evidence {
                            check: "native.relocalize_click".to_owned(),
                            ok: true,
                            detail: format!(
                                "app={app} text={text} exact={exact} strategy={strategy}"
                            ),
                        }],
                        changes: Vec::new(),
                    }),
                    None => Err(format!(
                        "relocalize could not find `{text}` in {app} via AX or OCR"
                    )),
                }
            }
            "native.wait_text" => {
                let app = str_arg("app").ok_or("native.wait_text requires app.")?;
                let text = str_arg("text").ok_or("native.wait_text requires text.")?;
                let timeout = args
                    .get("timeout")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(3.0) as f32;
                let out = sidecars::act_wait_text(None, Some(&app), &text, timeout)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.wait_text".to_owned(),
                        ok: true,
                        detail: format!(
                            "app={app} text={text} {}",
                            out.lines().next().unwrap_or("")
                        ),
                    }],
                    changes: Vec::new(),
                })
            }
            "native.wait_setting" => {
                let key = str_arg("key").ok_or("native.wait_setting requires key.")?;
                let value = str_arg("value").ok_or("native.wait_setting requires value.")?;
                let timeout_ms = args
                    .get("timeout_ms")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(4_000)
                    .min(15_000);
                if !key.eq_ignore_ascii_case("appearance") {
                    return Err(format!(
                        "native.wait_setting only supports key `appearance` (got `{key}`)."
                    ));
                }
                let started = std::time::Instant::now();
                loop {
                    let observed = get_appearance()?;
                    if observed.eq_ignore_ascii_case(&value) {
                        return Ok(StepResult {
                            evidence: vec![Evidence {
                                check: "native.wait_setting".to_owned(),
                                ok: true,
                                detail: format!(
                                    "key={key} requested={value} observed={observed} waited_ms={}",
                                    started.elapsed().as_millis()
                                ),
                            }],
                            changes: Vec::new(),
                        });
                    }
                    if started.elapsed().as_millis() as u64 >= timeout_ms {
                        return Err(format!(
                            "appearance did not become `{value}` within {timeout_ms} ms (observed `{observed}`)."
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
            }
            "native.wait_frontmost" => {
                let app = str_arg("app").ok_or("native.wait_frontmost requires app.")?;
                let timeout_ms = args
                    .get("timeout_ms")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(4_000)
                    .min(15_000);
                let started = std::time::Instant::now();
                loop {
                    let observed = frontmost_app().unwrap_or_default();
                    if observed.eq_ignore_ascii_case(&app) {
                        return Ok(StepResult {
                            evidence: vec![Evidence {
                                check: "native.wait_frontmost".to_owned(),
                                ok: true,
                                detail: format!(
                                    "app={app} observed={observed} waited_ms={}",
                                    started.elapsed().as_millis()
                                ),
                            }],
                            changes: Vec::new(),
                        });
                    }
                    if started.elapsed().as_millis() as u64 >= timeout_ms {
                        return Err(format!(
                            "{app} did not become frontmost within {timeout_ms} ms (frontmost `{observed}`)."
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            "native.type_text" => {
                let app = str_arg("app").ok_or("native.type_text requires app.")?;
                let text = str_arg("text").ok_or("native.type_text requires text.")?;
                let unicode = args
                    .get("unicode")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let out = sidecars::act_type_text(None, Some(&app), &text, unicode)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.type_text".to_owned(),
                        ok: true,
                        detail: format!(
                            "app={app} chars={} unicode={unicode} {}",
                            text.chars().count(),
                            out.lines().last().unwrap_or("")
                        ),
                    }],
                    changes: Vec::new(),
                })
            }
            "native.open_url" => {
                let url = str_arg("url").ok_or("native.open_url requires url.")?;
                let target = if url.starts_with("x-apple.systempreferences:") {
                    url.clone()
                } else {
                    alterc_core::normalize_open_target(&url)
                        .ok_or_else(|| format!("Not a valid http(s) URL: {url}"))?
                };
                sidecars::open_url(&target)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.open_url".to_owned(),
                        ok: true,
                        detail: format!("url={target}"),
                    }],
                    changes: Vec::new(),
                })
            }
            "native.press_key" => {
                let app = str_arg("app").ok_or("native.press_key requires app.")?;
                let key = str_arg("key").ok_or("native.press_key requires key.")?;
                let out = sidecars::act_press_key(None, Some(&app), &key)?;
                Ok(StepResult {
                    evidence: vec![Evidence {
                        check: "native.press_key".to_owned(),
                        ok: true,
                        detail: format!("app={app} key={key} {}", out.lines().last().unwrap_or("")),
                    }],
                    changes: Vec::new(),
                })
            }
            "native.inspect" => read_check(args),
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

    #[test]
    fn selector_store_persists_and_fans_out_workers() {
        let dir = std::env::temp_dir().join(format!("alterc-selectors-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("selectors.json");
        let mut store = SelectorStore::default();
        store
            .selectors
            .insert(SelectorStore::key("Notes", "Save"), "ax".into());
        store.save(&path).unwrap();
        assert_eq!(SelectorStore::load(&path).get("notes", "save"), Some("ax"));
        let mut backend = MacBackend;
        let steps = ["lsappinfo", "defaults", "open", "shasum"]
            .into_iter()
            .map(|tool| {
                (
                    "native.inspect".to_owned(),
                    BTreeMap::from([("tool".to_owned(), serde_json::json!(tool))]),
                )
            })
            .collect();
        let started = std::time::Instant::now();
        let results = backend.execute_parallel(steps);
        assert_eq!(results.len(), 4);
        let main_id = format!("{:?}", std::thread::current().id());
        for result in results {
            let detail = result.unwrap().evidence[0].detail.clone();
            assert!(detail.contains("installed=true"), "{detail}");
            assert!(detail.contains("[worker "), "{detail}");
            assert!(!detail.contains(&main_id), "{detail}");
        }
        println!(
            "PARALLEL_FANOUT workers=4 elapsed_ms={}",
            started.elapsed().as_millis()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_target_center_and_window_id_parse_compact_lines() {
        let lines = vec![
            "# window Appearance id=13958 bounds=740x882".to_owned(),
            "1 control \"Desktop & Dock\" | c=96,438 | box=40,425,110,24".to_owned(),
            "2 control \"Battery \\/ Menu Bar\" | c=72,124".to_owned(),
            "3 control \"• Desktop & Dock\" | c=84,439".to_owned(),
        ];
        assert_eq!(scan_window_id(&lines).as_deref(), Some("13958"));
        assert_eq!(
            scan_target_center(&lines, "Desktop & Dock", true, false),
            Some((96.0, 438.0))
        );
        assert_eq!(scan_target_center(&lines, "Dock", true, false), None);
        assert_eq!(
            scan_target_center(&lines, "Dock", false, false),
            Some((96.0, 438.0))
        );
        assert_eq!(
            scan_target_center(&lines, "Battery", false, false),
            Some((72.0, 124.0))
        );
        assert_eq!(scan_target_center(&lines, "Battery", true, false), None);
        assert_eq!(scan_target_center(&lines, "Nothing", false, false), None);
    }

    #[test]
    fn parses_default_https_handler_and_lsappinfo_bundle_id() {
        let json = serde_json::json!({
            "LSHandlers": [
                {"LSHandlerURLScheme": "mailto", "LSHandlerRoleAll": "com.apple.mail"},
                {"LSHandlerURLScheme": "https", "LSHandlerRoleAll": "com.apple.Safari"}
            ]
        });
        assert_eq!(
            default_https_handler_from_json(&json).as_deref(),
            Some("com.apple.Safari")
        );
        assert!(default_https_handler_from_json(&serde_json::json!({"LSHandlers": []})).is_none());
        let info = "[ NULL ] ASN:0x0-0x1: (in front)\n    bundleID=\"com.apple.finder\"\n    bundle path=[ NULL ]";
        assert_eq!(
            frontmost_bundle_id_from_lsappinfo(info).as_deref(),
            Some("com.apple.finder")
        );
        assert!(frontmost_bundle_id_from_lsappinfo("no bundle id").is_none());
    }

    #[test]
    fn scan_target_center_prefers_leftmost_sidebar_match() {
        let duplicate = vec![
            "# window Privacy & Security id=1 bounds=740x882".to_owned(),
            "2 control \"Privacy & Security\" | c=391,26".to_owned(),
            "63 control \"Privacy & Security\" | c=104,819".to_owned(),
        ];
        assert_eq!(
            scan_target_center(&duplicate, "Privacy & Security", true, false),
            Some((391.0, 26.0))
        );
        assert_eq!(
            scan_target_center(&duplicate, "Privacy & Security", true, true),
            Some((104.0, 819.0))
        );
    }
}

/// Keep the floating host above every normal/full-screen app and on all
/// Spaces, without stealing menu-level placement.
#[cfg(target_os = "macos")]
pub fn configure_overlay_window(window: &freya::winit::window::Window) {
    use freya::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use objc2_app_kit::{NSStatusWindowLevel, NSWindowCollectionBehavior as Behavior};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: winit returns its live NSView; the call runs on the UI thread.
    unsafe {
        let view = handle.ns_view.as_ptr().cast::<objc2_app_kit::NSView>();
        let Some(view) = view.as_ref() else {
            return;
        };
        let Some(ns_window) = view.window() else {
            return;
        };
        ns_window.setCollectionBehavior(
            Behavior::CanJoinAllSpaces
                | Behavior::FullScreenAuxiliary
                | Behavior::Stationary
                | Behavior::IgnoresCycle,
        );
        ns_window.setLevel(NSStatusWindowLevel);
        ns_window.setHidesOnDeactivate(false);
        ns_window.setCanHide(false);
    }
}

/// Unhide the app and activate it after a global-shortcut summon.
#[cfg(target_os = "macos")]
pub fn reveal_app() {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.unhide(None);
    app.activateIgnoringOtherApps(true);
}

#[cfg(not(target_os = "macos"))]
pub fn configure_overlay_window(_window: &freya::winit::window::Window) {}

#[cfg(not(target_os = "macos"))]
pub fn reveal_app() {}
