//! AlterC v0.2.2 — paper-and-ink floating command bar, multilingual composer,
//! rotating prompts, mini mode, and a collapsible activity log.

mod agent;
mod config_store;
mod i18n;
mod icons;
mod palette;
mod settings;
mod sidecars;
mod voice_models;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent::{AgentEvent, ProviderRuntime};
use alterc_core::{
    Command, MiniCorner, MiniPosition, ProviderConfig, TextDirection, VoiceEngine, about_lines,
    detect_direction, estimate_lines, find_recipe, help_lines, normalize_open_target,
    parse_command, recipe_lines, recipe_list_lines, summarize,
};
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use freya::winit::dpi::{LogicalSize, PhysicalPosition};
use freya::winit::window::{Window, WindowLevel};
use i18n::{Lang, is_rtl, placeholder_lang, placeholder_sequence, resolve, text_font, tr, ui_font};
use keyboard_types::{Key, Modifiers, NamedKey};
use palette::{Palette, alpha, palette};
use serde_json::Value;

const WIDTH_IDLE: f64 = 520.0;
const WIDTH_ACTIVE: f64 = 664.0;
const MINI_WIDTH: f64 = 184.0;
const MINI_HEIGHT: f64 = 48.0;
/// No outer margin, border or shadow: the window is the ink dock itself.
const DOCK_PAD_X: f32 = 12.0;
const DOCK_PAD_Y: f32 = 9.0;
const MINI_MARGIN: f64 = 12.0;
const INITIAL_HEIGHT: f64 = 54.0;

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    config_store::init();

    launch(
        LaunchConfig::new()
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Medium.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-SemiBold.ttf")),
            )
            .with_font(
                "Vazirmatn",
                Bytes::from_static(include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Regular.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Medium.ttf")),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!(
                    "../assets/fonts/InstrumentSans-SemiBold.ttf"
                )),
            )
            .with_font(
                "Instrument Sans",
                Bytes::from_static(include_bytes!("../assets/fonts/InstrumentSans-Bold.ttf")),
            )
            .with_fallback_font("Vazirmatn")
            .with_fallback_font("PingFang SC")
            .with_window(
                WindowConfig::new(app)
                    .with_title("AlterC")
                    .with_size(WIDTH_IDLE, INITIAL_HEIGHT)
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
                            let width = WIDTH_IDLE * scale;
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
    /// Activity/log details. Closed by default; never auto-opened.
    details_open: State<bool>,
    /// Final report card after a task ends or a local command runs.
    result_open: State<bool>,
    running: State<bool>,
    cancel: State<Arc<AtomicBool>>,
    notice: State<Option<Notice>>,
    context: State<Option<String>>,
    recording: State<bool>,
    picking: State<bool>,
    menu: State<Option<Menu>>,
    mic_busy: State<bool>,
    /// Mini corner puck while a task runs.
    mini: State<bool>,
}

#[derive(Clone, PartialEq)]
struct WindowRequest {
    width: f64,
    height: f64,
    mini: bool,
    mini_cfg: alterc_core::MiniConfig,
}

#[derive(Default)]
struct WindowMemory {
    last_size: Option<(f64, f64)>,
    was_mini: bool,
    /// Top-centre position of the full panel before it shrank into mini mode.
    full_pos: Option<(i32, i32)>,
}

#[derive(Clone, Copy)]
struct SizeInput<'a> {
    text: &'a str,
    details_open: bool,
    result_open: bool,
    report_present: bool,
    report: Option<&'a str>,
    running: bool,
    mini: bool,
    entries: &'a [LogEntry],
    menu: Option<Menu>,
    notice: bool,
    context: bool,
    active_extra: bool,
    provider_count: usize,
}

fn tool_lines(result: &str) -> Vec<String> {
    let lines: Vec<String> = result
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .map(|l| sidecars::truncate(l.trim(), 140))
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
        Menu::Model => 12.0 + provider_count as f32 * 31.0 + 40.0,
        Menu::Voice => 12.0 + 22.0 + 4.0 * 31.0 + 22.0 + 3.0 * 31.0,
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

fn mini_target_position(
    window: &Window,
    corner: MiniCorner,
    saved: Option<MiniPosition>,
    width: f64,
    height: f64,
) -> PhysicalPosition<i32> {
    let scale = window.scale_factor();
    if let Some(pos) = saved {
        // Keep a saved drag only if it still intersects the current display.
        if let Some(monitor) = window.current_monitor() {
            let origin = monitor.position();
            let size = monitor.size();
            let w = (width * scale) as i32;
            let h = (height * scale) as i32;
            let inside = pos.x + w > origin.x
                && pos.y + h > origin.y
                && pos.x < origin.x + size.width as i32
                && pos.y < origin.y + size.height as i32;
            if inside {
                return PhysicalPosition::new(pos.x, pos.y);
            }
        }
    }
    if let Some(monitor) = window.current_monitor() {
        let scale = monitor.scale_factor();
        let origin = monitor.position();
        let size = monitor.size();
        let w = (width * scale) as i32;
        let h = (height * scale) as i32;
        let margin = (MINI_MARGIN * scale) as i32;
        let top_clear = ((MINI_MARGIN + 26.0) * scale) as i32;
        let x = match corner {
            MiniCorner::TopLeft | MiniCorner::BottomLeft => origin.x + margin,
            MiniCorner::TopRight | MiniCorner::BottomRight => {
                origin.x + size.width as i32 - w - margin
            }
        };
        let y = match corner {
            MiniCorner::TopLeft | MiniCorner::TopRight => origin.y + top_clear,
            MiniCorner::BottomLeft | MiniCorner::BottomRight => {
                origin.y + size.height as i32 - h - margin
            }
        };
        PhysicalPosition::new(x, y)
    } else {
        PhysicalPosition::new(0, 0)
    }
}

fn composer_metrics(text: &str) -> (f32, f32) {
    let lines = if text.trim().is_empty() {
        1
    } else {
        estimate_lines(text, 60).min(7)
    };
    let input_h = 24.0 + 20.0 * (lines.saturating_sub(1)) as f32;
    let row_h = input_h.max(36.0);
    (input_h, row_h)
}

fn report_height(text: &str) -> f32 {
    let lines = estimate_lines(text, 66).min(8);
    22.0 + lines as f32 * 20.0
}

fn desired_window_size(input: SizeInput<'_>) -> (f64, f64) {
    if input.mini {
        return (MINI_WIDTH, MINI_HEIGHT);
    }
    let typing = !input.text.trim().is_empty();
    let working_full = input.running && !input.mini;
    let active = typing
        || input.context
        || input.notice
        || input.active_extra
        || input.result_open
        || input.details_open
        || input.running
        || input.menu.is_some();
    let width = if active { WIDTH_ACTIVE } else { WIDTH_IDLE };
    let (_, row_h) = composer_metrics(input.text);
    let mut height = DOCK_PAD_Y as f64 * 2.0 + row_h as f64;
    if input.context && !input.notice && !working_full {
        height += 6.0 + 26.0;
    }
    if input.notice {
        height += 6.0 + 20.0;
    }
    if input.menu.is_some() {
        height += 6.0 + 30.0 * input.provider_count as f64;
    }
    if working_full {
        height += 6.0 + 36.0;
        if input.details_open {
            height += 8.0 + log_scroll_height(input.entries) as f64;
        }
    }
    if input.result_open && !input.running && input.report_present {
        let rep = input.report.unwrap_or("");
        height += 8.0 + 46.0 + report_height(rep) as f64;
        if input.details_open {
            height += 10.0 + log_scroll_height(input.entries) as f64;
        }
    }
    (width, height.clamp(54.0, 860.0))
}

// --- Submission --------------------------------------------------------------

fn submit_prompt(raw: String, mut handles: Handles, config: alterc_core::AppConfig, lang: Lang) {
    let prompt = raw.trim().to_owned();
    if prompt.is_empty() || *handles.running.read() {
        return;
    }
    let ui_lang = resolve(config.language);

    let target = config.planner_target();
    let provider_ready = target.is_some();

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
            handles.menu.set(None);
            handles.notice.set(None);
            run_local_command(prompt, handles, ui_lang);
            return;
        }
        let provider = config.active_provider().cloned();
        let text = match provider {
            None => tr(
                lang,
                "No planner selected. Open Settings → Providers.",
                "پلنری انتخاب نشده. از تنظیمات → ارائه‌دهنده‌ها یکی را انتخاب کن.",
                "لم يتم اختيار مخطط. افتح الإعدادات ← المزوّدون.",
                "还没有选择规划模型，请到设置 → 提供方添加。",
            )
            .to_owned(),
            Some(p) => format!(
                "{}: {}",
                p.label,
                tr(
                    lang,
                    "no API key saved. Open Settings → Providers → Add.",
                    "کلید API ذخیره نشده. تنظیمات → ارائه‌دهنده‌ها → افزودن را بزن.",
                    "لا يوجد مفتاح API محفوظ. الإعدادات ← المزوّدون ← إضافة.",
                    "还没有保存 API 密钥，请到设置 → 提供方 → 添加。",
                )
            ),
        };
        handles.command.set(prompt);
        handles.notice.set(Some(Notice { ok: false, text }));
        return;
    }

    let target = target.expect("provider ready");
    let provider_base = target.provider.clone();
    let runtime_provider = ProviderConfig {
        id: provider_base.id.clone(),
        label: provider_base.label.clone(),
        protocol: provider_base.protocol,
        base_url: target.base_url.clone(),
        model: target.model.clone(),
        keys: Vec::new(),
        local: provider_base.local,
    };
    let api_key = if provider_base.local {
        // Ollama and other local runtimes do not use API keys.
        String::new()
    } else {
        let key_entry = target.key.as_ref().expect("cloud target has key metadata");
        let account = config_store::keychain_account(&provider_base.id, &key_entry.id);
        match config_store::keychain_get_account(&account) {
            Ok(Some(key)) => key,
            Ok(None) => {
                handles.command.set(prompt);
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!(
                        "{} · {}: {}",
                        provider_base.label,
                        key_entry.title,
                        tr(
                            lang,
                            "key not found in Keychain. Open Settings → Models.",
                            "کلید در Keychain پیدا نشد. تنظیمات → مدل‌ها را باز کن.",
                            "المفتاح غير موجود في Keychain. افتح الإعدادات ← النماذج.",
                            "Keychain 里找不到这个密钥，请到设置 → 模型处理。"
                        )
                    ),
                }));
                return;
            }
            Err(err) => {
                handles.command.set(prompt);
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("Keychain: {err}"),
                }));
                return;
            }
        }
    };

    handles.command.set(String::new());
    handles.menu.set(None);
    handles.notice.set(None);
    handles.result_open.set(false);
    handles.details_open.set(false);
    let context = handles.context.read().clone();
    handles.context.set(None);

    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    handles.cancel.set(cancel_flag.clone());
    handles.running.set(true);
    handles.mini.set(true);

    let runtime = ProviderRuntime {
        provider: runtime_provider,
        api_key,
    };
    let mut entries = handles.entries;
    let mut running = handles.running;
    let mut cancel_state = handles.cancel;
    let mut mini_state = handles.mini;
    let mut result_state = handles.result_open;
    let mut details_state = handles.details_open;
    let mut notice_state = handles.notice;
    let tts_model = config.voice.tts_model.trim().to_owned();
    let prompt_for_task = prompt.clone();

    spawn_in_window(async move {
        agent::run_task(
            &runtime,
            &prompt_for_task,
            context.as_deref(),
            cancel_flag.clone(),
            move |event| match event {
                AgentEvent::AssistantText(text) => {
                    let duplicate = matches!(entries.read().last(), Some(LogEntry::Assistant(prev)) if prev.trim() == text.trim());
                    if !duplicate && !text.trim().is_empty() {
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
                    let last_same = matches!(entries.read().last(), Some(LogEntry::Assistant(text)) if text.trim() == summary.trim());
                    if !last_same && !summary.trim().is_empty() {
                        entries.write().push(LogEntry::Assistant(summary.clone()));
                    }
                    // Reporting starts: leave mini mode and show the result.
                    cancel_state.set(Arc::new(AtomicBool::new(false)));
                    running.set(false);
                    mini_state.set(false);
                    details_state.set(false);
                    result_state.set(true);
                    notice_state.set(None);
                    if !tts_model.is_empty()
                        && voice_models::is_tts(&tts_model)
                        && voice_models::is_installed(&tts_model)
                    {
                        let model_id = tts_model.clone();
                        let speech = summary.clone();
                        spawn_in_window(async move {
                            let _ = voice_models::speak_text(&model_id, &speech).await;
                        });
                    }
                }
                AgentEvent::Stopped => {
                    entries.write().push(LogEntry::Assistant(
                        tr(lang, "Stopped.", "متوقف شد.", "تم الإيقاف.", "已停止。").to_owned(),
                    ));
                    cancel_state.set(Arc::new(AtomicBool::new(false)));
                    running.set(false);
                    mini_state.set(false);
                    details_state.set(false);
                    result_state.set(true);
                    notice_state.set(None);
                }
                AgentEvent::Failed(error) => {
                    let message = format!(
                        "{}\n\n{}",
                        tr(
                            lang,
                            "Task failed before it could finish.",
                            "کار قبل از اتمام متوقف شد.",
                            "فشلت المهمة قبل أن تكتمل.",
                            "任务未能完成。",
                        ),
                        error
                    );
                    entries.write().push(LogEntry::Assistant(message));
                    cancel_state.set(Arc::new(AtomicBool::new(false)));
                    running.set(false);
                    mini_state.set(false);
                    details_state.set(false);
                    result_state.set(true);
                    notice_state.set(None);
                }
            },
        )
        .await;
        if *running.read() {
            running.set(false);
            mini_state.set(false);
            result_state.set(true);
            notice_state.set(None);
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

/// The assistant text of the current task (everything after the last user turn).
fn report_text(entries: &[LogEntry]) -> Option<String> {
    let last_user = entries
        .iter()
        .rposition(|e| matches!(e, LogEntry::User(_)))?;
    let parts: Vec<&str> = entries[last_user + 1..]
        .iter()
        .filter_map(|entry| match entry {
            LogEntry::Assistant(text) if !text.trim().is_empty() => Some(text.trim()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn run_local_command(prompt: String, mut handles: Handles, ui_lang: Lang) {
    {
        let mut entries = handles.entries.write();
        entries.clear();
        entries.push(LogEntry::User(prompt.clone()));
    }
    handles.details_open.set(false);
    handles.mini.set(false);
    handles.result_open.set(true);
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
                None => handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!("No built-in recipe named `{name}`."),
                })),
            },
        },
        Command::Open { target } => match normalize_open_target(&target) {
            Some(url) => match sidecars::open_url(&url) {
                Ok(()) => handles
                    .entries
                    .write()
                    .push(LogEntry::Assistant(format!("Opened {url}."))),
                Err(err) => handles.notice.set(Some(Notice {
                    ok: false,
                    text: err,
                })),
            },
            None => handles.notice.set(Some(Notice {
                ok: false,
                text: format!(
                    "{target} {}",
                    tr(
                        ui_lang,
                        "is not an http(s) URL.",
                        "یک URL معتبر http(s) نیست.",
                        "ليس رابط http(s) صالحًا.",
                        "不是有效的 http(s) 地址。",
                    )
                ),
            })),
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
            let mut result_state = handles.result_open;
            spawn_in_window(async move {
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
                        text: tr(
                            ui_lang,
                            "Scan failed — grant Screen Recording to AlterC or open the log.",
                            "اسکن نشد — دسترسی Screen Recording را به AlterC بده یا لاگ را باز کن.",
                            "فشل المسح — امنح AlterC تسجيل الشاشة أو افتح السجل.",
                            "扫描失败 — 请给 AlterC 屏幕录制权限，或查看日志。",
                        )
                        .to_owned(),
                    }));
                }
                running.set(false);
                result_state.set(true);
                let lines = entries_to_history_lines(&entries.read());
                let summary = history_summary(&entries.read());
                config_store::append_history(&prompt, &summary, lines);
            });
        }
        _ => {
            handles.entries.write().push(LogEntry::Assistant(
                tr(
                    ui_lang,
                    "Configure a planner in Settings to run natural language.",
                    "برای اجرای دستورهای طبیعی یک پلنر در تنظیمات بساز.",
                    "أضف مخططًا في الإعدادات لتشغيل الأوامر الطبيعية.",
                    "请先在设置里配置规划模型。",
                )
                .to_owned(),
            ));
        }
    }
}

// --- Pointer pick --------------------------------------------------------------

fn start_pointer_pick(mut handles: Handles, lang: Lang) {
    if *handles.picking.read() || *handles.running.read() {
        return;
    }
    handles.picking.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: tr(
            lang,
            "Drag over a screen region…",
            "یک ناحیه از صفحه را بکش…",
            "اسحب فوق منطقة من الشاشة…",
            "在屏幕上拖选一个区域…",
        )
        .to_owned(),
    }));
    let mut picking = handles.picking;
    let mut context = handles.context;
    let mut notice = handles.notice;
    let image_path = std::env::temp_dir().join(format!("alterc-pick-{}.png", std::process::id()));
    let path_string = image_path.to_string_lossy().into_owned();
    spawn_in_window(async move {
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
                                "{} ({}).",
                                tr(
                                    lang,
                                    "Screen context attached",
                                    "زمینهٔ صفحه پیوست شد",
                                    "أُرفق سياق الشاشة",
                                    "已附上屏幕内容",
                                ),
                                lines.len().min(36)
                            ),
                        }));
                    }
                    Ok(_) => notice.set(Some(Notice {
                        ok: false,
                        text: tr(
                            lang,
                            "No text recognized in that region.",
                            "متنی در آن ناحیه تشخیص داده نشد.",
                            "لم يتم التعرف على نص في تلك المنطقة.",
                            "这个区域里没有识别到文字。",
                        )
                        .to_owned(),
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
                        text: format!(
                            "{}: {err}",
                            tr(
                                lang,
                                "Screen selection failed",
                                "انتخاب صفحه شکست خورد",
                                "فشل اختيار الشاشة",
                                "屏幕选区失败",
                            )
                        ),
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

/// Account holding the key for cloud transcription: the active key if the
/// transcription provider is also the planner, otherwise its first key, else
/// the legacy single-key account.
fn voice_key_account(config: &alterc_core::AppConfig, provider_id: &str) -> String {
    if let Some((_, key)) = config.key_entry(provider_id, None) {
        config_store::keychain_account(provider_id, &key.id)
    } else {
        provider_id.to_owned()
    }
}

fn start_voice(mut handles: Handles, config: alterc_core::AppConfig, lang: Lang) {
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
    let selected_model = config.voice.effective_input_model();

    let apple_locale: Option<&str> = match language.as_str() {
        "fa-IR" => apple_fa.then_some("fa-IR"),
        "en-US" => apple_en.then_some("en-US"),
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

    let (_, cloud_provider, cloud_model) = voice_settings(&config);
    let cloud_account = voice_key_account(&config, &cloud_provider.id);
    let mut cloud_key: Option<String> = None;
    let mut local_model: Option<String> = None;
    let mut use_apple = false;

    match selected_model.as_str() {
        "apple" => {
            if apple_locale.is_none() {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: tr(
                        lang,
                        "Apple Speech does not support this language on this Mac. Pick another model in Settings → Voice.",
                        "Apple Speech این زبان را روی این مک پشتیبانی نمی‌کند. در تنظیمات → صدا مدل دیگری انتخاب کن.",
                        "لا يدعم Apple Speech هذه اللغة على هذا الـ Mac. اختر نموذجًا آخر من الإعدادات ← الصوت.",
                        "这台 Mac 的 Apple Speech 不支持所选语言，请在设置 → 语音里换一个模型。",
                    )
                    .to_owned(),
                }));
                return;
            }
            use_apple = true;
        }
        "cloud" => {
            if cloud_provider.protocol != alterc_core::Protocol::OpenAi || cloud_model.is_empty() {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: tr(
                        lang,
                        "Cloud transcription needs an OpenAI-compatible provider with an API key in Settings → Models.",
                        "رونویسی ابری به یک ارائه‌دهندهٔ سازگار OpenAI با کلید API در تنظیمات → مدل‌ها نیاز دارد.",
                        "تحتاج النسخ السحابي إلى مزوّد متوافق مع OpenAI ومفتاح API في الإعدادات ← النماذج.",
                        "云端转录需要带 API 密钥的 OpenAI 兼容提供方，见设置 → 模型。",
                    )
                    .to_owned(),
                }));
                return;
            }
            match config_store::keychain_get_account(&cloud_account) {
                Ok(Some(key)) => cloud_key = Some(key),
                Ok(None) => {
                    handles.notice.set(Some(Notice {
                        ok: false,
                        text: format!(
                            "{} · {}",
                            cloud_provider.label,
                            tr(
                                lang,
                                "has no API key for transcription. Add one in Settings → Models.",
                                "برای رونویسی کلید API ندارد. در تنظیمات → مدل‌ها اضافه کن.",
                                "ليس لديه مفتاح API للنسخ. أضف واحدًا في الإعدادات ← النماذج.",
                                "没有可用于转录的 API 密钥，请到设置 → 模型添加。",
                            )
                        ),
                    }));
                    return;
                }
                Err(err) => {
                    handles.notice.set(Some(Notice {
                        ok: false,
                        text: format!("Keychain: {err}"),
                    }));
                    return;
                }
            }
        }
        "auto" => {
            if apple_locale.is_some() {
                use_apple = true;
            } else {
                let candidates: &[&str] = if language == "en-US" {
                    &["whisper-small", "shenava-koochik", "nemotron-farsi"]
                } else {
                    &["shenava-koochik", "whisper-small", "nemotron-farsi"]
                };
                if let Some(id) = candidates.iter().find(|id| voice_models::is_installed(id)) {
                    local_model = Some((*id).to_owned());
                } else {
                    handles.notice.set(Some(Notice {
                        ok: false,
                        text: tr(
                            lang,
                            "Apple Speech has no Persian here. Open Settings → Voice and install a Persian speech model (for example Shenava Koochik).",
                            "Apple Speech برای فارسی روی این مک نیست. تنظیمات → صدا را باز کن و یک مدل گفتار فارسی نصب کن (مثلاً Shenava Koochik).",
                            "لا يدعم Apple Speech الفارسية هنا. افتح الإعدادات ← الصوت وثبّت نموذج كلام فارسيًا (مثل Shenava Koochik).",
                            "这台 Mac 的 Apple Speech 不支持波斯语。请到设置 → 语音安装一个波斯语语音模型（如 Shenava Koochik）。",
                        )
                        .to_owned(),
                    }));
                    return;
                }
            }
        }
        other => {
            let Some(model) = voice_models::spec(other) else {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!(
                        "Unknown speech model `{other}`. Choose one in Settings → Voice."
                    ),
                }));
                return;
            };
            if !voice_models::is_installed(other) {
                handles.notice.set(Some(Notice {
                    ok: false,
                    text: format!(
                        "{}: {}",
                        model.title,
                        tr(
                            lang,
                            "not installed. Open Settings → Voice to download it.",
                            "نصب نشده. تنظیمات → صدا را برای دانلود باز کن.",
                            "غير مثبّت. افتح الإعدادات ← الصوت لتنزيله.",
                            "尚未安装。请到设置 → 语音下载。",
                        )
                    ),
                }));
                return;
            }
            local_model = Some(other.to_owned());
        }
    }

    handles.recording.set(true);
    handles.menu.set(None);
    handles.notice.set(Some(Notice {
        ok: true,
        text: tr(
            lang,
            "Listening… speak, pause to finish.",
            "گوش می‌دهم… حرف بزن، برای پایان مکث کن.",
            "أستمع… تحدّث ثم توقّف لإنهاء التسجيل.",
            "正在听… 说话后停顿即可结束。",
        )
        .to_owned(),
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
    let voice_language = language.clone();

    mic_busy.set(true);
    spawn_in_window(async move {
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
        let wav_str = wav_string.clone();
        if was_cancelled {
            sidecars::remove_file_quiet(&wav_str);
            mic_busy.set(false);
            notice.set(None);
            return;
        }
        if let Err(err) = wait_result {
            sidecars::remove_file_quiet(&wav_str);
            mic_busy.set(false);
            notice.set(Some(Notice {
                ok: false,
                text: format!("Voice helper failed: {err}"),
            }));
            return;
        }
        let Some(value) = parsed else {
            sidecars::remove_file_quiet(&wav_str);
            mic_busy.set(false);
            notice.set(Some(Notice {
                ok: false,
                text: "Voice helper returned no result. Check Microphone and Speech permissions."
                    .to_owned(),
            }));
            return;
        };
        if let Some(err) = value.get("error").and_then(Value::as_str) {
            sidecars::remove_file_quiet(&wav_str);
            mic_busy.set(false);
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
            let session = format!(
                "alterc-voice-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
            let attempt = if let Some(model_id) = local_model.clone() {
                voice_models::transcribe_local(&model_id, &wav_str, &voice_language).await
            } else {
                match cloud_key.clone() {
                    Some(key) => {
                        alterc_llm::transcribe_audio(
                            &cloud_provider.id,
                            &cloud_provider.base_url,
                            &key,
                            &cloud_model,
                            &session,
                            &wav_str,
                        )
                        .await
                    }
                    None => Err("Voice provider has no API key.".to_owned()),
                }
            };
            sidecars::remove_file_quiet(&wav_str);
            match attempt {
                Ok(text) => transcript = text,
                Err(err) => {
                    mic_busy.set(false);
                    notice.set(Some(Notice {
                        ok: false,
                        text: err,
                    }));
                    return;
                }
            }
        } else {
            sidecars::remove_file_quiet(&wav_str);
        }
        mic_busy.set(false);
        if transcript.trim().is_empty() {
            notice.set(Some(Notice {
                ok: false,
                text: tr(
                    lang,
                    "No speech was recognized.",
                    "گفتاری تشخیص داده نشد.",
                    "لم يتم التعرف على كلام.",
                    "没有识别到语音。",
                )
                .to_owned(),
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
            text: tr(
                lang,
                "Transcript added to the composer.",
                "متن گفتار به ورودی اضافه شد.",
                "أُضيف النص إلى مربع الإدخال.",
                "转写已加入输入框。",
            )
            .to_owned(),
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

fn squircle(radius: f32, smoothing: f32) -> CornerRadius {
    CornerRadius::new_all(radius).with_smoothing(smoothing)
}

fn app() -> impl IntoElement {
    use_init_theme(light_theme);

    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let p = palette(config.theme);
    let lang = resolve(config.language);
    let rtl = is_rtl(lang);
    let root_font = ui_font(lang);
    let main_window_id = Platform::window_id();

    let mut handles = Handles {
        command: use_state(String::new),
        entries: use_state(Vec::<LogEntry>::new),
        details_open: use_state(|| false),
        result_open: use_state(|| false),
        running: use_state(|| false),
        cancel: use_state(|| Arc::new(AtomicBool::new(false))),
        notice: use_state(|| None::<Notice>),
        context: use_state(|| None::<String>),
        recording: use_state(|| false),
        picking: use_state(|| false),
        menu: use_state(|| None::<Menu>),
        mic_busy: use_state(|| false),
        mini: use_state(|| false),
    };

    // Rotating placeholder: a cheap timer swaps the text every few seconds.
    // Per-frame fade animation was removed because it re-rendered the whole app
    // at 60 fps and made the UI and agent work feel sluggish.
    let mut placeholder_idx = use_state(|| 0usize);
    let ph_handles = handles;
    let is_focused = Platform::get().current_window().is_app_focused;
    use_hook(move || {
        spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(4200)).await;
                if !*is_focused.read() {
                    continue;
                }
                let empty = ph_handles.command.read().trim().is_empty();
                let busy = *ph_handles.running.read() || *ph_handles.mini.read();
                if empty && !busy {
                    let next = placeholder_idx.read().wrapping_add(1);
                    placeholder_idx.set(next);
                }
            }
        });
    });
    let ph_sequence = placeholder_sequence(config.language);
    let ph_count = ph_sequence.len().max(1);
    let ph_index = (*placeholder_idx.read()) % ph_count;
    let ph_phrase = ph_sequence
        .get(ph_index)
        .copied()
        .unwrap_or("Ask a question…");
    let ph_lang = placeholder_lang(ph_phrase);

    let text_now = handles.command.read().clone();
    let entries_now = handles.entries.read().clone();
    let details_open = *handles.details_open.read();
    let result_open = *handles.result_open.read();
    let running = *handles.running.read();
    let mini = *handles.mini.read();
    let recording = *handles.recording.read();
    let picking = *handles.picking.read();
    let open_menu = *handles.menu.read();
    let notice_now = handles.notice.read().clone();
    let context_now = handles.context.read().clone();
    let active_extra = recording || picking;
    let typing = !text_now.trim().is_empty();
    let report = report_text(&entries_now);
    let report_present = report.is_some();

    // Voice/Model chip row removed; only a picked screen-context chip needs a row.
    let show_secondary = context_now.is_some();
    let dir = if text_now.chars().any(|c| c.is_alphabetic()) {
        detect_direction(&text_now)
    } else if is_rtl(ph_lang) || rtl {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    };
    let align = if dir == TextDirection::Rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let input_font = if text_now.is_empty() {
        ui_font(if rtl {
            lang
        } else {
            placeholder_lang(ph_phrase)
        })
    } else {
        text_font(&text_now, lang)
    };
    let (input_height, capsule_height) = composer_metrics(&text_now);
    let capsule_radius = if input_height > 28.0 { 17.0 } else { 21.0 };

    let desired = desired_window_size(SizeInput {
        text: &text_now,
        details_open,
        result_open,
        report_present,
        report: report.as_deref(),
        running,
        mini,
        entries: &entries_now,
        menu: open_menu,
        notice: notice_now.is_some(),
        context: context_now.is_some(),
        active_extra,
        provider_count: config.providers.len(),
    });
    let window_mem = use_hook(|| {
        Arc::new(Mutex::new(WindowMemory {
            last_size: Some((WIDTH_IDLE, INITIAL_HEIGHT)),
            was_mini: false,
            full_pos: None,
        }))
    });
    {
        let mem = window_mem.clone();
        let window_request = WindowRequest {
            width: desired.0,
            height: desired.1,
            mini,
            mini_cfg: config.mini.clone(),
        };
        use_side_effect_with_deps(&window_request, move |req| {
            let w = req.width;
            let h = req.height;
            let mini_now = req.mini;
            let saved = req.mini_cfg.position;
            let corner = req.mini_cfg.corner;
            let mut guard = mem.lock().unwrap();
            if mini_now != guard.was_mini {
                let entering = mini_now;
                let mem_in = mem.clone();
                Platform::get().with_window(Platform::window_id(), move |window| {
                    if entering {
                        if let Ok(pos) = window.outer_position() {
                            mem_in.lock().unwrap().full_pos = Some((pos.x, pos.y));
                        }
                        let target = mini_target_position(window, corner, saved, w, h);
                        let _ = window.request_inner_size(LogicalSize::new(w, h));
                        window.set_outer_position(target);
                    } else {
                        if let Ok(pos) = window.outer_position() {
                            let next = MiniPosition { x: pos.x, y: pos.y };
                            if saved != Some(next) {
                                config_store::set_mini_position(Some(next));
                            }
                        }
                        let restore = mem_in.lock().unwrap().full_pos;
                        let _ = window.request_inner_size(LogicalSize::new(w, h));
                        if let Some((x, y)) = restore {
                            window.set_outer_position(PhysicalPosition::new(x, y));
                        } else if let Some(monitor) = window.current_monitor() {
                            let scale = window.scale_factor();
                            let origin = monitor.position();
                            let size = monitor.size();
                            let win_w = (w * scale) as i32;
                            let x = origin.x + ((size.width as i32 - win_w) / 2).max(0);
                            let y = origin.y + (size.height as f64 * 0.15).max(48.0 * scale) as i32;
                            window.set_outer_position(PhysicalPosition::new(x, y));
                        }
                    }
                });
                guard.was_mini = mini_now;
                guard.last_size = Some((w, h));
            } else if guard.last_size != Some((w, h)) {
                guard.last_size = Some((w, h));
                drop(guard);
                resize_window(w, h);
            }
        });
    }

    let input_submit = {
        let handles = handles;
        let config = config.clone();
        move |e: Event<KeyboardEventData>| -> bool {
            if matches!(e.key, Key::Named(NamedKey::Enter))
                && !e.modifiers.contains(Modifiers::SHIFT)
            {
                let raw = handles.command.read().clone();
                submit_prompt(raw, handles, config.clone(), lang);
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
                    text: tr(
                        lang,
                        "Stopping…",
                        "در حال توقف…",
                        "جارٍ الإيقاف…",
                        "正在停止…",
                    )
                    .to_owned(),
                }));
            } else if *handles.recording.read() {
                cancel_voice(handles);
            } else if !handles.command.read().trim().is_empty() {
                let raw = handles.command.read().clone();
                submit_prompt(raw, handles, config.clone(), lang);
            } else {
                start_voice(handles, config.clone(), lang);
            }
        }
    };
    let pick_click = {
        let handles = handles;
        move |_: Event<PressEventData>| start_pointer_pick(handles, lang)
    };
    let settings_click = {
        let config_for_settings = config.clone();
        move |_: Event<PressEventData>| {
            settings::open_settings_window(main_window_id, config_for_settings.clone());
        }
    };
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
    let close_result_click = {
        let handles = handles;
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            if !*handles.running.read() {
                handles.result_open.set(false);
                handles.details_open.set(false);
            }
        }
    };
    let toggle_details = {
        let handles = handles;
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            let open = *handles.details_open.read();
            handles.details_open.set(!open);
        }
    };
    let expand_mini = {
        let handles = handles;
        move |_: Event<PressEventData>| {
            let mut handles = handles;
            if *handles.mini.read() {
                handles.mini.set(false);
            }
        }
    };
    let mini_stop = {
        let handles = handles;
        move |e: Event<PressEventData>| {
            e.stop_propagation();
            let mut handles = handles;
            if *handles.running.read() {
                handles.cancel.read().store(true, Ordering::SeqCst);
            }
            if *handles.recording.read() {
                cancel_voice(handles);
            }
            handles.notice.set(Some(Notice {
                ok: true,
                text: tr(
                    lang,
                    "Stopping…",
                    "در حال توقف…",
                    "جارٍ الإيقاف…",
                    "正在停止…",
                )
                .to_owned(),
            }));
        }
    };

    // Mini mode: a small ink puck floating in the corner. No border, no shadow.
    if mini {
        let mut pill = rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .background(p.dock_bg)
            .corner_radius(squircle(24., 0.2))
            .padding(Gaps::new(0., 8., 0., 12.))
            .window_drag()
            .on_press(expand_mini)
            .child(
                SvgViewer::new(icons::LOGO_ON_INK)
                    .width(Size::px(23.))
                    .height(Size::px(23.))
                    .show_loader(false),
            );
        pill = pill.child(
            PulseDot {
                active: recording,
                p,
            }
            .into_element(),
        );
        pill = pill.child(
            label()
                .text(if recording {
                    tr(lang, "Listening", "می‌شنوم", "أستمع", "正在听")
                } else {
                    tr(lang, "Working", "در حال اجرا", "قيد التنفيذ", "执行中")
                })
                .font_family(ui_font(lang))
                .font_size(12.)
                .font_weight(FontWeight::MEDIUM)
                .color(p.dock_fg)
                .width(Size::flex(1.)),
        );
        pill = pill.child(
            Button::new()
                .flat()
                .background(alpha(p.dock_fg, 18))
                .hover_background(p.dock_hover)
                .border_fill(alpha(p.dock_fg, 0))
                .corner_radius(squircle(9., 0.2))
                .width(Size::px(30.))
                .height(Size::px(30.))
                .padding(Gaps::new_all(0.))
                .on_press(mini_stop)
                .child(icons::icon(icons::STOP, 13., p.dock_fg)),
        );
        return rect()
            .expanded()
            .font_family(root_font)
            .content(Content::Flex)
            .child(pill);
    }

    let dock_fg = p.dock_fg;
    let dock_muted = p.dock_muted;
    let dock_faint = p.dock_faint;
    let dock_hover = p.dock_hover;
    let dock_accent = p.dock_accent;
    let dock_on_accent = p.dock_on_accent;

    let (action_icon, action_color, action_bg) = if running || recording {
        (icons::STOP, dock_fg, alpha(dock_fg, 20))
    } else if typing {
        (icons::SEND, dock_on_accent, alpha(dock_accent, 255))
    } else {
        (icons::MIC, dock_fg, alpha(dock_fg, 12))
    };

    // One solid ink dock, no outer border, no outer margin, no drop shadow.
    // The window itself is exactly this rounded capsule/card.
    let mut dock = rect()
        .expanded()
        .content(Content::Flex)
        .background(p.dock_bg)
        .corner_radius(squircle(23., 0.28))
        .padding(Gaps::new(DOCK_PAD_Y, DOCK_PAD_X, DOCK_PAD_Y, DOCK_PAD_X))
        .spacing(0.)
        .font_family(root_font)
        .font_size(14.)
        .color(dock_fg);

    let logo = rect()
        .width(Size::px(30.))
        .height(Size::px(36.))
        .center()
        .window_drag()
        .child(
            SvgViewer::new(icons::LOGO_ON_INK)
                .width(Size::px(25.))
                .height(Size::px(25.))
                .show_loader(false),
        );

    let input = Input::new(handles.command)
        .multiline(true)
        .auto_focus(true)
        .flat()
        .width(Size::fill())
        .height(Size::fill())
        .background(p.dock_bg)
        .focus_background(p.dock_bg)
        .border_fill(alpha(p.dock_bg, 0))
        .focus_border_fill(alpha(p.dock_bg, 0))
        .color(dock_fg)
        .placeholder(ph_phrase)
        .placeholder_color(alpha(dock_faint, 185))
        .corner_radius(0.)
        .padding(Gaps::new(3., 0., 3., 0.))
        .text_align(align)
        .on_pre_key_down(input_submit);

    let input_wrap = rect()
        .width(Size::flex(1.))
        .height(Size::px(input_height))
        .font_family(input_font)
        .font_size(14.5)
        .child(input);

    let send_button = Button::new()
        .flat()
        .background(action_bg)
        .hover_background(if typing {
            alpha(dock_accent, 255)
        } else {
            alpha(dock_hover, 255)
        })
        .border_fill(alpha(p.dock_bg, 0))
        .corner_radius(squircle(17., 0.18))
        .width(Size::px(34.))
        .height(Size::px(34.))
        .padding(Gaps::new_all(0.))
        .on_press(composer_action)
        .child(icons::icon(action_icon, 16., action_color));

    let pick_button = ghost_dock_button(
        icons::PICK,
        p,
        if picking { dock_accent } else { dock_muted },
        picking,
        pick_click,
    );
    let settings_button = ghost_dock_button(icons::SETTINGS, p, dock_muted, false, settings_click);

    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(7.)
        .cross_align(Alignment::Center);
    if rtl {
        row = row
            .child(settings_button)
            .child(pick_button)
            .child(input_wrap)
            .child(send_button)
            .child(logo);
    } else {
        row = row
            .child(logo)
            .child(input_wrap)
            .child(send_button)
            .child(pick_button)
            .child(settings_button);
    }
    dock = dock.child(row);

    // Rows inside the dock are indented to line up with the text input.
    let indent = if rtl {
        Gaps::new(0., 37., 0., 0.)
    } else {
        Gaps::new(0., 0., 0., 37.)
    };

    if context_now.is_some() {
        let ctx = context_now.clone().unwrap_or_default();
        dock = dock.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(26.))
                .padding(indent)
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .horizontal()
                        .height(Size::px(24.))
                        .spacing(5.)
                        .cross_align(Alignment::Center)
                        .padding(Gaps::new(0., 4., 0., 9.))
                        .background(alpha(dock_fg, 10))
                        .corner_radius(squircle(8., 0.25))
                        .child(
                            label()
                                .text(format!(
                                    "{} · {}",
                                    tr(lang, "Screen", "صفحه", "الشاشة", "屏幕"),
                                    ctx.lines().count()
                                ))
                                .font_family(root_font)
                                .font_size(11.)
                                .color(dock_muted),
                        )
                        .child(small_x_button(p, clear_context_click)),
                ),
        );
    }

    if let Some(notice) = notice_now {
        dock = dock.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(22.))
                .padding(indent)
                .content(Content::Flex)
                .spacing(6.)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .width(Size::px(6.))
                        .height(Size::px(6.))
                        .corner_radius(3.)
                        .background(if notice.ok { p.success } else { dock_accent }),
                )
                .child(
                    label()
                        .text(notice.text)
                        .font_family(root_font)
                        .font_size(11.5)
                        .color(if notice.ok {
                            dock_muted
                        } else {
                            (255, 176, 148)
                        })
                        .width(Size::flex(1.)),
                )
                .child(small_x_button(p, clear_notice_click)),
        );
    }

    if running && !mini {
        let tool_count = entries_now
            .iter()
            .filter(|e| matches!(e, LogEntry::Tool { .. }))
            .count();
        let head = rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(34.))
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new(0., 4., 0., 10.))
            .background(alpha(dock_fg, 8))
            .corner_radius(squircle(11., 0.25))
            .child(
                PulseDot {
                    active: recording,
                    p,
                }
                .into_element(),
            )
            .child(
                label()
                    .text(tr(lang, "Working", "در حال اجرا", "قيد التنفيذ", "执行中"))
                    .font_family(root_font)
                    .font_size(12.)
                    .color(dock_fg)
                    .width(Size::flex(1.)),
            )
            .child(details_toggle_button(
                details_open,
                tool_count,
                p,
                lang,
                toggle_details,
                root_font,
            ));
        let mut block = rect()
            .width(Size::fill())
            .padding(indent)
            .spacing(6.)
            .child(head);
        if details_open {
            block = block.child(dock_activity_list(entries_now.clone(), p, rtl, lang));
        }
        dock = dock.child(block);
    }

    if result_open && !running {
        if let Some(report_text) = report.clone() {
            let report_is_ltr = placeholder_lang(&report_text) == Lang::En
                || placeholder_lang(&report_text) == Lang::Zh;
            let report_align = if report_is_ltr {
                TextAlign::Left
            } else {
                TextAlign::Right
            };
            let tool_count = entries_now
                .iter()
                .filter(|e| matches!(e, LogEntry::Tool { .. }))
                .count();
            let header = rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(24.))
                .content(Content::Flex)
                .spacing(7.)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .width(Size::px(14.))
                        .height(Size::px(3.))
                        .corner_radius(1.5)
                        .background(dock_accent),
                )
                .child(
                    label()
                        .text(tr(lang, "REPORT", "گزارش", "التقرير", "结果").to_owned())
                        .font_family("Menlo")
                        .font_size(10.)
                        .color(dock_accent),
                )
                .child(rect().width(Size::flex(1.)))
                .child(details_toggle_button(
                    details_open,
                    tool_count,
                    p,
                    lang,
                    toggle_details,
                    root_font,
                ))
                .child(small_x_button(p, close_result_click));
            let mut block = rect()
                .width(Size::fill())
                .padding(indent)
                .spacing(6.)
                .child(header)
                .child(
                    label()
                        .text(report_text.clone())
                        .font_family(text_font(&report_text, lang))
                        .font_size(14.5)
                        .color(dock_fg)
                        .text_align(report_align)
                        .width(Size::fill()),
                );
            if details_open {
                block = block.child(dock_activity_list(entries_now.clone(), p, rtl, lang));
            }
            dock = dock.child(block);
        }
    }

    dock
}

/// Small accent pulse used in the mini puck and running strip.
#[derive(PartialEq)]
struct PulseDot {
    active: bool,
    p: Palette,
}

impl Component for PulseDot {
    fn render(&self) -> impl IntoElement {
        // Static accent dot: no infinite 60 fps animation while a task runs.
        rect()
            .width(Size::px(6.))
            .height(Size::px(6.))
            .corner_radius(3.)
            .background(if self.active {
                self.p.dock_accent
            } else {
                self.p.dock_accent
            })
            .opacity(0.92)
    }
}

fn ghost_dock_button(
    svg: &'static [u8],
    p: Palette,
    color: (u8, u8, u8),
    active: bool,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    Button::new()
        .flat()
        .background(if active {
            alpha(p.dock_accent, 34)
        } else {
            alpha(p.dock_fg, 0)
        })
        .hover_background(p.dock_hover)
        .border_fill(alpha(p.dock_fg, 0))
        .corner_radius(squircle(16., 0.2))
        .width(Size::px(32.))
        .height(Size::px(32.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(svg, 15., color))
}

fn small_x_button(p: Palette, on_press: impl FnMut(Event<PressEventData>) + 'static) -> Button {
    Button::new()
        .flat()
        .background(alpha(p.dock_fg, 0))
        .hover_background(p.dock_hover)
        .border_fill(alpha(p.dock_fg, 0))
        .corner_radius(7.)
        .width(Size::px(22.))
        .height(Size::px(22.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(icons::icon(icons::CLOSE, 9., p.dock_faint))
}

fn details_toggle_button(
    open: bool,
    tool_count: usize,
    p: Palette,
    lang: Lang,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
    font: &'static str,
) -> Button {
    let label_text = if open {
        tr(
            lang,
            "Hide activity",
            "بستن فعالیت",
            "إخفاء النشاط",
            "收起活动",
        )
        .to_owned()
    } else if tool_count > 0 {
        format!(
            "{} · {}",
            tr(lang, "Activity", "فعالیت", "النشاط", "活动"),
            tool_count
        )
    } else {
        tr(lang, "Activity", "فعالیت", "النشاط", "活动").to_owned()
    };
    Button::new()
        .flat()
        .background(if open {
            alpha(p.dock_fg, 16)
        } else {
            alpha(p.dock_fg, 0)
        })
        .hover_background(alpha(p.dock_fg, 22))
        .border_fill(alpha(p.dock_fg, 0))
        .corner_radius(squircle(8., 0.25))
        .height(Size::px(24.))
        .padding(Gaps::new(0., 7., 0., 7.))
        .on_press(on_press)
        .child(
            rect()
                .horizontal()
                .spacing(4.)
                .cross_align(Alignment::Center)
                .child(icons::icon(
                    icons::LIST,
                    10.,
                    if open { p.dock_fg } else { p.dock_muted },
                ))
                .child(
                    label()
                        .text(label_text)
                        .font_family(font)
                        .font_size(10.5)
                        .color(if open { p.dock_fg } else { p.dock_muted }),
                ),
        )
}

fn dock_activity_list(entries: Vec<LogEntry>, p: Palette, rtl: bool, lang: Lang) -> Rect {
    let scroll_height = log_scroll_height(&entries);
    rect()
        .width(Size::fill())
        .background(alpha(p.dock_fg, 7))
        .corner_radius(squircle(10., 0.25))
        .padding(Gaps::new(8., 9., 6., 9.))
        .child(
            ScrollView::new()
                .width(Size::fill())
                .height(Size::px(scroll_height))
                .spacing(5.)
                .show_scrollbar(true)
                .children(if entries.is_empty() {
                    vec![
                        label()
                            .text(tr(
                                lang,
                                "No activity yet.",
                                "هنوز فعالیتی نیست.",
                                "لا يوجد نشاط بعد.",
                                "暂无活动。",
                            ))
                            .font_family(ui_font(lang))
                            .font_size(11.5)
                            .color(p.dock_faint)
                            .into_element(),
                    ]
                } else {
                    entries
                        .iter()
                        .enumerate()
                        .map(|(i, entry)| dock_log_entry_view(entry.clone(), i, p, rtl, lang))
                        .collect()
                }),
        )
}

fn dock_log_entry_view(
    entry: LogEntry,
    index: usize,
    p: Palette,
    rtl: bool,
    lang: Lang,
) -> Element {
    let color = p.dock_muted;
    match entry {
        LogEntry::User(text) => {
            let align = if text.chars().any(|c| c.is_alphabetic()) {
                if detect_direction(&text) == TextDirection::Rtl {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                }
            } else if rtl {
                TextAlign::Right
            } else {
                TextAlign::Left
            };
            rect()
                .key(index)
                .width(Size::fill())
                .padding(Gaps::new(0., 0., 3., 0.))
                .child(
                    label()
                        .text(text.clone())
                        .font_family(text_font(&text, lang))
                        .font_size(12.5)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.dock_fg)
                        .text_align(align),
                )
                .into_element()
        }
        LogEntry::Assistant(text) => {
            let align = if text.chars().any(|c| c.is_alphabetic()) {
                if detect_direction(&text) == TextDirection::Rtl {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                }
            } else if rtl {
                TextAlign::Right
            } else {
                TextAlign::Left
            };
            rect()
                .key(index)
                .width(Size::fill())
                .child(
                    label()
                        .text(text.clone())
                        .font_family(text_font(&text, lang))
                        .font_size(12.)
                        .color(color)
                        .text_align(align),
                )
                .into_element()
        }
        LogEntry::Tool { name, args, result } => {
            let mut block = rect().key(index).width(Size::fill()).spacing(1.);
            match result {
                None => {
                    block = block.child(
                        label()
                            .text(format!("· {name}  {args}"))
                            .font_family("Menlo")
                            .font_size(10.)
                            .color(p.dock_faint),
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
                                .font_size(10.)
                                .color(if ok { p.success } else { (255, 170, 140) }),
                        )
                        .child(
                            label()
                                .text(name.clone())
                                .font_family("Menlo")
                                .font_size(10.)
                                .color(p.dock_muted),
                        );
                    if !args.is_empty() {
                        head = head.child(
                            label()
                                .text(sidecars::truncate(&args, 52))
                                .font_family("Menlo")
                                .font_size(9.5)
                                .color(p.dock_faint),
                        );
                    }
                    block = block.child(head);
                    for (i, line) in lines.iter().take(4).enumerate() {
                        block = block.child(
                            label()
                                .key(1000 + i)
                                .text(format!("  {line}"))
                                .font_family("Menlo")
                                .font_size(9.5)
                                .color(if ok { p.dock_faint } else { (255, 170, 140) }),
                        );
                    }
                }
            }
            block.into_element()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_menu(
    menu: Menu,
    config: &alterc_core::AppConfig,
    p: Palette,
    handles: Handles,
    main_window_id: freya::winit::window::WindowId,
    lang: Lang,
    rtl: bool,
) -> Rect {
    let pad = if rtl {
        Gaps::new(0., 52., 0., 0.)
    } else {
        Gaps::new(0., 0., 0., 52.)
    };
    let font = ui_font(lang);
    let mut box_el = rect().width(Size::fill()).padding(pad).child(
        rect()
            .width(Size::fill())
            .background(p.surface)
            .border(Border::new().width(1.).fill(p.border_strong))
            .corner_radius(squircle(13., 0.3))
            .shadow((
                0.,
                2.,
                0.,
                0.,
                alpha(
                    if p.dark { (0, 0, 0) } else { p.text },
                    if p.dark { 110 } else { 26 },
                ),
            ))
            .padding(Gaps::new(6., 6., 6., 6.))
            .spacing(1.)
            .children(match menu {
                Menu::Model => {
                    let mut rows: Vec<Element> = Vec::new();
                    for provider in &config.providers {
                        let active_provider = provider.id == config.active_provider;
                        let selected_key = if active_provider {
                            config
                                .selected_key_id(provider)
                                .and_then(|id| provider.keys.iter().find(|k| k.id == id).cloned())
                        } else {
                            provider.keys.first().cloned()
                        };
                        let (text, hint) = match &selected_key {
                            Some(key) => (
                                format!(
                                    "{}  ·  {}",
                                    provider.label,
                                    sidecars::truncate(&key.model, 28)
                                ),
                                Some(key.masked_label()),
                            ),
                            None => (
                                format!(
                                    "{}  ·  {}",
                                    provider.label,
                                    sidecars::truncate(&provider.model, 28)
                                ),
                                Some(
                                    tr(lang, "no key", "بدون کلید", "بلا مفتاح", "无密钥")
                                        .to_owned(),
                                ),
                            ),
                        };
                        let mut menu_state = handles.menu;
                        let id = provider.id.clone();
                        let first_key = provider
                            .keys
                            .first()
                            .map(|k| k.id.clone())
                            .unwrap_or_default();
                        rows.push(
                            menu_row(
                                &text,
                                hint.as_deref(),
                                active_provider && selected_key.is_some(),
                                p,
                                font,
                                move |_: Event<PressEventData>| {
                                    let value = id.clone();
                                    let key_id = first_key.clone();
                                    config_store::update(move |cfg| {
                                        cfg.active_provider = value.clone();
                                        // Keep the active key if it belongs to the newly selected provider,
                                        // otherwise fall back to its first key.
                                        let valid = cfg
                                            .provider(&value)
                                            .map(|pr| {
                                                pr.keys.iter().any(|k| k.id == cfg.active_key)
                                            })
                                            .unwrap_or(false);
                                        if !valid {
                                            cfg.active_key = key_id.clone();
                                        }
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
                                    .hover_background(p.accent_soft)
                                    .border_fill(alpha(p.surface, 0))
                                    .corner_radius(7.)
                                    .padding(Gaps::new(3., 7., 3., 7.))
                                    .on_press({
                                        let mut menu_state = handles.menu;
                                        move |_: Event<PressEventData>| {
                                            menu_state.set(None);
                                            settings::open_settings_window(
                                                main_window_id,
                                                config_store::snapshot(),
                                            );
                                        }
                                    })
                                    .child(
                                        label()
                                            .text(tr(
                                                lang,
                                                "Providers & keys…",
                                                "ارائه‌دهنده‌ها و کلیدها…",
                                                "المزوّدون والمفاتيح…",
                                                "提供方与密钥…",
                                            ))
                                            .font_family(font)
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
                    rows.push(
                        menu_caption(tr(lang, "Engine", "موتور", "المحرّك", "引擎"), p, font)
                            .into_element(),
                    );
                    for engine in VoiceEngine::ALL {
                        let selected = config.voice.engine == engine;
                        let mut menu_state = handles.menu;
                        rows.push(
                            menu_row(
                                engine.label(),
                                None,
                                selected,
                                p,
                                font,
                                move |_: Event<PressEventData>| {
                                    config_store::update(move |cfg| cfg.voice.engine = engine);
                                    menu_state.set(None);
                                },
                            )
                            .into_element(),
                        );
                    }
                    rows.push(
                        menu_caption(tr(lang, "Language", "زبان", "اللغة", "语言"), p, font)
                            .into_element(),
                    );
                    for (value, label) in [
                        ("auto", tr(lang, "Auto", "خودکار", "تلقائي", "自动")),
                        ("fa-IR", "فارسی"),
                        ("en-US", "English"),
                    ] {
                        let selected = config.voice.language == value;
                        let value = value.to_owned();
                        let mut menu_state = handles.menu;
                        rows.push(
                            menu_row(
                                label,
                                None,
                                selected,
                                p,
                                font,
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
    box_el = box_el;
    box_el
}

fn menu_caption(text: &str, p: Palette, font: &'static str) -> Rect {
    rect()
        .width(Size::fill())
        .padding(Gaps::new(5., 9., 2., 9.))
        .child(
            label()
                .text(text.to_owned())
                .font_family(font)
                .font_size(10.5)
                .color(p.faint),
        )
}

fn menu_row(
    text: &str,
    hint: Option<&str>,
    selected: bool,
    p: Palette,
    font: &'static str,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::SpaceBetween)
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(
            label()
                .text(text.to_owned())
                .font_family(font)
                .font_size(12.)
                .color(if selected { p.accent_text } else { p.text })
                .width(Size::flex(1.)),
        );
    if let Some(hint) = hint {
        row = row.child(
            label()
                .text(hint.to_owned())
                .font_family("Menlo")
                .font_size(9.5)
                .color(p.faint),
        );
    }
    Button::new()
        .flat()
        .background(if selected { p.accent_soft } else { p.surface })
        .hover_background(if selected { p.accent_soft } else { p.surface_2 })
        .border_fill(if selected { p.accent_soft } else { p.surface })
        .corner_radius(8.)
        .height(Size::px(30.))
        .width(Size::fill())
        .padding(Gaps::new(0., 9., 0., 9.))
        .on_press(on_press)
        .child(row)
}
