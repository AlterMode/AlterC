//! AlterC v0.2 — minimal floating command panel.

mod agent;
mod config_store;
mod icons;
mod palette;
mod settings;
mod sidecars;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use agent::{AgentEvent, ProviderRuntime};
use alterc_core::{
    Command, TextDirection, VoiceEngine, about_lines, detect_direction, estimate_lines,
    find_recipe, help_lines, normalize_open_target, parse_command, recipe_lines, recipe_list_lines,
    summarize,
};
use freya::borderless::BorderlessPlugin;
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use freya::winit::dpi::{LogicalSize, PhysicalPosition};
use freya::winit::window::WindowLevel;
use keyboard_types::{Key, Modifiers, NamedKey};
use palette::{Palette, alpha, palette};
use serde_json::Value;

const IDLE_WIDTH: f64 = 690.0;
const ACTIVE_WIDTH: f64 = 800.0;
const PANEL_PAD: f32 = 14.0;
const TOP_ROW_H: f32 = 46.0;

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    config_store::init();

    launch(
        LaunchConfig::new()
            .with_plugin(BorderlessPlugin::new().with_corner_radius(20.))
            .with_window(
                WindowConfig::new(app)
                    .with_title("AlterC")
                    .with_size(IDLE_WIDTH, 74.)
                    .with_decorations(false)
                    .with_transparency(true)
                    .with_background(Color::TRANSPARENT)
                    .with_window_attributes(|attrs, _| {
                        attrs.with_window_level(WindowLevel::AlwaysOnTop)
                    })
                    .with_window_handle(|window| {
                        if let Some(monitor) = window.current_monitor() {
                            let scale = monitor.scale_factor();
                            let size = monitor.size();
                            let width = IDLE_WIDTH * scale;
                            let x = ((size.width as f64 - width) / 2.0).max(0.0);
                            let y = (size.height as f64 * 0.16).max(48.0 * scale);
                            window.set_outer_position(PhysicalPosition::new(x as i32, y as i32));
                        }
                    }),
            ),
    );
}

// --- State ------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Notice {
    ok: bool,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
enum LogEntry {
    User(String),
    Assistant(String),
    Tool {
        name: String,
        args: String,
        result: Option<(bool, Vec<String>)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
    Model,
    Voice,
}

#[derive(Clone, Copy)]
struct Handles {
    command: State<String>,
    entries: State<Vec<LogEntry>>,
    session_open: State<bool>,
    running: State<bool>,
    cancel: State<Arc<AtomicBool>>,
    notice: State<Option<Notice>>,
    context: State<Option<String>>,
    recording: State<bool>,
    picking: State<bool>,
    menu: State<Option<Menu>>,
    mic_busy: State<bool>,
}

fn tool_lines(result: &str) -> Vec<String> {
    let lines: Vec<String> = result
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(4)
        .map(|l| sidecars::truncate(l.trim(), 100))
        .collect();
    if lines.is_empty() {
        vec!["(no output)".to_owned()]
    } else {
        lines
    }
}

fn log_entry_height(entry: &LogEntry) -> f32 {
    match entry {
        LogEntry::User(text) => 32.0 + (text.chars().count() as f32 / 74.0).ceil() * 18.0,
        LogEntry::Assistant(text) => 28.0 + (text.chars().count() as f32 / 82.0).ceil() * 17.0,
        LogEntry::Tool { result, .. } => match result {
            None => 26.0,
            Some((_, lines)) => 26.0 + lines.len() as f32 * 15.0,
        },
    }
}

fn log_scroll_height(entries: &[LogEntry]) -> f32 {
    if entries.is_empty() {
        36.0
    } else {
        let total: f32 = entries.iter().map(log_entry_height).sum();
        total.clamp(72.0, 300.0)
    }
}

fn menu_height(menu: Menu, provider_count: usize) -> f32 {
    match menu {
        Menu::Model => 16.0 + provider_count as f32 * 38.0 + 33.0,
        Menu::Voice => 16.0 + 3.0 * 34.0 + 3.0 * 34.0 + 18.0,
    }
}

// --- Window sizing -----------------------------------------------------------

fn resize_window(width: f64, height: f64) {
    Platform::get().with_window(Platform::window_id(), move |window| {
        let scale = window.scale_factor();
        let old = window.outer_size();
        let pos = window
            .outer_position()
            .unwrap_or(PhysicalPosition::new(0, 0));
        let _ = window.request_inner_size(LogicalSize::new(width, height));
        let new_width = (width * scale) as i32;
        let diff = new_width - old.width as i32;
        if diff.abs() > 4 {
            let x = (pos.x - diff / 2).max(0);
            window.set_outer_position(PhysicalPosition::new(x, pos.y));
        }
    });
}

fn top_row_height(text: &str) -> f32 {
    let lines = estimate_lines(text, 46).min(6) as f32;
    let input_height = if text.trim().is_empty() {
        34.0
    } else {
        (lines * 22.0 + 8.0).max(36.0)
    };
    (input_height + 8.0).max(TOP_ROW_H)
}

fn desired_window_size(
    text: &str,
    session_open: bool,
    entries: &[LogEntry],
    menu: Option<Menu>,
    notice: bool,
    context: bool,
    active_extra: bool,
    provider_count: usize,
) -> (f64, f64) {
    let typing = !text.trim().is_empty();
    let active = typing || session_open || active_extra || menu.is_some() || notice || context;
    let width = if active { ACTIVE_WIDTH } else { IDLE_WIDTH };
    let row_h = top_row_height(text);
    let mut height = PANEL_PAD * 2.0 + row_h;
    let show_secondary =
        active_extra || typing || session_open || menu.is_some() || notice || context;
    if show_secondary {
        height += 8.0 + 34.0;
    }
    if notice {
        height += 8.0 + 32.0;
    }
    if let Some(menu) = menu {
        height += 8.0 + menu_height(menu, provider_count);
    }
    if session_open {
        height += 10.0 + 42.0 + log_scroll_height(entries);
    }
    (width, height.clamp(74.0, 760.0) as f64)
}

// --- Submission --------------------------------------------------------------

fn submit_prompt(raw: String, mut handles: Handles, config: alterc_core::AppConfig) {
    let prompt = raw.trim().to_owned();
    if prompt.is_empty() {
        return;
    }
    if *handles.running.read() {
        return;
    }

    // Deterministic local commands stay instant and work without a model.
    match parse_command(&prompt) {
        Command::Help
        | Command::About
        | Command::Recipe { .. }
        | Command::Open { .. }
        | Command::Scan { .. } => {
            handles.command.set(String::new());
            handles.session_open.set(true);
            handles.menu.set(None);
            handles.notice.set(None);
            run_local_command(prompt, handles);
            return;
        }
        _ => {}
    }

    // Everything else goes to the configured planner model.
    let Some(provider) = config.active_provider().cloned() else {
        handles.notice.set(Some(Notice {
            ok: false,
            text: "No planner selected. Open Settings → Models & Providers.".to_owned(),
        }));
        return;
    };
    if provider.base_url.trim().is_empty() || provider.model.trim().is_empty() {
        handles.notice.set(Some(Notice {
            ok: false,
            text: format!(
                "{} is missing a base URL or model. Open Settings.",
                provider.label
            ),
        }));
        handles.command.set(prompt);
        return;
    }
    let Some(api_key) = config_store::keychain_get(&provider.id) else {
        handles.notice.set(Some(Notice {
            ok: false,
            text: format!(
                "{} has no API key yet. Add one in Settings → Models & Providers.",
                provider.label
            ),
        }));
        handles.command.set(prompt);
        return;
    };

    handles.command.set(String::new());
    handles.session_open.set(true);
    handles.menu.set(None);
    handles.notice.set(None);
    let context = handles.context.read().clone();
    handles.context.set(None);

    handles.entries.write().push(LogEntry::User(prompt.clone()));
    handles.entries.write().push(LogEntry::Assistant(format!(
        "Thinking with {} · {}…",
        provider.label, provider.model
    )));

    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag.clone());
    handles.running.set(true);

    let runtime = ProviderRuntime { provider, api_key };
    let mut entries = handles.entries;
    let mut running = handles.running;
    let session_open = handles.session_open;
    let mut cancel_state = handles.cancel;
    let prompt_for_task = prompt.clone();

    spawn(async move {
        // Replace the transient "Thinking" entry once the task starts producing events.
        if matches!(entries.read().last(), Some(LogEntry::Assistant(t)) if t.starts_with("Thinking with "))
        {
            entries.write().pop();
        }
        agent::run_task(
            &runtime,
            &prompt_for_task,
            context.as_deref(),
            cancel_flag.clone(),
            move |event| match event {
                AgentEvent::AssistantText(text) => {
                    // Avoid duplicating a final answer that arrives via Finished.
                    let duplicate = matches!(entries.read().last(), Some(LogEntry::Assistant(prev)) if prev.trim() == text.trim());
                    if !duplicate {
                        entries.write().push(LogEntry::Assistant(text));
                    }
                }
                AgentEvent::ToolStarted { name, args } => {
                    entries.write().push(LogEntry::Tool {
                        name,
                        args,
                        result: None,
                    });
                }
                AgentEvent::ToolFinished { name, ok, result } => {
                    let lines = tool_lines(&result);
                    let mut list = entries.write();
                    let target = list.iter_mut().rev().find(|entry| {
                        matches!(entry, LogEntry::Tool { name: n, result: None, .. } if *n == name)
                    });
                    if let Some(LogEntry::Tool { result: slot, .. }) = target {
                        *slot = Some((ok, lines));
                    } else if name != "planner" || !ok {
                        list.push(LogEntry::Tool {
                            name,
                            args: String::new(),
                            result: Some((ok, lines)),
                        });
                    }
                }
                AgentEvent::Finished(summary) => {
                    let last_assistant = matches!(entries.read().last(), Some(LogEntry::Assistant(text)) if text.trim() == summary.trim());
                    if !last_assistant && !summary.trim().is_empty() {
                        entries.write().push(LogEntry::Assistant(summary));
                    }
                    cancel_state.set(Arc::new(AtomicBool::new(false)));
                    running.set(false);
                }
                AgentEvent::Stopped => {
                    entries.write().push(LogEntry::Assistant("Stopped.".to_owned()));
                    cancel_state.set(Arc::new(AtomicBool::new(false)));
                    running.set(false);
                }
            },
        )
        .await;

        // If run_task returned because of an error event without emitting Finished, ensure idle.
        if *running.read() {
            running.set(false);
        }
        // Persist history when enabled.
        let lines = entries_to_history_lines(&entries.read());
        let summary = history_summary(&entries.read());
        config_store::append_history(&prompt_for_task, &summary, lines);
        let _ = session_open;
    });
}

fn entries_to_history_lines(entries: &[LogEntry]) -> Vec<String> {
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            LogEntry::User(text) => lines.push(format!("YOU: {text}")),
            LogEntry::Assistant(text) => lines.push(format!("ALTERC: {text}")),
            LogEntry::Tool { name, args, result } => {
                let state = match result {
                    None => "pending".to_owned(),
                    Some((true, out)) => format!("ok: {}", out.join(" | ")),
                    Some((false, out)) => format!("error: {}", out.join(" | ")),
                };
                lines.push(format!("TOOL {name} {args} -> {state}"));
            }
        }
    }
    lines
}

fn history_summary(entries: &[LogEntry]) -> String {
    entries
        .iter()
        .rev()
        .find_map(|entry| match entry {
            LogEntry::Assistant(text) if !text.starts_with("Thinking with ") => {
                Some(summarize(text, 160))
            }
            _ => None,
        })
        .unwrap_or_else(|| "Completed".to_owned())
}

fn run_local_command(prompt: String, mut handles: Handles) {
    handles.entries.write().push(LogEntry::User(prompt.clone()));
    let parsed = parse_command(&prompt);
    match parsed {
        Command::Help => {
            for line in help_lines() {
                handles.entries.write().push(LogEntry::Assistant(line));
            }
        }
        Command::About => {
            for line in about_lines() {
                handles.entries.write().push(LogEntry::Assistant(line));
            }
        }
        Command::Recipe { name } => match name {
            None => {
                for line in recipe_list_lines() {
                    handles.entries.write().push(LogEntry::Assistant(line));
                }
            }
            Some(name) => match find_recipe(&name) {
                Some(recipe) => {
                    for line in recipe_lines(recipe) {
                        handles.entries.write().push(LogEntry::Assistant(line));
                    }
                }
                None => {
                    handles.notice.set(Some(Notice {
                        ok: false,
                        text: format!("No built-in recipe named `{name}`. Try `recipe list`."),
                    }));
                }
            },
        },
        Command::Open { target } => match normalize_open_target(&target) {
            Some(url) => match sidecars::open_url(&url) {
                Ok(()) => {
                    handles
                        .entries
                        .write()
                        .push(LogEntry::Assistant(format!("Opened {url}.")));
                }
                Err(err) => {
                    handles.notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    }));
                }
            },
            None => {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("`{target}` does not look like an http(s) URL."),
                }));
            }
        },
        Command::Scan { app } => {
            handles.running.set(true);
            handles.entries.write().push(LogEntry::Tool {
                name: "ui-scan".to_owned(),
                args: app.clone(),
                result: None,
            });
            let mut entries = handles.entries;
            let mut running = handles.running;
            let mut notice = handles.notice;
            spawn(async move {
                let result = tokio::task::spawn_blocking(move || sidecars::scan_app(&app))
                    .await
                    .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
                let (ok, text) = match result {
                    Ok(outcome) => (outcome.ok, outcome.lines.join("\n")),
                    Err(err) => (false, err),
                };
                let mut list = entries.write();
                if let Some(LogEntry::Tool { result: slot, .. }) = list.last_mut() {
                    *slot = Some((ok, tool_lines(&text)));
                }
                drop(list);
                if !ok {
                    notice.set(Some(Notice {
                        ok: false,
                        text: "Scan failed — see the log or grant Screen Recording to AlterC."
                            .to_owned(),
                    }));
                }
                running.set(false);
                let lines = entries_to_history_lines(&entries.read());
                let summary = history_summary(&entries.read());
                config_store::append_history(&prompt, &summary, lines);
            });
        }
        _ => {
            handles.entries.write().push(LogEntry::Assistant(
                "That needs the planner model. Configure a provider in Settings.".to_owned(),
            ));
        }
    }
}

// --- Event handlers -----------------------------------------------------------

fn start_pointer_pick(mut handles: Handles) {
    if *handles.picking.read() || *handles.running.read() {
        return;
    }
    handles.picking.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: "Drag over the part of the screen you want AlterC to see…".to_owned(),
    }));
    let mut picking = handles.picking;
    let mut context = handles.context;
    let mut notice = handles.notice;
    let image_path = std::env::temp_dir().join(format!("alterc-pick-{}.png", std::process::id()));
    let image_path_string = image_path.to_string_lossy().into_owned();
    spawn(async move {
        let path_for_task = image_path_string.clone();
        let picked =
            tokio::task::spawn_blocking(move || sidecars::pick_screen_region(&path_for_task))
                .await
                .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
        match picked {
            Ok(()) => {
                let path_for_scan = image_path_string.clone();
                let scan =
                    tokio::task::spawn_blocking(move || sidecars::scan_image(&path_for_scan))
                        .await
                        .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
                sidecars::remove_file_quiet(&image_path_string);
                match scan {
                    Ok(lines) if !lines.is_empty() => {
                        let context_text: String = lines
                            .iter()
                            .take(36)
                            .map(|l| sidecars::truncate(l, 110))
                            .collect::<Vec<_>>()
                            .join("\n");
                        context.set(Some(context_text));
                        notice.set(Some(Notice {
                            ok: true,
                            text: format!(
                                "Screen context attached ({} lines).",
                                lines.len().min(36)
                            ),
                        }));
                    }
                    Ok(_) => {
                        notice.set(Some(Notice {
                            ok: false,
                            text: "No text was recognized in that region. Try a larger area with visible text.".to_owned(),
                        }));
                    }
                    Err(err) => {
                        notice.set(Some(Notice {
                            ok: false,
                            text: err,
                        }));
                    }
                }
            }
            Err(err) => {
                sidecars::remove_file_quiet(&image_path_string);
                if err != "Selection cancelled." {
                    notice.set(Some(Notice {
                        ok: false,
                        text: if err.is_empty() {
                            "Screen selection needs Screen Recording permission for AlterC."
                                .to_owned()
                        } else {
                            format!("Screen selection failed: {err}")
                        },
                    }));
                } else {
                    notice.set(None);
                }
            }
        }
        picking.set(false);
    });
}

fn start_voice(mut handles: Handles, config: alterc_core::AppConfig) {
    if *handles.recording.read() {
        cancel_voice(handles);
        return;
    }
    if *handles.running.read() || *handles.mic_busy.read() {
        return;
    }
    let locale = config.voice.language.clone();
    let engine = config.voice.engine;
    let cloud_model = config.voice.cloud_model.clone();
    let active = config.active_provider().cloned();
    let cloud_key = active
        .as_ref()
        .and_then(|p| config_store::keychain_get(&p.id));

    let Some(bin) = sidecars::sidecar_path("alterc-system") else {
        handles.notice.set(Some(Notice {
            ok: false,
            text: "alterc-system helper is missing from this build.".to_owned(),
        }));
        return;
    };

    let status = sidecars::system_status().ok();
    let apple_fa = status
        .as_ref()
        .and_then(|v| v.get("apple_fa"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let apple_en = status
        .as_ref()
        .and_then(|v| v.get("apple_en"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let want_rtl = matches!(detect_direction("فارسی"), TextDirection::Rtl) && locale != "en-US";
    let apple_locale = match locale.as_str() {
        "fa-IR" => {
            if apple_fa {
                Some("fa-IR")
            } else {
                None
            }
        }
        "en-US" => {
            if apple_en {
                Some("en-US")
            } else {
                None
            }
        }
        _ => {
            // Auto: use the Persian-friendly path only if Apple supports it or cloud is available.
            if apple_fa {
                Some("fa-IR")
            } else if cloud_key.is_some()
                && active
                    .as_ref()
                    .map(|p| p.protocol == alterc_core::Protocol::OpenAi)
                    .unwrap_or(false)
            {
                None
            } else {
                Some("en-US")
            }
        }
    };
    let use_apple = match engine {
        VoiceEngine::Apple => apple_locale.is_some(),
        VoiceEngine::Cloud => false,
        VoiceEngine::Auto => apple_locale.is_some(),
    };

    if !use_apple {
        // Cloud path requires an OpenAI-compatible provider with a key.
        let Some(provider) = active.clone() else {
            handles.notice.set(Some(Notice {
                ok: false,
                text: "No provider configured for cloud transcription.".to_owned(),
            }));
            return;
        };
        if provider.protocol != alterc_core::Protocol::OpenAi || cloud_key.is_none() {
            handles.notice.set(Some(Notice {
                ok: false,
                text: "Apple Speech does not support fa-IR on this Mac. Select a cloud-capable OpenAI-compatible provider with a key in Settings → Voice, or switch language to en-US.".to_owned(),
            }));
            return;
        }
    }

    handles.recording.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: "Listening… speak now. Pause to finish, or press the stop button.".to_owned(),
    }));

    let mut recording = handles.recording;
    let mut mic_busy = handles.mic_busy;
    let mut command = handles.command;
    let mut notice = handles.notice;
    let json_path = std::env::temp_dir().join(format!("alterc-voice-{}.json", std::process::id()));
    let json_path_string = json_path.to_string_lossy().into_owned();
    let wav_path = std::env::temp_dir().join(format!("alterc-voice-{}.wav", std::process::id()));
    let wav_path_string = wav_path.to_string_lossy().into_owned();
    let _ = want_rtl;

    mic_busy.set(true);
    spawn(async move {
        let mut cmd = tokio::process::Command::new(&bin);
        if use_apple {
            let locale_for_apple = apple_locale.unwrap_or("en-US");
            cmd.args([
                "listen",
                "--locale",
                locale_for_apple,
                "--max-seconds",
                "15",
                "--out",
                &json_path_string,
            ]);
        } else {
            cmd.args([
                "record",
                "--max-seconds",
                "15",
                "--out",
                &json_path_string,
                "--wav",
                &wav_path_string,
            ]);
        }
        cmd.stdout(std::process::Stdio::null());
        cmd.stderr(std::process::Stdio::null());
        let child = cmd.spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(err) => {
                recording.set(false);
                mic_busy.set(false);
                notice.set(Some(Notice {
                    ok: false,
                    text: format!("Could not start voice helper: {err}"),
                }));
                return;
            }
        };

        // Store the PID in a global so the stop button can cancel it.
        VOICE_PID.store(child.id().unwrap_or(0) as i32, Ordering::SeqCst);

        let wait_result = child.wait().await;
        VOICE_PID.store(0, Ordering::SeqCst);
        let was_cancelled = !*recording.read();
        recording.set(false);

        let parsed: Option<Value> = std::fs::read_to_string(&json_path_string)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        let _ = sidecars::remove_file_quiet(&json_path_string);

        if was_cancelled {
            let _ = sidecars::remove_file_quiet(&wav_path_string);
            notice.set(None);
            mic_busy.set(false);
            return;
        }
        if let Err(err) = wait_result {
            notice.set(Some(Notice {
                ok: false,
                text: format!("Voice helper failed: {err}"),
            }));
            mic_busy.set(false);
            return;
        }

        let Some(value) = parsed else {
            notice.set(Some(Notice {
                ok: false,
                text: "Voice helper returned no result. Check Microphone and Speech Recognition permissions.".to_owned(),
            }));
            mic_busy.set(false);
            return;
        };
        if let Some(err) = value.get("error").and_then(Value::as_str) {
            notice.set(Some(Notice {
                ok: false,
                text: err.to_owned(),
            }));
            mic_busy.set(false);
            return;
        }

        let mut transcript = value
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if transcript.is_empty() && !use_apple {
            // Cloud transcription from the recorded WAV.
            let Some(provider) = active.clone() else {
                notice.set(Some(Notice {
                    ok: false,
                    text: "No provider configured for transcription.".to_owned(),
                }));
                mic_busy.set(false);
                return;
            };
            let Some(key) = cloud_key.clone() else {
                notice.set(Some(Notice {
                    ok: false,
                    text: "No API key for cloud transcription.".to_owned(),
                }));
                mic_busy.set(false);
                return;
            };
            let session = format!(
                "alterc-voice-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
            match alterc_llm::transcribe_audio(
                &provider.id,
                &provider.base_url,
                &key,
                &cloud_model,
                &session,
                &wav_path_string,
            )
            .await
            {
                Ok(text) => transcript = text,
                Err(err) => {
                    let _ = sidecars::remove_file_quiet(&wav_path_string);
                    notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    }));
                    mic_busy.set(false);
                    return;
                }
            }
        }
        let _ = sidecars::remove_file_quiet(&wav_path_string);
        if transcript.trim().is_empty() {
            notice.set(Some(Notice {
                ok: false,
                text: "No speech was recognized.".to_owned(),
            }));
            mic_busy.set(false);
            return;
        }
        // Insert into the composer without auto-sending.
        let existing = command.read().clone();
        let joined = if existing.trim().is_empty() {
            transcript
        } else {
            format!("{} {}", existing.trim_end(), transcript)
        };
        command.set(joined);
        notice.set(Some(Notice {
            ok: true,
            text: "Transcript added to the composer. Press Enter to run it.".to_owned(),
        }));
        mic_busy.set(false);
    });
}

static VOICE_PID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn cancel_voice(mut handles: Handles) {
    if !*handles.recording.read() {
        return;
    }
    handles.recording.set(false);
    let pid = VOICE_PID.load(Ordering::SeqCst);
    if pid > 0 {
        let _ = std::process::Command::new("/bin/kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
    handles.notice.set(None);
}

// --- UI -----------------------------------------------------------------------

fn app() -> impl IntoElement {
    use_init_theme(light_theme);

    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let p = palette(config.theme);

    let mut handles = Handles {
        command: use_state(String::new),
        entries: use_state(Vec::<LogEntry>::new),
        session_open: use_state(|| false),
        running: use_state(|| false),
        cancel: use_state(|| Arc::new(AtomicBool::new(false))),
        notice: use_state(|| None::<Notice>),
        context: use_state(|| None::<String>),
        recording: use_state(|| false),
        picking: use_state(|| false),
        menu: use_state(|| None::<Menu>),
        mic_busy: use_state(|| false),
    };

    // Resize the borderless window whenever composer/session/menu state changes.
    {
        let handles = handles;
        let config_for_effect = config.clone();
        use_side_effect(move || {
            let text = handles.command.read().clone();
            let session_open = *handles.session_open.read();
            let entries_now = handles.entries.read().clone();
            let menu = *handles.menu.read();
            let notice = handles.notice.read().is_some();
            let context = handles.context.read().is_some();
            let recording = *handles.recording.read();
            let picking = *handles.picking.read();
            let (w, h) = desired_window_size(
                &text,
                session_open,
                &entries_now,
                menu,
                notice,
                context,
                recording || picking,
                config_for_effect.providers.len(),
            );
            resize_window(w, h);
        });
    }

    let text_now = handles.command.read().clone();
    let typing = !text_now.trim().is_empty();
    let session_open = *handles.session_open.read();
    let running = *handles.running.read();
    let recording = *handles.recording.read();
    let picking = *handles.picking.read();
    let open_menu = *handles.menu.read();
    let notice_now = handles.notice.read().clone();
    let context_now = handles.context.read().clone();
    let active_extra = recording || picking;

    // Secondary toolbar visibility.
    let show_secondary = typing
        || session_open
        || open_menu.is_some()
        || notice_now.is_some()
        || context_now.is_some()
        || active_extra;

    let direction = detect_direction(&text_now);
    let align = if direction == TextDirection::Rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let lines = estimate_lines(&text_now, 46).min(6) as f32;
    let input_height = if text_now.trim().is_empty() {
        34.0
    } else {
        (lines * 22.0 + 8.0).max(36.0)
    };
    let capsule_height = input_height + 8.0;

    let provider = config.active_provider().cloned();

    // Closures for actions.
    let input_submit = {
        let handles = handles;
        let config = config.clone();
        move |e: Event<KeyboardEventData>| -> bool {
            if matches!(e.key, Key::Named(NamedKey::Enter))
                && !e.modifiers.contains(Modifiers::SHIFT)
            {
                let raw = handles.command.read().clone();
                submit_prompt(raw, handles, config.clone());
                false
            } else {
                true
            }
        }
    };
    let composer_action = {
        let handles = handles;
        let config = config.clone();
        move |_| {
            let mut handles = handles;
            if *handles.running.read() {
                handles.cancel.read().store(true, Ordering::SeqCst);
                handles.notice.set(Some(Notice {
                    ok: true,
                    text: "Stopping after the current action…".to_owned(),
                }));
            } else if *handles.recording.read() {
                cancel_voice(handles);
            } else if !handles.command.read().trim().is_empty() {
                let raw = handles.command.read().clone();
                submit_prompt(raw, handles, config.clone());
            } else {
                start_voice(handles, config.clone());
            }
        }
    };
    let pick_click = {
        let handles = handles;
        move |_| start_pointer_pick(handles)
    };
    let settings_click = move |_| settings::open_settings_window();
    let model_chip_click = {
        let handles = handles;
        move |_| {
            let mut handles = handles;
            let current = *handles.menu.read();
            handles.menu.set(if current == Some(Menu::Model) {
                None
            } else {
                Some(Menu::Model)
            });
        }
    };
    let voice_chip_click = {
        let handles = handles;
        move |_| {
            let mut handles = handles;
            let current = *handles.menu.read();
            handles.menu.set(if current == Some(Menu::Voice) {
                None
            } else {
                Some(Menu::Voice)
            });
        }
    };
    let clear_notice_click = {
        let handles = handles;
        move |_| {
            let mut handles = handles;
            handles.notice.set(None);
        }
    };
    let clear_context_click = {
        let handles = handles;
        move |_| {
            let mut handles = handles;
            handles.context.set(None);
        }
    };
    let clear_session_click = {
        let handles = handles;
        move |_| {
            let mut handles = handles;
            if !*handles.running.read() {
                handles.entries.write().clear();
                handles.session_open.set(false);
                handles.notice.set(None);
            }
        }
    };

    let model_label = match &provider {
        Some(pr) => format!("{} · {}", pr.label, sidecars::truncate(&pr.model, 22)),
        None => "No model".to_owned(),
    };
    let voice_lang = match config.voice.language.as_str() {
        "fa-IR" => "فارسی",
        "en-US" => "English",
        _ => "Auto",
    };
    let voice_engine_label = match config.voice.engine {
        VoiceEngine::Auto => "Auto",
        VoiceEngine::Apple => "Apple",
        VoiceEngine::Cloud => "Cloud",
    };
    let voice_label = format!("{} · {}", voice_engine_label, voice_lang);

    // Action button appearance.
    let (action_icon, action_color, action_bg, action_hover) = if running {
        (icons::STOP, p.text, p.surface_2, p.border)
    } else if recording {
        (icons::STOP, p.danger, p.surface_2, p.border)
    } else if typing {
        (icons::SEND, p.on_accent, p.accent, p.accent_hover)
    } else {
        (icons::MIC, p.text, p.surface_2, p.border)
    };

    let entries_now = handles.entries.read().clone();
    let log_height = log_scroll_height(&entries_now);

    let mut panel = rect()
        .expanded()
        .background(p.bg)
        .color(p.text)
        .font_family("Avenir Next")
        .font_size(14.)
        .corner_radius(20.)
        .border(Border::new().width(1.).fill(p.border))
        .padding(Gaps::new_all(PANEL_PAD))
        .spacing(8.)
        .content(Content::Flex)
        // Top composer row
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(9.)
                .cross_align(Alignment::Center)
                .child(
                    // Separate logo block
                    rect()
                        .width(Size::px(46.))
                        .height(Size::px(46.))
                        .corner_radius(13.)
                        .background(if p.dark { p.accent } else { (12, 20, 21) })
                        .center()
                        .window_drag()
                        .child(
                            SvgViewer::new(if p.dark {
                                icons::LOGO_ON_BLUE
                            } else {
                                icons::LOGO_ON_INK
                            })
                            .width(Size::px(31.))
                            .height(Size::px(31.))
                            .show_loader(false),
                        ),
                )
                .child(
                    // Capsule: expanding input + action button
                    rect()
                        .horizontal()
                        .width(Size::flex(1.))
                        .height(Size::px(capsule_height))
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(6.)
                        .background(p.surface)
                        .border(Border::new().width(1.).fill(
                            if typing && direction == TextDirection::Rtl {
                                p.accent
                            } else {
                                p.border
                            },
                        ))
                        .corner_radius(15.)
                        .padding(Gaps::new(4., 6., 4., 12.))
                        .child(
                            Input::new(handles.command)
                                .placeholder("Ask AlterC anything…  /  از AlterC بپرس…")
                                .multiline(true)
                                .auto_focus(true)
                                .flat()
                                .width(Size::flex(1.))
                                .height(Size::px(input_height))
                                .background(p.surface)
                                .focus_background(p.surface)
                                .border_fill(alpha(p.surface, 0))
                                .focus_border_fill(alpha(p.surface, 0))
                                .color(p.text)
                                .placeholder_color(p.faint)
                                .corner_radius(0.)
                                .padding(Gaps::new(4., 0., 4., 0.))
                                .text_align(align)
                                .on_pre_key_down(input_submit),
                        )
                        .child(
                            Button::new()
                                .flat()
                                .background(action_bg)
                                .hover_background(action_hover)
                                .border_fill(action_bg)
                                .corner_radius(18.)
                                .width(Size::px(36.))
                                .height(Size::px(36.))
                                .padding(Gaps::new_all(0.))
                                .on_press(composer_action)
                                .child(icons::icon(action_icon, 17., action_color)),
                        ),
                )
                .child(compact_icon_button(
                    icons::PICK,
                    p,
                    if picking { p.accent } else { p.text },
                    if picking { p.accent_soft } else { p.surface },
                    pick_click,
                ))
                .child(compact_icon_button(
                    icons::SETTINGS,
                    p,
                    p.text,
                    p.surface,
                    settings_click,
                )),
        );

    // Secondary toolbar
    if show_secondary {
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(34.))
            .content(Content::Flex)
            .spacing(7.)
            .cross_align(Alignment::Center);
        if recording {
            row = row.child(secondary_chip(
                "Listening… click stop to cancel or pause to finish",
                p,
                p.danger_text,
                p.surface_2,
                p.surface_2,
                |_| {},
                true,
            ));
        } else {
            row = row.child(secondary_chip(
                &format!("Voice · {voice_label}"),
                p,
                p.muted,
                p.surface_2,
                p.surface,
                voice_chip_click,
                open_menu == Some(Menu::Voice),
            ));
            row = row.child(secondary_chip(
                &format!("Model · {model_label}"),
                p,
                p.muted,
                p.surface_2,
                p.surface,
                model_chip_click,
                open_menu == Some(Menu::Model),
            ));
        }
        if let Some(ctx) = context_now.clone() {
            let count = ctx.lines().count();
            row = row.child(
                rect()
                    .horizontal()
                    .height(Size::px(30.))
                    .spacing(6.)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(0., 8., 0., 10.))
                    .background(p.accent_soft)
                    .corner_radius(15.)
                    .child(
                        label()
                            .text(format!("Screen context · {count} lines"))
                            .font_size(12.)
                            .font_weight(FontWeight::BOLD)
                            .color(if p.dark { (190, 202, 255) } else { p.accent }),
                    )
                    .child(small_x_button(p, clear_context_click)),
            );
        }
        // Flexible spacer
        row = row.child(rect().width(Size::flex(1.)));
        panel = panel.child(row);
    }

    if let Some(notice) = notice_now {
        panel = panel.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(32.))
                .content(Content::Flex)
                .spacing(8.)
                .cross_align(Alignment::Center)
                .padding(Gaps::new(0., 10., 0., 10.))
                .corner_radius(9.)
                .background(if notice.ok {
                    p.surface_2
                } else if p.dark {
                    (61, 38, 30)
                } else {
                    (255, 231, 220)
                })
                .child(
                    label()
                        .text(if notice.ok { "●" } else { "!" })
                        .font_family("Menlo")
                        .font_size(12.)
                        .color(if notice.ok { p.success } else { p.danger_text }),
                )
                .child(
                    label()
                        .text(notice.text)
                        .width(Size::flex(1.))
                        .font_size(12.5)
                        .color(if notice.ok { p.muted } else { p.danger_text }),
                )
                .child(small_x_button(p, clear_notice_click)),
        );
    }

    // Dropdown menus (inline panel under the toolbar).
    if let Some(menu) = open_menu {
        panel = panel.child(render_menu(menu, &config, p, handles));
    }

    // Session panel
    if session_open {
        let mut header = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .main_align(Alignment::SpaceBetween)
            .cross_align(Alignment::Center)
            .child(
                label()
                    .text(if running { "RUNNING" } else { "SESSION" })
                    .font_family("Menlo")
                    .font_size(10.)
                    .color(if running { p.accent } else { p.faint }),
            );
        if !running {
            header = header.child(small_x_button(p, clear_session_click));
        }
        let session = rect()
            .width(Size::fill())
            .background(p.surface)
            .border(Border::new().width(1.).fill(p.border))
            .corner_radius(14.)
            .padding(Gaps::new(10., 12., 10., 12.))
            .spacing(6.)
            .content(Content::Flex)
            .child(header)
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(log_height))
                    .spacing(7.)
                    .show_scrollbar(true)
                    .children(if entries_now.is_empty() {
                        vec![
                            rect().key(0).child(
                                label()
                                    .text("Waiting for the model…")
                                    .font_size(13.)
                                    .color(p.faint),
                            ),
                        ]
                    } else {
                        entries_now
                            .iter()
                            .enumerate()
                            .map(|(i, entry)| log_entry_view(entry.clone(), i, p))
                            .collect()
                    }),
            );
        panel = panel.child(session);
    }

    panel
}

// --- Small UI builders -------------------------------------------------------

fn compact_icon_button(
    svg: &'static [u8],
    p: Palette,
    color: (u8, u8, u8),
    bg: (u8, u8, u8),
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    Button::new()
        .flat()
        .background(bg)
        .hover_background(p.surface_2)
        .border_fill(if bg == p.surface_2 { p.border } else { bg })
        .corner_radius(14.)
        .width(Size::px(38.))
        .height(Size::px(38.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(svg, 17., color))
}

fn secondary_chip(
    text: &str,
    p: Palette,
    color: (u8, u8, u8),
    bg: (u8, u8, u8),
    hover: (u8, u8, u8),
    on_press: impl FnMut(Event<PressEventData>) + 'static,
    open: bool,
) -> Button {
    Button::new()
        .flat()
        .background(if open { p.border } else { bg })
        .hover_background(hover)
        .border_fill(if open { p.border } else { bg })
        .color(color)
        .corner_radius(17.)
        .height(Size::px(32.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            rect()
                .horizontal()
                .spacing(5.)
                .cross_align(Alignment::Center)
                .child(label().text(text.to_owned()).font_size(12.).color(color))
                .child(icons::icon(icons::CHEVRON, 12., p.faint)),
        )
}

fn small_x_button(p: Palette, on_press: impl FnMut(Event<PressEventData>) + 'static) -> Button {
    Button::new()
        .flat()
        .background(alpha(p.surface, 0))
        .hover_background(p.surface_2)
        .border_fill(alpha(p.surface, 0))
        .corner_radius(10.)
        .width(Size::px(26.))
        .height(Size::px(26.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(icons::CLOSE, 13., p.faint))
}

fn log_entry_view(entry: LogEntry, index: usize, p: Palette) -> Rect {
    match entry {
        LogEntry::User(text) => rect()
            .key(index)
            .width(Size::fill())
            .spacing(2.)
            .child(
                label()
                    .text("YOU")
                    .font_family("Menlo")
                    .font_size(9.5)
                    .color(p.accent),
            )
            .child(label().text(text).font_size(14.).color(p.text)),
        LogEntry::Assistant(text) => rect()
            .key(index)
            .width(Size::fill())
            .spacing(2.)
            .child(
                label()
                    .text("ALTERC")
                    .font_family("Menlo")
                    .font_size(9.5)
                    .color(p.faint),
            )
            .child(label().text(text).font_size(13.5).color(p.muted)),
        LogEntry::Tool { name, args, result } => {
            let mut block = rect().key(index).width(Size::fill()).spacing(2.);
            match result {
                None => {
                    block = block.child(
                        label()
                            .text(format!("… {name}  {args}"))
                            .font_family("Menlo")
                            .font_size(11.)
                            .color(p.faint),
                    );
                }
                Some((ok, lines)) => {
                    block = block.child(
                        rect()
                            .horizontal()
                            .spacing(6.)
                            .cross_align(Alignment::Center)
                            .child(
                                label()
                                    .text(if ok { "✓" } else { "!" })
                                    .font_family("Menlo")
                                    .font_size(11.)
                                    .color(if ok { p.success } else { p.danger_text }),
                            )
                            .child(
                                label()
                                    .text(name.clone())
                                    .font_family("Menlo")
                                    .font_size(11.)
                                    .font_weight(FontWeight::BOLD)
                                    .color(p.muted),
                            )
                            .maybe(!args.is_empty(), |el| {
                                el.child(
                                    label()
                                        .text(sidecars::truncate(&args, 60))
                                        .font_family("Menlo")
                                        .font_size(10.5)
                                        .color(p.faint),
                                )
                            }),
                    );
                    for (i, line) in lines.iter().take(4).enumerate() {
                        block = block.child(
                            label()
                                .key(1000 + i)
                                .text(format!("  {line}"))
                                .font_family("Menlo")
                                .font_size(10.5)
                                .color(if ok { p.faint } else { p.danger_text }),
                        );
                    }
                }
            }
            block
        }
    }
}

fn render_menu(menu: Menu, config: &alterc_core::AppConfig, p: Palette, handles: Handles) -> Rect {
    let mut box_el = rect()
        .width(Size::fill())
        .background(p.surface)
        .border(Border::new().width(1.).fill(p.border))
        .corner_radius(12.)
        .padding(Gaps::new(8., 8., 8., 8.))
        .spacing(2.);
    match menu {
        Menu::Model => {
            for provider in &config.providers {
                let selected = provider.id == config.active_provider;
                let id = provider.id.clone();
                let label_text = format!("{} · {}", provider.label, provider.model);
                let mut menu_state = handles.menu;
                let has_key = config_store::keychain_has(&provider.id);
                let row = menu_row(
                    &label_text,
                    if has_key { None } else { Some("no key") },
                    selected,
                    p,
                    move |_| {
                        let id = id.clone();
                        config_store::update(move |cfg| cfg.active_provider = id.clone());
                        menu_state.set(None);
                    },
                );
                box_el = box_el.child(row);
            }
            let mut menu_state = handles.menu;
            box_el = box_el.child(
                Button::new()
                    .flat()
                    .background(alpha(p.surface, 0))
                    .hover_background(p.surface_2)
                    .border_fill(alpha(p.surface, 0))
                    .corner_radius(7.)
                    .height(Size::px(30.))
                    .width(Size::fill())
                    .padding(Gaps::new(0., 10., 0., 10.))
                    .on_press(move |_| {
                        menu_state.set(None);
                        settings::open_settings_window();
                    })
                    .child(
                        label()
                            .text("Providers & API keys…")
                            .font_size(12.)
                            .color(p.accent),
                    ),
            );
        }
        Menu::Voice => {
            box_el = box_el.child(menu_caption("Engine", p));
            for engine in VoiceEngine::ALL {
                let selected = config.voice.engine == engine;
                let mut menu_state = handles.menu;
                box_el = box_el.child(menu_row(engine.label(), None, selected, p, move |_| {
                    config_store::update(move |cfg| cfg.voice.engine = engine);
                    menu_state.set(None);
                }));
            }
            box_el = box_el.child(menu_caption("Language", p));
            for (value, label) in [
                ("auto", "Auto (follow input)"),
                ("fa-IR", "فارسی (fa-IR)"),
                ("en-US", "English (en-US)"),
            ] {
                let selected = config.voice.language == value;
                let mut menu_state = handles.menu;
                let value = value.to_owned();
                box_el = box_el.child(menu_row(
                    label,
                    if value == "fa-IR" {
                        Some("cloud")
                    } else {
                        None
                    },
                    selected,
                    p,
                    move |_| {
                        let value = value.clone();
                        config_store::update(move |cfg| cfg.voice.language = value.clone());
                        menu_state.set(None);
                    },
                ));
            }
        }
    }
    box_el
}

fn menu_caption(text: &str, p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .padding(Gaps::new(6., 10., 2., 10.))
        .child(
            label()
                .text(text.to_owned())
                .font_family("Menlo")
                .font_size(9.5)
                .color(p.faint),
        )
}

fn menu_row(
    text: &str,
    hint: Option<&str>,
    selected: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    Button::new()
        .flat()
        .background(if selected { p.accent_soft } else { p.surface })
        .hover_background(p.surface_2)
        .border_fill(if selected { p.accent_soft } else { p.surface })
        .corner_radius(7.)
        .height(Size::px(34.))
        .width(Size::fill())
        .padding(Gaps::new(0., 10., 0., 10.))
        .on_press(on_press)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(text.to_owned())
                        .font_size(12.5)
                        .color(if selected {
                            if p.dark { (190, 202, 255) } else { p.accent }
                        } else {
                            p.text
                        }),
                )
                .maybe(hint.is_some(), |el| {
                    el.child(
                        label()
                            .text(hint.unwrap_or("").to_owned())
                            .font_family("Menlo")
                            .font_size(10.)
                            .color(p.faint),
                    )
                }),
        )
}
