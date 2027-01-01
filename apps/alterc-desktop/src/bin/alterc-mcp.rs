// SPDX-License-Identifier: AGPL-3.0-or-later
//! Minimal stdio MCP server for AlterC.
//!
//! Run by an MCP-capable agent harness as:
//!   /path/to/AlterC.app/Contents/MacOS/alterc-mcp
//!
//! The server refuses requests until "Enable MCP server" is turned on in
//! AlterC Settings → Agents & MCP. It exposes the same macOS sidecar skills
//! the desktop agent uses; nothing is stored or sent anywhere else.

#[path = "../sidecars.rs"]
#[allow(dead_code)]
mod sidecars;

#[path = "../audio.rs"]
#[allow(dead_code)]
mod audio;

#[path = "../reminders.rs"]
#[allow(dead_code)]
mod reminders;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, Write};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use alterc_core::{
    Change, Command, Evidence, InputEnvelope, InputSource, LocalizedText, OutcomeStatus, Policy,
    Predicate, RecipeSource, RunEvent, SideEffect, Step, StepResult, TaskOutcome, Tier, Workflow,
    WorkflowBackend, find_recipe, normalize_open_target, parse_command, recipe_list_lines,
    run_workflow,
};
use serde_json::{Value, json};

fn config_path() -> std::path::PathBuf {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    home.join("Library")
        .join("Application Support")
        .join("AlterC")
        .join("config.json")
}

fn mcp_enabled() -> bool {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|cfg| cfg.pointer("/mcp/enabled").and_then(Value::as_bool))
        .unwrap_or(false)
}

fn mcp_legacy_ui_enabled() -> bool {
    std::env::var("ALTERC_LEGACY_UI")
        .map(|value| value.trim() == "1")
        .unwrap_or(false)
}

fn tool_list() -> Value {
    let tools = tool_list_all();
    let Some(items) = tools.as_array() else {
        return tools;
    };
    if mcp_legacy_ui_enabled() {
        return tools;
    }
    // Sidecar-backed UI helpers are opt-in debug tools: they are separate
    // binaries with their own TCC identity, so the MCP server hides them by
    // default just like the desktop planner. open_url/recipes/workflows stay
    // available.
    let filtered: Vec<Value> = items
        .iter()
        .filter(|tool| {
            let name = tool.get("name").and_then(Value::as_str).unwrap_or("");
            !matches!(
                name,
                "scan_window"
                    | "ax_windows"
                    | "app_launch"
                    | "click_text"
                    | "type_text"
                    | "press_key"
                    | "wait_text"
            )
        })
        .cloned()
        .collect();
    Value::Array(filtered)
}

fn tool_list_all() -> Value {
    fn app_schema(required: bool) -> Value {
        json!({
            "type": "object",
            "properties": {
                "app": {"type": "string", "description": "macOS application name, e.g. Finder or Google Chrome"}
            },
            "required": if required { json!(["app"]) } else { json!([]) }
        })
    }
    json!([
        {
            "name": "scan_window",
            "description": "Read a macOS window with the local ui-scan sidecar (Apple Vision OCR + Core ML detector). Returns a header with window id and compact element lines.",
            "inputSchema": app_schema(false)
        },
        {
            "name": "ax_windows",
            "description": "List AX windows for an application (including off-screen menu-bar windows).",
            "inputSchema": app_schema(true)
        },
        {
            "name": "app_launch",
            "description": "Launch a macOS application bundle and wait until its accessibility tree is ready.",
            "inputSchema": {"type":"object","properties":{"path":{"type":"string","description":"Absolute .app path, e.g. /Applications/Calculator.app"}},"required":["path"]}
        },
        {
            "name": "click_text",
            "description": "Scan a window, find text matching the pattern, and click its center with ui-act.",
            "inputSchema": {
                "type":"object",
                "properties": {
                    "app": {"type":"string"},
                    "window_id": {"type":"string"},
                    "text": {"type":"string","description":"Text or regex to click"},
                    "exact": {"type":"boolean","description":"Require a full-text match"},
                    "timeout": {"type":"number","description":"Seconds to poll, default 2"}
                },
                "required": ["text"]
            }
        },
        {
            "name": "type_text",
            "description": "Type or paste text into a window using ui-act.",
            "inputSchema": {
                "type":"object",
                "properties": {
                    "app": {"type":"string"},
                    "window_id": {"type":"string"},
                    "text": {"type":"string"},
                    "unicode": {"type":"boolean","description":"Send synthetic unicode key events instead of pasting"}
                },
                "required": ["text"]
            }
        },
        {
            "name": "press_key",
            "description": "Press one key or shortcut in a window, e.g. return, escape, cmd+s, cmd+shift+p.",
            "inputSchema": {
                "type":"object",
                "properties": {
                    "app": {"type":"string"},
                    "window_id": {"type":"string"},
                    "key": {"type":"string"}
                },
                "required": ["key"]
            }
        },
        {
            "name": "wait_text",
            "description": "Poll a window until matching text appears.",
            "inputSchema": {
                "type":"object",
                "properties": {
                    "app": {"type":"string"},
                    "window_id": {"type":"string"},
                    "text": {"type":"string"},
                    "timeout": {"type":"number","description":"Seconds, default 3"}
                },
                "required": ["text"]
            }
        },
        {
            "name": "open_url",
            "description": "Open an http(s) URL in the default browser.",
            "inputSchema": {"type":"object","properties":{"url":{"type":"string"}},"required":["url"]}
        },
        {
            "name": "list_recipes",
            "description": "List the built-in AlterC recipes and their steps.",
            "inputSchema": {"type":"object","properties":{}}
        },
        {
            "name": "run_local_workflow",
            "description": "Run a deterministic T0/T1 AlterC workflow through the same orchestrator, policy, runner and verifier as the dock. No provider or key is used.",
            "inputSchema": {"type":"object","properties":{"prompt":{"type":"string","description":"Local command or workflow request, e.g. open appearance settings"}},"required":["prompt"]}
        }
    ])
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn arg_f32(args: &Value, key: &str, default: f32) -> f32 {
    args.get(key)
        .and_then(Value::as_f64)
        .unwrap_or(default as f64) as f32
}

/// Run the desktop binary's headless `--t0 <prompt>` entry so MCP uses the
/// same Workflow IR registry, policy allow-list, runner and verifier as the
/// dock. No UI, config write, history or Keychain is touched by that path.
fn run_orchestrator(prompt: &str) -> Result<(bool, String), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = exe.parent().ok_or("executable has no parent directory")?;
    let candidates = [dir.join("AlterC"), dir.join("alterc-desktop")];
    let bin = candidates
        .iter()
        .find(|path| path.is_file())
        .ok_or("AlterC desktop executable not found next to alterc-mcp")?;
    let output = std::process::Command::new(bin)
        .args(["--t0", prompt])
        .output()
        .map_err(|err| format!("could not run local orchestrator: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let parsed: Value =
        serde_json::from_str(stdout.lines().last().unwrap_or("")).map_err(|_| {
            format!(
                "orchestrator returned no JSON (exit {:?})",
                output.status.code()
            )
        })?;
    if parsed.get("status").and_then(Value::as_str) == Some("verified_success") {
        let report = parsed
            .get("report")
            .and_then(Value::as_str)
            .unwrap_or("done")
            .to_owned();
        Ok((true, report))
    } else {
        Ok((false, stdout))
    }
}

/// Sidecar-backed tools exposed by MCP. They are routed through the same
/// InputEnvelope → Workflow IR → policy allow-list → deterministic runner path
/// as workflow steps. Their verifier is `always` because sidecar actions have
/// no generic postcondition; the sidecar's own exit status and output are the
/// evidence, and a sidecar error fails the step (never a false success).
const SIDECAR_TOOLS: &[&str] = &[
    "scan_window",
    "ax_windows",
    "app_launch",
    "click_text",
    "type_text",
    "press_key",
    "wait_text",
    "open_url",
];

struct McpBackend {
    output: String,
}

impl McpBackend {
    fn new() -> Self {
        Self {
            output: String::new(),
        }
    }
}

impl WorkflowBackend for McpBackend {
    fn check_predicate(&mut self, predicate: &Predicate) -> Result<bool, String> {
        match predicate {
            Predicate::Always => Ok(true),
            Predicate::FileExists { path } => Ok(std::path::Path::new(path).exists()),
            Predicate::ToolInstalled { name } => Ok(tool_installed(name)),
            Predicate::AppExists { bundle_id } => Ok(app_exists(bundle_id)),
            other => Err(format!("MCP sidecar backend cannot verify {other:?}")),
        }
    }

    fn execute(
        &mut self,
        uses: &str,
        args: &BTreeMap<String, Value>,
    ) -> Result<StepResult, String> {
        let args_value = Value::Object(
            args.iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        );
        let output = dispatch_sidecar(uses, &args_value)?;
        self.output = output.clone();
        Ok(StepResult {
            evidence: vec![Evidence {
                check: uses.to_owned(),
                ok: true,
                detail: sidecars::truncate(output.trim(), 2200),
            }],
            changes: Vec::<Change>::new(),
        })
    }
}

fn tool_installed(name: &str) -> bool {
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

fn app_exists(bundle_id: &str) -> bool {
    if bundle_id.trim().is_empty() || bundle_id.contains('/') {
        return false;
    }
    std::process::Command::new("/usr/bin/mdfind")
        .args([
            &format!("kMDItemCFBundleIdentifier == \"{bundle_id}\""),
            "-onlyin",
            "/Applications",
            "/System/Applications",
            "/System/Applications/Utilities",
        ])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn mcp_workflow(name: &str, args: &Value) -> Result<Workflow, String> {
    if !SIDECAR_TOOLS.contains(&name) {
        return Err(format!("Unknown or disallowed MCP tool `{name}`."));
    }
    let timeout_ms = args
        .get("timeout")
        .and_then(Value::as_f64)
        .map(|seconds| ((seconds.max(0.5) * 1000.0) as u64 + 3000).min(15_000))
        .unwrap_or(8_000);
    let args_map: BTreeMap<String, Value> = args
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    let workflow = Workflow {
        schema: 1,
        id: format!("mcp-{name}"),
        source: RecipeSource::User,
        triggers: vec![format!("mcp {name}")],
        params: BTreeMap::new(),
        preconditions: Vec::new(),
        steps: vec![Step {
            id: "run".to_owned(),
            uses: name.to_owned(),
            args: args_map,
            expect: Vec::new(),
            on_fail: Vec::new(),
            parallel: false,
        }],
        verify: vec![Predicate::Always],
        policy: Policy {
            side_effect: SideEffect::Ui,
            permissions: Vec::new(),
            timeout_ms,
            max_retries: 0,
            idempotent: false,
            snapshot: false,
            tools: vec![name.to_owned()],
            requires_confirmation: false,
        },
        report: LocalizedText {
            en: format!("MCP tool {name} completed."),
            fa: format!("ابزار MCP «{name}» اجرا شد."),
            ar: format!("اكتمل أداة MCP ‏{name}."),
            zh: format!("MCP 工具 {name} 已完成。"),
        },
        source_url: None,
        verified_on: None,
        status: None,
        enabled: true,
    };
    workflow.validate().map_err(|errors| errors.join("; "))?;
    Ok(workflow)
}

/// One InputEnvelope per MCP call; tool + args become a single-step workflow
/// so policy allow-list, timeout and runner semantics match the rest of AlterC.
fn envelope_for(name: &str, args: &Value) -> InputEnvelope {
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    InputEnvelope {
        source: InputSource::Mcp,
        text: format!("{name} {}", args),
        locale: None,
        timestamp_ms,
        context: alterc_core::ContextPack::default(),
    }
}

fn route_sidecar_tool(name: &str, args: &Value) -> Result<(TaskOutcome, String), String> {
    // Build the envelope from the MCP call, then compile its tool + args into
    // one policy-validated workflow step; nothing bypasses the allow-list.
    let envelope = envelope_for(name, args);
    let call_args: Value = envelope
        .text
        .split_once(' ')
        .and_then(|(_, rest)| serde_json::from_str(rest).ok())
        .unwrap_or_else(|| args.clone());
    let workflow = mcp_workflow(name, &call_args)?;
    let mut backend = McpBackend::new();
    let mut events: Vec<RunEvent> = Vec::new();
    let started = Instant::now();
    let mut outcome = run_workflow(
        &mut backend,
        &workflow,
        &BTreeMap::new(),
        "en",
        &mut events,
        started,
    );
    outcome.tier = Tier::T1;
    Ok((outcome, backend.output))
}

fn dispatch_sidecar(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "scan_window" => {
            let app = arg_str(args, "app").unwrap_or_else(|| "Finder".to_owned());
            let outcome = sidecars::scan_app(&app)?;
            let text = outcome.lines.join("\n");
            if outcome.ok { Ok(text) } else { Err(text) }
        }
        "ax_windows" => {
            let app = arg_str(args, "app").ok_or("ax_windows requires `app`.")?;
            sidecars::ax_windows(&app)
        }
        "app_launch" if !mcp_legacy_ui_enabled() => Err(
            "app_launch (legacy sidecar) is disabled in MCP by default. Set ALTERC_LEGACY_UI=1 only for local debugging; use the app planner for in-process launch."
                .to_owned(),
        ),
        "app_launch" => {
            let path = arg_str(args, "path").ok_or("app_launch requires `path`.")?;
            sidecars::app_launch(&path)
        }
        "click_text" => {
            let text = arg_str(args, "text").ok_or("click_text requires `text`.")?;
            let window_id = arg_str(args, "window_id");
            let app = arg_str(args, "app");
            sidecars::act_click_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                arg_bool(args, "exact"),
                arg_f32(args, "timeout", 2.0),
            )
        }
        "type_text" => {
            let text = arg_str(args, "text").ok_or("type_text requires `text`.")?;
            let window_id = arg_str(args, "window_id");
            let app = arg_str(args, "app");
            sidecars::act_type_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                arg_bool(args, "unicode"),
            )
        }
        "press_key" => {
            let key = arg_str(args, "key").ok_or("press_key requires `key`.")?;
            let window_id = arg_str(args, "window_id");
            let app = arg_str(args, "app");
            sidecars::act_press_key(window_id.as_deref(), app.as_deref(), &key)
        }
        "wait_text" => {
            let text = arg_str(args, "text").ok_or("wait_text requires `text`.")?;
            let window_id = arg_str(args, "window_id");
            let app = arg_str(args, "app");
            sidecars::act_wait_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                arg_f32(args, "timeout", 3.0),
            )
        }
        "open_url" => {
            let url = arg_str(args, "url").ok_or("open_url requires `url`.")?;
            let parsed = parse_command(&format!("open {url}"));
            let target = match parsed {
                Command::Open { target } => normalize_open_target(&target)
                    .ok_or_else(|| format!("Not a valid http(s) URL: {target}"))?,
                _ => normalize_open_target(&url)
                    .ok_or_else(|| format!("Not a valid http(s) URL: {url}"))?,
            };
            sidecars::open_url(&target)?;
            Ok(format!("Opened {target}"))
        }
        other => Err(format!("Unknown tool `{other}`.")),
    }
}

fn call_tool(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "run_local_workflow" => {
            let prompt = arg_str(args, "prompt").ok_or("run_local_workflow requires `prompt`.")?;
            let (ok, text) = run_orchestrator(&prompt)?;
            if ok { Ok(text) } else { Err(text) }
        }
        "app_launch" => {
            let path = arg_str(args, "path").ok_or("app_launch requires `path`.")?;
            let stem = std::path::Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !stem.is_empty() {
                if let Ok((true, report)) = run_orchestrator(&format!("open {stem}")) {
                    return Ok(report);
                }
            }
            let (outcome, output) = route_sidecar_tool("app_launch", args)?;
            if outcome.status == OutcomeStatus::VerifiedSuccess {
                Ok(output)
            } else {
                Err(outcome.report)
            }
        }
        "list_recipes" => {
            let mut lines = recipe_list_lines();
            for name in ["scan-front-window", "publish-draft", "open-altermode"] {
                if let Some(recipe) = find_recipe(name) {
                    lines.push(format!("{}: {}", recipe.name, recipe.steps.join(" -> ")));
                }
            }
            Ok(lines.join("\n"))
        }
        other if SIDECAR_TOOLS.contains(&other) => {
            let legacy_tcc_tool = matches!(
                other,
                "scan_window"
                    | "ax_windows"
                    | "click_text"
                    | "type_text"
                    | "press_key"
                    | "wait_text"
            );
            if legacy_tcc_tool && !mcp_legacy_ui_enabled() {
                return Err(format!(
                    "Sidecar tool `{other}` is disabled in MCP by default (legacy TCC identity). Set ALTERC_LEGACY_UI=1 only for local debugging."
                ));
            }
            let (outcome, output) = route_sidecar_tool(other, args)?;
            if outcome.status == OutcomeStatus::VerifiedSuccess {
                Ok(output)
            } else {
                Err(format!(
                    "{} (workflow {} / tier {:?})",
                    outcome.report, outcome.workflow_id, outcome.tier
                ))
            }
        }
        other => Err(format!("Unknown tool `{other}`.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sidecar_tool_builds_a_valid_policy_workflow() {
        let args = json!({"app": "Finder", "text": "OK", "key": "escape", "path": "/Applications/Calculator.app", "url": "https://example.com", "timeout": 2.0});
        for name in SIDECAR_TOOLS {
            let workflow = mcp_workflow(name, &args).unwrap_or_else(|err| panic!("{name}: {err}"));
            assert_eq!(workflow.policy.tools, vec![(*name).to_owned()]);
            assert_eq!(workflow.steps.len(), 1);
            assert_eq!(workflow.steps[0].uses, *name);
            assert_eq!(workflow.verify, vec![Predicate::Always]);
            // Unknown tools never build a workflow.
            assert!(mcp_workflow("shell.rm", &args).is_err());
        }
    }

    #[test]
    fn policy_validation_rejects_a_step_outside_the_allow_list() {
        let mut workflow = mcp_workflow("click_text", &json!({"text": "Save"})).unwrap();
        workflow.policy.tools = vec!["scan_window".to_owned()];
        let errors = workflow.validate().unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.contains("not in policy.tools")),
            "{errors:?}"
        );
        // MCP backend's default verifier is sidecar success evidence only.
        let mut backend = McpBackend::new();
        assert_eq!(backend.check_predicate(&Predicate::Always), Ok(true));
        assert!(
            backend
                .check_predicate(&Predicate::ShortcutResult {
                    name: "x".into(),
                    value: "y".into()
                })
                .is_err()
        );
    }

    #[test]
    fn envelope_carries_mcp_source_tool_and_args() {
        let envelope = envelope_for("click_text", &json!({"text": "Save"}));
        assert_eq!(envelope.source, InputSource::Mcp);
        assert!(envelope.text.starts_with("click_text "));
        assert!(envelope.text.contains("Save"));
        assert!(envelope.timestamp_ms > 0);
        // A fresh workflow keeps the args passed through the envelope.
        let workflow = mcp_workflow("click_text", &json!({"text": "Save"})).unwrap();
        assert_eq!(
            workflow.steps[0].args.get("text").and_then(Value::as_str),
            Some("Save")
        );
    }
}
fn respond(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn respond_err(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool_result(id: &Value, text: &str, is_error: bool) -> Value {
    respond(
        id,
        json!({
            "content": [{"type": "text", "text": text}],
            "isError": is_error
        }),
    )
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let enabled = mcp_enabled();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            let resp =
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}});
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let is_notification = id.is_none();

        if method.starts_with("notifications/") || is_notification {
            continue;
        }
        let id = id.unwrap_or(Value::Null);
        let response = if !enabled {
            respond_err(
                &id,
                -32002,
                "AlterC MCP is disabled. Open AlterC → Settings → Agents & MCP and enable it first.",
            )
        } else {
            match method {
                "initialize" => {
                    let version = msg
                        .pointer("/params/protocolVersion")
                        .and_then(Value::as_str)
                        .unwrap_or("2025-06-18");
                    respond(
                        &id,
                        json!({
                            "protocolVersion": version,
                            "capabilities": {"tools": {"listChanged": false}},
                            "serverInfo": {"name": "alterc-mcp", "version": env!("CARGO_PKG_VERSION")}
                        }),
                    )
                }
                "ping" => respond(&id, json!({})),
                "tools/list" => respond(&id, json!({"tools": tool_list()})),
                "tools/call" => {
                    let name = msg
                        .pointer("/params/name")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let args = msg
                        .pointer("/params/arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    match call_tool(name, &args) {
                        Ok(text) => tool_result(&id, &text, false),
                        Err(text) => tool_result(&id, &text, true),
                    }
                }
                "resources/list" => respond(&id, json!({"resources": []})),
                "prompts/list" => respond(&id, json!({"prompts": []})),
                _ => respond_err(&id, -32601, &format!("Method not found: {method}")),
            }
        };
        if writeln!(out, "{response}").is_err() || out.flush().is_err() {
            break;
        }
    }
}
