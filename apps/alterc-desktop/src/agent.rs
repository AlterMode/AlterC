//! Autonomous planner/tool loop for AlterC.
//!
//! There is no per-step confirmation in v0.2: after the user sends a prompt,
//! the model plans and executes tools until it produces a final answer, the
//! user presses Stop, or the step limit is reached.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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
    AssistantText(String),
    ToolStarted {
        name: String,
        args: String,
    },
    ToolFinished {
        name: String,
        ok: bool,
        result: String,
    },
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
            name: "list_recipes".to_owned(),
            description: "List the built-in AlterC recipes and their steps. Use this if the user asks about recipes.".to_owned(),
            parameters: obj(json!({}), vec![]),
        },
    ]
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
    if lower.contains("network error calling") || lower.contains("error sending request") {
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
Prefer scan_window before acting on a window so you can see its elements; the scan header contains `id=<number>` which you can pass as window_id to click_text, type_text, press_key or wait_text. \
For System Settings use open_settings (never open_url with x-apple links); to switch macOS light/dark try set_appearance first and fall back to open_settings pane=appearance if it is not permitted. \
When the task is done, reply with a short summary of what happened (in the user's language). \
If a tool fails (for example missing permissions), stop and explain clearly what failed and how to fix it. Keep replies concise."
        .to_owned()
}

/// Run one autonomous task. The callback receives streaming progress events
/// from the event loop thread (safe to update Freya State inside it).
pub async fn run_task<F: FnMut(AgentEvent)>(
    runtime: &ProviderRuntime,
    prompt: &str,
    context: Option<&str>,
    cancel: Arc<AtomicBool>,
    mut emit: F,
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
    let tools = tool_specs();

    for _step in 0..MAX_STEPS {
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
        // Poll the in-flight request alongside the stop flag so pressing Stop
        // during a slow provider call returns to the report promptly. Transient
        // network/429/5xx failures are retried with a short backoff instead of
        // aborting the whole task.
        let reply_result = {
            let mut attempt = 0usize;
            loop {
                attempt += 1;
                let pending = alterc_llm::complete(&request);
                tokio::pin!(pending);
                let result = loop {
                    tokio::select! {
                        result = &mut pending => break result,
                        _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                            if cancel.load(Ordering::SeqCst) {
                                emit(AgentEvent::Stopped);
                                return;
                            }
                        }
                    }
                };
                if let Err(err) = &result {
                    if attempt < 3 && !cancel.load(Ordering::SeqCst) && is_retryable_error(err) {
                        tokio::time::sleep(std::time::Duration::from_millis(700 * attempt as u64))
                            .await;
                        continue;
                    }
                }
                break result;
            }
        };
        let reply: ModelReply = match reply_result {
            Ok(reply) => reply,
            Err(err) => {
                emit(AgentEvent::ToolFinished {
                    name: "planner".to_owned(),
                    ok: false,
                    result: err.clone(),
                });
                emit(AgentEvent::Failed(err));
                return;
            }
        };

        let text = reply.text.trim().to_owned();
        if !text.is_empty() {
            emit(AgentEvent::AssistantText(text.clone()));
        }

        if reply.tool_calls.is_empty() {
            emit(AgentEvent::Finished(if text.is_empty() {
                "Done.".to_owned()
            } else {
                text
            }));
            return;
        }

        turns.push(Turn::Assistant {
            text: reply.text.clone(),
            tool_calls: reply.tool_calls.clone(),
        });

        for call in reply.tool_calls {
            if cancel.load(Ordering::SeqCst) {
                emit(AgentEvent::Stopped);
                return;
            }
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
            let args_preview = sidecars::truncate(&args.to_string(), 140);
            emit(AgentEvent::ToolStarted {
                name: call.name.clone(),
                args: args_preview,
            });

            let name_for_task = call.name.clone();
            let args_for_task = args.clone();
            let result =
                tokio::task::spawn_blocking(move || dispatch_tool(&name_for_task, &args_for_task))
                    .await
                    .unwrap_or_else(|err| Err(format!("Tool task failed: {err}")));

            let (ok, mut content) = match result {
                Ok(text) => (true, text),
                Err(err) => (false, err),
            };
            if !ok
                && matches!(
                    call.name.as_str(),
                    "scan_window" | "click_text" | "type_text" | "press_key" | "wait_text"
                )
            {
                let hint = sidecars::permission_failure_hint();
                if !hint.is_empty() {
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
    }

    emit(AgentEvent::Finished(format!(
        "Reached the {MAX_STEPS}-step limit without a final answer. Send a more specific prompt or press Stop next time."
    )));
}
