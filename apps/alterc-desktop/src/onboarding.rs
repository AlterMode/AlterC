// SPDX-License-Identifier: AGPL-3.0-or-later
//! Four-step first-run onboarding window (Welcome, Voice, Shortcut, Done).
//!
//! Triggered only when `config.onboarding.version` differs from the running
//! version and never in bench/test mode (`ALTERC_DATA_DIR` or `--bench*`).
//! Every choice and the current step are saved atomically through
//! `config_store::update`, so closing the window mid-way resumes at the same
//! step on the next launch.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use alterc_core::{AppConfig, HotkeyConfig, OnboardingConfig, TinyAsrManifest, select_packs};
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use keyboard_types::{Key, NamedKey};
use tokio::sync::Notify;

use crate::catalog;
use crate::config_store;
use crate::hotkey;
use crate::i18n::{
    FEATURED_LANGUAGES, Lang, bidi_ui_text, is_rtl, isolate_ltr, language_display,
    languages_display, resolve, text_font, tr, ui_font,
};
use crate::icons;
use crate::palette::{Palette, alpha, palette};
use crate::progress_ui;
use crate::voice_models::{self, InstallProgress, TinyAsrPhase};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const STEPS: usize = 4;
static ONBOARDING_OPEN: AtomicBool = AtomicBool::new(false);
static ONBOARDING_WINDOW: Mutex<Option<freya::winit::window::WindowId>> = Mutex::new(None);
static OWNER_WINDOW: Mutex<Option<freya::winit::window::WindowId>> = Mutex::new(None);

fn once_lock_notify() -> &'static std::sync::OnceLock<Notify> {
    static CELL: std::sync::OnceLock<Notify> = std::sync::OnceLock::new();
    &CELL
}

/// Notified when onboarding finishes so the dock can show the welcome notice.
pub fn welcome_notify() -> &'static Notify {
    once_lock_notify().get_or_init(Notify::new)
}

pub fn notify_welcome() {
    welcome_notify().notify_one();
}

// --- Pure logic (tested without a window) -----------------------------------

/// Onboarding should show only for an incomplete version and never in
/// bench/test mode.
pub fn should_show_onboarding(
    config: &AppConfig,
    has_alterc_data_dir: bool,
    has_bench_args: bool,
) -> bool {
    !has_alterc_data_dir && !has_bench_args && !config.onboarding.completed(CURRENT_VERSION)
}

pub fn process_has_bench_args(args: &[String]) -> bool {
    args.iter()
        .any(|arg| arg.starts_with("--bench") || arg == "--t0" || arg == "--tinyasr-worker")
}

/// Repair the 1.0.2-era stuck state where the wizard had persisted step 3
/// (Done) without recording completion. Such a config would reopen straight
/// on Done and skip Welcome/Voice/Shortcut. Audit fixtures can keep the Done
/// step with `ALTERC_KEEP_ONBOARDING_STEP=1`.
pub fn normalize_stale_state(config: &mut AppConfig) -> bool {
    if config.onboarding.version.trim().is_empty()
        && config.onboarding.step >= 3
        && std::env::var_os("ALTERC_KEEP_ONBOARDING_STEP").is_none()
    {
        config.onboarding.step = 0;
        return true;
    }
    false
}

/// True when every selected language is covered by the actually installed
/// TinyASR packs. Onboarding must not trust `voice_state` alone: upgrading or
/// deleting a pack can leave that flag stale.
pub fn languages_covered(selected: &[String], installed: &[String]) -> bool {
    !selected.is_empty()
        && selected
            .iter()
            .all(|language| installed.iter().any(|installed| installed == language))
}

fn shortcut_error_text(lang: Lang, error: &str) -> String {
    tr(
        lang,
        "Could not register this shortcut. Choose another combination.",
        "این شورتکات ثبت نشد. ترکیب دیگری انتخاب کن.",
        "تعذّر تسجيل هذا الاختصار. اختر تركيبة مختلفة.",
        "无法注册此快捷键，请选择其他组合。",
    )
    .to_owned()
        + " "
        + error
}

/// Default selected languages: interface language + English (deduplicated;
/// English alone for English UI). Unsupported language codes fall back to en.
pub fn default_languages(ui: Lang) -> Vec<String> {
    let code = match ui {
        Lang::Fa => "fa",
        Lang::Ar => "ar",
        Lang::Zh => "zh",
        Lang::En => "en",
    };
    if code == "en" {
        vec!["en".to_owned()]
    } else {
        vec![code.to_owned(), "en".to_owned()]
    }
}

pub fn toggle_language(languages: &mut Vec<String>, code: &str) {
    if let Some(index) = languages.iter().position(|lang| lang == code) {
        languages.remove(index);
    } else {
        languages.push(code.to_owned());
    }
}

/// Step transition: Voice requires installed or skipped; Shortcut requires a
/// saved shortcut or an explicit skip.
pub fn next_step(step: u32, config: &AppConfig) -> Option<u32> {
    match step {
        0 => Some(1),
        1 if config.onboarding.voice_installed() || config.onboarding.voice_skipped() => Some(2),
        2 if config.hotkey.is_set() || config.onboarding.shortcut_skipped => Some(3),
        3 => Some(3),
        _ => None,
    }
}

pub fn back_step(step: u32) -> u32 {
    step.saturating_sub(1)
}

pub fn skip_voice(config: &mut AppConfig) {
    config.onboarding.voice_state = "skipped".to_owned();
    config.onboarding.step = 2;
}

pub fn mark_voice_installed(config: &mut AppConfig) {
    config.onboarding.voice_state = "installed".to_owned();
}

pub fn skip_shortcut(config: &mut AppConfig) {
    config.onboarding.shortcut_skipped = true;
    config.hotkey.enabled = false;
    config.onboarding.step = 3;
}

pub fn save_shortcut(config: &mut AppConfig, hotkey: HotkeyConfig) {
    if hotkey.is_reserved() {
        return;
    }
    config.hotkey = hotkey;
    config.onboarding.shortcut_skipped = false;
}

pub fn finish_onboarding(config: &mut AppConfig) {
    config.onboarding.version = CURRENT_VERSION.to_owned();
    config.onboarding.step = 3;
}

pub fn welcome_message(config: &AppConfig, lang: Lang) -> String {
    if config.hotkey.is_set() {
        catalog::t("onboarding.welcome_notice", lang)
            .replace("{shortcut}", &config.hotkey.display())
    } else {
        catalog::t("onboarding.welcome_notice_no_shortcut", lang).to_owned()
    }
}

/// Ensure onboarding languages exist when launching the window.
pub fn ensure_default_languages(config: &mut AppConfig, lang: Lang) {
    if config.onboarding.languages.is_empty() {
        let defaults = default_languages(lang);
        config.onboarding.languages = defaults.clone();
        config.voice.tinyasr_languages = defaults;
    }
}

fn launch_onboarding(owner_window: freya::winit::window::WindowId, hide_owner: bool) -> bool {
    if *ONBOARDING_WINDOW.lock().unwrap() != None || ONBOARDING_OPEN.swap(true, Ordering::SeqCst) {
        return false;
    }
    let lang = resolve(config_store::snapshot().language);
    *OWNER_WINDOW.lock().unwrap() = Some(owner_window);
    let title = catalog::t("onboarding.window_title", lang);
    let rx = Platform::get().post_callback(move |renderer| {
        renderer.launch_window(
            WindowConfig::new(onboarding_app)
                .with_title(title)
                .with_size(560., 600.)
                .with_min_size(520., 540.)
                .with_window_handle(|window| center_window(window, 560.0, 600.0))
                .with_on_close(move |_, _| {
                    voice_models::cancel_install();
                    ONBOARDING_OPEN.store(false, Ordering::SeqCst);
                    *ONBOARDING_WINDOW.lock().unwrap() = None;
                    // Closing from Done counts as finishing the wizard; closing
                    // earlier resumes at the saved middle step. Never leave an
                    // empty completion version with step=3 that reopens Done.
                    let snap = config_store::snapshot();
                    if snap.onboarding.step >= 3 && !snap.onboarding.completed(CURRENT_VERSION) {
                        config_store::update(finish_onboarding);
                        notify_welcome();
                    }
                    Platform::get().with_window(owner_window, |window| {
                        window.set_visible(true);
                        window.focus_window();
                    });
                    CloseDecision::Close
                }),
        )
    });
    spawn_in_window(async move {
        match rx.await {
            Ok(window_id) => {
                *ONBOARDING_WINDOW.lock().unwrap() = Some(window_id);
                if hide_owner {
                    Platform::get().with_window(owner_window, |window| {
                        window.set_visible(false);
                    });
                }
            }
            Err(_) => {
                ONBOARDING_OPEN.store(false, Ordering::SeqCst);
                Platform::get().with_window(owner_window, |window| {
                    window.set_visible(true);
                    window.focus_window();
                });
            }
        }
    });
    true
}

/// Launch the onboarding window when needed. Returns true when a window was
/// scheduled. Uses the same renderer launch path as Settings.
pub fn maybe_open_onboarding(
    main_window_id: freya::winit::window::WindowId,
    config: &AppConfig,
) -> bool {
    let has_data_dir = std::env::var_os("ALTERC_DATA_DIR").is_some();
    let args: Vec<String> = std::env::args().collect();
    if !should_show_onboarding(config, has_data_dir, process_has_bench_args(&args)) {
        return false;
    }
    let lang = resolve(config.language);
    let mut cfg = config.clone();
    let normalized = normalize_stale_state(&mut cfg);
    ensure_default_languages(&mut cfg, lang);
    if normalized || cfg != *config {
        config_store::update(|stored| {
            normalize_stale_state(stored);
            ensure_default_languages(stored, lang);
        });
    }
    launch_onboarding(main_window_id, true)
}

/// Reopen onboarding from Settings → General → Run welcome again.
pub fn open_onboarding_again(owner_window: freya::winit::window::WindowId) -> bool {
    let lang = resolve(config_store::snapshot().language);
    config_store::update(|cfg| {
        ensure_default_languages(cfg, lang);
        cfg.onboarding.version.clear();
        cfg.onboarding.step = 0;
    });
    launch_onboarding(owner_window, false)
}

fn center_window(window: &mut freya::winit::window::Window, w: f64, h: f64) {
    if let Some(monitor) = window.current_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let origin = monitor.position();
        let pw = (w * scale) as i32;
        let ph = (h * scale) as i32;
        let x = origin.x + ((size.width as i32 - pw) / 2).max(0);
        let y = origin.y + ((size.height as i32 - ph) / 2).max(0);
        window.set_outer_position(freya::winit::dpi::PhysicalPosition::new(x, y));
    }
}

// --- UI ---------------------------------------------------------------------

fn onb_button(
    text: &str,
    primary: bool,
    enabled: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg, border) = if !enabled {
        (
            alpha(p.surface_2, 255),
            alpha(p.surface_2, 255),
            alpha(p.muted, 255),
            alpha(p.border, 255),
        )
    } else if primary {
        (
            alpha(p.signal, 255),
            alpha(p.signal_hover, 255),
            alpha(p.on_signal, 255),
            alpha(p.signal, 255),
        )
    } else {
        (
            alpha(p.bg, 0),
            alpha(p.surface_2, 255),
            alpha(p.text, 255),
            alpha(p.border, 255),
        )
    };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(hover)
        .border_fill(border)
        .corner_radius(8.)
        .height(Size::px(32.))
        .padding(Gaps::new(0., 14., 0., 14.))
        .enabled(enabled)
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(13.)
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
}

fn step_dots(step: u32, p: Palette, rtl: bool) -> Rect {
    let mut dots: Vec<Element> = Vec::new();
    for index in 0..STEPS {
        dots.push(
            rect()
                .width(Size::px(if index as u32 == step { 18. } else { 6. }))
                .height(Size::px(6.))
                .corner_radius(3.)
                .background(if index as u32 == step {
                    p.signal
                } else {
                    p.border
                })
                .into_element(),
        );
    }
    if rtl {
        dots.reverse();
    }
    let mut row = rect()
        .horizontal()
        .spacing(6.)
        .content(Content::Flex)
        .cross_align(Alignment::Center);
    for dot in dots {
        row = row.child(dot);
    }
    row
}

fn icon_tile(icon: &'static [u8], p: Palette) -> Rect {
    rect()
        .width(Size::px(32.))
        .height(Size::px(32.))
        .corner_radius(9.)
        .background(alpha(p.signal, 22))
        .center()
        .child(icons::icon(icon, 15., p.signal))
}

fn keycap(text: &str, p: Palette, active: bool) -> Rect {
    let chars = text.chars().count();
    let width = if chars <= 1 {
        34.0
    } else {
        (chars as f32 * 8.4 + 18.0).max(34.0)
    };
    rect()
        .width(Size::px(width))
        .height(Size::px(34.))
        .content(Content::Flex)
        .center()
        .background(if active {
            alpha(p.signal, 18)
        } else {
            alpha(p.surface, 255)
        })
        .border(
            Border::new()
                .fill(if active {
                    alpha(p.signal, 255)
                } else {
                    alpha(p.border, 255)
                })
                .width(BorderWidth {
                    top: 1.,
                    right: 1.,
                    bottom: 2.,
                    left: 1.,
                })
                .alignment(BorderAlignment::Inner),
        )
        .corner_radius(8.)
        .child(
            label()
                .text(text.to_owned())
                .font_family("Instrument Sans")
                .font_size(14.)
                .line_height(18.0 / 14.)
                .font_weight(FontWeight::SEMI_BOLD)
                .color(if active { p.signal } else { p.text }),
        )
}

fn keycaps_row(combo: &HotkeyConfig, p: Palette, active: bool) -> Rect {
    let mut row = rect()
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(5.);
    // Shortcuts read left-to-right even in RTL interfaces.
    for part in hotkey::keycap_parts(combo) {
        row = row.child(keycap(&part, p, active));
    }
    row
}

fn onboarding_footer(rtl: bool, back: Option<Button>, actions: Vec<Button>) -> Rect {
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.);
    let spacer = rect().width(Size::flex(1.)).height(Size::px(1.));
    if rtl {
        for action in actions.into_iter().rev() {
            row = row.child(action);
        }
        row = row.child(spacer);
        if let Some(back) = back {
            row = row.child(back);
        }
    } else {
        if let Some(back) = back {
            row = row.child(back);
        }
        row = row.child(spacer);
        for action in actions {
            row = row.child(action);
        }
    }
    row
}

fn onboarding_app() -> impl IntoElement {
    use_init_theme(light_theme);
    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let progress_rx = voice_models::subscribe_progress();
    use_track_watcher(&progress_rx);
    let progress: InstallProgress = { progress_rx.borrow().clone() };
    let p = palette(config.theme);
    let lang = resolve(config.language);
    let rtl = is_rtl(lang);
    let font = ui_font(lang);
    let align = if rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let mut step_state = use_state(|| config.onboarding.step.min(3));
    let step = *step_state.read();
    let mut recording = use_state(|| false);
    let mut hotkey_msg = use_state(|| None::<String>);
    let manifest = TinyAsrManifest::embedded();

    // Root key capture for shortcut recording (physical keycode + modifiers).
    let key_handles = (step_state, recording, hotkey_msg, lang);
    let root_key_down = move |event: Event<KeyboardEventData>| {
        let (_, mut recording, mut msg, lang) =
            (key_handles.0, key_handles.1, key_handles.2, key_handles.3);
        if *recording.read() && *key_handles.0.read() == 2 {
            if matches!(event.key, Key::Named(NamedKey::Escape)) {
                recording.set(false);
                msg.set(None);
                return;
            }
            if let Some(combo) = hotkey::from_key_event(&event) {
                if combo.is_reserved() {
                    msg.set(Some(
                        catalog::t("hotkey.reserved_conflict", lang).to_owned(),
                    ));
                } else if let Err(error) = hotkey::apply_global_hotkey(&combo) {
                    msg.set(Some(shortcut_error_text(lang, &error)));
                } else {
                    config_store::update(|cfg| save_shortcut(cfg, combo.clone()));
                    recording.set(false);
                    msg.set(None);
                }
            }
        }
    };

    let brand = label()
        .text("AlterC")
        .font_family("Instrument Sans")
        .font_size(15.)
        .font_weight(FontWeight::SEMI_BOLD)
        .color(p.text);
    let mut header = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .main_align(Alignment::SpaceBetween)
        .cross_align(Alignment::Center);
    if rtl {
        header = header.child(step_dots(step, p, rtl)).child(brand);
    } else {
        header = header.child(brand).child(step_dots(step, p, rtl));
    }

    let title_style = |text: &str| -> Label {
        label()
            .text(text.to_owned())
            .font_family(ui_font(lang))
            .font_size(24.)
            .line_height(32.0 / 24.0)
            .font_weight(FontWeight::BOLD)
            .color(p.text)
            .text_align(align)
            .width(Size::fill())
    };
    let body_style = |text: &str| -> Label {
        label()
            .text(bidi_ui_text(text, lang))
            .font_family(ui_font(lang))
            .font_size(13.)
            .line_height(20.0 / 13.0)
            .color(p.muted)
            .text_align(align)
            .width(Size::fill())
    };

    let mut body = rect().width(Size::fill()).spacing(14.);
    let mut back_button: Option<Button> = None;
    let mut actions: Vec<Button> = Vec::new();

    match step {
        0 => {
            let mark_rect = rect()
                .width(Size::px(76.))
                .height(Size::px(76.))
                .content(Content::Flex)
                .center()
                .background(p.surface)
                .border(
                    Border::new()
                        .fill(p.border)
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
                .corner_radius(20.)
                .child(crate::mark::mark(
                    crate::mark::MarkView::static_at(64., crate::mark::ANGLE_REST),
                    crate::palette::Palette {
                        bone: p.text,
                        host_signal: p.signal,
                        host_on_signal: p.on_signal,
                        ..p
                    },
                ));
            let caps = [
                (icons::MIC, catalog::t("onboarding.cap_voice", lang)),
                (icons::LIST, catalog::t("onboarding.cap_recipes", lang)),
                (icons::CROP, catalog::t("onboarding.cap_actions", lang)),
                (icons::KEY, catalog::t("onboarding.cap_byok", lang)),
            ];
            let mut cap_card = rect()
                .width(Size::fill())
                .vertical()
                .padding(Gaps::new(12., 14., 12., 14.))
                .spacing(0.)
                .background(p.surface)
                .border(
                    Border::new()
                        .fill(p.border)
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
                .corner_radius(12.);
            for (index, (icon, text)) in caps.into_iter().enumerate() {
                if index > 0 {
                    cap_card = cap_card.child(
                        rect()
                            .width(Size::fill())
                            .height(Size::px(1.))
                            .background(p.border),
                    );
                }
                let text_block = rect().width(Size::flex(1.)).child(
                    label()
                        .text(bidi_ui_text(text, lang))
                        .font_family(ui_font(lang))
                        .font_size(13.)
                        .line_height(20.0 / 13.0)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                );
                let mut row = rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(12.)
                    .padding(Gaps::new(9., 0., 9., 0.));
                if rtl {
                    row = row.child(text_block).child(icon_tile(icon, p));
                } else {
                    row = row.child(icon_tile(icon, p)).child(text_block);
                }
                cap_card = cap_card.child(row);
            }
            body = body
                .child(rect().width(Size::fill()).center().child(mark_rect))
                .child(title_style("AlterC"))
                .child(body_style(catalog::t("onboarding.welcome_body", lang)))
                .child(cap_card);
            let mut continue_state = step_state;
            actions.push(onb_button(
                catalog::t("onboarding.continue", lang),
                true,
                true,
                p,
                move |_| {
                    let next = next_step(0, &config_store::snapshot()).unwrap_or(1);
                    config_store::update(|cfg| cfg.onboarding.step = next);
                    continue_state.set(next);
                },
            ));
        }
        1 => {
            let selected = config.onboarding.languages.clone();
            let selection = {
                let refs: Vec<&str> = selected.iter().map(String::as_str).collect();
                select_packs(&manifest, &refs)
            };
            let mut chip_buttons: Vec<Element> = Vec::new();
            for code in FEATURED_LANGUAGES {
                let is_selected = selected.iter().any(|c| c == code);
                let pack_size = select_packs(&manifest, &[code]).total_size;
                let label = format!(
                    "{}{} · {}",
                    if is_selected { "✓ " } else { "" },
                    language_display(code),
                    isolate_ltr(&format!("{} MB", progress_ui::mb(pack_size)))
                );
                let code_owned = (*code).to_owned();
                chip_buttons.push(
                    onb_button(&label, false, true, p, move |_| {
                        let code = code_owned.clone();
                        config_store::update(move |cfg| {
                            toggle_language(&mut cfg.onboarding.languages, &code);
                            cfg.voice.tinyasr_languages = cfg.onboarding.languages.clone();
                        });
                    })
                    .background(if is_selected {
                        alpha(p.signal, 24)
                    } else {
                        alpha(p.surface, 255)
                    })
                    .border_fill(if is_selected { p.signal } else { p.border })
                    .width(Size::flex(1.))
                    .into_element(),
                );
            }
            let mut chip_grid = rect().width(Size::fill()).vertical().spacing(6.);
            for chunk in chip_buttons.chunks(3) {
                let mut row = rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(6.);
                if rtl {
                    for chip in chunk.iter().rev() {
                        row = row.child(chip.clone());
                    }
                } else {
                    for chip in chunk {
                        row = row.child(chip.clone());
                    }
                }
                for _ in chunk.len()..3 {
                    row = row.child(rect().width(Size::flex(1.)));
                }
                chip_grid = chip_grid.child(row);
            }
            let summary = if selection.packs.is_empty() {
                tr(
                    lang,
                    "Choose at least one language to download.",
                    "برای دانلود حداقل یک زبان انتخاب کن.",
                    "اختر لغة واحدة على الأقل للتنزيل.",
                    "请至少选择一种语言再下载。",
                )
                .to_owned()
            } else if !selection.uncovered.is_empty() {
                format!(
                    "{}: {}",
                    tr(
                        lang,
                        "Unsupported languages:",
                        "زبان‌های پشتیبانی‌نشده:",
                        "لغات غير مدعومة:",
                        "不支持的语言："
                    ),
                    selection.uncovered.join(", ")
                )
            } else {
                let amount = |bytes: u64| isolate_ltr(&format!("{} MB", progress_ui::mb(bytes)));
                catalog::t("onboarding.bundle_summary", lang)
                    .replace("{kit}", &amount(manifest.kit.size))
                    .replace("{packs}", &amount(selection.total_size))
                    .replace("{total}", &amount(selection.download_size))
            };
            let installed_languages = voice_models::installed_languages();
            let actual_installed =
                voice_models::tinyasr_ready() && languages_covered(&selected, &installed_languages);
            let installed = actual_installed;
            let skipped = config.onboarding.voice_skipped() && !actual_installed;
            let installing = voice_models::is_installing() || progress.is_active();
            let failed = progress.phase == TinyAsrPhase::Failed;

            body = body
                .child(title_style(catalog::t("onboarding.voice", lang)))
                .child(body_style(catalog::t("onboarding.voice_body", lang)))
                .child(chip_grid)
                .child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(10., 14., 10., 14.))
                        .background(p.surface_2)
                        .corner_radius(10.)
                        .child(
                            label()
                                .text(summary.clone())
                                .font_family(ui_font(lang))
                                .font_size(12.)
                                .line_height(19.0 / 12.0)
                                .color(p.text)
                                .text_align(align)
                                .width(Size::fill()),
                        ),
                );

            if installing || progress.phase != TinyAsrPhase::Idle || failed {
                if progress.phase != TinyAsrPhase::Installed || installing {
                    body = body.child(
                        rect()
                            .width(Size::fill())
                            .padding(Gaps::new(12., 14., 12., 14.))
                            .background(p.surface_2)
                            .corner_radius(10.)
                            .child(progress_ui::progress_view(&progress, p, lang, 472., rtl)),
                    );
                }
            }
            if installed {
                let ready = languages_display(&voice_models::installed_languages());
                body = body.child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(10., 14., 10., 14.))
                        .background(alpha(p.signal, 20))
                        .corner_radius(10.)
                        .child(
                            label()
                                .text(bidi_ui_text(
                                    &catalog::t("onboarding.voice_installed", lang)
                                        .replace("{languages}", &ready),
                                    lang,
                                ))
                                .font_family(ui_font(lang))
                                .font_size(12.5)
                                .font_weight(FontWeight::MEDIUM)
                                .color(p.signal)
                                .text_align(align)
                                .width(Size::fill()),
                        ),
                );
            } else if skipped {
                body = body.child(
                    label()
                        .text(bidi_ui_text(
                            catalog::t("onboarding.voice_not_installed", lang),
                            lang,
                        ))
                        .font_family(ui_font(lang))
                        .font_size(12.5)
                        .line_height(18.0 / 12.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                );
            }

            let mut back_state = step_state;
            back_button = Some(onb_button(
                catalog::t("onboarding.back", lang),
                false,
                !installing,
                p,
                move |_| {
                    if voice_models::is_installing() {
                        return;
                    }
                    let back = back_step(1);
                    config_store::update(|cfg| cfg.onboarding.step = back);
                    back_state.set(back);
                },
            ));
            if installed || skipped {
                let mut next_state = step_state;
                actions.push(onb_button(
                    catalog::t("onboarding.next", lang),
                    true,
                    true,
                    p,
                    move |_| {
                        config_store::update(|cfg| {
                            if actual_installed {
                                cfg.onboarding.voice_state = "installed".to_owned();
                            }
                            cfg.onboarding.step = 2;
                        });
                        next_state.set(2);
                    },
                ));
            } else if installing {
                actions.push(onb_button(
                    catalog::t("action.cancel", lang),
                    false,
                    true,
                    p,
                    |_| voice_models::cancel_install(),
                ));
            } else {
                let mut skip_state = step_state;
                actions.push(onb_button(
                    catalog::t("onboarding.skip", lang),
                    false,
                    true,
                    p,
                    move |_| {
                        config_store::update(|cfg| skip_voice(cfg));
                        skip_state.set(2);
                    },
                ));
                let langs: Vec<String> = selected.clone();
                let can_download = !selection.packs.is_empty() && selection.uncovered.is_empty();
                actions.push(onb_button(
                    if failed {
                        catalog::t("action.retry", lang)
                    } else {
                        catalog::t("onboarding.download", lang)
                    },
                    true,
                    can_download,
                    p,
                    move |_| {
                        if !can_download || voice_models::is_installing() {
                            return;
                        }
                        let langs = langs.clone();
                        spawn_in_window(async move {
                            let refs: Vec<&str> = langs.iter().map(String::as_str).collect();
                            match voice_models::install_languages(&refs).await {
                                Ok(_) => {
                                    config_store::update(|cfg| {
                                        cfg.onboarding.voice_state = "installed".to_owned();
                                        cfg.onboarding.languages = langs.clone();
                                        cfg.voice.tinyasr_languages = langs.clone();
                                    });
                                }
                                Err(_) => {}
                            }
                        });
                    },
                ));
            }
        }
        2 => {
            let current = config.hotkey.clone();
            let option_c = HotkeyConfig::option_c();
            let ctrl_opt_c = HotkeyConfig::control_option_c();
            let is_recording = *recording.read();
            let option_c_for_card = option_c.clone();
            let ctrl_opt_c_for_card = ctrl_opt_c.clone();

            let suggestion_card = |combo: HotkeyConfig,
                                   title: &'static str,
                                   badge: Option<&'static str>,
                                   selected: bool| {
                let mut top = rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .main_align(Alignment::SpaceBetween)
                    .cross_align(Alignment::Center);
                let check = rect()
                    .width(Size::px(16.))
                    .height(Size::px(16.))
                    .center()
                    .maybe(selected, |el| {
                        el.child(icons::icon(icons::CHECK, 13., p.signal))
                    });
                if rtl {
                    top = top.child(check).child(keycaps_row(&combo, p, selected));
                } else {
                    top = top.child(keycaps_row(&combo, p, selected)).child(check);
                }
                let title_label = label()
                    .text(title.to_owned())
                    .font_family("Instrument Sans")
                    .font_size(13.)
                    .line_height(18.0 / 13.)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(p.text)
                    .text_align(align)
                    .width(Size::flex(1.))
                    .into_element();
                let badge_el = badge.map(|text| {
                    rect()
                        .padding(Gaps::new(2., 6., 2., 6.))
                        .background(alpha(p.signal, 18))
                        .corner_radius(5.)
                        .child(
                            label()
                                .text(text.to_owned())
                                .font_family(ui_font(lang))
                                .font_size(10.)
                                .line_height(14.0 / 10.)
                                .font_weight(FontWeight::MEDIUM)
                                .color(p.signal),
                        )
                        .into_element()
                });
                let mut title_row = rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(6.);
                if rtl {
                    if let Some(badge_el) = badge_el {
                        title_row = title_row.child(badge_el);
                    }
                    title_row = title_row.child(title_label);
                } else {
                    title_row = title_row.child(title_label);
                    if let Some(badge_el) = badge_el {
                        title_row = title_row.child(badge_el);
                    }
                }
                let combo_for_press = combo.clone();
                Button::new()
                    .flat()
                    .width(Size::flex(1.))
                    .height(Size::px(94.))
                    .background(if selected {
                        alpha(p.signal, 14)
                    } else {
                        alpha(p.surface, 255)
                    })
                    .hover_background(if selected {
                        alpha(p.signal, 20)
                    } else {
                        alpha(p.surface, 255)
                    })
                    .border_fill(if selected { p.signal } else { p.border })
                    .corner_radius(12.)
                    .padding(Gaps::new(12., 14., 12., 14.))
                    .on_press(move |_| {
                        let combo = combo_for_press.clone();
                        match hotkey::apply_global_hotkey(&combo) {
                            Ok(()) => {
                                config_store::update(move |cfg| save_shortcut(cfg, combo.clone()));
                                recording.set(false);
                                hotkey_msg.set(None);
                            }
                            Err(error) => {
                                recording.set(false);
                                hotkey_msg.set(Some(shortcut_error_text(lang, &error)));
                            }
                        }
                    })
                    .child(
                        rect()
                            .width(Size::fill())
                            .vertical()
                            .spacing(10.)
                            .child(top)
                            .child(title_row),
                    )
                    .into_element()
            };
            let option_selected = current.is_set() && current == option_c_for_card;
            let ctrl_selected = current.is_set() && current == ctrl_opt_c_for_card;
            let option_card =
                suggestion_card(option_c.clone(), "Option + C", None, option_selected);
            let ctrl_card = suggestion_card(
                ctrl_opt_c.clone(),
                "Control + Option + C",
                Some(catalog::t("onboarding.shortcut_safe", lang)),
                ctrl_selected,
            );
            let mut cards_row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(10.);
            if rtl {
                cards_row = cards_row.child(ctrl_card).child(option_card);
            } else {
                cards_row = cards_row.child(option_card).child(ctrl_card);
            }

            let has_shortcut = config.hotkey.is_set() && !config.onboarding.shortcut_skipped;
            let tile = rect()
                .width(Size::px(32.))
                .height(Size::px(32.))
                .corner_radius(9.)
                .center()
                .background(alpha(p.signal, if is_recording { 26 } else { 18 }))
                .child(icons::icon(
                    icons::KEY,
                    15.,
                    if is_recording { p.signal } else { p.muted },
                ));
            let text_block = rect()
                .width(Size::flex(1.))
                .min_width(Size::px(0.))
                .vertical()
                .spacing(3.)
                .child(
                    label()
                        .text(if is_recording {
                            catalog::t("general.recording_shortcut", lang).to_owned()
                        } else {
                            catalog::t("onboarding.custom_shortcut", lang).to_owned()
                        })
                        .font_family(ui_font(lang))
                        .font_size(if is_recording { 14. } else { 12.5 })
                        .line_height(20.0 / 14.)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(if is_recording { p.signal } else { p.text })
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(if is_recording {
                            bidi_ui_text(catalog::t("onboarding.recording_hint", lang), lang)
                        } else if config.onboarding.shortcut_skipped {
                            catalog::t("onboarding.shortcut_skipped", lang).to_owned()
                        } else {
                            catalog::t("onboarding.custom_shortcut_hint", lang).to_owned()
                        })
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .line_height(17.0 / 11.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                );
            let mut field_row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(12.);
            if rtl {
                if has_shortcut && !is_recording {
                    field_row = field_row.child(keycaps_row(&config.hotkey, p, true));
                }
                field_row = field_row.child(text_block).child(tile);
            } else {
                field_row = field_row.child(tile).child(text_block);
                if has_shortcut && !is_recording {
                    field_row = field_row.child(keycaps_row(&config.hotkey, p, true));
                }
            }
            let mut record_toggle = recording;
            let field = Button::new()
                .flat()
                .width(Size::fill())
                .height(Size::px(84.))
                .background(if is_recording {
                    alpha(p.signal, 10)
                } else {
                    alpha(p.surface, 255)
                })
                .hover_background(if is_recording {
                    alpha(p.signal, 10)
                } else {
                    alpha(p.signal, 8)
                })
                .border_fill(if is_recording { p.signal } else { p.border })
                .corner_radius(12.)
                .padding(Gaps::new(12., 14., 12., 14.))
                .on_press(move |_| {
                    let next = !*record_toggle.read();
                    record_toggle.set(next);
                    hotkey_msg.set(None);
                })
                .child(field_row);

            body = body
                .child(title_style(catalog::t("onboarding.shortcut", lang)))
                .child(body_style(catalog::t("onboarding.shortcut_body", lang)))
                .child(cards_row)
                .child(
                    label()
                        .text(bidi_ui_text(
                            catalog::t("onboarding.shortcut_warning", lang),
                            lang,
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .line_height(17.0 / 11.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(field);
            if let Some(msg) = hotkey_msg.read().clone() {
                body = body.child(
                    label()
                        .text(bidi_ui_text(&msg, lang))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .line_height(17.0 / 11.5)
                        .color(p.signal)
                        .text_align(align)
                        .width(Size::fill()),
                );
            }

            let mut back_state = step_state;
            back_button = Some(onb_button(
                catalog::t("onboarding.back", lang),
                false,
                !is_recording,
                p,
                move |_| {
                    if *recording.read() {
                        recording.set(false);
                        return;
                    }
                    let back = back_step(2);
                    config_store::update(|cfg| cfg.onboarding.step = back);
                    back_state.set(back);
                },
            ));
            let mut skip_state = step_state;
            actions.push(onb_button(
                catalog::t("onboarding.skip", lang),
                false,
                !is_recording,
                p,
                move |_| {
                    config_store::update(|cfg| skip_shortcut(cfg));
                    skip_state.set(3);
                },
            ));
            let mut next_state = step_state;
            let can_next = config.hotkey.is_set() || config.onboarding.shortcut_skipped;
            actions.push(onb_button(
                catalog::t("onboarding.next", lang),
                true,
                can_next,
                p,
                move |_| {
                    let Some(next) = next_step(2, &config_store::snapshot()) else {
                        return;
                    };
                    config_store::update(|cfg| cfg.onboarding.step = next);
                    next_state.set(next);
                },
            ));
        }
        _ => {
            let installed_languages = voice_models::installed_languages();
            let voice_line = if voice_models::tinyasr_ready() && !installed_languages.is_empty() {
                catalog::t("onboarding.voice_line_installed", lang)
                    .replace("{languages}", &languages_display(&installed_languages))
            } else if config.onboarding.voice_skipped() {
                catalog::t("onboarding.voice_line_skipped", lang).to_owned()
            } else {
                catalog::t("onboarding.voice_not_installed", lang).to_owned()
            };
            let shortcut_set = config.hotkey.is_set();
            let shortcut_label = if shortcut_set {
                catalog::t("general.shortcut", lang).to_owned()
            } else {
                catalog::t("onboarding.shortcut_line_skipped", lang).to_owned()
            };
            let mut shortcut_row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .spacing(10.);
            let shortcut_text = label()
                .text(shortcut_label)
                .font_family(ui_font(lang))
                .font_size(13.)
                .line_height(20.0 / 13.)
                .color(p.text)
                .text_align(align)
                .width(Size::fill());
            if shortcut_set && rtl {
                shortcut_row = shortcut_row.child(keycaps_row(&config.hotkey, p, true));
                shortcut_row =
                    shortcut_row.child(rect().width(Size::flex(1.)).child(shortcut_text));
            } else if shortcut_set {
                shortcut_row =
                    shortcut_row.child(rect().width(Size::flex(1.)).child(shortcut_text));
                shortcut_row = shortcut_row.child(keycaps_row(&config.hotkey, p, true));
            } else {
                shortcut_row = shortcut_row.child(shortcut_text);
            }
            let summary = rect()
                .width(Size::fill())
                .vertical()
                .spacing(0.)
                .padding(Gaps::new(4., 14., 4., 14.))
                .background(p.surface)
                .border(
                    Border::new()
                        .fill(p.border)
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
                .corner_radius(12.)
                .child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(11., 0., 11., 0.))
                        .child(
                            label()
                                .text(bidi_ui_text(&voice_line, lang))
                                .font_family(ui_font(lang))
                                .font_size(13.)
                                .line_height(20.0 / 13.0)
                                .color(p.text)
                                .text_align(align)
                                .width(Size::fill()),
                        ),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::px(1.))
                        .background(p.border),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(11., 0., 11., 0.))
                        .child(shortcut_row),
                );
            body = body
                .child(title_style(catalog::t("onboarding.done", lang)))
                .child(body_style(catalog::t("onboarding.done_body", lang)))
                .child(summary)
                .child(
                    label()
                        .text(bidi_ui_text(
                            catalog::t("onboarding.permissions_hint", lang),
                            lang,
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .line_height(17.0 / 11.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                );
            let mut back_state = step_state;
            back_button = Some(onb_button(
                catalog::t("onboarding.back", lang),
                false,
                true,
                p,
                move |_| {
                    let back = back_step(3);
                    config_store::update(|cfg| cfg.onboarding.step = back);
                    back_state.set(back);
                },
            ));
            actions.push(onb_button(
                catalog::t("onboarding.open_alterc", lang),
                true,
                true,
                p,
                move |_| {
                    config_store::update(finish_onboarding);
                    notify_welcome();
                    if let Some(owner) = *OWNER_WINDOW.lock().unwrap() {
                        Platform::get().with_window(owner, |window| {
                            window.set_visible(true);
                            window.focus_window();
                        });
                    }
                    Platform::get().close_window(Platform::window_id());
                },
            ));
        }
    }

    let scroll = ScrollView::new()
        .width(Size::fill())
        .height(Size::flex(1.))
        .show_scrollbar(false)
        .child(body);
    let footer = onboarding_footer(rtl, back_button, actions);
    rect()
        .expanded()
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text)
        .vertical()
        .content(Content::Flex)
        .padding(Gaps::new(24., 28., 24., 28.))
        .spacing(14.)
        .child(header)
        .child(scroll)
        .child(footer)
        .on_global_key_down(root_key_down)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config() -> AppConfig {
        AppConfig::default()
    }

    #[test]
    fn onboarding_triggers_only_when_version_incomplete_and_never_in_bench() {
        let mut cfg = temp_config();
        assert!(should_show_onboarding(&cfg, false, false));
        assert!(!should_show_onboarding(&cfg, true, false));
        assert!(!should_show_onboarding(&cfg, false, true));
        cfg.onboarding.version = CURRENT_VERSION.to_owned();
        assert!(!should_show_onboarding(&cfg, false, false));
        // An older completed version also skips onboarding after an upgrade.
        cfg.onboarding.version = "0.9.0".to_owned();
        assert!(!should_show_onboarding(&cfg, false, false));
        assert!(process_has_bench_args(&["--bench-docs".to_owned()]));
        assert!(process_has_bench_args(&["--tinyasr-worker".to_owned()]));
        assert!(!process_has_bench_args(&["--help".to_owned()]));
    }

    #[test]
    fn default_languages_are_interface_language_plus_english() {
        assert_eq!(default_languages(Lang::Fa), vec!["fa", "en"]);
        assert_eq!(default_languages(Lang::Ar), vec!["ar", "en"]);
        assert_eq!(default_languages(Lang::Zh), vec!["zh", "en"]);
        assert_eq!(default_languages(Lang::En), vec!["en"]);
        let mut cfg = temp_config();
        ensure_default_languages(&mut cfg, Lang::Fa);
        assert_eq!(cfg.onboarding.languages, vec!["fa", "en"]);
        assert_eq!(cfg.voice.tinyasr_languages, vec!["fa", "en"]);
    }

    #[test]
    fn option_toggle_size_and_resolver_prefer_shared_pack() {
        let mut langs = vec!["fa".to_owned()];
        toggle_language(&mut langs, "en");
        assert_eq!(langs, vec!["fa", "en"]);
        toggle_language(&mut langs, "fa");
        assert_eq!(langs, vec!["en"]);
        let manifest = TinyAsrManifest::embedded();
        let selection = select_packs(&manifest, &["fa", "en"]);
        assert_eq!(selection.pack_ids(), vec!["en-fa"]);
        assert_eq!(
            selection.download_size,
            manifest.kit.size + manifest.pack("en-fa").unwrap().size
        );
        let single = select_packs(&manifest, &["ar"]);
        assert!(single.download_size > manifest.kit.size);
    }

    #[test]
    fn skip_next_done_and_resume_flow() {
        let mut cfg = temp_config();
        ensure_default_languages(&mut cfg, Lang::En);
        // Welcome -> Voice
        let next = next_step(0, &cfg).unwrap();
        cfg.onboarding.step = next;
        assert_eq!(cfg.onboarding.step, 1);
        // Cannot leave Voice before install/skip.
        assert_eq!(next_step(1, &cfg), None);
        skip_voice(&mut cfg);
        assert_eq!(cfg.onboarding.step, 2);
        assert!(cfg.onboarding.voice_skipped());
        // Resume mid-way uses saved step and choices.
        assert_eq!(cfg.onboarding.step, 2);
        // Shortcut cannot advance without a shortcut or skip.
        assert_eq!(next_step(2, &cfg), None);
        save_shortcut(&mut cfg, HotkeyConfig::control_option_c());
        assert_eq!(cfg.hotkey.display(), "⌃⌥C");
        let next = next_step(2, &cfg).unwrap();
        cfg.onboarding.step = next;
        assert_eq!(cfg.onboarding.step, 3);
        finish_onboarding(&mut cfg);
        assert!(cfg.onboarding.completed(CURRENT_VERSION));
        assert!(should_show_onboarding(&cfg, false, false) == false);
    }

    #[test]
    fn skip_shortcut_and_reserved_combo_rejection_and_welcome_message() {
        let mut cfg = temp_config();
        skip_shortcut(&mut cfg);
        assert_eq!(cfg.onboarding.step, 3);
        assert!(cfg.onboarding.shortcut_skipped);
        assert!(!cfg.hotkey.enabled);
        let msg = welcome_message(&cfg, Lang::En);
        assert!(msg.contains("Welcome to AlterC"));
        assert!(!msg.contains("press"));

        let mut cfg = temp_config();
        let reserved = HotkeyConfig {
            enabled: true,
            keycode: 49,
            modifiers: alterc_core::MOD_CMD,
        };
        save_shortcut(&mut cfg, reserved.clone());
        assert!(!cfg.hotkey.is_set(), "reserved combo must not be saved");
        save_shortcut(&mut cfg, HotkeyConfig::option_c());
        assert!(cfg.hotkey.is_set());
        let msg = welcome_message(&cfg, Lang::En);
        assert!(msg.contains("⌥C"));
    }

    #[test]
    fn version_initial_state_is_assumed_by_desktop_model() {
        let cfg = OnboardingConfig::default();
        assert_eq!(cfg.step, 0);
        assert!(!cfg.voice_installed());
        assert!(!cfg.voice_skipped());
    }

    #[test]
    fn stale_done_state_without_version_resets_to_welcome() {
        let mut cfg = temp_config();
        cfg.onboarding.step = 3;
        cfg.onboarding.version.clear();
        assert!(normalize_stale_state(&mut cfg));
        assert_eq!(cfg.onboarding.step, 0);
        // Completed older versions are not reset.
        let mut done = temp_config();
        done.onboarding.version = "1.0.0".to_owned();
        done.onboarding.step = 3;
        assert!(!normalize_stale_state(&mut done));
        assert_eq!(done.onboarding.step, 3);
        // Mid-wizard steps resume normally.
        let mut mid = temp_config();
        mid.onboarding.step = 2;
        assert!(!normalize_stale_state(&mut mid));
        assert_eq!(mid.onboarding.step, 2);
    }

    #[test]
    fn selected_languages_require_matching_installed_packs() {
        let installed = vec!["en".to_owned(), "fa".to_owned()];
        assert!(languages_covered(
            &["fa".to_owned(), "en".to_owned()],
            &installed
        ));
        assert!(!languages_covered(
            &["fa".to_owned(), "en".to_owned(), "ar".to_owned()],
            &installed
        ));
        assert!(!languages_covered(&[], &installed));
        assert!(!languages_covered(&["fa".to_owned()], &[]));
    }
}
