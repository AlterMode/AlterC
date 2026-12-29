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

use std::fs;
use std::io::{self, BufRead, Write};

use alterc_core::{Command, find_recipe, normalize_open_target, parse_command, recipe_list_lines};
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

fn tool_list() -> Value {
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

fn call_tool(name: &str, args: &Value) -> Result<String, String> {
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
            sidecars::app_launch(&path)
        }
        "run_local_workflow" => {
            let prompt = arg_str(args, "prompt").ok_or("run_local_workflow requires `prompt`.")?;
            let (ok, text) = run_orchestrator(&prompt)?;
            if ok { Ok(text) } else { Err(text) }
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
        "list_recipes" => {
            let mut lines = recipe_list_lines();
            for name in ["scan-front-window", "publish-draft", "open-altermode"] {
                if let Some(recipe) = find_recipe(name) {
                    lines.push(format!("{}: {}", recipe.name, recipe.steps.join(" -> ")));
                }
            }
            Ok(lines.join("\n"))
        }
        other => Err(format!("Unknown tool `{other}`.")),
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
