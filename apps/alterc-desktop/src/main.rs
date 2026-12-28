//! AlterC v0.2 — minimal floating command panel (Figma/OpenSkydive-inspired).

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
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use freya::winit::dpi::{LogicalSize, PhysicalPosition};
use freya::winit::window::WindowLevel;
use keyboard_types::{Key, Modifiers, NamedKey};
use palette::{Palette, alpha, palette};
use serde_json::Value;

const IDLE_WIDTH: f64 = 640.0;
const ACTIVE_WIDTH: f64 = 760.0;
const MARGIN: f32 = 10.0;

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    config_store::init();

    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(app)
                .with_title("AlterC")
                .with_size(IDLE_WIDTH, 66.)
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
                        let y = (size.height as f64 * 0.15).max(48.0 * scale);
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
        .map(|l| sidecars::truncate(l.trim(), 96))
        .collect();
    if lines.is_empty() {
        vec!["(no output)".to_owned()]
    } else {
        lines
    }
}

fn log_scroll_height(entries: &[LogEntry]) -> f32 {
    if entries.is_empty() {
        34.0
    } else {
        let mut total = 0.0;
        for entry in entries {
            total += match entry {
                LogEntry::User(text) => 20.0 + (text.chars().count() as f32 / 76.0).ceil() * 18.0,
                LogEntry::Assistant(text) => {
                    18.0 + (text.chars().count() as f32 / 84.0).ceil() * 17.0
                }
                LogEntry::Tool { result, .. } => match result {
                    None => 20.0,
                    Some((_, lines)) => 20.0 + lines.len() as f32 * 15.0,
                },
            };
        }
        total.clamp(44.0, 300.0)
    }
}

fn menu_height(menu: Menu, provider_count: usize) -> f32 {
    match menu {
        Menu::Model => 14.0 + provider_count as f32 * 32.0 + 32.0,
        Menu::Voice => 14.0 + 3.0 * 32.0 + 3.0 * 32.0 + 16.0,
    }
}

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

fn composer_metrics(text: &str) -> (f32, f32) {
    let lines = estimate_lines(text, 44).min(6);
    let input_h = if text.trim().is_empty() {
        30.0
    } else {
        20.0 * lines as f32 + 8.0
    };
    let capsule_h = (input_h + 14.0).max(46.0);
    (input_h, capsule_h)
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
    let (_, capsule_h) = composer_metrics(text);
    let row_h = capsule_h.max(44.0);
    let show_secondary = active || menu.is_some() || notice || context;
    let mut height = MARGIN * 2.0 + row_h;
    if show_secondary {
        height += 6.0 + 30.0;
    }
    if notice {
        height += 3.0 + 20.0;
    }
    if let Some(menu) = menu {
        height += 6.0 + menu_height(menu, provider_count);
    }
    if session_open {
        height += 8.0 + 12.0 + 14.0 + log_scroll_height(entries);
    }
    (width, height.clamp(66.0, 760.0) as f64)
}

// --- Submission --------------------------------------------------------------

fn submit_prompt(raw: String, mut handles: Handles, config: alterc_core::AppConfig) {
    let prompt = raw.trim().to_owned();
    if prompt.is_empty() || *handles.running.read() {
        return;
    }

    let provider = config.active_provider().cloned();
    let key_result = provider
        .as_ref()
        .map(|p| config_store::keychain_get(&p.id))
        .unwrap_or(Ok(None));
    let provider_ready = match (&provider, &key_result) {
        (Some(p), Ok(Some(_))) => !p.base_url.trim().is_empty() && !p.model.trim().is_empty(),
        _ => false,
    };

    // With a ready planner, every prompt goes to the model so natural language
    // ("open digikala and find adidas shoes") is never hijacked by a local parser.
    if !provider_ready {
        let local = parse_command(&prompt);
        if matches!(
            local,
            Command::Help
                | Command::About
                | Command::Recipe { .. }
                | Command::Open { .. }
                | Command::Scan { .. }
        ) {
            handles.command.set(String::new());
            handles.session_open.set(true);
            handles.menu.set(None);
            handles.notice.set(None);
            run_local_command(prompt, handles);
            return;
        }
        let text = match (&provider, &key_result) {
            (None, _) => "No planner selected. Open Settings → Models & Providers.",
            (Some(_), Ok(None)) => {
                "No API key stored for this planner. Open Settings → Models & Providers, paste the key and press Save."
            }
            (Some(_), Err(err)) => {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("Keychain: {err}"),
                }));
                return;
            }
            (Some(p), _) => {
                handles.command.set(prompt);
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("{} needs a Base URL and Model. Open Settings.", p.label),
                }));
                return;
            }
        };
        handles.command.set(prompt);
        handles.notice.set(Some(Notice {
            ok: false,
            text: text.to_owned(),
        }));
        return;
    }

    let provider = provider.expect("provider ready");
    let api_key = match config_store::keychain_get(&provider.id) {
        Ok(Some(key)) => key,
        Ok(None) => {
            handles.command.set(prompt);
            handles.notice.set(Some(Notice {
                ok: false,
                text: "No API key stored for this planner. Open Settings → Models & Providers."
                    .to_owned(),
            }));
            return;
        }
        Err(err) => {
            handles.command.set(prompt);
            handles.notice.set(Some(Notice {
                ok: false,
                text: format!("Keychain error: {err}"),
            }));
            return;
        }
    };

    handles.command.set(String::new());
    handles.session_open.set(true);
    handles.menu.set(None);
    handles.notice.set(None);
    let context = handles.context.read().clone();
    handles.context.set(None);

    handles.entries.write().push(LogEntry::User(prompt.clone()));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag.clone());
    handles.running.set(true);

    let runtime = ProviderRuntime { provider, api_key };
    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut cancel_state = handles.cancel;
    let prompt_for_task = prompt.clone();

    spawn(async move {
        agent::run_task(
            &runtime,
            &prompt_for_task,
            context.as_deref(),
            cancel_flag.clone(),
            move |event| match event {
                AgentEvent::AssistantText(text) => {
                    let duplicate = matches!(entries.read().last(), Some(LogEntry::Assistant(prev)) if prev.trim() == text.trim());
                    if !duplicate {
                        entries.write().push(LogEntry::Assistant(text));
                    }
                }
                AgentEvent::ToolStarted { name, args } => {
                    entries.write().push(LogEntry::Tool { name, args, result: None });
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
                        list.push(LogEntry::Tool { name, args: String::new(), result: Some((ok, lines)) });
                    }
                }
                AgentEvent::Finished(summary) => {
                    let last_same = matches!(entries.read().last(), Some(LogEntry::Assistant(text)) if text.trim() == summary.trim());
                    if !last_same && !summary.trim().is_empty() {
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
        if *running.read() {
            running.set(false);
        }
        let lines = entries_to_history_lines(&entries.read());
        let summary = history_summary(&entries.read());
        config_store::append_history(&prompt_for_task, &summary, lines);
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
            LogEntry::Assistant(text) => Some(summarize(text, 160)),
            _ => None,
        })
        .unwrap_or_else(|| "Completed".to_owned())
}

fn run_local_command(prompt: String, mut handles: Handles) {
    handles.entries.write().push(LogEntry::User(prompt.clone()));
    match parse_command(&prompt) {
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
                None => handles.notice.set(Some(Notice { ok: false, text: format!("No built-in recipe named `{name}`. Try `recipe list`.") })),
            },
        },
        Command::Open { target } => match normalize_open_target(&target) {
            Some(url) => match sidecars::open_url(&url) {
                Ok(()) => handles.entries.write().push(LogEntry::Assistant(format!("Opened {url}."))),
                Err(err) => handles.notice.set(Some(Notice { ok: false, text: err })),
            },
            None => handles.notice.set(Some(Notice { ok: false, text: format!("`{target}` is not an http(s) URL. Add an API key to let the planner handle natural-language commands.") })),
        },
        Command::Scan { app } => {
            handles.running.set(true);
            handles.entries.write().push(LogEntry::Tool { name: "ui-scan".to_owned(), args: app.clone(), result: None });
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
                    notice.set(Some(Notice { ok: false, text: "Scan failed — grant Screen Recording to AlterC or see the log.".to_owned() }));
                }
                running.set(false);
                let lines = entries_to_history_lines(&entries.read());
                let summary = history_summary(&entries.read());
                config_store::append_history(&prompt, &summary, lines);
            });
        }
        _ => {
            handles.entries.write().push(LogEntry::Assistant("Configure a planner in Settings to run natural language.".to_owned()));
        }
    }
}

// --- Pointer pick --------------------------------------------------------------

fn start_pointer_pick(mut handles: Handles) {
    if *handles.picking.read() || *handles.running.read() {
        return;
    }
    handles.picking.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: "Drag over a screen region…".to_owned(),
    }));
    let mut picking = handles.picking;
    let mut context = handles.context;
    let mut notice = handles.notice;
    let image_path = std::env::temp_dir().join(format!("alterc-pick-{}.png", std::process::id()));
    let path_string = image_path.to_string_lossy().into_owned();
    spawn(async move {
        let p1 = path_string.clone();
        let picked = tokio::task::spawn_blocking(move || sidecars::pick_screen_region(&p1))
            .await
            .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
        match picked {
            Ok(()) => {
                let p2 = path_string.clone();
                let scan = tokio::task::spawn_blocking(move || sidecars::scan_image(&p2))
                    .await
                    .unwrap_or_else(|err| Err(format!("Task failed: {err}")));
                sidecars::remove_file_quiet(&path_string);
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
                    Ok(_) => notice.set(Some(Notice {
                        ok: false,
                        text: "No text recognized in that region.".to_owned(),
                    })),
                    Err(err) => notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    })),
                }
            }
            Err(err) => {
                sidecars::remove_file_quiet(&path_string);
                if err == "Selection cancelled." || err.is_empty() {
                    notice.set(None);
                } else {
                    notice.set(Some(Notice {
                        ok: false,
                        text: format!("Screen selection failed: {err}"),
                    }));
                }
            }
        }
        picking.set(false);
    });
}

// --- Voice ---------------------------------------------------------------------

static VOICE_PID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn voice_settings(
    config: &alterc_core::AppConfig,
) -> (String, alterc_core::ProviderConfig, String) {
    let provider = config
        .provider(&config.voice.cloud_provider)
        .cloned()
        .or_else(|| config.active_provider().cloned())
        .unwrap_or_else(|| alterc_core::default_providers()[0].clone());
    let model = config.voice.cloud_model.trim().to_owned();
    (config.voice.language.clone(), provider, model)
}

fn start_voice(mut handles: Handles, config: alterc_core::AppConfig) {
    if *handles.recording.read() {
        cancel_voice(handles);
        return;
    }
    if *handles.running.read() || *handles.mic_busy.read() {
        return;
    }
    let Some(bin) = sidecars::sidecar_path("alterc-system") else {
        handles.notice.set(Some(Notice {
            ok: false,
            text: "Voice helper is missing from this build.".to_owned(),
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
    let language = config.voice.language.clone();
    let engine = config.voice.engine;

    let apple_locale: Option<&str> = match language.as_str() {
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
            if apple_en {
                Some("en-US")
            } else if apple_fa {
                Some("fa-IR")
            } else {
                None
            }
        }
    };
    let use_apple = match engine {
        VoiceEngine::Apple => apple_locale.is_some(),
        VoiceEngine::Cloud => false,
        VoiceEngine::Auto => apple_locale.is_some(),
    };

    if !use_apple {
        if engine == VoiceEngine::Auto && language != "en-US" {
            // Never silently hit a planner provider's endpoint for audio.
            handles.notice.set(Some(Notice {
                ok: false,
                text: "Apple Speech does not support Persian on this Mac. Add an audio-capable provider and choose Cloud transcription in Settings → Voice.".to_owned(),
            }));
            return;
        }
        // Explicit cloud engine: validate its dedicated provider and key first.
        let (_, provider, model) = voice_settings(&config);
        if provider.protocol != alterc_core::Protocol::OpenAi || model.is_empty() {
            handles.notice.set(Some(Notice { ok: false, text: "Cloud transcription needs an OpenAI-compatible transcription provider and model in Settings → Voice.".to_owned() }));
            return;
        }
        let key_probe = config_store::keychain_get(&provider.id);
        match key_probe {
            Ok(Some(_)) => {}
            Ok(None) => {
                handles.notice.set(Some(Notice { ok: false, text: format!("The voice provider (${}) has no API key stored. Open Settings → Models & Providers.", provider.label) }));
                return;
            }
            Err(err) => {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("Keychain error: {err}"),
                }));
                return;
            }
        }
    }

    let (_, cloud_provider, cloud_model) = voice_settings(&config);
    let cloud_key = config_store::keychain_get(&cloud_provider.id)
        .ok()
        .flatten();

    handles.recording.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: "Listening… speak, pause to finish.".to_owned(),
    }));

    let mut recording = handles.recording;
    let mut mic_busy = handles.mic_busy;
    let mut command = handles.command;
    let mut notice = handles.notice;
    let json_path = std::env::temp_dir().join(format!("alterc-voice-{}.json", std::process::id()));
    let json_string = json_path.to_string_lossy().into_owned();
    let wav_path = std::env::temp_dir().join(format!("alterc-voice-{}.wav", std::process::id()));
    let wav_string = wav_path.to_string_lossy().into_owned();
    let locale_owned = apple_locale.unwrap_or("en-US").to_owned();
    let engine_use_apple = use_apple;

    mic_busy.set(true);
    spawn(async move {
        let mut cmd = tokio::process::Command::new(&bin);
        if engine_use_apple {
            cmd.args([
                "listen",
                "--locale",
                &locale_owned,
                "--max-seconds",
                "15",
                "--out",
                &json_string,
            ]);
        } else {
            cmd.args([
                "record",
                "--max-seconds",
                "15",
                "--out",
                &json_string,
                "--wav",
                &wav_string,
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
        VOICE_PID.store(child.id().unwrap_or(0) as i32, Ordering::SeqCst);
        let wait_result = child.wait().await;
        VOICE_PID.store(0, Ordering::SeqCst);
        let was_cancelled = !*recording.read();
        recording.set(false);
        let parsed: Option<Value> = std::fs::read_to_string(&json_string)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        sidecars::remove_file_quiet(&json_string);
        sidecars::remove_file_quiet(&wav_string);
        mic_busy.set(false);
        if was_cancelled {
            notice.set(None);
            return;
        }
        if let Err(err) = wait_result {
            notice.set(Some(Notice {
                ok: false,
                text: format!("Voice helper failed: {err}"),
            }));
            return;
        }
        let Some(value) = parsed else {
            notice.set(Some(Notice {
                ok: false,
                text: "Voice helper returned no result. Check Microphone and Speech permissions."
                    .to_owned(),
            }));
            return;
        };
        if let Some(err) = value.get("error").and_then(Value::as_str) {
            notice.set(Some(Notice {
                ok: false,
                text: err.to_owned(),
            }));
            return;
        }
        let mut transcript = value
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if transcript.is_empty() && !engine_use_apple {
            let Some(key) = cloud_key.clone() else {
                notice.set(Some(Notice {
                    ok: false,
                    text: "Voice provider has no API key.".to_owned(),
                }));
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
                &cloud_provider.id,
                &cloud_provider.base_url,
                &key,
                &cloud_model,
                &session,
                &wav_string,
            )
            .await
            {
                Ok(text) => transcript = text,
                Err(err) => {
                    notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    }));
                    return;
                }
            }
        }
        if transcript.trim().is_empty() {
            notice.set(Some(Notice {
                ok: false,
                text: "No speech was recognized.".to_owned(),
            }));
            return;
        }
        let existing = command.read().clone();
        let joined = if existing.trim().is_empty() {
            transcript
        } else {
            format!("{} {}", existing.trim_end(), transcript)
        };
        command.set(joined);
        notice.set(Some(Notice {
            ok: true,
            text: "Transcript added to the composer.".to_owned(),
        }));
    });
}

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

// --- Main UI -------------------------------------------------------------------

fn app() -> impl IntoElement {
    use_init_theme(light_theme);

    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let p = palette(config.theme);
    let main_window_id = Platform::window_id();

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
    let (input_height, capsule_height) = composer_metrics(&text_now);
    let provider = config.active_provider().cloned();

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
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            if *handles.running.read() {
                handles.cancel.read().store(true, Ordering::SeqCst);
                handles.notice.set(Some(Notice {
                    ok: true,
                    text: "Stopping…".to_owned(),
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
        move |_: Event<PressEventData>| start_pointer_pick(handles)
    };
    let settings_click =
        move |_: Event<PressEventData>| settings::open_settings_window(main_window_id);
    let model_chip_click = {
        let handles = handles;
        move |_: Event<PressEventData>| {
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
        move |_: Event<PressEventData>| {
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
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            handles.notice.set(None);
        }
    };
    let clear_context_click = {
        let handles = handles;
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            handles.context.set(None);
        }
    };
    let clear_session_click = {
        let handles = handles;
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            if !*handles.running.read() {
                handles.entries.write().clear();
                handles.session_open.set(false);
                handles.notice.set(None);
            }
        }
    };

    let model_label = match &provider {
        Some(pr) => format!("{} · {}", pr.label, sidecars::truncate(&pr.model, 24)),
        None => "No model".to_owned(),
    };
    let voice_lang = match config.voice.language.as_str() {
        "fa-IR" => "فارسی",
        "en-US" => "English",
        _ => "Auto",
    };
    let voice_label = format!("{} · {}", config.voice.engine.label(), voice_lang);

    let (action_icon, action_color, action_bg) = if running || recording {
        (icons::STOP, p.text, p.surface_2)
    } else if typing {
        (icons::SEND, p.on_accent, p.accent)
    } else {
        (icons::MIC, p.muted, p.surface_2)
    };

    let entries_now = handles.entries.read().clone();
    let scroll_height = log_scroll_height(&entries_now);
    let capsule_radius = if input_height > 32.0 { 18.0 } else { 23.0 };

    let mut root = rect()
        .expanded()
        .padding(Gaps::new_all(MARGIN))
        .spacing(6.)
        .content(Content::Flex)
        .font_family("Helvetica Neue")
        .font_size(14.)
        .color(p.text);

    // Row 1: logo block + composer capsule + pointer-pick + settings.
    root = root.child(
        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .spacing(8.)
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::px(44.))
                    .height(Size::px(44.))
                    .corner_radius(14.)
                    .background(p.accent)
                    .center()
                    .window_drag()
                    .child(
                        SvgViewer::new(icons::LOGO_ON_BLUE)
                            .width(Size::px(29.))
                            .height(Size::px(29.))
                            .show_loader(false),
                    ),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::flex(1.))
                    .height(Size::px(capsule_height))
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(4.)
                    .background(p.surface)
                    .border(Border::new().width(1.).fill(if typing {
                        p.border_strong
                    } else {
                        p.border
                    }))
                    .corner_radius(capsule_radius)
                    .padding(Gaps::new(3., 5., 3., 15.))
                    .child(
                        Input::new(handles.command)
                            .placeholder("Ask AlterC anything…")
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
                            .padding(Gaps::new(2., 0., 2., 0.))
                            .text_align(align)
                            .on_pre_key_down(input_submit),
                    )
                    .child(
                        Button::new()
                            .flat()
                            .background(action_bg)
                            .hover_background(p.surface_3)
                            .border_fill(action_bg)
                            .corner_radius(17.)
                            .width(Size::px(34.))
                            .height(Size::px(34.))
                            .padding(Gaps::new_all(0.))
                            .on_press(composer_action)
                            .child(icons::icon(action_icon, 16., action_color)),
                    ),
            )
            .child(circle_icon_button(
                icons::PICK,
                p,
                if picking { p.accent } else { p.muted },
                pick_click,
            ))
            .child(circle_icon_button(
                icons::SETTINGS,
                p,
                p.muted,
                settings_click,
            )),
    );

    // Secondary controls (only when active / session / menu / notice / context).
    if show_secondary {
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(30.))
            .padding(Gaps::new(0., 2., 0., 54.))
            .content(Content::Flex)
            .spacing(6.)
            .cross_align(Alignment::Center);
        if recording {
            row = row.child(mini_pill(
                "Listening… click the stop button to cancel",
                p,
                p.danger_text,
                p.surface,
                p.border,
                |_| {},
                true,
            ));
        } else {
            row = row.child(mini_pill(
                &format!("Voice · {voice_label}"),
                p,
                p.muted,
                p.surface,
                p.border,
                voice_chip_click,
                open_menu == Some(Menu::Voice),
            ));
            row = row.child(mini_pill(
                &format!("Model · {model_label}"),
                p,
                p.muted,
                p.surface,
                p.border,
                model_chip_click,
                open_menu == Some(Menu::Model),
            ));
        }
        if let Some(ctx) = context_now.clone() {
            row = row.child(
                rect()
                    .horizontal()
                    .height(Size::px(27.))
                    .spacing(5.)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(0., 6., 0., 10.))
                    .background(p.surface)
                    .border(Border::new().width(1.).fill(p.border))
                    .corner_radius(14.)
                    .child(
                        label()
                            .text(format!("Screen · {} lines", ctx.lines().count()))
                            .font_size(11.5)
                            .color(p.muted),
                    )
                    .child(small_x_button(p, clear_context_click)),
            );
        }
        row = row.child(rect().width(Size::flex(1.)));
        root = root.child(row);
    }

    if let Some(notice) = notice_now {
        root = root.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(20.))
                .padding(Gaps::new(0., 2., 0., 54.))
                .content(Content::Flex)
                .spacing(6.)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(if notice.ok { "●" } else { "!" })
                        .font_size(10.)
                        .color(if notice.ok { p.success } else { p.danger_text }),
                )
                .child(
                    label()
                        .text(notice.text)
                        .font_size(11.5)
                        .color(if notice.ok { p.muted } else { p.danger_text })
                        .width(Size::flex(1.)),
                )
                .child(small_x_button(p, clear_notice_click)),
        );
    }

    if let Some(menu) = open_menu {
        root = root.child(render_menu(menu, &config, p, handles, main_window_id));
    }

    if session_open {
        let mut header = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .main_align(Alignment::SpaceBetween)
            .cross_align(Alignment::Center);
        if running {
            header = header.child(
                rect()
                    .horizontal()
                    .spacing(6.)
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .width(Size::px(6.))
                            .height(Size::px(6.))
                            .corner_radius(3.)
                            .background(p.accent),
                    )
                    .child(label().text("Working").font_size(11.).color(p.faint)),
            );
        } else {
            header = header.child(rect());
        }
        if !running {
            header = header.child(small_x_button(p, clear_session_click));
        }
        let session = rect()
            .width(Size::fill())
            .background(p.surface)
            .border(Border::new().width(1.).fill(p.border))
            .corner_radius(18.)
            .padding(Gaps::new(10., 12., 10., 12.))
            .spacing(4.)
            .content(Content::Flex)
            .child(header)
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(scroll_height))
                    .spacing(6.)
                    .show_scrollbar(true)
                    .children(if entries_now.is_empty() {
                        vec![
                            rect()
                                .key(0)
                                .child(label().text("Working…").font_size(12.5).color(p.faint)),
                        ]
                    } else {
                        entries_now
                            .iter()
                            .enumerate()
                            .map(|(i, entry)| log_entry_view(entry.clone(), i, p))
                            .collect()
                    }),
            );
        root = root.child(session);
    }

    root
}

// --- Small UI builders ---------------------------------------------------------

fn circle_icon_button(
    svg: &'static [u8],
    p: Palette,
    color: (u8, u8, u8),
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    Button::new()
        .flat()
        .background(p.surface)
        .hover_background(p.surface_2)
        .border_fill(p.border)
        .corner_radius(19.)
        .width(Size::px(38.))
        .height(Size::px(38.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(svg, 16., color))
}

fn mini_pill(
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
        .background(if open { p.surface_2 } else { bg })
        .hover_background(hover)
        .border_fill(p.border)
        .color(color)
        .corner_radius(14.)
        .height(Size::px(27.))
        .padding(Gaps::new(0., 11., 0., 11.))
        .on_press(on_press)
        .child(
            rect()
                .horizontal()
                .spacing(4.)
                .cross_align(Alignment::Center)
                .child(label().text(text.to_owned()).font_size(11.5).color(color))
                .child(icons::icon(icons::CHEVRON, 10., p.faint)),
        )
}

fn small_x_button(p: Palette, on_press: impl FnMut(Event<PressEventData>) + 'static) -> Button {
    Button::new()
        .flat()
        .background(p.surface)
        .hover_background(p.surface_2)
        .border_fill(p.surface)
        .corner_radius(9.)
        .width(Size::px(20.))
        .height(Size::px(20.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(icons::CLOSE, 10., p.faint))
}

fn log_entry_view(entry: LogEntry, index: usize, p: Palette) -> Rect {
    match entry {
        LogEntry::User(text) => rect()
            .key(index)
            .width(Size::fill())
            .padding(Gaps::new(0., 0., 4., 0.))
            .child(
                label()
                    .text(text)
                    .font_size(13.5)
                    .font_weight(FontWeight::MEDIUM)
                    .color(p.text),
            ),
        LogEntry::Assistant(text) => rect()
            .key(index)
            .width(Size::fill())
            .child(label().text(text).font_size(13.).color(p.muted)),
        LogEntry::Tool { name, args, result } => {
            let mut block = rect().key(index).width(Size::fill()).spacing(1.);
            match result {
                None => {
                    block = block.child(
                        label()
                            .text(format!("· {name}  {args}"))
                            .font_family("Menlo")
                            .font_size(10.5)
                            .color(p.faint),
                    );
                }
                Some((ok, lines)) => {
                    let mut head = rect()
                        .horizontal()
                        .spacing(5.)
                        .cross_align(Alignment::Center)
                        .child(
                            label()
                                .text(if ok { "✓" } else { "!" })
                                .font_family("Menlo")
                                .font_size(10.5)
                                .color(if ok { p.success } else { p.danger_text }),
                        )
                        .child(
                            label()
                                .text(name.clone())
                                .font_family("Menlo")
                                .font_size(10.5)
                                .color(p.muted),
                        );
                    if !args.is_empty() {
                        head = head.child(
                            label()
                                .text(sidecars::truncate(&args, 52))
                                .font_family("Menlo")
                                .font_size(10.)
                                .color(p.faint),
                        );
                    }
                    block = block.child(head);
                    for (i, line) in lines.iter().take(4).enumerate() {
                        block = block.child(
                            label()
                                .key(1000 + i)
                                .text(format!("  {line}"))
                                .font_family("Menlo")
                                .font_size(10.)
                                .color(if ok { p.faint } else { p.danger_text }),
                        );
                    }
                }
            }
            block
        }
    }
}

fn render_menu(
    menu: Menu,
    config: &alterc_core::AppConfig,
    p: Palette,
    handles: Handles,
    main_window_id: freya::winit::window::WindowId,
) -> Rect {
    let mut box_el = rect()
        .width(Size::fill())
        .padding(Gaps::new(0., 54., 0., 54.))
        .child(
            rect()
                .width(Size::fill())
                .background(p.surface)
                .border(Border::new().width(1.).fill(p.border))
                .corner_radius(14.)
                .padding(Gaps::new(6., 6., 6., 6.))
                .spacing(1.)
                .children(match menu {
                    Menu::Model => {
                        let mut rows: Vec<Element> = Vec::new();
                        for provider in &config.providers {
                            let selected = provider.id == config.active_provider;
                            let mut menu_state = handles.menu;
                            let has_key = config_store::keychain_has(&provider.id);
                            let id = provider.id.clone();
                            rows.push(
                                menu_row(
                                    &format!(
                                        "{}  ·  {}",
                                        provider.label,
                                        sidecars::truncate(&provider.model, 30)
                                    ),
                                    if has_key { None } else { Some("no key") },
                                    selected,
                                    p,
                                    move |_: Event<PressEventData>| {
                                        let value = id.clone();
                                        config_store::update(move |cfg| {
                                            cfg.active_provider = value.clone()
                                        });
                                        menu_state.set(None);
                                    },
                                )
                                .into_element(),
                            );
                        }
                        rows.push(
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .main_align(Alignment::End)
                                .padding(Gaps::new(4., 8., 2., 8.))
                                .child(
                                    Button::new()
                                        .flat()
                                        .background(p.surface)
                                        .hover_background(p.surface_2)
                                        .border_fill(p.surface)
                                        .padding(Gaps::new(2., 6., 2., 6.))
                                        .on_press({
                                            let mut menu_state = handles.menu;
                                            move |_: Event<PressEventData>| {
                                                menu_state.set(None);
                                                settings::open_settings_window(main_window_id);
                                            }
                                        })
                                        .child(
                                            label()
                                                .text("Providers & keys…")
                                                .font_size(11.5)
                                                .color(p.muted),
                                        ),
                                )
                                .into_element(),
                        );
                        rows
                    }
                    Menu::Voice => {
                        let mut rows: Vec<Element> = Vec::new();
                        rows.push(menu_caption("Engine", p).into_element());
                        for engine in VoiceEngine::ALL {
                            let selected = config.voice.engine == engine;
                            let mut menu_state = handles.menu;
                            rows.push(
                                menu_row(
                                    engine.label(),
                                    None,
                                    selected,
                                    p,
                                    move |_: Event<PressEventData>| {
                                        config_store::update(move |cfg| cfg.voice.engine = engine);
                                        menu_state.set(None);
                                    },
                                )
                                .into_element(),
                            );
                        }
                        rows.push(menu_caption("Language", p).into_element());
                        for (value, label) in
                            [("auto", "Auto"), ("fa-IR", "فارسی"), ("en-US", "English")]
                        {
                            let selected = config.voice.language == value;
                            let value = value.to_owned();
                            let mut menu_state = handles.menu;
                            rows.push(
                                menu_row(
                                    label,
                                    None,
                                    selected,
                                    p,
                                    move |_: Event<PressEventData>| {
                                        let value = value.clone();
                                        config_store::update(move |cfg| {
                                            cfg.voice.language = value.clone()
                                        });
                                        menu_state.set(None);
                                    },
                                )
                                .into_element(),
                            );
                        }
                        rows
                    }
                }),
        );
    box_el
}

fn menu_caption(text: &str, p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .padding(Gaps::new(5., 9., 2., 9.))
        .child(label().text(text.to_owned()).font_size(10.).color(p.faint))
}

fn menu_row(
    text: &str,
    hint: Option<&str>,
    selected: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::SpaceBetween)
        .cross_align(Alignment::Center)
        .child(
            label()
                .text(text.to_owned())
                .font_size(12.)
                .color(if selected { p.accent_text } else { p.text }),
        );
    if let Some(hint) = hint {
        row = row.child(label().text(hint.to_owned()).font_size(10.).color(p.faint));
    }
    Button::new()
        .flat()
        .background(if selected { p.accent_soft } else { p.surface })
        .hover_background(p.surface_2)
        .border_fill(if selected { p.accent_soft } else { p.surface })
        .corner_radius(8.)
        .height(Size::px(32.))
        .width(Size::fill())
        .padding(Gaps::new(0., 9., 0., 9.))
        .on_press(on_press)
        .child(row)
}
