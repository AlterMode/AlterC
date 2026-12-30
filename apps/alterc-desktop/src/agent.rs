// SPDX-License-Identifier: AGPL-3.0-or-later
//! Autonomous planner/tool loop for AlterC.
//!
//! There is no per-step confirmation in v0.2: after the user sends a prompt,
//! the model plans and executes tools until it produces a final answer, the
//! user presses Stop, or the step limit is reached.

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use alterc_core::ProviderConfig;
use alterc_llm::{ModelReply, Request, ToolSpec, Turn};
use serde_json::{Value, json};

use crate::sidecars;

pub const MAX_STEPS: usize = 18;

#[derive(Clone, Debug)]
pub struct ProviderRuntime {
    pub provider: ProviderConfig,
    pub api_key: String,
}

#[derive(Clone, Debug)]
pub enum AgentEvent {
    /// Live streamed planner text for the running status strip. Never saved as
    /// the report; cleared when the step finishes.
    Progress(String),
    /// Interim assistant text that accompanied tool calls. Saved to the request
    /// log only; the floating panel shows the final report.
    Plan(String),
    ToolStarted {
        name: String,
        args: String,
    },
    ToolFinished {
        name: String,
        ok: bool,
        result: String,
    },
    /// One planner round-trip completed; used for the timing section of logs.
    Step {
        step: usize,
        elapsed_ms: u64,
    },
    AssistantText(String),
    Finished(String),
    Failed(String),
    Stopped,
}

pub fn tool_specs() -> Vec<ToolSpec> {
    let obj = |props: Value, required: Vec<&str>| json!({"type":"object","properties":props,"required":required});
    vec![
        ToolSpec {
            name: "scan_window".to_owned(),
            description: "Read a macOS window with local Apple Vision OCR and Core ML control detection. Returns a header line containing the window `id=<number>` plus compact element lines with text and click centers. Use this before clicking/typing when you need to see what is on screen.".to_owned(),
            parameters: obj(json!({"app": {"type":"string","description":"Application name, e.g. Finder or Google Chrome. Defaults to Finder."}}), vec![]),
        },
        ToolSpec {
            name: "ax_windows".to_owned(),
            description: "List accessibility windows for an app (including off-screen menu bar windows) without taking a screenshot.".to_owned(),
            parameters: obj(json!({"app": {"type":"string"}}), vec!["app"]),
        },
        ToolSpec {
            name: "app_launch".to_owned(),
            description: "Launch a macOS .app bundle and wait until its accessibility tree and a window are ready.".to_owned(),
            parameters: obj(json!({"path": {"type":"string","description":"Absolute path to a .app bundle"}}), vec!["path"]),
        },
        ToolSpec {
            name: "click_text".to_owned(),
            description: "Scan a window, find visible text matching a substring or regex, and click its center. Provide app or window_id. This performs a real mouse click in the target window.".to_owned(),
            parameters: obj(json!({
                "app": {"type":"string"},
                "window_id": {"type":"string","description":"Numeric id from a scan_window header, without the w- prefix"},
                "text": {"type":"string"},
                "exact": {"type":"boolean"},
                "timeout": {"type":"number","description":"Seconds to poll, default 2"}
            }), vec!["text"]),
        },
        ToolSpec {
            name: "type_text".to_owned(),
            description: "Type or paste text into the focused window. If clicking a field first is needed, call click_text first. Default uses clipboard paste; set unicode=true for synthetic key events.".to_owned(),
            parameters: obj(json!({
                "app": {"type":"string"},
                "window_id": {"type":"string"},
                "text": {"type":"string"},
                "unicode": {"type":"boolean"}
            }), vec!["text"]),
        },
        ToolSpec {
            name: "press_key".to_owned(),
            description: "Press a key or shortcut in the target window, e.g. `return`, `escape`, `tab`, `cmd+s`, `cmd+shift+p`.".to_owned(),
            parameters: obj(json!({
                "app": {"type":"string"},
                "window_id": {"type":"string"},
                "key": {"type":"string"}
            }), vec!["key"]),
        },
        ToolSpec {
            name: "wait_text".to_owned(),
            description: "Poll a window until the given text appears; useful to confirm an action completed.".to_owned(),
            parameters: obj(json!({
                "app": {"type":"string"},
                "window_id": {"type":"string"},
                "text": {"type":"string"},
                "timeout": {"type":"number","description":"Seconds, default 3"}
            }), vec!["text"]),
        },
        ToolSpec {
            name: "open_url".to_owned(),
            description: "Open an http(s) URL in the default browser.".to_owned(),
            parameters: obj(json!({"url": {"type":"string"}}), vec!["url"]),
        },
        ToolSpec {
            name: "open_settings".to_owned(),
            description: "Open a macOS System Settings pane directly. Use this instead of open_url for System Settings. Pane: appearance, screen_recording, accessibility, microphone, speech, privacy.".to_owned(),
            parameters: obj(json!({"pane": {"type":"string","description":"appearance, screen_recording, accessibility, microphone, speech or privacy"}}), vec!["pane"]),
        },
        ToolSpec {
            name: "set_appearance".to_owned(),
            description: "Set macOS appearance to light or dark through System Events. Requires Automation permission for System Events; if it fails, call open_settings with pane=appearance and switch it with clicks.".to_owned(),
            parameters: obj(json!({"mode": {"type":"string","enum":["light","dark"]}}), vec!["mode"]),
        },
        ToolSpec {
            name: "set_volume".to_owned(),
            description: "Set the macOS output volume to an exact level 0–100 using the native audio control (osascript direct, never Terminal or System Settings UI), unmute the output, and verify the observed level.".to_owned(),
            parameters: obj(json!({"level": {"type":"integer","minimum":0,"maximum":100}}), vec!["level"]),
        },
        ToolSpec {
            name: "workflow_ir".to_owned(),
            description: "Resolve the request to an explicit AlterC Workflow IR response: a registered workflow id (or trigger phrase) plus filled slot values. The deterministic local runner executes and verifies the workflow. Prefer this over generic UI tools when the request matches a registered workflow; only use it when confident. Call list_recipes first if you are not sure of the workflow id or its declared parameters. Never invent slots: parameterless workflows such as set-appearance-dark or open-appearance-settings take an empty slots object {}.".to_owned(),
            parameters: obj(json!({
                "workflow": {"type":"string","description":"Registered workflow id or trigger phrase, e.g. set-appearance-dark or open appearance settings"},
                "slots": {"type":"object","additionalProperties":{"type":["string","number","boolean"]},"description":"Slot values keyed ONLY by parameters declared for that workflow; use {} for parameterless workflows (e.g. set-appearance-dark, open-appearance-settings)"},
                "confidence": {"type":"number","minimum":0.0,"maximum":1.0,"description":"Confidence that the workflow and slots are correct; below 0.5 refuse and use UI tools"}
            }), vec!["workflow"]),
        },
        ToolSpec {
            name: "list_recipes".to_owned(),
            description: "List the built-in AlterC recipes and their steps. Use this if the user asks about recipes.".to_owned(),
            parameters: obj(json!({}), vec![]),
        },
    ]
}

/// T2 slimming: choose a small, stable tool subset from the initial prompt /
/// context so the stable prompt prefix is cache-friendly and the model is not
/// offered unrelated tools. Unknown/general tasks keep the full UI set.
pub fn tool_specs_for_prompt(prompt: &str, context: Option<&str>) -> Vec<ToolSpec> {
    let text = format!("{} {}", prompt, context.unwrap_or("")).to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|key| text.contains(key));
    let all = tool_specs();
    let wanted: &[&str] = if has(&["recipe", "دستور", "وصف", "配方"]) {
        &["list_recipes"]
    } else if has(&[
        "setting",
        "appearance",
        "dark mode",
        "light mode",
        "theme",
        "system settings",
        "open_settings",
        "set_appearance",
        "تنظیمات",
        "ظاهر",
        "تیره",
        "روشن",
        "الإعدادات",
        "المظهر",
        "设置",
        "外观",
        "深色",
        "浅色",
    ]) {
        &[
            "open_settings",
            "set_appearance",
            "list_recipes",
            "workflow_ir",
        ]
    } else if has(&[
        "scan",
        "ocr",
        "read screen",
        "read the window",
        "اسکن",
        "بخوان",
        "اقرأ",
        "扫描",
    ]) {
        &["scan_window", "ax_windows", "list_recipes"]
    } else {
        return all;
    };
    all.into_iter()
        .filter(|tool| wanted.iter().any(|name| *name == tool.name))
        .collect()
}

/// The single allowed repair hint. A second failed tool call ends the task with
/// the real error instead of another planner round-trip.
pub fn repair_hint(error: &str, repairs_used: &mut u8) -> Option<String> {
    if *repairs_used >= 1 {
        return None;
    }
    *repairs_used = 1;
    Some(format!(
        "{error}\n[Repair 1/1: fix this failed step or use an allowed fallback; a second tool failure stops the task with this error.]"
    ))
}

fn str_arg(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn bool_arg(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn f32_arg(args: &Value, key: &str, default: f32) -> f32 {
    args.get(key)
        .and_then(Value::as_f64)
        .unwrap_or(default as f64) as f32
}

fn dispatch_tool(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "scan_window" => {
            let app = str_arg(args, "app").unwrap_or_else(|| "Finder".to_owned());
            let outcome = sidecars::scan_app(&app)?;
            let text = outcome.lines.join("\n");
            if outcome.ok { Ok(text) } else { Err(text) }
        }
        "ax_windows" => {
            let app = str_arg(args, "app").ok_or("ax_windows requires app.")?;
            sidecars::ax_windows(&app)
        }
        "app_launch" => {
            let path = str_arg(args, "path").ok_or("app_launch requires path.")?;
            sidecars::app_launch(&path)
        }
        "click_text" => {
            let text = str_arg(args, "text").ok_or("click_text requires text.")?;
            let window_id = str_arg(args, "window_id");
            let app = str_arg(args, "app");
            sidecars::act_click_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                bool_arg(args, "exact"),
                f32_arg(args, "timeout", 2.0),
            )
        }
        "type_text" => {
            let text = str_arg(args, "text").ok_or("type_text requires text.")?;
            let window_id = str_arg(args, "window_id");
            let app = str_arg(args, "app");
            sidecars::act_type_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                bool_arg(args, "unicode"),
            )
        }
        "press_key" => {
            let key = str_arg(args, "key").ok_or("press_key requires key.")?;
            let window_id = str_arg(args, "window_id");
            let app = str_arg(args, "app");
            sidecars::act_press_key(window_id.as_deref(), app.as_deref(), &key)
        }
        "wait_text" => {
            let text = str_arg(args, "text").ok_or("wait_text requires text.")?;
            let window_id = str_arg(args, "window_id");
            let app = str_arg(args, "app");
            sidecars::act_wait_text(
                window_id.as_deref(),
                app.as_deref(),
                &text,
                f32_arg(args, "timeout", 3.0),
            )
        }
        "open_url" => {
            let url = str_arg(args, "url").ok_or("open_url requires url.")?;
            if url.starts_with("x-apple.systempreferences:") {
                sidecars::open_url(&url)?;
                return Ok(format!("Opened System Settings URL {url}."));
            }
            let target = alterc_core::normalize_open_target(&url)
                .ok_or_else(|| format!("Not a valid http(s) URL: {url}"))?;
            sidecars::open_url(&target)?;
            Ok(format!("Opened {target} in the default browser."))
        }
        "open_settings" => {
            let pane = str_arg(args, "pane").unwrap_or_else(|| "appearance".to_owned());
            sidecars::open_settings_pane(&pane)?;
            Ok(format!("Opened System Settings pane: {pane}."))
        }
        "set_appearance" => {
            let mode =
                str_arg(args, "mode").ok_or("set_appearance requires mode light or dark.")?;
            sidecars::set_appearance(&mode)?;
            Ok(format!("macOS appearance set to {mode}."))
        }
        "set_volume" => {
            let raw = args
                .get("level")
                .and_then(|v| {
                    v.as_u64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(str::to_owned))
                })
                .ok_or("set_volume requires level 0..100.")?;
            let level = raw
                .trim()
                .trim_end_matches('%')
                .parse::<u8>()
                .ok()
                .filter(|v| *v <= 100)
                .ok_or_else(|| format!("set_volume invalid level `{raw}`"))?;
            let observed = sidecars::set_volume(level)?;
            Ok(format!(
                "Mac output volume set to {observed}% and verified."
            ))
        }
        "workflow_ir" => {
            let ir = alterc_core::WorkflowIrResponse::from_value(args)?;
            let (workflow, params) = crate::orchestrator::resolve_ir(&ir)?;
            let (outcome, _events) =
                crate::orchestrator::run_local(&workflow, &params, "en", alterc_core::Tier::T2);
            let payload = json!({
                "workflow_id": outcome.workflow_id,
                "status": outcome.status,
                "report": outcome.report,
                "evidence": outcome.evidence,
                "duration_ms": outcome.duration_ms,
                "slots": params,
                "confidence": ir.confidence,
            });
            if outcome.is_success() {
                Ok(payload.to_string())
            } else {
                Err(format!(
                    "workflow `{}` did not verify: {}",
                    outcome.workflow_id, outcome.report
                ))
            }
        }
        "list_recipes" => {
            let mut lines = alterc_core::recipe_list_lines();
            for name in ["scan-front-window", "publish-draft", "open-altermode"] {
                if let Some(recipe) = alterc_core::find_recipe(name) {
                    lines.push(format!("{}: {}", recipe.name, recipe.steps.join(" -> ")));
                }
            }
            Ok(lines.join("\n"))
        }
        other => Err(format!("Unknown tool: {other}")),
    }
}

/// Errors worth retrying automatically: connection resets, DNS hiccups,
/// timeouts, rate limits and provider 5xx responses. Configuration mistakes
/// (bad key, bad model, 4xx) fail immediately with their real message.
fn is_retryable_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    if lower.contains("network error") || lower.contains("error sending request") {
        return true;
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return true;
    }
    for code in [
        "http 408", "http 429", "http 500", "http 502", "http 503", "http 504",
    ] {
        if lower.contains(code) {
            return true;
        }
    }
    false
}

pub fn system_prompt() -> String {
    "You are AlterC, an autonomous desktop command agent running on macOS. \
The user gives you a goal in Persian or English. Plan briefly, then act through your tools to accomplish it on this Mac. \
Do not ask the user for confirmation; you are authorized to run tools autonomously. \
Do not narrate each step to the user; only the final reply is shown as the report. Put the useful result and what changed there. \
Prefer scan_window before acting on a window so you can see its elements; the scan header contains `id=<number>` which you can pass as window_id to click_text, type_text, press_key or wait_text. \
Batch independent read-only checks in one reply. Do not call scan_window twice in a row for the same app unless a UI action happened. \
For System Settings use open_settings (never open_url with x-apple links); to switch macOS light/dark try set_appearance first and fall back to open_settings pane=appearance if it is not permitted. For volume requests use workflow_ir or set_volume directly; never open Terminal or replay osascript in a terminal window. \
When the request matches a registered AlterC workflow, call workflow_ir with its id or trigger and ONLY its declared slots (use {} for parameterless workflows such as set-appearance-dark; call list_recipes first if unsure) instead of replaying the UI steps yourself; the deterministic runner executes and verifies it. 
When the task is done, reply with a short summary of what happened (in the user's language). \
If a tool fails (for example missing permissions), stop and explain clearly what failed and how to fix it. Do not retry the same failing UI tool. Keep replies concise."
        .to_owned()
}

fn is_read_only_tool(name: &str) -> bool {
    matches!(name, "scan_window" | "ax_windows" | "list_recipes")
}

fn extract_window_id(scan_text: &str) -> Option<String> {
    let first = scan_text.lines().next()?;
    let pos = first.find("id=")?;
    let digits: String = first[pos + 3..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        Some(digits)
    }
}

/// Connectors that must follow the app name for a speculative pre-open: the
/// prompt has to ask for something more than just opening the app (exact
/// `open <App>` is handled locally by T0 before T2 ever starts).
const SPECULATIVE_CONNECTORS: &[&str] = &[
    "and ", "to ", "with ", "then ", "for ", "so ", "و ", "سپس ", "ثم ", "并", "並",
];

/// Conservative target extraction for speculative `open -g`: an explicit
/// open/launch verb, an installed app name, and a follow-up instruction.
fn speculative_app_target(prompt: &str, installed: &[String]) -> Option<String> {
    let query = alterc_core::normalize_text(prompt);
    let prefixes = [
        "open ",
        "launch ",
        "start ",
        "باز کن ",
        "باز کردن ",
        "اجرا کن ",
        "افتح ",
        "فتح ",
        "打开 ",
        "打开应用 ",
    ];
    let rest = prefixes
        .iter()
        .find_map(|prefix| query.strip_prefix(prefix))?
        .trim();
    let rest = rest
        .strip_prefix("the ")
        .or_else(|| rest.strip_prefix("app "))
        .or_else(|| rest.strip_prefix("application "))
        .unwrap_or(rest)
        .trim();
    let mut best: Option<(usize, String)> = None;
    for app in installed {
        let norm = alterc_core::normalize_text(app);
        if norm.is_empty() {
            continue;
        }
        let Some(after) = rest.strip_prefix(&norm) else {
            continue;
        };
        if !after.starts_with(' ') {
            continue;
        }
        let after = after.trim_start();
        if after.is_empty() || !SPECULATIVE_CONNECTORS.iter().any(|c| after.starts_with(c)) {
            continue;
        }
        if best
            .as_ref()
            .map(|(len, _)| norm.len() > *len)
            .unwrap_or(true)
        {
            best = Some((norm.len(), app.clone()));
        }
    }
    best.map(|(_, app)| app)
}

/// Launch the obvious app in the background with `open -g` while the T2
/// planner handles its first turn. Skips already-running apps and any prompt
/// that is not unambiguous; the command never steals focus.
fn speculative_preopen(prompt: &str) -> Option<String> {
    let installed = crate::orchestrator::installed_apps();
    let app = speculative_app_target(prompt, &installed)?;
    let running = Command::new("/usr/bin/pgrep")
        .args(["-x", &app])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(true);
    if running {
        return None;
    }
    let started = Instant::now();
    // Do not wait for `open` to return: the app boots in the background while
    // the planner request starts immediately (detached child, no focus steal).
    let child = Command::new("/usr/bin/open")
        .args(["-g", "-a", &app])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let pid = child.id();
    Some(format!(
        "app={app} spawned_pid={pid} spawn_ms={}",
        started.elapsed().as_millis()
    ))
}

/// Run one autonomous task. The callback receives streaming progress events
/// from the event loop thread (safe to update Freya State inside it).
pub async fn run_task<F: FnMut(AgentEvent)>(
    runtime: &ProviderRuntime,
    prompt: &str,
    context: Option<&str>,
    cancel: Arc<AtomicBool>,
    emit: F,
) {
    run_task_with_tools(runtime, prompt, context, cancel, emit, None).await;
}

/// Same loop with an optional fixed tool list (bench replay and tests).
pub(crate) async fn run_task_with_tools<F: FnMut(AgentEvent)>(
    runtime: &ProviderRuntime,
    prompt: &str,
    context: Option<&str>,
    cancel: Arc<AtomicBool>,
    mut emit: F,
    tools_override: Option<Vec<ToolSpec>>,
) {
    let session_id = format!(
        "alterc-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let mut user_text = prompt.trim().to_owned();
    if let Some(ctx) = context.map(str::trim).filter(|c| !c.is_empty()) {
        user_text
            .push_str("\n\n[Attached screen context — OCR text from a region the user picked]\n");
        user_text.push_str(ctx);
    }
    let mut turns = vec![Turn::User(user_text)];
    // The subset is fixed from the initial prompt/context so the system+tools
    // prefix stays identical across steps and can be prompt-cached.
    let tools = tools_override.unwrap_or_else(|| tool_specs_for_prompt(prompt, context));
    let mut repairs_used: u8 = 0;
    // T2 only (T0/T1 already ran); a clear "open <installed app> and ..."
    // request pre-launches the app in the background without stealing focus.
    if let Some(note) = speculative_preopen(prompt) {
        emit(AgentEvent::Plan(format!(
            "Speculative background open (-g): {note}"
        )));
    }

    // Per-task UI state: TCC is checked once before the first UI sidecar, window
    // ids from scan headers are reused by click/type/key, and a scan result is
    // cached until the next mutating tool so duplicate scans cost no OCR.
    let mut ui_perms: Option<sidecars::UiPermissions> = None;
    let mut window_ids: HashMap<String, String> = HashMap::new();
    let mut scan_cache: HashMap<String, (u64, String)> = HashMap::new();
    let mut ui_generation: u64 = 0;

    for step in 1..=MAX_STEPS {
        if cancel.load(Ordering::SeqCst) {
            emit(AgentEvent::Stopped);
            return;
        }
        let request = Request {
            protocol: runtime.provider.protocol,
            provider_id: &runtime.provider.id,
            base_url: &runtime.provider.base_url,
            api_key: &runtime.api_key,
            model: &runtime.provider.model,
            system: &system_prompt(),
            turns: &turns,
            tools: &tools,
            session_id: &session_id,
        };
        let step_started = Instant::now();
        // Poll the streaming request alongside the stop flag and a throttled
        // progress channel so the dock can show live text without re-rendering
        // at token rate. Transient network/429/5xx failures retry with backoff.
        let reply_result = {
            let mut attempt = 0usize;
            loop {
                attempt += 1;
                if attempt > 1 {
                    emit(AgentEvent::Progress(String::new()));
                    if cancel.load(Ordering::SeqCst) {
                        emit(AgentEvent::Stopped);
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(700 * attempt as u64)).await;
                }
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                let pending = alterc_llm::complete_streaming(&request, move |delta| {
                    let _ = tx.send(delta.to_owned());
                });
                tokio::pin!(pending);
                let mut streamed = String::new();
                let mut last_emit: Option<Instant> = None;
                let result = loop {
                    tokio::select! {
                        result = &mut pending => break result,
                        maybe = rx.recv() => {
                            if let Some(delta) = maybe {
                                streamed.push_str(&delta);
                                let due = last_emit
                                    .map(|at| at.elapsed() >= Duration::from_millis(90))
                                    .unwrap_or(true);
                                if due {
                                    emit(AgentEvent::Progress(streamed.clone()));
                                    last_emit = Some(Instant::now());
                                }
                            }
                        }
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {
                            if cancel.load(Ordering::SeqCst) {
                                emit(AgentEvent::Stopped);
                                return;
                            }
                        }
                    }
                };
                if let Err(err) = &result {
                    if attempt < 3 && !cancel.load(Ordering::SeqCst) && is_retryable_error(err) {
                        continue;
                    }
                }
                break result;
            }
        };
        let reply: ModelReply = match reply_result {
            Ok(reply) => reply,
            Err(err) => {
                emit(AgentEvent::Progress(String::new()));
                emit(AgentEvent::ToolFinished {
                    name: "planner".to_owned(),
                    ok: false,
                    result: err.clone(),
                });
                emit(AgentEvent::Failed(err));
                return;
            }
        };
        emit(AgentEvent::Progress(String::new()));
        emit(AgentEvent::Step {
            step,
            elapsed_ms: step_started.elapsed().as_millis() as u64,
        });

        let text = reply.text.trim().to_owned();
        if reply.tool_calls.is_empty() {
            let final_text = if text.is_empty() {
                "Done.".to_owned()
            } else {
                text.clone()
            };
            if !text.is_empty() {
                emit(AgentEvent::AssistantText(text));
            }
            emit(AgentEvent::Finished(final_text));
            return;
        }
        // Interim narration belongs to the step log, never to the final report.
        if !text.is_empty() {
            emit(AgentEvent::Plan(text.clone()));
        }

        turns.push(Turn::Assistant {
            text: reply.text.clone(),
            tool_calls: reply.tool_calls.clone(),
        });

        // Independent read-only calls in one planner reply run concurrently.
        // Anything that can mutate the screen/window stays strictly ordered.
        let parallel_readonly = reply.tool_calls.len() > 1
            && reply
                .tool_calls
                .iter()
                .all(|call| is_read_only_tool(&call.name));
        if parallel_readonly {
            let mut jobs: Vec<(
                alterc_llm::ToolCall,
                Value,
                Option<tokio::task::JoinHandle<Result<String, String>>>,
                Option<Result<String, String>>,
            )> = Vec::new();
            for call in reply.tool_calls.clone() {
                let args: Value =
                    serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
                emit(AgentEvent::ToolStarted {
                    name: call.name.clone(),
                    args: sidecars::truncate(&args.to_string(), 140),
                });
                let cache_hit = if call.name == "scan_window" {
                    let app = str_arg(&args, "app").unwrap_or_else(|| "Finder".to_owned());
                    scan_cache
                        .get(&app.to_lowercase())
                        .and_then(|(generation, text)| {
                            (*generation == ui_generation).then(|| Ok(text.clone()))
                        })
                } else {
                    None
                };
                if cache_hit.is_some() {
                    jobs.push((call, args, None, cache_hit));
                    continue;
                }
                let preflight = if sidecars::tool_permission_needs(&call.name) != (false, false) {
                    let perms = *ui_perms.get_or_insert_with(sidecars::ui_permissions);
                    match sidecars::preflight_tool(&call.name, perms) {
                        Ok(()) => None,
                        Err(err) => {
                            ui_perms = None;
                            Some(Err(err))
                        }
                    }
                } else {
                    None
                };
                if preflight.is_some() {
                    jobs.push((call, args, None, preflight));
                    continue;
                }
                let name = call.name.clone();
                let args_for_task = args.clone();
                let handle =
                    tokio::task::spawn_blocking(move || dispatch_tool(&name, &args_for_task));
                jobs.push((call, args, Some(handle), None));
            }
            for (call, args, handle, immediate) in jobs {
                let result = if let Some(result) = immediate {
                    result
                } else if let Some(handle) = handle {
                    handle
                        .await
                        .unwrap_or_else(|err| Err(format!("Tool task failed: {err}")))
                } else {
                    Err("Tool result missing.".to_owned())
                };
                let (ok, mut content) = match result {
                    Ok(text) => (true, text),
                    Err(err) => (false, err),
                };
                if ok && call.name == "scan_window" {
                    let app = str_arg(&args, "app").unwrap_or_else(|| "Finder".to_owned());
                    let key = app.to_lowercase();
                    if let Some(id) = extract_window_id(&content) {
                        window_ids.insert(key.clone(), id);
                    }
                    scan_cache.insert(key, (ui_generation, content.clone()));
                }
                if !ok {
                    match repair_hint(&content, &mut repairs_used) {
                        Some(hint) => content = hint,
                        None => {
                            emit(AgentEvent::Progress(String::new()));
                            emit(AgentEvent::Failed(format!(
                                "{content}\nThe failed step was not repaired; the one allowed repair was already used."
                            )));
                            return;
                        }
                    }
                }
                if !ok
                    && matches!(
                        call.name.as_str(),
                        "scan_window"
                            | "click_text"
                            | "type_text"
                            | "press_key"
                            | "wait_text"
                            | "ax_windows"
                    )
                {
                    let hint = sidecars::permission_failure_hint();
                    if !hint.is_empty() && !content.contains("Permission preflight failed") {
                        content.push('\n');
                        content.push_str(&hint);
                    }
                }
                emit(AgentEvent::ToolFinished {
                    name: call.name.clone(),
                    ok,
                    result: sidecars::truncate(content.trim(), 2200),
                });
                turns.push(Turn::ToolResult {
                    tool_call_id: call.id,
                    name: call.name,
                    content,
                });
            }
            continue;
        }

        for call in reply.tool_calls {
            if cancel.load(Ordering::SeqCst) {
                emit(AgentEvent::Stopped);
                return;
            }
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
            let mut effective_args = args.clone();

            // Reuse the window id from the latest scan header when the planner
            // omits window_id. This avoids a second ui-scan just to resolve it.
            if matches!(
                call.name.as_str(),
                "click_text" | "type_text" | "press_key" | "wait_text"
            ) && effective_args
                .get("window_id")
                .and_then(Value::as_str)
                .is_none()
            {
                if let Some(app) = str_arg(&args, "app") {
                    if let Some(id) = window_ids.get(&app.to_lowercase()) {
                        effective_args["window_id"] = json!(id);
                    }
                }
            }

            emit(AgentEvent::ToolStarted {
                name: call.name.clone(),
                args: sidecars::truncate(&effective_args.to_string(), 140),
            });

            let mut cached_scan: Option<Result<String, String>> = None;
            if call.name == "scan_window" {
                let app = str_arg(&args, "app").unwrap_or_else(|| "Finder".to_owned());
                if let Some((generation, text)) = scan_cache.get(&app.to_lowercase()) {
                    if *generation == ui_generation {
                        cached_scan = Some(Ok(text.clone()));
                    }
                }
            }

            let result = if let Some(hit) = cached_scan {
                hit
            } else {
                let preflight_error =
                    if sidecars::tool_permission_needs(&call.name) != (false, false) {
                        let perms = *ui_perms.get_or_insert_with(sidecars::ui_permissions);
                        match sidecars::preflight_tool(&call.name, perms) {
                            Ok(()) => None,
                            Err(err) => {
                                ui_perms = None;
                                Some(err)
                            }
                        }
                    } else {
                        None
                    };
                if let Some(err) = preflight_error {
                    Err(err)
                } else {
                    let name_for_task = call.name.clone();
                    let args_for_task = effective_args.clone();
                    tokio::task::spawn_blocking(move || {
                        dispatch_tool(&name_for_task, &args_for_task)
                    })
                    .await
                    .unwrap_or_else(|err| Err(format!("Tool task failed: {err}")))
                }
            };

            let (ok, mut content) = match result {
                Ok(text) => (true, text),
                Err(err) => (false, err),
            };

            if ok && call.name == "scan_window" {
                let app = str_arg(&args, "app").unwrap_or_else(|| "Finder".to_owned());
                let key = app.to_lowercase();
                if let Some(id) = extract_window_id(&content) {
                    window_ids.insert(key.clone(), id);
                }
                scan_cache.insert(key, (ui_generation, content.clone()));
            } else if !is_read_only_tool(&call.name) {
                // Mutating or externally visible action: later scans must be
                // fresh. Window ids survive same-window clicks/types/presses.
                ui_generation = ui_generation.wrapping_add(1);
                if matches!(call.name.as_str(), "open_settings" | "app_launch") {
                    window_ids.clear();
                }
            }
            if !ok {
                match repair_hint(&content, &mut repairs_used) {
                    Some(hint) => content = hint,
                    None => {
                        emit(AgentEvent::Progress(String::new()));
                        emit(AgentEvent::Failed(format!(
                            "{content}\nThe failed step was not repaired; the one allowed repair was already used."
                        )));
                        return;
                    }
                }
            }

            if !ok
                && matches!(
                    call.name.as_str(),
                    "scan_window"
                        | "click_text"
                        | "type_text"
                        | "press_key"
                        | "wait_text"
                        | "ax_windows"
                )
            {
                let hint = sidecars::permission_failure_hint();
                if !hint.is_empty() && !content.contains("Permission preflight failed") {
                    content.push('\n');
                    content.push_str(&hint);
                }
            }
            emit(AgentEvent::ToolFinished {
                name: call.name.clone(),
                ok,
                result: sidecars::truncate(content.trim(), 2200),
            });
            let ir_report = if call.name == "workflow_ir" && ok {
                serde_json::from_str::<Value>(&content)
                    .ok()
                    .and_then(|value| {
                        value
                            .get("report")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .or_else(|| Some(content.clone()))
            } else {
                None
            };
            turns.push(Turn::ToolResult {
                tool_call_id: call.id,
                name: call.name,
                content,
            });
            if let Some(report) = ir_report {
                emit(AgentEvent::Progress(String::new()));
                emit(AgentEvent::Finished(report));
                return;
            }
        }
    }

    emit(AgentEvent::Finished(format!(
        "Reached the {MAX_STEPS}-step limit without a final answer. Send a more specific prompt or press Stop next time."
    )));
}

#[cfg(test)]
mod tests {
    use super::*;
    use alterc_core::{Protocol, ProviderConfig};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn read_request(stream: &mut std::net::TcpStream) -> String {
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        let mut expected_total: Option<usize> = None;
        loop {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            if expected_total.is_none()
                && let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n")
            {
                let headers = String::from_utf8_lossy(&data[..pos]);
                let len: usize = headers
                    .lines()
                    .find_map(|line| {
                        let lower = line.to_ascii_lowercase();
                        lower
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                expected_total = Some(pos + 4 + len);
            }
            if let Some(total) = expected_total {
                if data.len() >= total {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    fn respond_sse(stream: &mut std::net::TcpStream, body: &str) {
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.flush();
    }

    #[tokio::test]
    async fn streaming_loop_keeps_plan_out_of_final_report() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let requests_for_server = requests.clone();
        let server = std::thread::spawn(move || {
            let bodies = [
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"I will check recipes.\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"list_recipes\",\"arguments\":\"{}\"}}]}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                    "data: [DONE]\n\n"
                ),
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Recipes listed.\"}}]}\n\n",
                    "data: [DONE]\n\n"
                ),
            ];
            for body in bodies {
                let (mut stream, _) = listener.accept().unwrap();
                let req = read_request(&mut stream);
                requests_for_server.lock().unwrap().push(req);
                respond_sse(&mut stream, body);
            }
        });

        let runtime = ProviderRuntime {
            provider: ProviderConfig {
                id: "mock".to_owned(),
                label: "Mock".to_owned(),
                protocol: Protocol::OpenAi,
                base_url: format!("http://{addr}/v1"),
                model: "mock-model".to_owned(),
                keys: Vec::new(),
                local: true,
            },
            api_key: String::new(),
        };
        let events = Arc::new(Mutex::new(Vec::<AgentEvent>::new()));
        let sink = events.clone();
        run_task(
            &runtime,
            "list recipes",
            None,
            Arc::new(AtomicBool::new(false)),
            move |event| sink.lock().unwrap().push(event),
        )
        .await;
        server.join().unwrap();

        let events = events.lock().unwrap().clone();
        assert!(events.iter().any(
            |event| matches!(event, AgentEvent::Plan(text) if text == "I will check recipes.")
        ));
        assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolFinished { name, ok: true, .. } if name == "list_recipes")));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::Step { step: 1, .. }))
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::Step { step: 2, .. }))
        );
        let finals: Vec<&String> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Finished(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(finals, vec!["Recipes listed."]);

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("\"stream\":true"));
        assert!(requests[1].contains("\"role\":\"tool\""));
    }

    #[test]
    fn t2_tool_subset_is_smaller_for_settings_and_recipes_and_stable() {
        let full = tool_specs();
        let full_bytes: usize = full
            .iter()
            .map(|t| serde_json::to_string(t).unwrap().len())
            .sum();
        let settings = tool_specs_for_prompt(
            "please open appearance settings and switch to dark mode",
            None,
        );
        let names: Vec<&str> = settings.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "open_settings",
                "set_appearance",
                "workflow_ir",
                "list_recipes"
            ]
        );
        let settings_bytes: usize = settings
            .iter()
            .map(|t| serde_json::to_string(t).unwrap().len())
            .sum();
        assert!(
            settings_bytes * 100 < full_bytes * 50,
            "{settings_bytes} vs {full_bytes}"
        );
        println!(
            "T2_TOOL_SCHEMA full_tools={} full_bytes={full_bytes} settings_tools={} settings_bytes={settings_bytes}",
            full.len(),
            names.len()
        );
        let recipes = tool_specs_for_prompt("list my recipes", None);
        assert_eq!(recipes.len(), 1);
        assert_eq!(recipes[0].name, "list_recipes");
        // Same prompt/context always yields the same ordered subset.
        assert_eq!(
            tool_specs_for_prompt("please open appearance settings", None)
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>(),
            tool_specs_for_prompt("please open appearance settings", None)
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn t2_allows_exactly_one_repair_then_stops_with_real_error() {
        let mut repairs = 0u8;
        let first = repair_hint("exit 1", &mut repairs).expect("first repair allowed");
        assert!(first.contains("Repair 1/1"));
        assert_eq!(repairs, 1);
        assert!(repair_hint("exit 2", &mut repairs).is_none());
        assert_eq!(repairs, 1);
    }

    #[tokio::test]
    async fn explicit_workflow_ir_tool_runs_deterministic_runner_in_one_round_trip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let requests_for_server = requests.clone();
        let args =
            json!({"workflow":"docs-check-app-app-store","slots":{},"confidence":0.9}).to_string();
        let chunk = json!({"choices":[{"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_ir","type":"function","function":{"name":"workflow_ir","arguments":args}}]}}]});
        let body = format!(
            "data: {chunk}\n\ndata: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"tool_calls\"}}],\"usage\":{{\"prompt_tokens\":123,\"completion_tokens\":17,\"total_tokens\":140}}}}\n\ndata: [DONE]\n\n"
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request(&mut stream);
            requests_for_server.lock().unwrap().push(req);
            respond_sse(&mut stream, &body);
        });
        let runtime = ProviderRuntime {
            provider: ProviderConfig {
                id: "mock".to_owned(),
                label: "Mock".to_owned(),
                protocol: Protocol::OpenAi,
                base_url: format!("http://{addr}/v1"),
                model: "mock-model".to_owned(),
                keys: Vec::new(),
                local: true,
            },
            api_key: String::new(),
        };
        let events = Arc::new(Mutex::new(Vec::<AgentEvent>::new()));
        let sink = events.clone();
        run_task(
            &runtime,
            "check this Mac's environment",
            None,
            Arc::new(AtomicBool::new(false)),
            move |event| sink.lock().unwrap().push(event),
        )
        .await;
        server.join().unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(
            requests.len(),
            1,
            "explicit IR must finish in one planner round-trip"
        );
        assert!(requests[0].contains("\"workflow_ir\""));
        drop(requests);
        let events = events.lock().unwrap().clone();
        assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolFinished { name, ok: true, result } if name == "workflow_ir" && result.contains("docs-check-app-app-store"))));
        assert!(events.iter().any(|event| matches!(event, AgentEvent::Finished(report) if report.contains("App Store is present"))));
    }

    #[test]
    fn speculative_preopen_target_is_conservative() {
        let installed = vec![
            "Calculator".to_owned(),
            "Google Chrome".to_owned(),
            "System Settings".to_owned(),
        ];
        assert_eq!(
            speculative_app_target("open Calculator and compute 2 plus 2", &installed).as_deref(),
            Some("Calculator")
        );
        assert_eq!(
            speculative_app_target("open Google Chrome and search for rust", &installed).as_deref(),
            Some("Google Chrome")
        );
        assert_eq!(
            speculative_app_target("باز کن Calculator و ۱۲ ضربدر ۳", &installed).as_deref(),
            Some("Calculator")
        );
        // Exact open is T0; extra words without a connector are not speculative.
        assert_eq!(speculative_app_target("open Calculator", &installed), None);
        assert_eq!(
            speculative_app_target("open Calculator please", &installed),
            None
        );
        assert_eq!(
            speculative_app_target("what is Calculator used for", &installed),
            None
        );
        assert_eq!(
            speculative_app_target("open TextEdit and type hello", &installed),
            None
        );
    }
}
