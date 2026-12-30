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
    FEATURED_LANGUAGES, Lang, is_rtl, language_display, languages_display, resolve, text_font, tr,
    ui_font,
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
    ensure_default_languages(&mut cfg, lang);
    if cfg != *config {
        config_store::update(|stored| {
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
                } else {
                    config_store::update(|cfg| save_shortcut(cfg, combo.clone()));
                    recording.set(false);
                    msg.set(None);
                }
            }
        }
    };

    let mut content = rect()
        .width(Size::fill())
        .height(Size::fill())
        .vertical()
        .padding(Gaps::new(24., 28., 24., 28.))
        .spacing(14.)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text("AlterC")
                        .font_family("Instrument Sans")
                        .font_size(14.)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(p.text),
                )
                .child(step_dots(step, p, rtl)),
        );

    let title_style = |text: &str| -> Label {
        label()
            .text(text.to_owned())
            .font_family(ui_font(lang))
            .font_size(22.)
            .line_height(30.0 / 22.0)
            .font_weight(FontWeight::BOLD)
            .color(p.text)
            .text_align(align)
            .width(Size::fill())
    };
    let body_style = |text: &str| -> Label {
        label()
            .text(text.to_owned())
            .font_family(ui_font(lang))
            .font_size(13.)
            .line_height(20.0 / 13.0)
            .color(p.muted)
            .text_align(align)
            .width(Size::fill())
    };

    match step {
        0 => {
            let mark_rect = rect()
                .width(Size::px(72.))
                .height(Size::px(72.))
                .center()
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
            let mut cap_list = rect().width(Size::fill()).spacing(8.);
            for (icon, text) in caps {
                let mut row = rect()
                    .horizontal()
                    .width(Size::fill())
                    .spacing(10.)
                    .cross_align(Alignment::Center)
                    .child(icons::icon(icon, 16., p.signal));
                if rtl {
                    row = row.child(rect().width(Size::flex(1.)).child(body_style(text)));
                } else {
                    row = row.child(rect().width(Size::flex(1.)).child(body_style(text)));
                }
                cap_list = cap_list.child(row);
            }
            content = content
                .child(rect().width(Size::fill()).center().child(mark_rect))
                .child(title_style("AlterC"))
                .child(body_style(catalog::t("onboarding.welcome_body", lang)))
                .child(cap_list);
            let mut continue_state = step_state;
            let primary = onb_button(
                catalog::t("onboarding.continue", lang),
                true,
                true,
                p,
                move |_| {
                    let next = next_step(0, &config_store::snapshot()).unwrap_or(1);
                    config_store::update(|cfg| cfg.onboarding.step = next);
                    continue_state.set(next);
                },
            );
            content = content.child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .main_align(if rtl { Alignment::End } else { Alignment::End })
                    .child(primary),
            );
        }
        1 => {
            let selected = config.onboarding.languages.clone();
            let selection = {
                let refs: Vec<&str> = selected.iter().map(String::as_str).collect();
                select_packs(&manifest, &refs)
            };
            let mut chips: Vec<Element> = Vec::new();
            for code in FEATURED_LANGUAGES {
                let is_selected = selected.iter().any(|c| c == code);
                let pack_size = select_packs(&manifest, &[code]).total_size;
                let label = format!(
                    "{} · {} MB",
                    language_display(code),
                    progress_ui::mb(pack_size)
                );
                let code_owned = (*code).to_owned();
                chips.push(
                    onb_button(&label, false, true, p, move |_| {
                        let code = code_owned.clone();
                        config_store::update(move |cfg| {
                            toggle_language(&mut cfg.onboarding.languages, &code);
                            cfg.voice.tinyasr_languages = cfg.onboarding.languages.clone();
                        });
                    })
                    .background(if is_selected {
                        alpha(p.signal, 36)
                    } else {
                        alpha(p.bg, 0)
                    })
                    .border_fill(if is_selected { p.signal } else { p.border })
                    .into_element(),
                );
            }
            if rtl {
                chips.reverse();
            }
            let mut chip_grid = rect().width(Size::fill()).spacing(6.);
            for chunk in chips.chunks(3) {
                let mut row = rect()
                    .horizontal()
                    .width(Size::fill())
                    .spacing(6.)
                    .content(Content::Flex);
                for chip in chunk {
                    row = row.child(chip.clone());
                }
                chip_grid = chip_grid.child(row);
            }
            let pack_breakdown = selection
                .packs
                .iter()
                .map(|pack| {
                    format!(
                        "{} ({})",
                        pack.id,
                        pack.languages
                            .iter()
                            .map(|code| language_display(code))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    )
                })
                .collect::<Vec<_>>()
                .join(" + ");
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
                format!(
                    "{} · {}",
                    pack_breakdown,
                    catalog::t("onboarding.bundle_summary", lang)
                        .replace("{kit}", &progress_ui::mb(manifest.kit.size))
                        .replace("{packs}", &progress_ui::mb(selection.total_size))
                        .replace("{total}", &progress_ui::mb(selection.download_size))
                )
            };
            let installed = config.onboarding.voice_installed();
            let skipped = config.onboarding.voice_skipped();
            let installing = voice_models::is_installing() || progress.is_active();
            let failed = progress.phase == TinyAsrPhase::Failed;

            content = content
                .child(title_style(catalog::t("onboarding.voice", lang)))
                .child(body_style(catalog::t("onboarding.voice_body", lang)))
                .child(chip_grid)
                .child(
                    label()
                        .text(summary.clone())
                        .font_family(ui_font(lang))
                        .font_size(12.)
                        .line_height(18.0 / 12.0)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                );

            if installing || progress.phase != TinyAsrPhase::Idle || failed {
                if progress.phase != TinyAsrPhase::Installed || installing {
                    content = content.child(
                        rect()
                            .width(Size::fill())
                            .padding(Gaps::new(10., 12., 10., 12.))
                            .background(p.surface_2)
                            .corner_radius(8.)
                            .child(progress_ui::progress_view(&progress, p, lang, 480., rtl)),
                    );
                }
            }
            if installed {
                let ready = languages_display(&voice_models::installed_languages());
                content = content.child(
                    label()
                        .text(
                            catalog::t("onboarding.voice_installed", lang)
                                .replace("{languages}", &ready),
                        )
                        .font_family(ui_font(lang))
                        .font_size(12.5)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.signal)
                        .text_align(align)
                        .width(Size::fill()),
                );
            } else if skipped {
                content = content.child(
                    label()
                        .text(catalog::t("onboarding.voice_not_installed", lang).to_owned())
                        .font_family(ui_font(lang))
                        .font_size(12.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                );
            }
            if let Some((ok, msg)) = None::<(bool, String)> {
                let _ = (ok, msg);
            }

            let mut back_state = step_state;
            let mut next_state = step_state;
            let mut buttons: Vec<Button> = Vec::new();
            buttons.push(onb_button(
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
                buttons.push(onb_button(
                    catalog::t("onboarding.next", lang),
                    true,
                    true,
                    p,
                    move |_| {
                        let next = next_step(1, &config_store::snapshot()).unwrap_or(2);
                        config_store::update(|cfg| cfg.onboarding.step = next);
                        next_state.set(next);
                    },
                ));
            } else if installing {
                buttons.push(onb_button(
                    catalog::t("action.cancel", lang),
                    false,
                    true,
                    p,
                    |_| voice_models::cancel_install(),
                ));
            } else {
                let mut skip_state = step_state;
                buttons.push(onb_button(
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
                let mut download_state = step_state;
                let can_download = !selection.packs.is_empty() && selection.uncovered.is_empty();
                buttons.push(onb_button(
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
                        let mut download_state = download_state;
                        spawn_in_window(async move {
                            let refs: Vec<&str> = langs.iter().map(String::as_str).collect();
                            match voice_models::install_languages(&refs).await {
                                Ok(_) => {
                                    config_store::update(|cfg| {
                                        cfg.onboarding.voice_state = "installed".to_owned();
                                        cfg.onboarding.languages = langs.clone();
                                        cfg.voice.tinyasr_languages = langs.clone();
                                    });
                                    let _ = download_state.read();
                                }
                                Err(_) => {}
                            }
                        });
                        let _ = download_state;
                    },
                ));
            }
            let mut row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .main_align(if rtl {
                    Alignment::End
                } else {
                    Alignment::Start
                });
            if rtl {
                for button in buttons.into_iter().rev() {
                    row = row.child(button);
                }
            } else {
                for button in buttons {
                    row = row.child(button);
                }
            }
            content = content.child(row);
        }
        2 => {
            let current = config.hotkey.clone();
            let option_c = HotkeyConfig::option_c();
            let ctrl_opt_c = HotkeyConfig::control_option_c();
            let mut chips_row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .cross_align(Alignment::Center);
            let mut option_btn = onb_button("⌥C · Option+C", false, true, p, {
                let combo = option_c.clone();
                move |_| {
                    let combo = combo.clone();
                    config_store::update(move |cfg| save_shortcut(cfg, combo.clone()));
                    recording.set(false);
                    hotkey_msg.set(None);
                }
            })
            .border_fill(if current == option_c {
                p.signal
            } else {
                p.border
            });
            let mut safe_btn = onb_button("⌃⌥C · Control+Option+C", false, true, p, {
                let combo = ctrl_opt_c.clone();
                move |_| {
                    let combo = combo.clone();
                    config_store::update(move |cfg| save_shortcut(cfg, combo.clone()));
                    recording.set(false);
                    hotkey_msg.set(None);
                }
            })
            .border_fill(if current == ctrl_opt_c {
                p.signal
            } else {
                p.border
            });
            let badge = label()
                .text(catalog::t("onboarding.shortcut_safe", lang).to_owned())
                .font_size(11.)
                .color(p.signal);
            if rtl {
                chips_row = chips_row.child(safe_btn).child(badge).child(option_btn);
            } else {
                chips_row = chips_row.child(option_btn.clone()).child(badge.clone());
                chips_row = chips_row.child(safe_btn.clone());
            }
            let current_text = if *recording.read() {
                catalog::t("general.recording_shortcut", lang).to_owned()
            } else if config.onboarding.shortcut_skipped {
                catalog::t("onboarding.shortcut_skipped", lang).to_owned()
            } else if config.hotkey.is_set() {
                catalog::t("onboarding.shortcut_current", lang)
                    .replace("{shortcut}", &config.hotkey.display())
            } else {
                catalog::t("onboarding.shortcut_none", lang).to_owned()
            };
            let mut record_toggle = recording;
            let record_button = onb_button(
                catalog::t("general.record_shortcut", lang),
                false,
                true,
                p,
                move |_| {
                    record_toggle.set(true);
                    hotkey_msg.set(None);
                },
            );
            content = content
                .child(title_style(catalog::t("onboarding.shortcut", lang)))
                .child(body_style(catalog::t("onboarding.shortcut_body", lang)))
                .child(chips_row)
                .child(
                    label()
                        .text(format!(
                            "⌥C: {}",
                            catalog::t("onboarding.shortcut_warning", lang)
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(10.)
                        .child(
                            label()
                                .text(current_text)
                                .font_family(if rtl { ui_font(lang) } else { "Menlo" })
                                .font_size(13.)
                                .color(p.text)
                                .width(Size::flex(1.)),
                        )
                        .child(record_button),
                )
                .child(
                    label()
                        .text(dithered_shortcut_status(
                            recording,
                            hotkey_msg.read().clone(),
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(if hotkey_msg.read().is_some() {
                            p.signal
                        } else {
                            p.muted
                        })
                        .text_align(align)
                        .width(Size::fill()),
                );
            let mut back_state = step_state;
            let mut next_state = step_state;
            let mut skip_state = step_state;
            let can_next = config.hotkey.is_set() || config.onboarding.shortcut_skipped;
            let mut buttons: Vec<Button> = Vec::new();
            buttons.push(onb_button(
                catalog::t("onboarding.back", lang),
                false,
                !*recording.read(),
                p,
                move |_| {
                    let back = back_step(2);
                    config_store::update(|cfg| cfg.onboarding.step = back);
                    back_state.set(back);
                },
            ));
            buttons.push(onb_button(
                catalog::t("onboarding.skip", lang),
                false,
                !*recording.read(),
                p,
                move |_| {
                    config_store::update(|cfg| skip_shortcut(cfg));
                    skip_state.set(3);
                },
            ));
            buttons.push(onb_button(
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
            let mut row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.);
            if rtl {
                for button in buttons.into_iter().rev() {
                    row = row.child(button);
                }
            } else {
                for button in buttons {
                    row = row.child(button);
                }
            }
            content = content.child(row);
        }
        _ => {
            let voice_line = if config.onboarding.voice_installed() {
                catalog::t("onboarding.voice_line_installed", lang).replace(
                    "{languages}",
                    &languages_display(&config.onboarding.languages),
                )
            } else if config.onboarding.voice_skipped() {
                catalog::t("onboarding.voice_line_skipped", lang).to_owned()
            } else {
                catalog::t("onboarding.voice_not_installed", lang).to_owned()
            };
            let shortcut_line = if config.hotkey.is_set() {
                catalog::t("onboarding.shortcut_line", lang)
                    .replace("{shortcut}", &config.hotkey.display())
            } else {
                catalog::t("onboarding.shortcut_line_skipped", lang).to_owned()
            };
            let mut summary = rect()
                .width(Size::fill())
                .spacing(8.)
                .padding(Gaps::new(12., 14., 12., 14.))
                .background(p.surface_2)
                .corner_radius(8.)
                .child(
                    label()
                        .text(voice_line)
                        .font_family(ui_font(lang))
                        .font_size(13.)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(shortcut_line)
                        .font_family(ui_font(lang))
                        .font_size(13.)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                );
            let mut back_state = step_state;
            let open_button = onb_button(
                catalog::t("onboarding.open_alterc", lang),
                true,
                true,
                p,
                move |_| {
                    config_store::update(finish_onboarding);
                    notify_welcome();
                    let cfg = config_store::snapshot();
                    let _ = cfg;
                    if let Some(owner) = *OWNER_WINDOW.lock().unwrap() {
                        Platform::get().with_window(owner, |window| {
                            window.set_visible(true);
                            window.focus_window();
                        });
                    }
                    Platform::get().close_window(Platform::window_id());
                },
            );
            let back_button = onb_button(
                catalog::t("onboarding.back", lang),
                false,
                true,
                p,
                move |_| {
                    let back = back_step(3);
                    config_store::update(|cfg| cfg.onboarding.step = back);
                    back_state.set(back);
                },
            );
            content = content
                .child(title_style(catalog::t("onboarding.done", lang)))
                .child(body_style(catalog::t("onboarding.done_body", lang)))
                .child(summary)
                .child(
                    label()
                        .text(catalog::t("onboarding.permissions_hint", lang).to_owned())
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                );
            let mut row = rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .main_align(Alignment::End);
            if rtl {
                row = row.child(open_button).child(back_button);
            } else {
                row = row.child(back_button).child(open_button);
            }
            content = content.child(row);
        }
    }

    let scroll = ScrollView::new()
        .width(Size::fill())
        .height(Size::fill())
        .show_scrollbar(true)
        .child(content);
    rect()
        .expanded()
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text)
        .vertical()
        .content(Content::Flex)
        .child(scroll)
        .on_global_key_down(root_key_down)
}

fn dithered_shortcut_status(recording: State<bool>, message: Option<String>) -> String {
    if let Some(message) = message {
        return message;
    }
    if *recording.read() {
        return String::new();
    }
    String::new()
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
        cfg.onboarding.version = "0.9.0".to_owned();
        assert!(should_show_onboarding(&cfg, false, false));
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
}
