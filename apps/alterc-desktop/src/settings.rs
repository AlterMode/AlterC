// SPDX-License-Identifier: AGPL-3.0-or-later
//! Separate AlterC Settings window (launched dynamically from the gear button).

use std::sync::atomic::{AtomicBool, Ordering};

use alterc_core::{
    AppConfig, MiniCorner, ProviderConfig, ProviderKey, RecipeSource, ThemeMode, UiLanguage,
    Workflow,
};
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use serde_json::{Value, json};

use crate::config_store;
use crate::hotkey;
use crate::i18n::{
    FEATURED_LANGUAGES, Lang, bidi_ui_text, is_rtl, is_rtl_char, isolate_latin_runs, isolate_ltr,
    language_display, languages_display, placeholder_lang, resolve, text_font, tr, ui_font,
};
use crate::icons;
use crate::mark;
use crate::onboarding;
use crate::orchestrator;
use crate::palette::{Palette, alpha, palette};
use crate::progress_ui;
use crate::sidecars;
use crate::voice_models;

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
static ADD_KEY_OPEN: AtomicBool = AtomicBool::new(false);
static SETTINGS_WINDOW: std::sync::Mutex<Option<freya::winit::window::WindowId>> =
    std::sync::Mutex::new(None);
static SHORTCUT_CAPTURE: AtomicBool = AtomicBool::new(false);
static SHORTCUT_MSG: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static TEACH_RECORDER: std::sync::Mutex<Option<crate::teach::TeachRecorder>> =
    std::sync::Mutex::new(None);
static SKILL_NOTICE: std::sync::Mutex<Option<(bool, String)>> = std::sync::Mutex::new(None);

fn set_skill_notice(ok: bool, text: impl Into<String>) {
    if let Ok(mut slot) = SKILL_NOTICE.lock() {
        *slot = Some((ok, text.into()));
    }
}

fn start_settings_teach() -> Result<(), String> {
    let app_name = crate::native::frontmost_app().unwrap_or_else(|_| "Demo".to_owned());
    let bundle = crate::native::frontmost_bundle_id().ok();
    let mut slot = TEACH_RECORDER
        .lock()
        .map_err(|_| "Teach recorder lock poisoned".to_owned())?;
    if slot.is_some() {
        return Err("Teach recording is already running. Stop & save it first.".to_owned());
    }
    let recorder = crate::teach::start_teach(app_name.clone(), bundle)?;
    *slot = Some(recorder);
    set_skill_notice(
        true,
        format!(
            "Recording a demo in {app_name}. Perform the task once, then press Stop & save in Settings → Skills."
        ),
    );
    Ok(())
}

fn stop_settings_teach() -> Result<String, String> {
    let recorder = TEACH_RECORDER
        .lock()
        .map_err(|_| "Teach recorder lock poisoned".to_owned())?
        .take()
        .ok_or_else(|| "No Teach recording is active.".to_owned())?;
    let trace = recorder.stop()?;
    let dir = config_store::data_dir().join("traces");
    std::fs::create_dir_all(&dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("demo-{now}.json"));
    let json = trace.to_json()?;
    std::fs::write(&path, json).map_err(|err| format!("write {}: {err}", path.display()))?;
    set_skill_notice(
        true,
        format!(
            "Saved redacted demo with {} event(s) to {}. Press Compile demo to Draft next.",
            trace.events.len(),
            path.display()
        ),
    );
    Ok(path.to_string_lossy().into_owned())
}

fn compile_latest_demo() -> Result<String, String> {
    let dir = config_store::data_dir().join("traces");
    let entries = std::fs::read_dir(&dir)
        .map_err(|err| format!("No demo traces in {}: {err}", dir.display()))?;
    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    let path = files
        .last()
        .ok_or_else(|| "No demo trace JSON found. Record and stop a demo first.".to_owned())?;
    let raw =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let trace = alterc_core::skill::DemoTrace::from_json(&raw)?;
    let (mut store, _errors) = config_store::load_skills();
    let existing: std::collections::BTreeSet<String> =
        store.skills.iter().map(|skill| skill.id.clone()).collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let skill =
        alterc_core::skill::compile_demo_trace_unique(&trace, now, &existing).ok_or_else(|| {
            "Demo trace is incomplete or has no independent verifier; refusing to store a skill."
                .to_owned()
        })?;
    let id = skill.id.clone();
    store.insert(skill)?;
    store.save(&config_store::skills_dir(), &id)?;
    set_skill_notice(
        true,
        format!(
            "Compiled draft skill `{id}`. Review it, then Test & verify with an independent run."
        ),
    );
    Ok(id)
}

#[cfg(feature = "gui-v2")]
fn verify_skill_now(id: &str) -> Result<String, String> {
    let (mut store, _errors) = config_store::load_skills();
    let skill = store
        .skills
        .iter()
        .find(|skill| skill.id == id)
        .cloned()
        .ok_or_else(|| format!("Unknown skill `{id}`"))?;
    if skill.source == alterc_core::skill::SkillSource::Builtin {
        return Err("Built-in skills are already verified and read-only.".to_owned());
    }
    let mut params = std::collections::BTreeMap::new();
    for param in &skill.params {
        if let Some(example) = &param.example {
            params.insert(param.name.clone(), example.clone());
        } else if param.required {
            return Err(format!(
                "Parameter `{}` is {} and has no safe example; run the skill with real input instead of a test.",
                param.name,
                if param.ty == "secret" {
                    "secret"
                } else {
                    "required"
                }
            ));
        }
    }
    let Some(backend_arc) = crate::agent::standalone_gui_backend() else {
        return Err("GUI backend unavailable. Build with --features gui-v2-native.".to_owned());
    };
    let app = skill
        .app_bundle_id
        .clone()
        .unwrap_or_else(|| skill.name.clone());
    let mut backend = crate::session_runtime::BackendSkillBackend::new(backend_arc, app);
    backend.allow_screenshots = false;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let started = std::time::Instant::now();
    let mut runtime = alterc_core::skill::SkillRuntime::new(skill.clone(), params, now)?;
    let mut terminal: Option<
        Result<
            (
                alterc_core::OutcomeStatus,
                Vec<alterc_core::Evidence>,
                String,
            ),
            String,
        >,
    > = None;
    for _ in 0..64 {
        match runtime.step(&mut backend) {
            alterc_core::skill::SkillStep::Progress { .. } => continue,
            alterc_core::skill::SkillStep::Finished {
                status,
                evidence,
                reason,
            } => {
                terminal = Some(Ok((status, evidence, reason)));
                break;
            }
            alterc_core::skill::SkillStep::Fallback { reason, .. } => {
                terminal = Some(Err(reason));
                break;
            }
            alterc_core::skill::SkillStep::Waiting { .. }
            | alterc_core::skill::SkillStep::Listening { .. } => {
                terminal = Some(Err(
                    "Interactive skill needs a hands-free session (Listen/Wait); open it with voice hands-free instead."
                        .to_owned(),
                ));
                break;
            }
            alterc_core::skill::SkillStep::Say { text, .. } => {
                let _ = text;
                terminal = Some(Err(
                    "Interactive Say step needs the hands-free controller.".to_owned()
                ));
                break;
            }
        }
    }
    let (status, evidence, report) = match terminal {
        Some(Ok(value)) => value,
        Some(Err(reason)) => {
            let outcome = alterc_core::TaskOutcome {
                workflow_id: id.to_owned(),
                status: alterc_core::OutcomeStatus::Failed,
                tier: alterc_core::Tier::T2,
                report: reason.clone(),
                changes: Vec::new(),
                evidence: Vec::new(),
                duration_ms: started.elapsed().as_millis() as u64,
                token_estimate: 0,
                retries: 0,
                fallbacks: 0,
            };
            let promoted = store
                .record_verification(&config_store::skills_dir(), id, &outcome, now)
                .unwrap_or(false);
            return Err(format!(
                "Verification failed (promoted={promoted}): {reason}"
            ));
        }
        None => return Err("Skill test did not finish within 64 steps.".to_owned()),
    };
    let outcome = alterc_core::TaskOutcome {
        workflow_id: id.to_owned(),
        status,
        tier: alterc_core::Tier::T2,
        report: report.clone(),
        changes: Vec::new(),
        evidence,
        duration_ms: started.elapsed().as_millis() as u64,
        token_estimate: 0,
        retries: 0,
        fallbacks: 0,
    };
    let promoted = store.record_verification(&config_store::skills_dir(), id, &outcome, now)?;
    if promoted {
        Ok(format!(
            "Independent run verified `{id}`; status is now Verified."
        ))
    } else {
        Err(format!(
            "Run finished without VerifiedSuccess/all-passing evidence: {report}"
        ))
    }
}

#[cfg(not(feature = "gui-v2"))]
fn verify_skill_now(_id: &str) -> Result<String, String> {
    Err("Skill verification needs the gui-v2-native build.".to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    General,
    Providers,
    Voice,
    Recipes,
    Skills,
    Permissions,
    Mcp,
    Privacy,
    About,
}

impl Section {
    const ALL: [Section; 9] = [
        Section::General,
        Section::Providers,
        Section::Voice,
        Section::Recipes,
        Section::Skills,
        Section::Permissions,
        Section::Mcp,
        Section::Privacy,
        Section::About,
    ];

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Section::General => crate::catalog::t("section.general", lang),
            Section::Providers => crate::catalog::t("section.models", lang),
            Section::Voice => crate::catalog::t("section.voice", lang),
            Section::Recipes => crate::catalog::t("section.recipes", lang),
            Section::Skills => crate::catalog::t("section.skills", lang),
            Section::Permissions => crate::catalog::t("section.permissions", lang),
            Section::Mcp => crate::catalog::t("section.mcp", lang),
            Section::Privacy => crate::catalog::t("section.privacy", lang),
            Section::About => crate::catalog::t("section.about", lang),
        }
    }
}

/// 1 px separators after sections 01, 04 and 06.
fn section_has_separator(index: usize) -> bool {
    matches!(index, 0 | 3 | 6)
}

pub fn open_settings_window(main_window_id: freya::winit::window::WindowId, config: AppConfig) {
    open_settings_window_with(main_window_id, config, None);
}

/// Open Settings focused on the Voice section (used by TinyASR install
/// notices in the dock).
pub fn open_voice_settings(main_window_id: freya::winit::window::WindowId, config: AppConfig) {
    open_settings_window_with(main_window_id, config, Some(Section::Voice));
}

/// Open Settings focused on the Models section (used by the missing-planner
/// notice action).
pub fn open_models_settings(main_window_id: freya::winit::window::WindowId, config: AppConfig) {
    open_settings_window_with(main_window_id, config, Some(Section::Providers));
}

fn open_settings_window_with(
    main_window_id: freya::winit::window::WindowId,
    config: AppConfig,
    initial_section: Option<Section>,
) {
    if let Some(window_id) = *SETTINGS_WINDOW.lock().unwrap() {
        Platform::get().focus_window(window_id);
        return;
    }
    if SETTINGS_OPEN.swap(true, Ordering::SeqCst) {
        Platform::get().with_window(main_window_id, |window| {
            window.set_visible(true);
            window.focus_window();
        });
        return;
    }
    let lang = resolve(config.language);
    let title = crate::catalog::t("window.settings_title", lang);
    // Launch directly in a renderer callback, then hide the dock only after
    // the new window exists. A failure releases the flag and restores the dock.
    let rx = Platform::get().post_callback(move |renderer| {
        renderer.launch_window(
            WindowConfig::new(move || settings_app(initial_section))
                .with_title(title)
                .with_size(880., 620.)
                .with_min_size(760., 540.)
                .with_on_close(move |_, _| {
                    SETTINGS_OPEN.store(false, Ordering::SeqCst);
                    *SETTINGS_WINDOW.lock().unwrap() = None;
                    Platform::get().with_window(main_window_id, |window| {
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
                *SETTINGS_WINDOW.lock().unwrap() = Some(window_id);
                Platform::get().with_window(main_window_id, |window| {
                    window.set_visible(false);
                });
            }
            Err(_err) => {
                SETTINGS_OPEN.store(false, Ordering::SeqCst);
                Platform::get().with_window(main_window_id, |window| {
                    window.set_visible(true);
                    window.focus_window();
                });
            }
        }
    });
}

/// Open one small dialog window for saving a new credential. It is a real
/// window so the form never fights the Settings layout; closing or saving it
/// updates the Providers list through config_store's watch channel.
pub fn open_add_key_window(target: ProviderConfig) {
    if ADD_KEY_OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    spawn_in_window(async move {
        let _ = Platform::get()
            .launch_window(
                WindowConfig::new(move || add_key_app(target.clone()))
                    .with_title(crate::catalog::t(
                        "window.add_key_title",
                        resolve(config_store::snapshot().language),
                    ))
                    .with_size(560., 560.)
                    .with_min_size(500., 520.)
                    .with_window_handle(|window| {
                        if let Some(monitor) = window.current_monitor() {
                            let scale = monitor.scale_factor();
                            let size = monitor.size();
                            let origin = monitor.position();
                            let w = (560.0 * scale) as i32;
                            let h = (560.0 * scale) as i32;
                            let x = origin.x + ((size.width as i32 - w) / 2).max(0);
                            let y = origin.y + ((size.height as i32 - h) / 2).max(0);
                            window
                                .set_outer_position(freya::winit::dpi::PhysicalPosition::new(x, y));
                        }
                    })
                    .with_on_close(|_, _| {
                        ADD_KEY_OPEN.store(false, Ordering::SeqCst);
                        CloseDecision::Close
                    }),
            )
            .await;
    });
}

fn settings_mark_palette(p: Palette) -> Palette {
    if p.dark {
        p
    } else {
        // On light Settings surfaces the dial uses Settings text + light
        // signal, never #FF7A3D.
        Palette {
            bone: p.text,
            host_signal: p.signal,
            host_on_signal: p.on_signal,
            ..p
        }
    }
}

fn settings_mark(size: f32, p: Palette) -> Rect {
    let mp = settings_mark_palette(p);
    mark::mark(mark::MarkView::static_at(size, mark::ANGLE_REST), mp)
}

fn settings_app(initial_section: Option<Section>) -> impl IntoElement {
    use_init_theme(light_theme);
    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let p = palette(config.theme);
    let lang = resolve(config.language);
    let font = ui_font(lang);
    let rtl = is_rtl(lang);

    let section_state = use_state(|| initial_section.unwrap_or(Section::General));
    let active = *section_state.read();

    let sidebar = render_sidebar(active, p, lang, rtl, font, section_state);
    let content = rect()
        .width(Size::flex(1.))
        .height(Size::fill())
        .padding(Gaps::new(6., 0., 0., 0.))
        .child(
            ScrollView::new()
                .key(active as usize)
                .width(Size::fill())
                .height(Size::fill())
                .spacing(0.)
                .show_scrollbar(true)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .padding(Gaps::new(30., 32., 32., 32.))
                        .content(Content::Flex)
                        .main_align(if rtl {
                            Alignment::End
                        } else {
                            Alignment::Start
                        })
                        .child(
                            rect()
                                .width(Size::fill())
                                .max_width(Size::px(640.))
                                .child(section_view(active, &config, p, lang)),
                        ),
                ),
        );

    let mut shell = rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text);
    if rtl {
        shell = shell.child(content).child(sidebar);
    } else {
        shell = shell.child(sidebar).child(content);
    }

    let key_lang = lang;
    let root_key_down = move |event: Event<KeyboardEventData>| {
        if !SHORTCUT_CAPTURE.load(Ordering::SeqCst) {
            return;
        }
        if matches!(
            event.key,
            keyboard_types::Key::Named(keyboard_types::NamedKey::Escape)
        ) {
            SHORTCUT_CAPTURE.store(false, Ordering::SeqCst);
            *SHORTCUT_MSG.lock().unwrap() = None;
            config_store::update(|_| {});
            return;
        }
        if let Some(combo) = hotkey::from_key_event(&event) {
            if combo.is_reserved() {
                *SHORTCUT_MSG.lock().unwrap() =
                    Some(crate::catalog::t("hotkey.reserved_conflict", key_lang).to_owned());
            } else if let Err(error) = hotkey::apply_global_hotkey(&combo) {
                *SHORTCUT_MSG.lock().unwrap() = Some(format!(
                    "{} {error}",
                    crate::i18n::tr(
                        key_lang,
                        "Could not register this shortcut. Choose another combination.",
                        "این شورتکات ثبت نشد. ترکیب دیگری انتخاب کن.",
                        "تعذّر تسجيل هذا الاختيار. اختر تركيبة مختلفة.",
                        "无法注册此快捷键，请选择其他组合。",
                    )
                ));
            } else {
                config_store::update(|cfg| {
                    cfg.hotkey = combo.clone();
                    cfg.onboarding.shortcut_skipped = false;
                });
                *SHORTCUT_MSG.lock().unwrap() = None;
            }
            SHORTCUT_CAPTURE.store(false, Ordering::SeqCst);
            config_store::update(|_| {});
        }
    };
    rect()
        .expanded()
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text)
        .child(shell)
        .on_global_key_down(root_key_down)
}

fn render_sidebar(
    active: Section,
    p: Palette,
    lang: Lang,
    rtl: bool,
    font: &'static str,
    mut section_state: State<Section>,
) -> Rect {
    let align = align_for(lang);
    let version = env!("CARGO_PKG_VERSION");
    let logo = rect()
        .width(Size::px(24.))
        .height(Size::px(24.))
        .center()
        .child(settings_mark(24., p));
    let brand_text = rect()
        .vertical()
        .spacing(4.)
        .width(Size::flex(1.))
        .child(
            label()
                .text("AlterC")
                .font_family("Instrument Sans")
                .font_size(15.)
                .line_height(22.0 / 15.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .color(p.text)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(
            label()
                .text(format!("v{version}"))
                .font_family("Instrument Sans")
                .font_size(11.)
                .line_height(16.0 / 11.0)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        );
    let mut brand = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.);
    if rtl {
        brand = brand.child(brand_text).child(logo);
    } else {
        brand = brand.child(logo).child(brand_text);
    }
    let header = rect()
        .width(Size::fill())
        .padding(Gaps::new(2., 8., 16., 8.))
        .spacing(6.)
        .child(brand)
        .child(
            label()
                .text(tr(lang, "Settings", "تنظیمات", "الإعدادات", "设置"))
                .font_family(font)
                .font_size(12.)
                .line_height(18.0 / 12.0)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        );

    let mut list = rect().width(Size::fill()).vertical().spacing(0.);
    for (index, item) in Section::ALL.into_iter().enumerate() {
        let selected = item == active;
        let tick_slot = rect()
            .width(Size::px(8.))
            .height(Size::px(2.))
            .corner_radius(1.)
            .background(if selected {
                alpha(p.signal, 255)
            } else {
                alpha(p.bg, 0)
            });
        let number = label()
            .text(format!("{:02}", index + 1))
            .font_family("Instrument Sans")
            .font_size(11.)
            .line_height(16.0 / 11.0)
            .color(if selected { p.text } else { p.muted })
            .width(Size::px(22.));
        let text = label()
            .text(item.label(lang))
            .font_family(font)
            .font_size(13.)
            .line_height(20.0 / 13.0)
            .font_weight(if selected {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            })
            .color(if selected { p.text } else { p.muted })
            .text_align(align)
            .width(Size::flex(1.));
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.);
        if rtl {
            row = row.child(text).child(number).child(tick_slot);
        } else {
            row = row.child(tick_slot).child(number).child(text);
        }
        list = list.child(
            Button::new()
                .flat()
                .background(alpha(p.bg, 255))
                .hover_background(alpha(p.surface_2, 255))
                .border_fill(alpha(p.bg, 0))
                .corner_radius(CornerRadius::new_all(6.))
                .width(Size::fill())
                .height(Size::px(52.))
                .padding(Gaps::new(0., 10., 0., 10.))
                .on_press(move |_| section_state.set(item))
                .child(row),
        );
        if section_has_separator(index) {
            list = list.child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(1.))
                    .background(p.border),
            );
        }
    }

    let mut sidebar = rect()
        .width(Size::px(216.))
        .height(Size::fill())
        .background(p.bg)
        .padding(Gaps::new(20., 16., 12., 16.))
        .spacing(0.);
    sidebar = sidebar.border(
        Border::new()
            .fill(p.border)
            .width(BorderWidth {
                top: 0.,
                right: if rtl { 1. } else { 0. },
                bottom: 0.,
                left: if rtl { 0. } else { 1. },
            })
            .alignment(BorderAlignment::Inner),
    );
    sidebar.child(header).child(list)
}

// Each section is its own component so its hooks live in an independent scope;
// switching sidebar sections unmounts one component and mounts another cleanly.

#[derive(PartialEq)]
struct GeneralSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for GeneralSection {
    fn render(&self) -> impl IntoElement {
        general_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct ProvidersSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for ProvidersSection {
    fn render(&self) -> impl IntoElement {
        providers_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct VoiceSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for VoiceSection {
    fn render(&self) -> impl IntoElement {
        voice_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct SkillsSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for SkillsSection {
    fn render(&self) -> impl IntoElement {
        skills_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct PermissionsSection {
    p: Palette,
    lang: Lang,
}

impl Component for PermissionsSection {
    fn render(&self) -> impl IntoElement {
        permissions_section(self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct McpSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for McpSection {
    fn render(&self) -> impl IntoElement {
        mcp_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct PrivacySection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for PrivacySection {
    fn render(&self) -> impl IntoElement {
        privacy_section(&self.config, self.p, self.lang)
    }
}

#[derive(PartialEq)]
struct AboutSection {
    p: Palette,
    lang: Lang,
}
#[derive(PartialEq)]
struct RecipesSection {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for RecipesSection {
    fn render(&self) -> impl IntoElement {
        recipes_section(&self.config, self.p, self.lang)
    }
}

impl Component for AboutSection {
    fn render(&self) -> impl IntoElement {
        about_section(self.p, self.lang)
    }
}

fn section_view(section: Section, config: &AppConfig, p: Palette, lang: Lang) -> Element {
    match section {
        Section::General => GeneralSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::Providers => ProvidersSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::Voice => VoiceSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::Skills => SkillsSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::Permissions => PermissionsSection { p, lang }.into_element(),
        Section::Mcp => McpSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::Privacy => PrivacySection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
        Section::About => AboutSection { p, lang }.into_element(),
        Section::Recipes => RecipesSection {
            config: config.clone(),
            p,
            lang,
        }
        .into_element(),
    }
}

// --- Shared helpers -----------------------------------------------------------

fn squircle(radius: f32, _smoothing: f32) -> CornerRadius {
    CornerRadius::new_all(radius)
}

fn align_for(lang: Lang) -> TextAlign {
    if is_rtl(lang) {
        TextAlign::Right
    } else {
        TextAlign::Left
    }
}

/// Paragraph alignment chosen from the text itself, so an English reply in a
/// Persian interface reads left-to-right instead of being right-aligned.
fn content_align(text: &str, _lang: Lang) -> TextAlign {
    match placeholder_lang(text) {
        Lang::En | Lang::Zh => TextAlign::Left,
        Lang::Fa | Lang::Ar => TextAlign::Right,
    }
}

fn section_header(title: &str, subtitle: &str, p: Palette, lang: Lang) -> Rect {
    let align = align_for(lang);
    rect()
        .width(Size::fill())
        .padding(Gaps::new(0., 0., 6., 0.))
        .spacing(4.)
        .child(
            label()
                .text(bidi_ui_text(title, lang))
                .font_family(ui_font(lang))
                .font_size(15.)
                .line_height(22.0 / 15.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .color(p.text)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(
            label()
                .text(bidi_ui_text(subtitle, lang))
                .font_family(ui_font(lang))
                .font_size(12.)
                .line_height(18.0 / 12.0)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        )
}

/// Sections are tables/lists, not cards: transparent, full width, no radius.
fn card(_p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .spacing(8.)
        .padding(Gaps::new(12., 0., 12., 0.))
}

/// A table-like setting block with a 1 px hairline at the bottom.
fn setting_block(p: Palette, divider: bool) -> Rect {
    let mut block = rect()
        .width(Size::fill())
        .vertical()
        .spacing(8.)
        .padding(Gaps::new(14., 0., 14., 0.));
    if divider {
        block = block.border(
            Border::new()
                .fill(p.border)
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: 1.,
                    left: 0.,
                })
                .alignment(BorderAlignment::Inner),
        );
    }
    block
}

fn button_group(rtl: bool, spacing: f32, buttons: Vec<Button>) -> Rect {
    let mut group = rect()
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(spacing);
    if rtl {
        for button in buttons.into_iter().rev() {
            group = group.child(button);
        }
    } else {
        for button in buttons {
            group = group.child(button);
        }
    }
    group
}

fn list_surface(_p: Palette) -> Rect {
    rect().width(Size::fill()).spacing(0.)
}

/// A horizontal row with a flexible text/content block and a fixed action.
/// Mirrors child order for RTL languages so the action sits on the left.
fn split_row(rtl: bool, spacing: f32, content: Element, action: Element) -> Rect {
    let content_wrap = rect()
        .width(Size::flex(1.))
        .min_width(Size::px(0.))
        .child(content);
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .main_align(Alignment::SpaceBetween)
        .cross_align(Alignment::Center)
        .spacing(spacing);
    if rtl {
        row = row.child(action).child(content_wrap);
    } else {
        row = row.child(content_wrap).child(action);
    }
    row
}

fn card_title(text: impl Into<String>, p: Palette, lang: Lang) -> Label {
    label()
        .text(bidi_ui_text(&text.into(), lang))
        .font_family(ui_font(lang))
        .font_size(13.)
        .line_height(20.0 / 13.0)
        .font_weight(FontWeight::MEDIUM)
        .color(p.text)
        .text_align(align_for(lang))
        .width(Size::fill())
}

fn card_note(text: impl Into<String>, p: Palette, lang: Lang) -> Label {
    label()
        .text(bidi_ui_text(&text.into(), lang))
        .font_family(ui_font(lang))
        .font_size(12.)
        .line_height(18.0 / 12.0)
        .color(p.muted)
        .text_align(align_for(lang))
        .width(Size::fill())
}

fn settings_input(
    state: State<String>,
    placeholder: &'static str,
    p: Palette,
    lang: Lang,
) -> Input {
    Input::new(state)
        .placeholder(placeholder)
        .flat()
        .width(Size::fill())
        .height(Size::px(32.))
        .background(p.surface)
        .focus_background(p.surface)
        .border_fill(p.border)
        .focus_border_fill(p.signal)
        .color(p.text)
        .placeholder_color(p.muted)
        .corner_radius(8.)
        .padding(Gaps::new(0., 10., 0., 10.))
        .text_align(align_for(lang))
}

fn field_label(text: &str, p: Palette, lang: Lang) -> Label {
    label()
        .text(text.to_owned())
        .font_size(11.)
        .line_height(16.0 / 11.0)
        .font_weight(FontWeight::MEDIUM)
        .color(p.muted)
        .text_align(align_for(lang))
        .width(Size::fill())
}

fn pill_button(
    text: impl Into<String>,
    selected: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let bg = if selected {
        alpha(p.surface_2, 255)
    } else {
        alpha(p.bg, 0)
    };
    let border = if selected { p.signal } else { p.border };
    let fg = if selected { p.signal } else { p.muted };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(p.surface_2)
        .border_fill(border)
        .corner_radius(8.)
        .height(Size::px(32.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            label()
                .text(text.into())
                .font_size(13.)
                .line_height(20.0 / 13.0)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .color(fg),
        )
}

fn segmented_track(p: Palette) -> Rect {
    rect()
        .horizontal()
        .spacing(6.)
        .padding(Gaps::new_all(0.))
        .background(alpha(p.bg, 0))
}

/// Segmented control whose option order is mirrored for RTL languages.
fn segmented_choice(rtl: bool, p: Palette, buttons: Vec<Button>) -> Rect {
    let mut track = segmented_track(p)
        .width(Size::fill())
        .content(Content::Flex)
        .main_align(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        });
    if rtl {
        for button in buttons.into_iter().rev() {
            track = track.child(button);
        }
    } else {
        for button in buttons {
            track = track.child(button);
        }
    }
    track
}

/// A row of buttons aligned to the trailing edge in reading order.
fn action_row(rtl: bool, spacing: f32, buttons: Vec<Button>) -> Rect {
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .main_align(if rtl {
            Alignment::Start
        } else {
            Alignment::End
        })
        .cross_align(Alignment::Center)
        .spacing(spacing);
    if rtl {
        for button in buttons.into_iter().rev() {
            row = row.child(button);
        }
    } else {
        for button in buttons {
            row = row.child(button);
        }
    }
    row
}

fn action_button(
    text: &str,
    primary: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    action_button_enabled(text, primary, true, p, on_press)
}

fn action_button_enabled(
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
        .padding(Gaps::new(0., 12., 0., 12.))
        .enabled(enabled)
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(13.)
                .line_height(20.0 / 13.0)
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
}

/// Filled chip used by the fixed four-column language grid so every cell in a
/// row has the same width instead of ragged intrinsic pills.
fn grid_pill_button(
    text: &str,
    selected: bool,
    lang: Lang,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let bg = if selected {
        alpha(p.signal, 24)
    } else {
        alpha(p.surface, 255)
    };
    let border = if selected { p.signal } else { p.border };
    let fg = if selected { p.signal } else { p.text };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(if selected {
            alpha(p.signal, 32)
        } else {
            alpha(p.surface_2, 255)
        })
        .border_fill(border)
        .corner_radius(8.)
        .height(Size::px(32.))
        .width(Size::fill())
        .padding(Gaps::new(0., 6., 0., 6.))
        .enabled(true)
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_family(ui_font(lang))
                .font_size(12.5)
                .line_height(18.0 / 12.5)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .color(fg)
                .text_align(TextAlign::Center)
                .width(Size::fill()),
        )
}

fn icon_text_button(
    svg: &'static [u8],
    text: &str,
    primary: bool,
    rtl: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg, border) = if primary {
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
        .padding(Gaps::new(0., 12., 0., 10.))
        .on_press(on_press)
        .child({
            let mut body = rect()
                .horizontal()
                .spacing(5.)
                .cross_align(Alignment::Center);
            let content = label()
                .text(text.to_owned())
                .font_size(13.)
                .line_height(20.0 / 13.0)
                .font_weight(FontWeight::MEDIUM)
                .color(fg);
            let icon = icons::icon(svg, 12., (fg.0, fg.1, fg.2));
            if rtl {
                body = body.child(content).child(icon);
            } else {
                body = body.child(icon).child(content);
            }
            body
        })
}

fn status_dot(ok: bool, p: Palette) -> Rect {
    rect()
        .width(Size::px(6.))
        .height(Size::px(6.))
        .corner_radius(3.)
        .background(if ok { p.text } else { p.signal })
}

fn permission_word_ok(ok: bool, lang: Lang) -> String {
    if ok {
        tr(lang, "Granted", "داده شده", "ممنوح", "已授权").to_owned()
    } else {
        tr(lang, "Not granted", "داده نشده", "غير ممنوح", "未授权").to_owned()
    }
}

// --- Keycaps ------------------------------------------------------------------

fn settings_keycap(text: &str, p: Palette, active: bool) -> Rect {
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

fn settings_keycaps(combo: &alterc_core::HotkeyConfig, p: Palette, active: bool) -> Rect {
    let mut row = rect()
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(5.);
    for part in hotkey::keycap_parts(combo) {
        row = row.child(settings_keycap(&part, p, active));
    }
    row
}

// --- General ------------------------------------------------------------------

fn corner_label(corner: MiniCorner, lang: Lang) -> &'static str {
    match corner {
        MiniCorner::TopLeft => tr(lang, "Top left", "بالا چپ", "أعلى اليسار", "左上"),
        MiniCorner::TopRight => tr(lang, "Top right", "بالا راست", "أعلى اليمين", "右上"),
        MiniCorner::BottomLeft => tr(lang, "Bottom left", "پایین چپ", "أسفل اليسار", "左下"),
        MiniCorner::BottomRight => tr(lang, "Bottom right", "پایین راست", "أسفل اليمين", "右下"),
    }
}

fn theme_label(theme: ThemeMode, lang: Lang) -> &'static str {
    match theme {
        ThemeMode::System => tr(lang, "System", "سیستم", "النظام", "跟随系统"),
        ThemeMode::Light => tr(lang, "Light", "روشن", "فاتح", "浅色"),
        ThemeMode::Dark => tr(lang, "Dark", "تیره", "داكن", "深色"),
    }
}

fn aligned_keycaps(combo: &alterc_core::HotkeyConfig, p: Palette, rtl: bool, active: bool) -> Rect {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .main_align(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
        .child(settings_keycaps(combo, p, active))
}

fn general_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let mut launch_msg = use_state(|| None::<(bool, String)>);
    let current_theme = config.theme;
    let launch_enabled = config.launch_at_login;
    let ui_language = config.language;
    let corner = config.mini.corner;
    let has_drag_pos = config.mini.position.is_some();
    let is_recording = SHORTCUT_CAPTURE.load(Ordering::SeqCst);
    let shortcut_msg = SHORTCUT_MSG.lock().unwrap().clone();

    let theme_buttons = ThemeMode::ALL
        .into_iter()
        .map(|theme| {
            let selected = theme == current_theme;
            pill_button(theme_label(theme, lang), selected, p, move |_| {
                config_store::update(move |cfg| cfg.theme = theme);
            })
        })
        .collect::<Vec<_>>();
    let language_buttons = UiLanguage::ALL
        .into_iter()
        .map(|choice| {
            let selected = choice == ui_language;
            pill_button(choice.label(), selected, p, move |_| {
                config_store::update(move |cfg| cfg.language = choice);
            })
        })
        .collect::<Vec<_>>();
    let corner_buttons = MiniCorner::ALL
        .into_iter()
        .map(|choice| {
            let selected = choice == corner;
            pill_button(corner_label(choice, lang), selected, p, move |_| {
                config_store::set_mini_corner(choice);
            })
        })
        .collect::<Vec<_>>();

    let appearance = setting_block(p, true)
        .child(card_title(
            tr(lang, "Appearance", "ظاهر", "المظهر", "外观"),
            p,
            lang,
        ))
        .child(segmented_choice(rtl, p, theme_buttons))
        .child(card_note(
            tr(
                lang,
                "System follows the macOS appearance when AlterC starts. Light and dark apply across open windows immediately.",
                "حالت سیستم هنگام شروع AlterC از ظاهر macOS پیروی می‌کند. روشن و تیره فوراً روی همهٔ پنجره‌ها اعمال می‌شود.",
                "يتبع النظام مظهر macOS عند بدء AlterC. يُطبَّق الفاتح والداكن فورًا على كل النوافذ.",
                "跟随系统会在 AlterC 启动时读取 macOS 外观。浅色和深色会立即应用到已打开的窗口。",
            ),
            p,
            lang,
        ));

    let language = setting_block(p, true)
        .child(card_title(
            tr(lang, "Language", "زبان", "اللغة", "语言"),
            p,
            lang,
        ))
        .child(segmented_choice(rtl, p, language_buttons))
        .child(card_note(
            tr(
                lang,
                "System follows the macOS language (English when unsupported) and composer prompts rotate only in that resolved language. Picking a language locks the interface and its prompts to that language.",
                "حالت سیستم از زبان macOS پیروی می‌کند (اگر پشتیبانی نشود انگلیسی) و پیام‌های ورودی فقط به همان زبان می‌چرخند. با انتخاب یک زبان، رابط و پیام‌ها به همان زبان قفل می‌شوند.",
                "يتبع النظام لغة macOS (الإنجليزية إن لم تكن مدعومة) وتتبدّل عبارات الإدخال بتلك اللغة فقط. اختيار لغة يثبّت الواجهة وعبارات الإدخال عليها.",
                "“跟随系统”使用 macOS 语言（不支持时用英语），输入框提示只在该语言内轮换。选定语言后，界面与提示都会固定在该语言。",
            ),
            p,
            lang,
        ));

    let corner_block = setting_block(p, true)
        .child(card_title(
            tr(
                lang,
                "Mini mode corner",
                "گوشهٔ حالت کوچک",
                "زاوية الوضع المصغّر",
                "迷你模式角落",
            ),
            p,
            lang,
        ))
        .child(segmented_choice(rtl, p, corner_buttons))
        .child(card_note(
            tr(
                lang,
                "When a prompt starts running, the panel shrinks into a small draggable puck in this corner. Drag it anywhere; the dragged position is remembered. Changing the corner here resets that saved position.",
                "وقتی درخواستی اجرا می‌شود پنل به یک قرص کوچک قابل‌کشیدن در این گوشه تبدیل می‌شود. هر جا بکشیش همان‌جا می‌ماند و موقعیت ذخیره می‌شود. تغییر گوشه از اینجا موقعیت ذخیره‌شده را پاک می‌کند.",
                "عند بدء تنفيذ طلب يتحوّل اللوح إلى قرص صغير قابل للسحب في هذه الزاوية. اسحبه حيث تشاء ويُحفظ الموضع. تغيير الزاوية هنا يعيد ضبط الموضع المحفوظ.",
                "任务开始执行时，面板会缩成这个角落里的可拖动小胶囊，拖到别处后位置会被记住。在这里改选角落会清除已保存的拖动位置。",
            ),
            p,
            lang,
        ))
        .maybe(has_drag_pos, |el| {
            el.child(
                label()
                    .text(bidi_ui_text(
                        tr(
                            lang,
                            "Using your dragged position instead of the corner preset.",
                            "در حال استفاده از موقعیت کشیده‌شدهٔ تو به‌جای گوشهٔ پیش‌فرض.",
                            "يُستخدم الموضع الذي سحبته بدلًا من الزاوية المحددة.",
                            "当前使用你拖动保存的位置，而不是角落预设。",
                        ),
                        lang,
                    ))
                    .font_family(ui_font(lang))
                    .font_size(11.5)
                    .color(p.signal)
                    .text_align(align)
                    .width(Size::fill()),
            )
        });

    let launch_content = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(3.)
        .child(card_title(
            tr(
                lang,
                "Launch at login",
                "اجرا در شروع ورود",
                "التشغيل عند تسجيل الدخول",
                "登录时启动",
            ),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "Starts AlterC when you sign in (~/Library/LaunchAgents/xyz.altermode.alterc.plist).",
                "AlterC را هنگام ورود به حسابت اجرا می‌کند (~/Library/LaunchAgents/xyz.altermode.alterc.plist).",
                "يشغّل AlterC عند تسجيل الدخول (~/Library/LaunchAgents/xyz.altermode.alterc.plist).",
                "登录时自动启动 AlterC（~/Library/LaunchAgents/xyz.altermode.alterc.plist）。",
            ),
            p,
            lang,
        ))
        .into_element();
    let launch_block = setting_block(p, true)
        .child(split_row(
            rtl,
            12.,
            launch_content,
            pill_button(
                if launch_enabled {
                    tr(lang, "On", "روشن", "مفعّل", "开")
                } else {
                    tr(lang, "Off", "خاموش", "متوقف", "关")
                },
                launch_enabled,
                p,
                move |_| {
                    let enable = !launch_enabled;
                    match config_store::apply_launch_at_login(enable) {
                        Ok(()) => {
                            config_store::update(move |cfg| cfg.launch_at_login = enable);
                            launch_msg.set(Some((
                                true,
                                tr(lang, "Saved.", "ذخیره شد.", "تم الحفظ.", "已保存。").to_owned(),
                            )));
                        }
                        Err(err) => launch_msg.set(Some((false, err))),
                    }
                },
            )
            .into_element(),
        ))
        .maybe(launch_msg.read().is_some(), |el| {
            let msg = launch_msg.read().clone().unwrap_or((true, String::new()));
            el.child(
                label()
                    .text(bidi_ui_text(&msg.1, lang))
                    .font_family(ui_font(lang))
                    .font_size(12.)
                    .color(if msg.0 { p.text } else { p.signal })
                    .text_align(align)
                    .width(Size::fill()),
            )
        });

    let mut shortcut_content = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(4.)
        .child(card_title(
            crate::catalog::t("general.shortcut", lang),
            p,
            lang,
        ));
    if is_recording {
        shortcut_content = shortcut_content
            .child(
                label()
                    .text(crate::catalog::t("general.recording_shortcut", lang))
                    .font_family(ui_font(lang))
                    .font_size(13.)
                    .line_height(20.0 / 13.0)
                    .font_weight(FontWeight::MEDIUM)
                    .color(p.signal)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(bidi_ui_text(
                        crate::catalog::t("onboarding.recording_hint", lang),
                        lang,
                    ))
                    .font_family(ui_font(lang))
                    .font_size(11.5)
                    .line_height(17.0 / 11.5)
                    .color(p.muted)
                    .text_align(align)
                    .width(Size::fill()),
            );
    } else if let Some(msg) = shortcut_msg.or_else(|| {
        if config.hotkey.is_set() {
            hotkey::hotkey_error().map(|err| {
                format!(
                    "{} {err}",
                    crate::i18n::tr(
                        lang,
                        "Shortcut unavailable:",
                        "شورتکات در دسترس نیست:",
                        "الاختصار غير متاح:",
                        "快捷键不可用：",
                    )
                )
            })
        } else {
            None
        }
    }) {
        shortcut_content = shortcut_content.child(
            label()
                .text(bidi_ui_text(&msg, lang))
                .font_family(ui_font(lang))
                .font_size(12.5)
                .line_height(19.0 / 12.5)
                .font_weight(FontWeight::MEDIUM)
                .color(p.signal)
                .text_align(align)
                .width(Size::fill()),
        );
    } else if config.hotkey.is_set() {
        shortcut_content = shortcut_content
            .child(aligned_keycaps(&config.hotkey, p, rtl, true))
            .child(card_note(
                crate::catalog::t("general.shortcut_help", lang),
                p,
                lang,
            ));
    } else {
        shortcut_content = shortcut_content
            .child(card_note(
                if config.onboarding.shortcut_skipped {
                    crate::catalog::t("onboarding.shortcut_skipped", lang)
                } else {
                    crate::catalog::t("general.shortcut_not_set", lang)
                },
                p,
                lang,
            ))
            .child(card_note(
                crate::catalog::t("general.shortcut_help", lang),
                p,
                lang,
            ));
    }
    let shortcut_actions = button_group(
        rtl,
        8.,
        vec![
            action_button(
                if is_recording {
                    crate::catalog::t("action.cancel", lang)
                } else {
                    crate::catalog::t("general.record_shortcut", lang)
                },
                true,
                p,
                move |_| {
                    SHORTCUT_CAPTURE.store(!is_recording, Ordering::SeqCst);
                    *SHORTCUT_MSG.lock().unwrap() = None;
                    config_store::update(|_| {});
                },
            ),
            action_button(
                crate::catalog::t("general.clear_shortcut", lang),
                false,
                p,
                move |_| {
                    SHORTCUT_CAPTURE.store(false, Ordering::SeqCst);
                    *SHORTCUT_MSG.lock().unwrap() = None;
                    config_store::update(|cfg| {
                        cfg.hotkey.enabled = false;
                        cfg.onboarding.shortcut_skipped = true;
                    });
                },
            ),
        ],
    );
    let shortcut_block = setting_block(p, true).child(split_row(
        rtl,
        12.,
        shortcut_content.into_element(),
        shortcut_actions.into_element(),
    ));

    let welcome_content = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(3.)
        .child(card_title(
            crate::catalog::t("general.run_welcome", lang),
            p,
            lang,
        ))
        .child(card_note(
            crate::catalog::t("general.run_welcome_note", lang),
            p,
            lang,
        ))
        .into_element();
    let welcome_block = setting_block(p, true).child(split_row(
        rtl,
        12.,
        welcome_content,
        action_button(
            crate::catalog::t("general.run_welcome", lang),
            false,
            p,
            |_| {
                let settings_window = Platform::window_id();
                let _ = onboarding::open_onboarding_again(settings_window);
            },
        )
        .into_element(),
    ));

    let composer_block = setting_block(p, false)
        .child(card_title(
            tr(lang, "Composer", "ورودی متن", "مربع الإدخال", "输入框"),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "The empty composer starts as one compact line and grows line by line into a text area (up to seven visible lines). Enter sends, Shift+Enter adds a line. Persian/Arabic text aligns and orders right-to-left automatically; prompts rotate every few seconds without animation.",
                "ورودی خالی یک خط کوتاه است و با تایپ خط‌به‌خط به textarea تبدیل می‌شود (حداکثر هفت خط دیده می‌شود). Enter می‌فرستد و Shift+Enter خط جدید می‌زند. متن فارسی/عربی خودکار راست‌چین و راست‌به‌چپ می‌شود و پیام‌های ورودی هر چند ثانیه بدون انیمیشن عوض می‌شوند.",
                "يبدأ الإدخال الفارغ سطرًا واحدًا قصيرًا ثم يكبر سطرًا بسطر إلى منطقة نص (حتى سبعة أسطر ظاهرة). Enter يرسل و Shift+Enter يضيف سطرًا. النص الفارسي/العربي يُحاذى ويُرتَّب من اليمين لليسار تلقائيًا، وتتبدّل العبارات الإرشادية كل بضع ثوانٍ دون حركة.",
                "空输入框默认只占一行，输入时逐行变高成为多行文本域（最多显示七行）。Enter 发送，Shift+Enter 换行。波斯语/阿拉伯语会自动右对齐并按从右到左排版；占位提示每隔几秒切换，不做动画。",
            ),
            p,
            lang,
        ));

    rect()
        .spacing(0.)
        .child(section_header(
            tr(lang, "General", "عمومی", "عام", "通用"),
            tr(
                lang,
                "Appearance, language, and how AlterC behaves while it works.",
                "ظاهر، زبان و رفتار AlterC هنگام کار.",
                "المظهر واللغة وسلوك AlterC أثناء العمل.",
                "外观、语言，以及 AlterC 工作时的行为。",
            ),
            p,
            lang,
        ))
        .child(appearance)
        .child(language)
        .child(corner_block)
        .child(launch_block)
        .child(shortcut_block)
        .child(welcome_block)
        .child(composer_block)
}

// --- Providers ----------------------------------------------------------------

fn providers_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let align = align_for(lang);
    let active_line = match config.planner_target() {
        Some(target) if target.provider.local => format!(
            "{} · {} · {}",
            tr(
                lang,
                "Active planner",
                "پلنر فعال",
                "المخطط النشط",
                "当前规划模型"
            ),
            target.provider.label,
            target.model
        ),
        Some(target) => format!(
            "{} · {} · {}",
            tr(
                lang,
                "Active planner",
                "پلنر فعال",
                "المخطط النشط",
                "当前规划模型"
            ),
            target.provider.label,
            target
                .key
                .as_ref()
                .map(|k| k.title.clone())
                .unwrap_or_default()
        ),
        None => tr(
            lang,
            "No active planner yet. Enable Ollama below and pick a local model, or add a cloud key.",
            "هنوز پلنر فعالی نداری. Ollama را پایین فعال کن و یک مدل محلی انتخاب کن، یا کلید ابری اضافه کن.",
            "لا يوجد مخطط نشط بعد. فعّل Ollama أدناه واختر نموذجًا محليًا، أو أضف مفتاحًا سحابيًا.",
            "还没有主力模型。在下面启用 Ollama 并选择本地模型，或添加云端密钥。",
        )
        .to_owned(),
    };
    let mut info = rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Models", "مدل‌ها", "النماذج", "模型"),
            tr(
                lang,
                "Cloud providers need an API key: press Add, paste one key, and choose it with Use. Ollama is optional and stays off until you enable it.",
                "ارائه‌دهنده‌های ابری کلید API می‌خواهند: افزودن را بزن، کلید را وارد کن و با استفاده انتخابش کن. Ollama اختیاری است و تا فعالش نکنی خاموش می‌ماند.",
                "تحتاج المزوّدات السحابية مفتاح API: اضغط إضافة وألصق المفتاح ثم اختره بـ استخدام. Ollama اختياري ويظل متوقفًا حتى تفعّله.",
                "云端提供方需要 API 密钥：点“添加”，粘贴密钥后用“使用”选中。Ollama 是可选项，未启用前保持关闭。",
            ),
            p,
            lang,
        ))
        .child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(10., 14., 10., 14.))
                .background(p.surface_2)
                .corner_radius(squircle(10., 0.3))
                .child(
                    label()
                        .text(active_line)
                        .font_size(12.5)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                ),
        );
    if config.ollama_enabled {
        info = info.child(
            OllamaCard {
                config: config.clone(),
                p,
                lang,
            }
            .into_element(),
        );
    } else {
        info = info.child(OllamaOffCard { p, lang }.into_element());
    }
    for provider in &config.providers {
        if provider.id == "ollama" {
            continue;
        }
        let active_key_id = if provider.id == config.active_provider {
            config.selected_key_id(provider)
        } else {
            None
        };
        info = info.child(
            ProviderCard {
                provider: provider.clone(),
                active_provider: provider.id == config.active_provider,
                active_key_id,
                p,
                lang,
            }
            .into_element(),
        );
    }
    info
}

/// Opt-in card shown while Ollama is off. It never probes the local server and
/// does not show an address or port until the user turns Ollama on.
#[derive(PartialEq)]
struct OllamaOffCard {
    p: Palette,
    lang: Lang,
}

impl Component for OllamaOffCard {
    fn render(&self) -> impl IntoElement {
        let p = self.p;
        let lang = self.lang;
        let rtl = is_rtl(lang);
        let align = align_for(lang);
        let content = rect()
            .spacing(4.)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(7.)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .text("Ollama (local)")
                            .font_size(13.5)
                            .font_weight(FontWeight::BOLD)
                            .color(p.text)
                            .text_align(align)
                            .width(Size::flex(1.)),
                    )
                    .child(
                        label()
                            .text(tr(lang, "OFF", "خاموش", "متوقف", "关").to_ascii_uppercase())
                            .font_family("Menlo")
                            .font_size(9.)
                            .color(p.faint),
                    ),
            )
            .child(card_note(
                tr(
                    lang,
                    "Optional. Off by default: AlterC does not contact any local Ollama server, and its address and port stay hidden. Turn it on to see the server URL and your installed local models.",
                    "اختیاری. پیش‌فرض خاموش است: AlterC به هیچ سرور محلی Ollama متصل نمی‌شود و آدرس و پورت آن نمایش داده نمی‌شود. برای دیدن آدرس سرور و مدل‌های محلی نصب‌شده روشنش کن.",
                    "اختياري. متوقف افتراضيًا: لا يتصل AlterC بأي خادم Ollama محلي ولا يظهر عنوانه ومنفذه. فعّله لرؤية رابط الخادم ونماذجك المحلية المثبّتة.",
                    "可选，默认关闭：AlterC 不会连接本机 Ollama 服务，也不会显示地址和端口。启用后可查看服务地址和本地已安装模型。",
                ),
                p,
                lang,
            ))
            .into_element();
        let action = pill_button(
            tr(lang, "Enable", "فعال‌سازی", "تفعيل", "启用"),
            false,
            p,
            move |_| {
                config_store::update(|cfg| cfg.ollama_enabled = true);
            },
        )
        .into_element();
        setting_block(p, true).child(split_row(rtl, 12., content, action))
    }
}

/// Ollama is the one local-LLM path: only mounted after the user enables it,
/// so the server URL and models are never fetched or shown by default.
#[derive(PartialEq)]
struct OllamaCard {
    config: AppConfig,
    p: Palette,
    lang: Lang,
}

impl Component for OllamaCard {
    fn render(&self) -> impl IntoElement {
        let p = self.p;
        let lang = self.lang;
        let rtl = is_rtl(lang);
        let align = align_for(lang);
        let provider = self.config.provider("ollama").cloned().unwrap_or_else(|| {
            alterc_core::default_providers()
                .into_iter()
                .find(|x| x.id == "ollama")
                .expect("ollama preset")
        });
        let initial_url = provider.base_url.clone();
        let active = self.config.active_provider == "ollama";
        let active_model = provider.model.clone();
        let server_url = use_state(|| initial_url.clone());
        let result = use_state(|| None::<Result<Vec<String>, String>>);
        let mut loading = use_state(|| true);
        let mut result_for_hook = result;
        let mut loading_for_hook = loading;
        let url_for_hook = initial_url.clone();
        use_hook(move || {
            spawn(async move {
                let res = alterc_llm::ollama_models(&url_for_hook).await;
                result_for_hook.set(Some(res));
                loading_for_hook.set(false);
            });
        });

        let refresh_status = loading;
        let refresh_result = result;
        let refresh_url = server_url;
        let reload = move || {
            let url = refresh_url.read().clone();
            loading.set(true);
            let mut res_state = refresh_result;
            let mut load_state = refresh_status;
            spawn_in_window(async move {
                let res = alterc_llm::ollama_models(&url).await;
                res_state.set(Some(res));
                load_state.set(false);
            });
        };
        let mut reload_for_button = reload;
        let mut reload_for_save = reload;
        let save_url_state = server_url;
        let url_for_list = server_url;

        let content = rect()
            .spacing(3.)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(7.)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .text("Ollama (local)")
                            .font_size(13.5)
                            .font_weight(FontWeight::BOLD)
                            .color(p.text)
                            .text_align(align)
                            .width(Size::flex(1.)),
                    )
                    .maybe(active, |el| {
                        el.child(
                            label()
                                .text(
                                    tr(lang, "ACTIVE", "فعال", "نشط", "当前")
                                        .to_ascii_uppercase(),
                                )
                                .font_family("Menlo")
                                .font_size(9.)
                                .color(p.signal),
                        )
                    }),
            )
            .child(card_note(
                tr(
                    lang,
                    "Local text models through Ollama. No API key; models stay on this Mac. Only Ollama exposes a server address in Settings.",
                    "مدل‌های متنی محلی از طریق Ollama. بدون کلید API؛ مدل‌ها روی همین مک می‌مانند. فقط Ollama در تنظیمات آدرس سرور دارد.",
                    "نماذج نصية محلية عبر Ollama. بلا مفتاح API؛ تبقى النماذج على هذا الـ Mac. Ollama وحده يعرض عنوان خادم في الإعدادات.",
                    "通过 Ollama 使用本地文本模型，不需要 API 密钥，模型只在这台 Mac 上。只有 Ollama 会在设置里显示服务地址。",
                ),
                p,
                lang,
            ))
            .into_element();
        let actions = rect()
            .horizontal()
            .spacing(6.)
            .cross_align(Alignment::Center)
            .child(pill_button(
                tr(lang, "On", "روشن", "مفعّل", "开"),
                true,
                p,
                move |_| {
                    config_store::update(|cfg| {
                        cfg.ollama_enabled = false;
                        if cfg.active_provider == "ollama" {
                            cfg.active_provider.clear();
                            cfg.active_key.clear();
                        }
                    });
                },
            ))
            .child(action_button(
                tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                false,
                p,
                move |_| {
                    if !active {
                        // `active` here means the planner is active; refresh
                        // runs whenever the card is mounted.
                    }
                    reload_for_button();
                },
            ))
            .into_element();
        let mut card_el = rect()
            .width(Size::fill())
            .background(alpha(p.surface, 0))
            .border(
                Border::new()
                    .fill(p.border)
                    .width(BorderWidth {
                        top: 0.,
                        right: 0.,
                        bottom: 1.,
                        left: 0.,
                    })
                    .alignment(BorderAlignment::Inner),
            )
            .padding(Gaps::new(12., 0., 12., 0.))
            .spacing(9.)
            .child(split_row(rtl, 10., content, actions));

        let url_input = settings_input(server_url, "http://127.0.0.1:11434/v1", p, lang)
            .text_align(TextAlign::Left);
        card_el = card_el.child(
            rect()
                .width(Size::fill())
                .spacing(6.)
                .child(field_label(
                    tr(
                        lang,
                        "Server URL (local)",
                        "آدرس سرور (محلی)",
                        "رابط الخادم (محلي)",
                        "服务地址（本地）",
                    ),
                    p,
                    lang,
                ))
                .child(split_row(
                    rtl,
                    8.,
                    rect().width(Size::fill()).child(url_input).into_element(),
                    action_button(
                        tr(lang, "Save", "ذخیره", "حفظ", "保存"),
                        false,
                        p,
                        move |_| {
                            let mut value = save_url_state
                                .read()
                                .trim()
                                .trim_end_matches('/')
                                .to_owned();
                            if !value.starts_with("http://") && !value.starts_with("https://") {
                                value = format!("http://{value}");
                            }
                            if !value.ends_with("/v1") {
                                value.push_str("/v1");
                            }
                            config_store::update(move |cfg| {
                                if let Some(pr) = cfg.provider_mut("ollama") {
                                    pr.base_url = value.clone();
                                    pr.local = true;
                                } else {
                                    cfg.providers.push(ProviderConfig {
                                        id: "ollama".to_owned(),
                                        label: "Ollama (local)".to_owned(),
                                        protocol: alterc_core::Protocol::OpenAi,
                                        base_url: value.clone(),
                                        model: "llama3.2".to_owned(),
                                        keys: Vec::new(),
                                        local: true,
                                        vision: false,
                                        tuning: alterc_core::ProviderTuning::default(),
                                    });
                                }
                            });
                            reload_for_save();
                        },
                    )
                    .into_element(),
                )),
        );

        let value = result.read().clone();
        let body = if *loading.read() {
            label()
                .text(tr(
                    lang,
                    "Checking Ollama…",
                    "در حال بررسی Ollama…",
                    "جارٍ فحص Ollama…",
                    "正在检测 Ollama…",
                ))
                .font_family(ui_font(lang))
                .font_size(12.)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill())
                .into_element()
        } else {
            match value {
                Some(Ok(models)) if models.is_empty() => label()
                    .text(tr(
                        lang,
                        "Ollama is running but has no models. In Terminal run:  ollama pull llama3.2",
                        "Ollama اجراست ولی مدلی ندارد. در ترمینال اجرا کن:  ollama pull llama3.2",
                        "Ollama يعمل لكن لا نماذج لديه. نفّذ في الطرفية:  ollama pull llama3.2",
                        "Ollama 正在运行但还没有模型。在终端运行：ollama pull llama3.2",
                    ))
                    .font_family(ui_font(lang))
                    .font_size(12.)
                    .color(p.muted)
                    .text_align(align)
                    .width(Size::fill())
                    .into_element(),
                Some(Ok(models)) => {
                    let url_value = url_for_list.read().clone();
                    let mut list = rect().width(Size::fill()).spacing(4.);
                    for name in models {
                        let is_active = active && active_model == name;
                        let model_name = name.clone();
                        let model_url = url_value.clone();
                        let name_label = label()
                            .text(name.clone())
                            .font_family("Menlo")
                            .font_size(11.5)
                            .color(p.text)
                            .text_align(TextAlign::Left)
                            .width(Size::fill())
                            .into_element();
                        let action = if is_active {
                            label()
                                .text(
                                    tr(lang, "ACTIVE", "فعال", "نشط", "当前")
                                        .to_ascii_uppercase(),
                                )
                                .font_family("Menlo")
                                .font_size(9.)
                                .color(p.signal)
                                .into_element()
                        } else {
                            action_button(
                                tr(lang, "Use", "استفاده", "استخدام", "使用"),
                                true,
                                p,
                                move |_| {
                                    let model = model_name.clone();
                                    let base_url = model_url.clone();
                                    config_store::update(move |cfg| {
                                        if let Some(pr) = cfg.provider_mut("ollama") {
                                            pr.base_url = base_url.clone();
                                            pr.model = model.clone();
                                            pr.local = true;
                                        } else {
                                            cfg.providers.push(ProviderConfig {
                                                id: "ollama".to_owned(),
                                                label: "Ollama (local)".to_owned(),
                                                protocol: alterc_core::Protocol::OpenAi,
                                                base_url: base_url.clone(),
                                                model: model.clone(),
                                                keys: Vec::new(),
                                                local: true,
                                                vision: false,
                                                tuning: alterc_core::ProviderTuning::default(),
                                            });
                                        }
                                        cfg.active_provider = "ollama".to_owned();
                                        cfg.active_key = String::new();
                                    });
                                },
                            )
                            .into_element()
                        };
                        let row = split_row(rtl, 8., name_label, action)
                            .background(if is_active { p.signal_soft } else { p.surface_2 })
                            .corner_radius(squircle(8., 0.25))
                            .padding(Gaps::new(8., 10., 8., 10.));
                        list = list.child(row);
                    }
                    list.into_element()
                }
                Some(Err(_err)) => rect()
                    .width(Size::fill())
                    .spacing(6.)
                    .child(
                        label()
                            .text(tr(
                                lang,
                                "Ollama was not found on this Mac. Install it from ollama.com, run `ollama serve`, then press Refresh. If your server uses another address, edit Server URL above.",
                                "Ollama روی این مک پیدا نشد. از ollama.com نصبش کن، «ollama serve» را اجرا کن و بعد Refresh را بزن. اگر سرور آدرس دیگری دارد همان Server URL بالا را عوض کن.",
                                "لم يتم العثور على Ollama على هذا الـ Mac. ثبّته من ollama.com وشغّل `ollama serve` ثم اضغط تحديث. إن كان الخادم بعنوان آخر فعدّل Server URL أعلاه.",
                                "这台 Mac 上没有检测到 Ollama。请从 ollama.com 安装，运行 `ollama serve` 后点刷新；如果服务在其他地址，修改上面的 Server URL。",
                            ))
                            .font_family(ui_font(lang))
                            .font_size(12.)
                            .color(p.muted)
                            .text_align(align)
                            .width(Size::fill()),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .spacing(8.)
                            .child(action_button(
                                "ollama.com",
                                false,
                                p,
                                move |_| {
                                    let _ = sidecars::open_url("https://ollama.com/download");
                                },
                            ))
                            .child(action_button(
                                tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                                false,
                                p,
                                move |_| reload_for_button(),
                            )),
                    )
                    .into_element(),
                None => rect().width(Size::fill()).into_element(),
            }
        };
        card_el = card_el.child(body).child(card_note(
            tr(
                lang,
                "Use the default http://127.0.0.1:11434/v1 unless your Ollama runs elsewhere. Chat never needs a cloud key here.",
                "همان http://127.0.0.1:11434/v1 پیش‌فرض را نگه دار، مگر اینکه Ollama جای دیگری اجرا شود. چت اینجا به کلید ابری نیاز ندارد.",
                "استخدم http://127.0.0.1:11434/v1 الافتراضي إلا إذا كان Ollama يعمل في مكان آخر. الدردشة هنا لا تحتاج مفتاحًا سحابيًا.",
                "除非 Ollama 在别处运行，否则保持默认 http://127.0.0.1:11434/v1。这里的聊天不需要云端密钥。",
            ),
            p,
            lang,
        ));
        card_el
    }
}

#[derive(PartialEq)]
struct ProviderCard {
    provider: ProviderConfig,
    active_provider: bool,
    active_key_id: Option<String>,
    p: Palette,
    lang: Lang,
}

impl Component for ProviderCard {
    fn render(&self) -> impl IntoElement {
        let p = self.p;
        let lang = self.lang;
        let rtl = is_rtl(lang);
        let align = align_for(lang);
        let provider = self.provider.clone();
        let target = provider.clone();
        let has_keys = !provider.keys.is_empty();

        let name_label = label()
            .text(provider.label.clone())
            .font_family(ui_font(lang))
            .font_size(14.)
            .line_height(20.0 / 14.)
            .font_weight(FontWeight::SEMI_BOLD)
            .color(p.text)
            .max_lines(1)
            .into_element();
        let protocol_label = label()
            .text(provider.protocol.label())
            .font_family("Menlo")
            .font_size(9.5)
            .line_height(15.0 / 9.5)
            .color(p.faint)
            .into_element();
        let planner_badge = rect()
            .padding(Gaps::new(2., 6., 2., 6.))
            .background(alpha(p.signal, 16))
            .corner_radius(5.)
            .child(
                label()
                    .text(tr(lang, "PLANNER", "پلنر", "المخطط", "主力").to_ascii_uppercase())
                    .font_family("Menlo")
                    .font_size(9.)
                    .line_height(13.0 / 9.)
                    .color(p.signal),
            )
            .into_element();
        let active_key = self.active_provider && self.active_key_id.is_some();
        let mut header = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .main_align(if rtl {
                Alignment::End
            } else {
                Alignment::Start
            })
            .cross_align(Alignment::Center)
            .spacing(8.);
        if rtl {
            if active_key {
                header = header.child(planner_badge);
            }
            header = header.child(protocol_label).child(name_label);
        } else {
            header = header.child(name_label).child(protocol_label);
            if active_key {
                header = header.child(planner_badge);
            }
        }
        let content = rect()
            .width(Size::fill())
            .min_width(Size::px(0.))
            .spacing(4.)
            .child(header)
            .into_element();
        let add = icon_text_button(
            icons::PLUS,
            tr(lang, "Add", "افزودن", "إضافة", "添加"),
            false,
            rtl,
            p,
            move |_| open_add_key_window(target.clone()),
        )
        .into_element();

        let mut block = setting_block(p, true).child(split_row(rtl, 12., content, add));
        if has_keys {
            let mut keys = rect().width(Size::fill()).vertical().spacing(8.);
            for key in &provider.keys {
                let active =
                    self.active_provider && self.active_key_id.as_deref() == Some(key.id.as_str());
                keys = keys.child(
                    rect().key(key.id.clone()).width(Size::fill()).child(
                        ProviderKeyRow {
                            provider_id: provider.id.clone(),
                            protocol: provider.protocol,
                            key: key.clone(),
                            active,
                            p,
                            lang,
                        }
                        .into_element(),
                    ),
                );
            }
            block = block.child(keys);
        } else {
            block = block.child(
                label()
                    .text(bidi_ui_text(
                        tr(
                            lang,
                            "No keys yet. Press Add to save the first API key for this provider.",
                            "هنوز کلیدی نیست. افزودن را بزن تا اولین کلید API این ارائه‌دهنده ذخیره شود.",
                            "لا مفاتيح بعد. اضغط إضافة لحفظ أول مفتاح API لهذا المزوّد.",
                            "还没有密钥。点“添加”保存这个提供方的第一个 API 密钥。",
                        ),
                        lang,
                    ))
                    .font_family(ui_font(lang))
                    .font_size(12.)
                    .line_height(18.0 / 12.)
                    .color(p.faint)
                    .text_align(align)
                    .width(Size::fill()),
            );
        }
        block
    }
}

#[derive(PartialEq)]
struct ProviderKeyRow {
    provider_id: String,
    protocol: alterc_core::Protocol,
    key: ProviderKey,
    active: bool,
    p: Palette,
    lang: Lang,
}

impl Component for ProviderKeyRow {
    fn render(&self) -> impl IntoElement {
        let p = self.p;
        let lang = self.lang;
        let rtl = is_rtl(lang);
        let align = align_for(lang);
        let key = self.key.clone();
        let provider_id = self.provider_id.clone();
        let protocol = self.protocol;
        let mut status = use_state(|| None::<(bool, String)>);

        let account_remove = config_store::keychain_account(&self.provider_id, &key.id);
        let remove_id = key.id.clone();

        let use_key = key.id.clone();
        let use_provider = provider_id.clone();

        let test_provider_id = provider_id.clone();
        let test_account = config_store::keychain_account(&self.provider_id, &key.id);
        let test_base = key.base_url.clone();
        let test_model = key.model.clone();
        let mut status_for_test = status;
        let mut status_for_use = status;

        let icon = rect()
            .width(Size::px(30.))
            .height(Size::px(30.))
            .corner_radius(8.)
            .background(if self.active {
                alpha(p.signal, 16)
            } else {
                alpha(p.bg, 255)
            })
            .center()
            .child(icons::icon(
                icons::KEY,
                14.,
                if self.active { p.signal } else { p.muted },
            ))
            .into_element();

        let title = label()
            .text(key.title.clone())
            .font_family(ui_font(lang))
            .font_size(13.)
            .line_height(19.0 / 13.)
            .font_weight(FontWeight::SEMI_BOLD)
            .color(p.text)
            .max_lines(1)
            .into_element();
        let active_badge = label()
            .text(tr(lang, "ACTIVE", "فعال", "نشط", "当前").to_ascii_uppercase())
            .font_family("Menlo")
            .font_size(9.)
            .line_height(13.0 / 9.)
            .color(p.signal)
            .into_element();
        let mut title_row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .main_align(if rtl {
                Alignment::End
            } else {
                Alignment::Start
            })
            .cross_align(Alignment::Center)
            .spacing(7.);
        if rtl {
            if self.active {
                title_row = title_row.child(active_badge);
            }
            title_row = title_row.child(title);
        } else {
            title_row = title_row.child(title);
            if self.active {
                title_row = title_row.child(active_badge);
            }
        }

        let meta = isolate_ltr(&format!(
            "{}  ·  {}",
            key.masked_label(),
            sidecars::truncate(&key.model, 24)
        ));
        let url = isolate_ltr(&sidecars::truncate(&key.base_url, 44));
        let info = rect()
            .width(Size::flex(1.))
            .min_width(Size::px(0.))
            .spacing(2.)
            .child(title_row)
            .child(
                label()
                    .text(meta)
                    .font_family("Menlo")
                    .font_size(10.)
                    .line_height(15.0 / 10.)
                    .color(p.muted)
                    .text_align(align)
                    .max_lines(1)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(url)
                    .font_family("Menlo")
                    .font_size(9.5)
                    .line_height(14.5 / 9.5)
                    .color(p.faint)
                    .text_align(align)
                    .max_lines(1)
                    .width(Size::fill()),
            )
            .into_element();

        let mut actions: Vec<Button> = Vec::new();
        if !self.active {
            actions.push(action_button(
                tr(lang, "Use", "استفاده", "استخدام", "使用"),
                true,
                p,
                move |_| {
                    let provider = use_provider.clone();
                    let key_id = use_key.clone();
                    status_for_use.set(None);
                    config_store::update(move |cfg| {
                        cfg.active_provider = provider.clone();
                        cfg.active_key = key_id.clone();
                    });
                },
            ));
        }
        actions.push(action_button(
            tr(lang, "Test", "تست", "اختبار", "测试"),
            false,
            p,
            move |_| {
                let provider_id = test_provider_id.clone();
                let key_account = test_account.clone();
                let base = test_base.clone();
                let model = test_model.clone();
                status_for_test.set(Some((
                    true,
                    tr(lang, "Testing…", "در حال تست…", "جارٍ الاختبار…", "测试中…").to_owned(),
                )));
                spawn_in_window(async move {
                    let secret = match config_store::keychain_get_account(&key_account) {
                        Ok(Some(secret)) => secret,
                        Ok(None) => {
                            status_for_test.set(Some((
                                false,
                                tr(
                                    lang,
                                    "No secret in Keychain for this key.",
                                    "کلیدی در Keychain برای این مورد نیست.",
                                    "لا يوجد سر في Keychain لهذا المفتاح.",
                                    "Keychain 里没有这个密钥。",
                                )
                                .to_owned(),
                            )));
                            return;
                        }
                        Err(err) => {
                            status_for_test.set(Some((false, format!("Keychain: {err}"))));
                            return;
                        }
                    };
                    let result =
                        alterc_llm::test_connection(protocol, &provider_id, &base, &secret, &model)
                            .await;
                    match result {
                        Ok(msg) => status_for_test.set(Some((true, msg))),
                        Err(err) => status_for_test.set(Some((false, err))),
                    }
                });
            },
        ));
        let remove_button = Button::new()
            .flat()
            .background(alpha(p.surface, 0))
            .hover_background(alpha(p.signal, 24))
            .border_fill(alpha(p.surface, 0))
            .corner_radius(8.)
            .width(Size::px(32.))
            .height(Size::px(32.))
            .padding(Gaps::new_all(0.))
            .a11y_alt(bidi_ui_text(
                tr(lang, "Remove key", "حذف کلید", "إزالة المفتاح", "移除密钥"),
                lang,
            ))
            .on_press(move |_| {
                let account = account_remove.clone();
                let key_id = remove_id.clone();
                match config_store::keychain_set_account(&account, "") {
                    Ok(()) => {
                        let provider_for_update = provider_id.clone();
                        let key_for_update = key_id.clone();
                        config_store::update(move |cfg| {
                            let removed_active = cfg.active_key == key_for_update;
                            let was_empty = cfg.active_key.is_empty();
                            let mut next_key = None;
                            if let Some(provider) = cfg.provider_mut(&provider_for_update) {
                                provider.keys.retain(|k| k.id != key_for_update);
                                next_key = provider.keys.first().map(|k| k.id.clone());
                            }
                            if removed_active || was_empty {
                                cfg.active_key = next_key.unwrap_or_default();
                            }
                        });
                    }
                    Err(err) => status.set(Some((false, err))),
                }
            })
            .child(
                rect()
                    .center()
                    .child(icons::icon(icons::TRASH, 14., p.muted)),
            )
            .into_element();
        let action_group = button_group(rtl, 6., actions)
            .child(rect().width(Size::px(2.)).height(Size::px(1.)))
            .child(remove_button)
            .into_element();

        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .padding(Gaps::new(11., 12., 11., 12.))
            .spacing(10.)
            .cross_align(Alignment::Center)
            .background(p.surface_2)
            .border(
                Border::new()
                    .fill(if self.active {
                        alpha(p.signal, 120)
                    } else {
                        alpha(p.border, 255)
                    })
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
            .corner_radius(10.);
        if rtl {
            row = row.child(action_group).child(info).child(icon);
        } else {
            row = row.child(icon).child(info).child(action_group);
        }

        let mut out = rect().width(Size::fill()).spacing(4.).child(row);
        if let Some((ok, message)) = status.read().clone() {
            out = out.child(
                label()
                    .text(bidi_ui_text(&message, lang))
                    .font_family(ui_font(lang))
                    .font_size(11.)
                    .line_height(17.0 / 11.)
                    .color(if ok { p.muted } else { p.signal })
                    .text_align(align)
                    .max_lines(3)
                    .text_overflow(TextOverflow::Ellipsis)
                    .width(Size::fill())
                    .padding(Gaps::new(0., 4., 2., 4.)),
            );
        }
        out
    }
}

#[derive(PartialEq)]
struct AddKeyApp {
    target: ProviderConfig,
}

impl Component for AddKeyApp {
    fn render(&self) -> impl IntoElement {
        add_key_app_view(self.target.clone())
    }
}

fn add_key_app(target: ProviderConfig) -> impl IntoElement {
    AddKeyApp { target }.into_element()
}

fn add_key_app_view(target: ProviderConfig) -> Rect {
    use_init_theme(light_theme);
    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = { rx.borrow().clone() };
    let p = palette(config.theme);
    let lang = resolve(config.language);
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let font = ui_font(lang);
    let provider_label = target.label.clone();
    let provider_id = target.id.clone();
    let protocol = target.protocol;
    let title = use_state(String::new);
    let key_input = use_state(String::new);
    let base_url = use_state(|| target.base_url.clone());
    let model = use_state(|| target.model.clone());
    let status = use_state(|| None::<(bool, String)>);
    let mut save_status = status;
    let save_title = title;
    let save_key = key_input;
    let save_base = base_url;
    let save_model = model;
    let window_id = Platform::window_id();
    let close_window_id = window_id;

    rect()
        .expanded()
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text)
        .padding(Gaps::new(24., 26., 22., 26.))
        .spacing(8.)
        .child(
            rect()
                .spacing(3.)
                .child(
                    label()
                        .text(format!(
                            "{} · {}",
                            tr(lang, "Add key", "افزودن کلید", "إضافة مفتاح", "添加密钥"),
                            provider_label
                        ))
                        .font_size(15.)
                        .line_height(22.0 / 15.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(format!(
                            "{} · {}",
                            protocol.label(),
                            tr(
                                lang,
                                "secret stored in macOS Keychain",
                                "کلید محرمانه در Keychain مک ذخیره می‌شود",
                                "يُحفظ السر في Keychain على macOS",
                                "密钥保存在 macOS Keychain",
                            )
                        ))
                        .font_family("Menlo")
                        .font_size(9.5)
                        .color(p.faint)
                        .text_align(align)
                        .width(Size::fill()),
                ),
        )
        .child(field_label(tr(lang, "Title", "عنوان", "العنوان", "标题"), p, lang))
        .child(settings_input(
            title,
            tr(
                lang,
                "e.g. Personal, Work, Backup",
                "مثلاً شخصی، کاری، بکاپ",
                "مثلًا شخصي، عمل، احتياطي",
                "例如：个人、工作、备用",
            ),
            p,
            lang,
        ))
        .child(field_label("API key", p, lang))
        .child(
            settings_input(
                key_input,
                tr(
                    lang,
                    "Paste the secret key",
                    "کلید را اینجا بچسبان",
                    "ألصق المفتاح السري",
                    "粘贴密钥",
                ),
                p,
                lang,
            )
            .mode(InputMode::new_password()),
        )
        .child(field_label("Base URL", p, lang))
        .child(settings_input(base_url, "https://…", p, lang).text_align(TextAlign::Left))
        .child(field_label(tr(lang, "Model", "مدل", "النموذج", "模型"), p, lang))
        .child(settings_input(model, "model id", p, lang).text_align(TextAlign::Left))
        .child(
            label()
                .text(tr(
                    lang,
                    "config.json keeps only the title, URL, model, and the last four characters as a hint. The secret itself goes to Keychain. The first key added to a provider with no planner becomes the active planner.",
                    "در config.json فقط عنوان، URL، مدل و چهار کاراکتر آخر به‌عنوان راهنما می‌ماند؛ خود کلید در Keychain است. اولین کلیدی که به ارائه‌دهنده‌ای بدون پلنر اضافه شود، پلنر فعال هم می‌شود.",
                    "يحفظ config.json العنوان والرابط والنموذج وآخر أربعة أحرف كتلميح فقط؛ السر في Keychain. أول مفتاح يضاف لمزوّد بلا مخطط يصبح المخطط النشط.",
                    "config.json 只保留标题、地址、模型和末四位提示，密钥本身存入 Keychain。如果该提供方还没有主力模型，第一个密钥会自动成为主力。",
                ))
                .font_family(font)
                .font_size(11.5)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        )
        .maybe(status.read().is_some(), |el| {
            let msg = status.read().clone().unwrap_or((true, String::new()));
            el.child(
                label()
                    .text(msg.1)
                    .font_family(font)
                    .font_size(11.5)
                    .color(p.signal)
                    .text_align(align)
                    .width(Size::fill()),
            )
        })
        .child(rect().width(Size::fill()).height(Size::px(6.)))
        .child(action_row(
            rtl,
            8.,
            vec![
                action_button(
                    tr(lang, "Cancel", "انصراف", "إلغاء", "取消"),
                    false,
                    p,
                    move |_| {
                        ADD_KEY_OPEN.store(false, Ordering::SeqCst);
                        Platform::get().close_window(close_window_id);
                    },
                ),
                action_button(
                    tr(lang, "Save", "ذخیره", "حفظ", "保存"),
                    true,
                    p,
                    move |_| {
                        let key = save_key.read().trim().to_owned();
                        let title_value = save_title.read().trim().to_owned();
                        let base = save_base.read().trim().to_owned();
                        let model_value = save_model.read().trim().to_owned();
                        if key.is_empty() || base.is_empty() || model_value.is_empty() {
                            save_status.set(Some((
                                false,
                                tr(
                                    lang,
                                    "API key, Base URL, and Model are required.",
                                    "کلید API، Base URL و مدل لازم‌اند.",
                                    "مفتاح API وBase URL والنموذج مطلوبة.",
                                    "API 密钥、Base URL 和模型都必须填写。",
                                )
                                .to_owned(),
                            )));
                            return;
                        }
                        let id = config_store::new_key_id();
                        match config_store::keychain_set_for(&provider_id, &id, &key) {
                            Ok(()) => {
                                let hint = config_store::key_tail(&key);
                                let title_final = if title_value.is_empty() {
                                    format!(
                                        "{} {}",
                                        provider_label,
                                        tr(lang, "key", "کلید", "مفتاح", "密钥")
                                    )
                                } else {
                                    title_value
                                };
                                let provider_for_update = provider_id.clone();
                                let id_for_update = id.clone();
                                let entry = ProviderKey {
                                    id,
                                    title: title_final,
                                    base_url: base,
                                    model: model_value,
                                    hint,
                                };
                                config_store::update(move |cfg| {
                                    let is_first = cfg
                                        .provider(&provider_for_update)
                                        .map(|pr| pr.keys.is_empty())
                                        .unwrap_or(false);
                                    if let Some(provider) = cfg.provider_mut(&provider_for_update) {
                                        provider.keys.push(entry);
                                    }
                                    if is_first
                                        || (cfg.active_provider == provider_for_update
                                            && cfg.active_key.is_empty())
                                    {
                                        cfg.active_provider = provider_for_update.clone();
                                        cfg.active_key = id_for_update.clone();
                                    }
                                });
                                ADD_KEY_OPEN.store(false, Ordering::SeqCst);
                                Platform::get().close_window(window_id);
                            }
                            Err(err) => save_status.set(Some((false, err))),
                        }
                    },
                ),
            ],
        ))
}

// --- Voice --------------------------------------------------------------------

fn radio_dot(selected: bool, p: Palette) -> Rect {
    rect()
        .width(Size::px(17.))
        .height(Size::px(17.))
        .corner_radius(9.)
        .background(if selected { p.signal } else { p.surface_2 })
        .center()
        .maybe_child(selected.then(|| {
            rect()
                .width(Size::px(7.))
                .height(Size::px(7.))
                .corner_radius(4.)
                .background(p.surface)
                .into_element()
        }))
}

#[allow(clippy::too_many_arguments)]
fn voice_builtin_row(
    id: &'static str,
    title: &str,
    subtitle: &str,
    meta: &str,
    meta_ok: bool,
    selected: bool,
    p: Palette,
    lang: Lang,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let content = rect()
        .width(Size::flex(1.))
        .min_width(Size::px(0.))
        .spacing(2.)
        .child(
            label()
                .text(title.to_owned())
                .font_size(13.5)
                .font_weight(FontWeight::BOLD)
                .color(p.text)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(
            label()
                .text(subtitle.to_owned())
                .font_size(11.5)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(
            label()
                .text(meta.to_owned())
                .font_family(if rtl { ui_font(lang) } else { "Menlo" })
                .font_size(9.5)
                .color(if meta_ok { p.text } else { p.faint })
                .text_align(align)
                .width(Size::fill()),
        )
        .into_element();
    let action = if selected {
        label()
            .text(tr(lang, "SELECTED", "انتخاب‌شده", "محدّد", "已选").to_ascii_uppercase())
            .font_family("Menlo")
            .font_size(9.)
            .color(p.signal)
            .into_element()
    } else {
        action_button(
            tr(lang, "Use", "استفاده", "استخدام", "使用"),
            false,
            p,
            on_press,
        )
        .into_element()
    };
    let dot = radio_dot(selected, p).into_element();
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .padding(Gaps::new(12., 14., 12., 14.))
        .spacing(11.)
        .cross_align(Alignment::Center);
    if rtl {
        row = row.child(action).child(content).child(dot);
    } else {
        row = row.child(dot).child(content).child(action);
    }
    row.key(id)
}

fn thin_rule(p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(1.))
        .background(p.border)
}

fn switch_button(
    checked: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let knob = if checked { p.on_signal } else { p.muted };
    let track = if checked {
        alpha(p.signal, 255)
    } else {
        alpha(p.border, 255)
    };
    let mut body = rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .main_align(if checked {
            Alignment::End
        } else {
            Alignment::Start
        })
        .padding(Gaps::new(0., 2., 0., 2.));
    body = body.child(
        rect()
            .width(Size::px(16.))
            .height(Size::px(16.))
            .corner_radius(CornerRadius::new_all(8.))
            .background(knob),
    );
    Button::new()
        .flat()
        .background(track)
        .hover_background(track)
        .border_fill(alpha(p.border, 0))
        .corner_radius(CornerRadius::new_all(10.))
        .width(Size::px(34.))
        .height(Size::px(20.))
        .padding(Gaps::new_all(0.))
        .on_press(on_press)
        .child(body)
}

fn voice_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let rx = voice_models::subscribe_progress();
    use_track_watcher(&rx);
    let progress = {
        let guard = rx.borrow();
        guard.clone()
    };
    let installing = voice_models::is_installing() || progress.is_active();
    let mut fs_rev = use_state(|| 0u32);
    let _fs_rev_value = *fs_rev.read();
    let mut tts_rev = use_state(|| 0u32);
    let _tts_rev_value = *tts_rev.read();
    let mut message = use_state(|| None::<(bool, String)>);
    let manifest = voice_models::manifest();
    let kit_installed = voice_models::kit_installed();
    let installed_ids = voice_models::installed_pack_ids();
    let installed_languages = voice_models::installed_languages();
    let selected_languages = config.voice.tinyasr_languages.clone();
    let tts_installed = voice_models::is_tts_installed("tiny-ava");

    // Preferred languages chips: a fixed four-column grid (13 featured
    // languages -> 4/4/4/1 rows). Cells share width and mirror per row in RTL.
    let mut chips: Vec<Element> = Vec::new();
    for code in FEATURED_LANGUAGES {
        let selected = selected_languages.iter().any(|lang_code| lang_code == code);
        let code_owned = (*code).to_owned();
        let chip = grid_pill_button(&language_display(code), selected, lang, p, move |_| {
            let code = code_owned.clone();
            config_store::update(move |cfg| {
                if let Some(pos) = cfg
                    .voice
                    .tinyasr_languages
                    .iter()
                    .position(|value| value == &code)
                {
                    cfg.voice.tinyasr_languages.remove(pos);
                } else {
                    cfg.voice.tinyasr_languages.push(code.clone());
                }
            });
        })
        .into_element();
        chips.push(chip);
    }
    let mut chips_grid = rect().width(Size::fill()).spacing(6.);
    for chunk in chips.chunks(4) {
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .spacing(6.);
        if rtl {
            for _ in chunk.len()..4 {
                row = row.child(rect().width(Size::flex(1.)));
            }
            for chip in chunk.iter().rev() {
                row = row.child(rect().width(Size::flex(1.)).child(chip.clone()));
            }
        } else {
            for chip in chunk {
                row = row.child(rect().width(Size::flex(1.)).child(chip.clone()));
            }
            for _ in chunk.len()..4 {
                row = row.child(rect().width(Size::flex(1.)));
            }
        }
        chips_grid = chips_grid.child(row);
    }

    let selection_preview = {
        let refs: Vec<&str> = selected_languages.iter().map(String::as_str).collect();
        let selection = alterc_core::select_packs(&manifest, &refs);
        let mut covered: Vec<String> = Vec::new();
        for pack in &selection.packs {
            for code in &pack.languages {
                let name = language_display(code);
                if !covered.iter().any(|item| item == &name) {
                    covered.push(name);
                }
            }
        }
        let pack_names = vec![covered.join(" · ")];
        let missing: Vec<&alterc_core::TinyPack> = selection
            .packs
            .iter()
            .filter(|pack| !installed_ids.iter().any(|id| id == &pack.id))
            .collect();
        (
            pack_names.join(" + "),
            selection.download_size,
            missing.len(),
            selection.uncovered.clone(),
        )
    };

    let progress_for_cancel = progress.clone();
    let progress_view = if progress.phase != voice_models::TinyAsrPhase::Idle
        && progress.phase != voice_models::TinyAsrPhase::Installed
        || installing
    {
        let mut panel = rect()
            .width(Size::fill())
            .spacing(8.)
            .padding(Gaps::new(10., 12., 10., 12.))
            .background(p.surface_2)
            .corner_radius(8.)
            .child(progress_ui::progress_view(&progress, p, lang, 560., rtl));
        if progress.is_active() || installing {
            panel = panel.child(action_row(
                rtl,
                8.,
                vec![action_button(
                    tr(lang, "Cancel", "انصراف", "إلغاء", "取消"),
                    false,
                    p,
                    move |_| {
                        let _ = &progress_for_cancel;
                        voice_models::cancel_install();
                    },
                )],
            ));
        } else if progress.phase == voice_models::TinyAsrPhase::Failed {
            let langs: Vec<String> = selected_languages.clone();
            panel = panel.child(action_row(
                rtl,
                8.,
                vec![action_button(
                    tr(lang, "Retry", "تلاش دوباره", "إعادة المحاولة", "重试"),
                    true,
                    p,
                    move |_| {
                        let langs = langs.clone();
                        if voice_models::is_installing() {
                            return;
                        }
                        spawn_in_window(async move {
                            let refs: Vec<&str> = langs.iter().map(String::as_str).collect();
                            let _ = voice_models::install_languages(&refs).await;
                        });
                    },
                )],
            ));
        } else {
            panel = panel.child(action_row(
                rtl,
                8.,
                vec![action_button(
                    tr(lang, "Dismiss", "بستن", "إخفاء", "关闭"),
                    false,
                    p,
                    |_| voice_models::dismiss_progress(),
                )],
            ));
        }
        panel.into_element()
    } else {
        rect().into_element()
    };

    // Kit card.
    let kit_status = if kit_installed {
        tr(lang, "Installed", "نصب‌شده", "مثبّت", "已安装")
    } else {
        tr(lang, "Not installed", "نصب نشده", "غير مثبّت", "未安装")
    };
    let kit_action = action_button(
        if kit_installed {
            tr(
                lang,
                "Reinstall kit",
                "نصب مجدد کیت",
                "إعادة تثبيت الحزمة",
                "重新安装套件",
            )
        } else {
            tr(lang, "Install kit", "نصب کیت", "تثبيت الحزمة", "安装套件")
        },
        !kit_installed,
        p,
        move |_| {
            if voice_models::is_installing() {
                return;
            }
            spawn_in_window(async move {
                let _ = voice_models::install_kit().await;
            });
        },
    );

    // Language packs table: all manifest packs with real installed state.
    let mut pack_rows: Vec<Element> = Vec::new();
    for pack in &manifest.packs {
        let installed = installed_ids.iter().any(|id| id == &pack.id);
        let languages_text: Vec<String> = pack
            .languages
            .iter()
            .map(|code| language_display(code))
            .collect();
        let meta = format!(
            "{} · {} MB · Apache-2.0",
            pack.id,
            progress_ui::mb(pack.size)
        );
        let status_label = if installed {
            tr(lang, "INSTALLED", "نصب‌شده", "مثبّت", "已安装")
        } else {
            tr(lang, "NOT INSTALLED", "نصب‌نشده", "غير مثبّت", "未安装")
        };
        let id_owned = pack.id.clone();
        let id_for_update = pack.id.clone();
        let id_for_remove = pack.id.clone();
        let mut actions: Vec<Button> = Vec::new();
        if installed {
            actions.push(action_button(
                tr(lang, "Update", "به‌روزرسانی", "تحديث", "更新"),
                false,
                p,
                move |_| {
                    if voice_models::is_installing() {
                        return;
                    }
                    let id = id_for_update.clone();
                    spawn_in_window(async move {
                        let _ = voice_models::install_pack(&id, true).await;
                    });
                },
            ));
            actions.push(action_button(
                tr(lang, "Remove", "حذف", "إزالة", "移除"),
                false,
                p,
                move |_| {
                    if voice_models::is_installing() {
                        return;
                    }
                    let id = id_for_remove.clone();
                    match voice_models::remove_tinyasr_pack(&id) {
                        Ok(()) => {
                            let next = fs_rev.read().wrapping_add(1);
                            fs_rev.set(next);
                            message.set(Some((
                                true,
                                tr(
                                    lang,
                                    "Pack removed.",
                                    "بسته حذف شد.",
                                    "أُزيلت الحزمة.",
                                    "语言包已移除。",
                                )
                                .to_owned(),
                            )));
                        }
                        Err(err) => message.set(Some((false, err))),
                    }
                },
            ));
        } else {
            actions.push(action_button(
                tr(lang, "Install", "نصب", "تثبيت", "安装"),
                true,
                p,
                move |_| {
                    if voice_models::is_installing() {
                        return;
                    }
                    let id = id_owned.clone();
                    spawn_in_window(async move {
                        let _ = voice_models::install_pack(&id, false).await;
                    });
                },
            ));
        }
        let content = rect()
            .width(Size::flex(1.))
            .min_width(Size::px(0.))
            .spacing(2.)
            .child(
                label()
                    .text(bidi_ui_text(
                        &format!("{} · {}", languages_text.join(" · "), status_label),
                        lang,
                    ))
                    .font_family(if rtl {
                        ui_font(lang)
                    } else {
                        "Instrument Sans"
                    })
                    .font_size(12.5)
                    .font_weight(FontWeight::MEDIUM)
                    .color(p.text)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(if rtl {
                        isolate_ltr(&meta)
                    } else {
                        meta.clone()
                    })
                    .font_family(if rtl { ui_font(lang) } else { "Menlo" })
                    .font_size(10.5)
                    .color(p.muted)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .into_element();
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new(8., 4., 8., 4.));
        if rtl {
            for button in actions.into_iter().rev() {
                row = row.child(button);
            }
            row = row.child(content);
        } else {
            row = row.child(content);
            for button in actions {
                row = row.child(button);
            }
        }
        pack_rows.push(row.into_element());
    }

    // Install missing language for the selected languages.
    let langs_for_missing: Vec<String> = selected_languages.clone();
    let missing_label = if selection_preview.2 == 0 && kit_installed {
        tr(
            lang,
            "All selected languages are installed",
            "همهٔ زبان‌های انتخاب‌شده نصب‌اند",
            "كل اللغات المحددة مثبّتة",
            "所选语言均已安装",
        )
    } else {
        tr(
            lang,
            "Install missing language",
            "نصب زبان‌های جامانده",
            "تثبيت اللغة الناقصة",
            "安装缺少的语言",
        )
    };

    let remove_legacy = move |_| {
        match voice_models::remove_legacy_models() {
            Ok(count) if count > 0 => message.set(Some((
                true,
                format!(
                    "{} {count}",
                    tr(
                        lang,
                        "Removed legacy model folder(s):",
                        "پوشه‌های مدل قدیمی حذف شدند:",
                        "أُزيلت مجلدات النماذج القديمة:",
                        "已移除旧模型文件夹：",
                    )
                ),
            ))),
            Ok(_) => message.set(Some((
                true,
                tr(
                    lang,
                    "No legacy model folders found.",
                    "پوشهٔ مدل قدیمی پیدا نشد.",
                    "لم تُوجد مجلدات نماذج قديمة.",
                    "没有找到旧模型文件夹。",
                )
                .to_owned(),
            ))),
            Err(err) => message.set(Some((false, err))),
        }
        let next = fs_rev.read().wrapping_add(1);
        fs_rev.set(next);
    };

    // TTS Speech output section.
    let tts_spec = voice_models::tts_spec("tiny-ava").expect("tiny-ava spec");
    let tts_row = {
        let installed = tts_installed;
        let actions = if installed {
            vec![action_button(
                tr(lang, "Remove", "حذف", "إزالة", "移除"),
                false,
                p,
                move |_| match voice_models::remove_tts_model("tiny-ava") {
                    Ok(()) => {
                        config_store::update(|cfg| {
                            cfg.voice.speak_replies = false;
                        });
                        let next = tts_rev.read().wrapping_add(1);
                        tts_rev.set(next);
                        message.set(Some((
                            true,
                            tr(
                                lang,
                                "TTS voice removed.",
                                "صدای TTS حذف شد.",
                                "أُزيل الصوت TTS.",
                                "TTS 声音已移除。",
                            )
                            .to_owned(),
                        )));
                    }
                    Err(err) => message.set(Some((false, err))),
                },
            )]
        } else {
            vec![action_button(
                tr(lang, "Install", "نصب", "تثبيت", "安装"),
                true,
                p,
                move |_| {
                    if *tts_rev.read() == u32::MAX {
                        return;
                    }
                    spawn_in_window(async move {
                        match voice_models::install_tts_model("tiny-ava").await {
                            Ok(()) => {
                                config_store::update(|cfg| {
                                    if cfg.voice.tts_model.trim().is_empty() {
                                        cfg.voice.tts_model = "tiny-ava".to_owned();
                                    }
                                });
                                let next = tts_rev.read().wrapping_add(1);
                                tts_rev.set(next);
                                message.set(Some((
                                    true,
                                    tr(
                                        lang,
                                        "TTS voice installed.",
                                        "صدای TTS نصب شد.",
                                        "ثُبّت الصوت TTS.",
                                        "TTS 声音已安装。",
                                    )
                                    .to_owned(),
                                )));
                            }
                            Err(err) => message.set(Some((false, err))),
                        }
                    });
                },
            )]
        };
        let content = rect()
            .width(Size::flex(1.))
            .min_width(Size::px(0.))
            .spacing(2.)
            .child(
                label()
                    .text(tts_spec.title.to_owned())
                    .font_size(13.5)
                    .font_weight(FontWeight::BOLD)
                    .color(p.text)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(bidi_ui_text(&tts_spec.subtitle, lang))
                    .font_family(ui_font(lang))
                    .font_size(11.5)
                    .color(p.muted)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(format!(
                        "{} · {} · {}",
                        tts_spec.size_label,
                        tts_spec.license,
                        if installed {
                            tr(lang, "INSTALLED", "نصب‌شده", "مثبّت", "已安装")
                        } else {
                            tr(lang, "NOT INSTALLED", "نصب‌نشده", "غير مثبّت", "未安装")
                        }
                    ))
                    .font_family(if rtl { ui_font(lang) } else { "Menlo" })
                    .font_size(9.5)
                    .color(p.faint)
                    .text_align(align)
                    .width(Size::fill()),
            )
            .into_element();
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new(12., 4., 12., 4.));
        if rtl {
            for button in actions.into_iter().rev() {
                row = row.child(button);
            }
            row = row.child(content);
        } else {
            row = row.child(content);
            for button in actions {
                row = row.child(button);
            }
        }
        row
    };

    let speak_on = config.voice.speak_replies;
    let speak_title = rect()
        .width(Size::flex(1.))
        .min_width(Size::px(0.))
        .spacing(2.)
        .child(card_title(
            tr(
                lang,
                "Read final report aloud",
                "خواندن گزارش نهایی با صدا",
                "قراءة التقرير النهائي بصوت عالٍ",
                "朗读最终报告",
            ),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "Optional and off by default. Only a successful final report is spoken; stopped or failed tasks stay silent.",
                "اختیاری و پیش‌فرض خاموش. فقط گزارش نهایی موفق خوانده می‌شود؛ کارهای متوقف یا ناموفق بی‌صدا می‌مانند.",
                "اختياري ومتوقف افتراضيًا. يُقرأ التقرير النهائي الناجح فقط؛ المهام المتوقفة أو الفاشلة تبقى صامتة.",
                "可选，默认关闭。只有成功的最终报告会被朗读；已停止或失败的任务保持静音。",
            ),
            p,
            lang,
        ))
        .into_element();

    let mut out = rect()
        .spacing(14.)
        .child(section_header(
            crate::catalog::t("voice.title", lang),
            crate::catalog::t("voice.subtitle", lang),
            p,
            lang,
        ))
        .child(
            card(p)
                .spacing(8.)
                .child(split_row(
                    rtl,
                    10.,
                    rect()
                        .width(Size::fill())
                        .min_width(Size::px(0.))
                        .spacing(2.)
                        .child(card_title(
                            format!(
                                "TinyASR kit · {}",
                                tr(
                                    lang,
                                    "Apache-2.0",
                                    "Apache-2.0",
                                    "Apache-2.0",
                                    "Apache-2.0"
                                )
                            ),
                            p,
                            lang,
                        ))
                        .child(card_note(
                            format!(
                                "{} · {} MB · {} {}",
                                tr(lang, "Kit: tinylid, silero_vad, tinypar", "کیت: tinylid، silero_vad، tinypar", "الحزمة: tinylid وsilero_vad وtinypar", "套件：tinylid、silero_vad、tinypar"),
                                progress_ui::mb(manifest.kit.size),
                                tr(lang, "revision", "ریویژن", "المراجعة", "修订"),
                                &manifest.revision[..12],
                            ),
                            p,
                            lang,
                        ))
                        .into_element(),
                    kit_action.into_element(),
                ))
                .child(card_note(
                    format!(
                        "{} {}",
                        tr(
                            lang,
                            "Installed languages:",
                            "زبان‌های نصب‌شده:",
                            "اللغات المثبّتة:",
                            "已安装语言：",
                        ),
                        if installed_languages.is_empty() {
                            tr(lang, "none", "هیچ", "لا شيء", "无").to_owned()
                        } else {
                            languages_display(&installed_languages)
                        }
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .spacing(8.)
                .child(card_title(
                    tr(
                        lang,
                        "Speech recognition languages",
                        "زبان‌های تشخیص گفتار",
                        "لغات التعرّف على الكلام",
                        "语音识别语言",
                    ),
                    p,
                    lang,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "Choose the languages you speak. Install picks the fewest packs; a shared pack such as en-fa is suggested when it covers your choices. Language detection is automatic across installed packs with tinylid and Silero VAD.",
                        "زبان‌هایی را که حرف می‌زنی انتخاب کن. نصب کم‌ترین بسته‌ها را انتخاب می‌کند؛ بستهٔ مشترک مثل en-fa وقتی انتخاب‌هایت را بپوشاند پیشنهاد می‌شود. تشخیص زبان بین بسته‌های نصب‌شده با tinylid و Silero VAD خودکار است.",
                        "اختر اللغات التي تتحدثها. التثبيت يختار أقل عدد من الحزم؛ وتُقترح حزمة مشتركة مثل en-fa إن غطّت اختياراتك. كشف اللغة تلقائي بين الحزم المثبّتة عبر tinylid وSilero VAD.",
                        "选择你会说的语言。安装会选最少的语言包；当共享包（如 en-fa）覆盖所选语言时会推荐它。语言检测通过 tinylid 和 Silero VAD 在已安装语言包间自动完成。",
                    ),
                    p,
                    lang,
                ))
                .child(chips_grid)
                .child(card_note(
                    format!(
                        "{}: {} {} · {} MB{}",
                        tr(lang, "Suggested packs", "بسته‌های پیشنهادی", "الحزم المقترحة", "建议语言包"),
                        if selection_preview.0.is_empty() {
                            tr(lang, "none", "هیچ", "لا شيء", "无").to_owned()
                        } else {
                            selection_preview.0.clone()
                        },
                        tr(lang, "download", "دانلود", "تنزيل", "下载"),
                        progress_ui::mb(selection_preview.1),
                        if selection_preview.3.is_empty() {
                            String::new()
                        } else {
                            format!(
                                " · {} {}",
                                tr(lang, "unsupported:", "پشتیبانی‌نشده:", "غير مدعوم:", "不支持："),
                                selection_preview.3.join(", ")
                            )
                        }
                    ),
                    p,
                    lang,
                ))
                .child(action_row(
                    rtl,
                    8.,
                    vec![action_button(
                        missing_label,
                        selection_preview.2 > 0 || !kit_installed,
                        p,
                        move |_| {
                            if voice_models::is_installing() {
                                return;
                            }
                            let langs: Vec<String> = langs_for_missing.clone();
                            spawn_in_window(async move {
                                let refs: Vec<&str> = langs.iter().map(String::as_str).collect();
                                match voice_models::install_languages(&refs).await {
                                    Ok(_) => message.set(Some((
                                        true,
                                        tr(
                                            lang,
                                            "TinyASR language packs installed.",
                                            "بسته‌های زبان TinyASR نصب شدند.",
                                            "ثُبّتت حزم لغات TinyASR.",
                                            "TinyASR 语言包已安装。",
                                        )
                                        .to_owned(),
                                    ))),
                                    Err(err) => message.set(Some((false, err))),
                                }
                            });
                        },
                    )],
                )),
        )
        .child(progress_view)
        .child(
            card(p)
                .spacing(8.)
                .child(card_title(
                    tr(
                        lang,
                        "LANGUAGE PACKS",
                        "بسته‌های زبان",
                        "حزم اللغات",
                        "语言包",
                    ),
                    p,
                    lang,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "Each pack is ~30–39 MB and licensed Apache-2.0. Install/Update download the kit when missing, verify SHA-256, and swap into place atomically; Remove deletes only that pack's file.",
                        "هر بسته حدود ۳۰–۳۹ مگابایت و با لایسنس Apache-2.0 است. نصب/به‌روزرسانی کیت را در صورت نبود دانلود می‌کند، SHA-256 را بررسی می‌کند و atomic جایگزین می‌کند؛ حذف فقط فایل همان بسته را پاک می‌کند.",
                        "كل حزمة بحجم ‏~30–39MB ورخصتها Apache-2.0. التثبيت/التحديث ينزّل الحزمة عند غيابها ويتحقق من SHA-256 ويستبدل ذريًا؛ الإزالة تحذف ملف تلك الحزمة فقط.",
                        "每个语言包约 30–39 MB，许可证 Apache-2.0。安装/更新在缺少套件时下载、校验 SHA-256 并原子替换；移除只删除该语言包文件。",
                    ),
                    p,
                    lang,
                ))
                .children(pack_rows),
        )
        .child(
            card(p)
                .spacing(8.)
                .child(card_title(
crate::catalog::t("voice.speech_output", lang),
                    p,
                    lang,
                ))
                .child(split_row(
                    rtl,
                    8.,
                    speak_title,
                    switch_button(speak_on, p, move |_| {
                        config_store::update(|cfg| {
                            cfg.voice.speak_replies = !cfg.voice.speak_replies;
                        });
                    })
                    .into_element(),
                ))
                .child(tts_row)
                .child(card_note(
                    tr(
                        lang,
                        "آوا/tiny-ava is the light optional voice (Persian + English, code Apache-2.0, weights CC BY 4.0). Future voices (macOS system speech, Piper per-voice review, Kokoro, Supertonic OpenRAIL-M evaluation) are documented in docs/MODELS.md and none is installed automatically.",
                        "آوا/tiny-ava صدای اختیاری سبک است (فارسی + انگلیسی، کد Apache-2.0، وزن‌ها CC BY 4.0). گزینه‌های بعدی (صدای سیستم macOS، بررسی تک‌تک voiceهای Piper، Kokoro و ارزیابی Supertonic با OpenRAIL-M) در docs/MODELS.md مستندند و هیچ‌کدام خودکار نصب نمی‌شوند.",
                        "آوا/tiny-ava هو الصوت الاختياري الخفيف (فارسية + إنجليزية، الكود Apache-2.0، الأوزان CC BY 4.0). الأصوات المستقبلية (صوت نظام macOS، مراجعة كل voice في Piper، Kokoro، وتقييم Supertonic بترخيص OpenRAIL-M) موثّقة في docs/MODELS.md ولا يُثبَّت أي منها تلقائيًا.",
                        "آوا/tiny-ava 是轻量可选声音（波斯语 + 英语，代码 Apache-2.0，权重 CC BY 4.0）。后续候选（macOS 系统语音、逐个审查 Piper voice、Kokoro、Supertonic OpenRAIL-M 评估）记录在 docs/MODELS.md，均不会自动安装。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .spacing(8.)
                .child(split_row(
                    rtl,
                    8.,
                    rect()
                        .width(Size::flex(1.))
                        .min_width(Size::px(0.))
                        .spacing(2.)
                        .child(card_title(
                            tr(
                                lang,
                                "Hands-free sessions",
                                "جلسه‌های دست‌آزاد",
                                "الجلسات بدون يدين",
                                "免手会话",
                            ),
                            p,
                            lang,
                        ))
                        .child(card_note(
                            tr(
                                lang,
                                "Opt-in. Opens the microphone only while Listening; while Waiting the microphone stays closed and no planner model is called. Chess needs a one-time board calibration first.",
                                "اختیاری. میکروفون فقط در حالت Listening باز می‌شود؛ در Waiting میکروفون کاملاً بسته است و مدل پلنر صدا زده نمی‌شود. شطرنج اول به کالیبراسیون یک‌بارهٔ صفحه نیاز دارد.",
                                "اختياري. يُفتح الميكروفون فقط أثناء الاستماع؛ وفي الانتظار يبقى مغلقًا ولا يُستدعى نموذج المخطط. يحتاج الشطرنج إلى معايرة لوحة لمرة واحدة.",
                                "可选。仅在 Listening 时打开麦克风；Waiting 时麦克风完全关闭且不调用规划模型。国际象棋需要先一次性校准棋盘。",
                            ),
                            p,
                            lang,
                        ))
                        .into_element(),
                    switch_button(config.voice.hands_free, p, move |_| {
                        config_store::update(|cfg| {
                            cfg.voice.hands_free = !cfg.voice.hands_free;
                        });
                    })
                    .into_element(),
                )),
        )
        .child(
            card(p)
                .spacing(8.)
                .child(card_title(
crate::catalog::t("voice.legacy", lang),
                    p,
                    lang,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "Older preview builds used other speech engines. Nothing is deleted automatically; this button removes leftover legacy model folders under Application Support/AlterC/models.",
                        "بیلدهای پیش‌نمایش قدیمی از موتورهای گفتار دیگری استفاده می‌کردند. چیزی خودکار حذف نمی‌شود؛ این دکمه پوشه‌های مدل قدیمی باقی‌مانده زیر Application Support/AlterC/models را پاک می‌کند.",
                        "استخدمت إصدارات المعاينة القديمة محرّكات كلام أخرى. لا يُحذف شيء تلقائيًا؛ هذا الزر يزيل مجلدات النماذج القديمة المتبقية تحت Application Support/AlterC/models.",
                        "旧预览版使用过其他语音引擎。应用不会自动删除任何内容；此按钮只清理 Application Support/AlterC/models 下遗留的旧模型文件夹。",
                    ),
                    p,
                    lang,
                ))
                .child(action_row(
                    rtl,
                    8.,
                    vec![action_button(
crate::catalog::t("voice.remove_legacy", lang),
                        false,
                        p,
                        remove_legacy,
                    )],
                )),
        );
    if let Some((ok, text)) = message.read().clone() {
        out = out.child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(9., 12., 9., 12.))
                .background(if ok { p.signal_soft } else { p.surface_2 })
                .corner_radius(8.)
                .child(
                    label()
                        .text(bidi_ui_text(&text, lang))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(if ok { p.text } else { p.signal })
                        .text_align(align)
                        .width(Size::fill()),
                ),
        );
    }
    out
}

// --- Permissions --------------------------------------------------------------

fn permission_row(
    title: &'static str,
    state_text: String,
    ok: bool,
    p: Palette,
    lang: Lang,
    button: Button,
) -> Rect {
    let rtl = is_rtl(lang);
    let dot = status_dot(ok, p).into_element();
    let title_label = label()
        .text(title)
        .font_family(ui_font(lang))
        .font_size(13.)
        .font_weight(FontWeight::BOLD)
        .color(p.text)
        .max_lines(1)
        .into_element();
    let state_label = label()
        .text(state_text)
        .font_family(if rtl { ui_font(lang) } else { "Menlo" })
        .font_size(10.)
        .color(if ok { p.text } else { p.signal })
        .max_lines(1)
        .into_element();
    let mut info = rect()
        .horizontal()
        .content(Content::Flex)
        .spacing(9.)
        .cross_align(Alignment::Center)
        .width(Size::flex(1.))
        .min_width(Size::px(0.));
    // Keep dot + title + state as one group on the reading edge instead of
    // letting the flexible title push the state label next to the button.
    if rtl {
        info = info
            .child(rect().width(Size::flex(1.)))
            .child(state_label)
            .child(title_label)
            .child(dot);
    } else {
        info = info
            .child(dot)
            .child(title_label)
            .child(state_label)
            .child(rect().width(Size::flex(1.)));
    }
    let mut row = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.);
    if rtl {
        row = row.child(button).child(info);
    } else {
        row = row.child(info).child(button);
    }
    card(p).spacing(0.).child(row)
}

fn permissions_section(p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let status = use_state(|| sidecars::permission_doctor_with_mic_probe(false));
    let hint = use_state(|| None::<(bool, String)>);
    // Cheap raw checks + AX/screen probes refresh while mounted; the 300 ms
    // microphone probe only runs on explicit Refresh/Grant so idle polling
    // never opens the microphone.
    let mut poll_status = status;
    use_hook(move || {
        spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                let next = tokio::task::spawn_blocking(|| {
                    sidecars::permission_doctor_with_mic_probe(false)
                })
                .await
                .unwrap_or_else(|err| json!({"error": err.to_string()}));
                if *poll_status.read() != next {
                    poll_status.set(next);
                }
            }
        });
    });
    let mut status_for_focus = status;
    let window = Platform::get().current_window();
    let focused = *window.is_app_focused.read();
    use_side_effect_with_deps(&focused, move |is_focused| {
        if *is_focused {
            status_for_focus.set(sidecars::permission_doctor_with_mic_probe(false));
        }
    });
    let refresh = {
        let mut status = status;
        move || {
            status.set(sidecars::permission_doctor_full());
        }
    };
    let value = status.read().clone();
    let screen = value
        .get("screen_capture")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ax = value
        .get("accessibility")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mic_raw = value.get("microphone").and_then(Value::as_i64).unwrap_or(0);
    let input_ok = value
        .get("input_monitoring")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let reminders_raw = value.get("reminders").and_then(Value::as_i64).unwrap_or(0);
    let reminders_label = match reminders_raw {
        0 => tr(
            lang,
            "Not requested yet",
            "هنوز درخواست نشده",
            "لم يُطلب بعد",
            "尚未请求",
        )
        .to_owned(),
        1 => tr(lang, "Restricted", "محدود", "مقيّد", "受限").to_owned(),
        2 => tr(lang, "Denied", "رد شده", "مرفوض", "已拒绝").to_owned(),
        3 => tr(lang, "Full access", "دسترسی کامل", "وصول كامل", "完全访问").to_owned(),
        4 => tr(lang, "Write only", "فقط نوشتن", "كتابة فقط", "仅写入").to_owned(),
        other => format!("status {other}"),
    };
    let probe_ok = |service: &str| {
        value
            .pointer(&format!("/permissions/{service}/probe_ok"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    let probe_detail = |service: &str| {
        value
            .pointer(&format!("/permissions/{service}/detail"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let ax_probe = probe_ok("accessibility");
    let screen_probe = probe_ok("screen_recording");
    let mic_probe = probe_ok("microphone");
    let input_probe = probe_ok("input_monitoring");
    let mic_label = match mic_raw {
        3 => tr(lang, "Granted", "داده شده", "ممنوح", "已授权").to_owned(),
        2 => tr(lang, "Denied", "رد شده", "مرفوض", "已拒绝").to_owned(),
        1 => tr(lang, "Restricted", "محدود", "مقيّد", "受限").to_owned(),
        -1 => tr(lang, "Unknown", "نامشخص", "غير معروف", "未知").to_owned(),
        _ => tr(
            lang,
            "Not requested yet",
            "هنوز درخواست نشده",
            "لم يُطلب بعد",
            "尚未请求",
        )
        .to_owned(),
    };
    let screen_button = if screen {
        action_button(
            tr(
                lang,
                "Open System Settings",
                "باز کردن تنظیمات سیستم",
                "فتح إعدادات النظام",
                "打开系统设置",
            ),
            false,
            p,
            move |_| {
                let _ = sidecars::open_permission_settings("screen_recording");
            },
        )
    } else {
        let mut status_after_request = status;
        let mut hint_state = hint;
        action_button(
            tr(
                lang,
                "Grant Screen Recording",
                "اعطای دسترسی ضبط صفحه",
                "منح تسجيل الشاشة",
                "授权屏幕录制",
            ),
            true,
            p,
            move |_| {
                let granted = sidecars::request_screen_capture();
                status_after_request.set(sidecars::permission_doctor_full());
                if granted {
                    hint_state.set(Some((
                        true,
                        tr(
                            lang,
                            "Screen Recording is already allowed. If capture still fails, press Relaunch AlterC.",
                            "ضبط صفحه از قبل مجاز است. اگر باز هم نشد Relaunch AlterC را بزن.",
                            "تسجيل الشاشة مسموح به بالفعل. إذا فشل الالتقاط بعد، اضغط إعادة تشغيل AlterC.",
                            "屏幕录制已经授权。如果仍无法捕获，请点击重启 AlterC。",
                        )
                        .to_owned(),
                    )));
                } else {
                    let _ = sidecars::open_permission_settings("screen_recording");
                    hint_state.set(Some((
                        false,
                        tr(
                            lang,
                            "Turn on AlterC in System Settings → Screen & System Audio Recording, then come back and press Relaunch AlterC (macOS needs a fresh process to apply it).",
                            "در تنظیمات سیستم → ضبط صفحه و صدای سیستم، AlterC را روشن کن، برگرد و Relaunch AlterC را بزن (macOS برای اعمالش به اجرای مجدد نیاز دارد).",
                            "شغّل AlterC في إعدادات النظام ← تسجيل الشاشة والصوت系统工程، ثم ارجع واضغط إعادة تشغيل AlterC (يحتاج macOS إلى عملية جديدة لتطبيقه).",
                            "在系统设置 → 屏幕与系统音频录制里打开 AlterC，然后回来点击重启 AlterC（macOS 需要新进程才会生效）。",
                        )
                        .replace("النظام ← تسجيل الشاشة والصوت系统工程", "النظام ← تسجيل الشاشة والصوت")
                        .to_owned(),
                    )));
                }
            },
        )
    };
    let ax_button = if ax {
        action_button(
            tr(
                lang,
                "Open System Settings",
                "باز کردن تنظیمات سیستم",
                "فتح إعدادات النظام",
                "打开系统设置",
            ),
            false,
            p,
            move |_| {
                let _ = sidecars::open_permission_settings("accessibility");
            },
        )
    } else {
        let mut status_after_request = status;
        let mut hint_state = hint;
        action_button(
            tr(
                lang,
                "Grant Accessibility",
                "اعطای دسترسی دسترس‌پذیری",
                "منح إمكانية الوصول",
                "授权辅助功能",
            ),
            true,
            p,
            move |_| {
                let _ = sidecars::request_accessibility();
                let _ = sidecars::open_permission_settings("accessibility");
                status_after_request.set(sidecars::permission_doctor_full());
                hint_state.set(Some((
                    false,
                    tr(
                        lang,
                        "Turn on AlterC under Accessibility in System Settings. If it still shows Not granted after switching it on, press Relaunch AlterC (macOS caches permission state per running process).",
                        "در تنظیمات سیستم بخش دسترس‌پذیری AlterC را روشن کن. اگر بعد از روشن‌کردن هنوز «داده نشده» دیدی، «اجرای مجدد AlterC» را بزن؛ macOS وضعیت دسترسی را برای پردازش در حال اجرا نگه می‌دارد.",
                        "شغّل AlterC ضمن إمكانية الوصول في إعدادات النظام. إذا بقي «غير ممنوح» بعد التفعيل فاضغط إعادة تشغيل AlterC؛ يحتفظ macOS بحالة الإذن لكل عملية قيد التشغيل.",
                        "在系统设置的“辅助功能”里打开 AlterC。打开后仍显示“未授权”时，请点击“重启 AlterC”；macOS 会按正在运行的进程缓存权限状态。",
                    )
                    .to_owned(),
                )));
            },
        )
    };
    let mic_button = if mic_raw == 0 {
        let mut status_after_request = status;
        let mut hint_state = hint;
        action_button(
            tr(
                lang,
                "Grant Microphone",
                "اعطای دسترسی میکروفون",
                "منح إذن الميكروفون",
                "授权麦克风",
            ),
            true,
            p,
            move |_| {
                spawn(async move {
                    match crate::audio::request_microphone_async().await {
                        Ok(3) => {
                            let next =
                                tokio::task::spawn_blocking(sidecars::permission_doctor_full)
                                    .await
                                    .unwrap_or_else(|err| json!({"error": err.to_string()}));
                            status_after_request.set(next);
                            hint_state.set(Some((
                                true,
                                tr(
                                    lang,
                                    "Microphone access granted. Try recording now.",
                                    "دسترسی میکروفون داده شد. حالا ضبط را امتحان کن.",
                                    "تم منح إذن الميكروفون. جرّب التسجيل الآن.",
                                    "已授予麦克风权限。现在可以尝试录音。",
                                )
                                .to_owned(),
                            )));
                        }
                        Ok(2) => {
                            let _ = sidecars::open_permission_settings("microphone");
                            status_after_request
                                .set(sidecars::permission_doctor_with_mic_probe(false));
                            hint_state.set(Some((
                                false,
                                tr(
                                    lang,
                                    "Microphone access is blocked. Enable AlterC in System Settings → Privacy & Security → Microphone.",
                                    "دسترسی میکروفون مسدود است. در تنظیمات سیستم → حریم خصوصی و امنیت → میکروفون AlterC را روشن کن.",
                                    "إذن الميكروفون محظور. شغّل AlterC في إعدادات النظام ← الخصوصية والأمان ← الميكروفون.",
                                    "麦克风权限被拒绝。请在系统设置 → 隐私与安全性 → 麦克风中打开 AlterC。",
                                )
                                .to_owned(),
                            )));
                        }
                        Ok(code) => {
                            let _ = sidecars::open_permission_settings("microphone");
                            status_after_request
                                .set(sidecars::permission_doctor_with_mic_probe(false));
                            hint_state.set(Some((
                                false,
                                format!(
                                    "{} (status {code})",
                                    tr(
                                        lang,
                                        "Microphone access was not granted.",
                                        "دسترسی میکروفون داده نشد.",
                                        "لم يُمنح إذن الميكروفون.",
                                        "未授予麦克风权限。",
                                    )
                                ),
                            )));
                        }
                        Err(err) => {
                            hint_state.set(Some((false, err)));
                        }
                    }
                });
            },
        )
    } else {
        action_button(
            tr(
                lang,
                "Open System Settings",
                "باز کردن تنظیمات سیستم",
                "فتح إعدادات النظام",
                "打开系统设置",
            ),
            false,
            p,
            move |_| {
                let _ = sidecars::open_permission_settings("microphone");
            },
        )
    };
    let input_button = action_button(
        tr(
            lang,
            "Input Monitoring",
            "شنود ورودی",
            "مراقبة الإدخال",
            "输入监控",
        ),
        false,
        p,
        move |_| {
            let _ = sidecars::request_input_monitoring();
            let _ = sidecars::open_permission_settings("input_monitoring");
        },
    );
    let reminders_button = action_button(
        tr(
            lang,
            "Open Settings",
            "باز کردن تنظیمات",
            "فتح الإعدادات",
            "打开设置",
        ),
        false,
        p,
        move |_| {
            let _ = sidecars::open_permission_settings("reminders");
        },
    );
    let mut reminder_reset_hint = hint;
    let reminder_reset_row = action_row(
        rtl,
        8.,
        vec![action_button(
            tr(
                lang,
                "Reset Reminders",
                "بازنشانی یادآورها",
                "إعادة تعيين التذكيرات",
                "重置提醒事项",
            ),
            false,
            p,
            move |_| match sidecars::reset_or_regrant("reminders") {
                Ok(()) => {}
                Err(err) => reminder_reset_hint.set(Some((false, err))),
            },
        )],
    );
    let mut reset_hint = hint;
    let reset_row = action_row(
        rtl,
        8.,
        vec![
            action_button(
                tr(
                    lang,
                    "Reset Accessibility",
                    "بازنشانی دسترس‌پذیری",
                    "إعادة تعيين إمكانية الوصول",
                    "重置辅助功能",
                ),
                false,
                p,
                move |_| match sidecars::reset_or_regrant("accessibility") {
                    Ok(()) => {}
                    Err(err) => reset_hint.set(Some((false, err))),
                },
            ),
            action_button(
                tr(
                    lang,
                    "Reset Screen Recording",
                    "بازنشانی ضبط صفحه",
                    "إعادة تعيين تسجيل الشاشة",
                    "重置屏幕录制",
                ),
                false,
                p,
                move |_| match sidecars::reset_or_regrant("screen_recording") {
                    Ok(()) => {}
                    Err(err) => reset_hint.set(Some((false, err))),
                },
            ),
            action_button(
                tr(
                    lang,
                    "Reset Microphone",
                    "بازنشانی میکروفون",
                    "إعادة تعيين الميكروفون",
                    "重置麦克风",
                ),
                false,
                p,
                move |_| match sidecars::reset_or_regrant("microphone") {
                    Ok(()) => {}
                    Err(err) => reset_hint.set(Some((false, err))),
                },
            ),
            action_button(
                tr(
                    lang,
                    "Reset Input",
                    "بازنشانی ورودی",
                    "إعادة تعيين الإدخال",
                    "重置输入监控",
                ),
                false,
                p,
                move |_| match sidecars::reset_or_regrant("input_monitoring") {
                    Ok(()) => {}
                    Err(err) => reset_hint.set(Some((false, err))),
                },
            ),
        ],
    );
    let mut refresh_header = refresh;
    let mut relaunch_hint = hint;
    let relaunch_click = move |_: Event<PressEventData>| {
        if let Err(err) = sidecars::relaunch_current_bundle() {
            relaunch_hint.set(Some((false, err)));
        }
    };

    let identity = value.get("identity").cloned().unwrap_or_else(|| json!({}));
    let warnings: Vec<String> = value
        .get("warnings")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let bundle_id = identity
        .get("bundle_id")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let version = identity
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let inside_app = identity
        .get("inside_app")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let executable = identity
        .get("executable_path")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let signature = identity
        .get("signature")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let adhoc = signature
        .get("adhoc")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let authorities = signature
        .get("authorities")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let requirement = signature
        .get("designated_requirement")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let identity_text = format!(
        "bundle={bundle_id} version={version} inside_app={inside_app}\nexe={executable}\nsigner={}\nrequirement={}",
        if adhoc {
            "ad-hoc (grants reset on rebuild)".to_owned()
        } else if authorities.is_empty() {
            "signed".to_owned()
        } else {
            authorities
        },
        requirement
    );
    let mut identity_card = card(p)
        .spacing(6.)
        .child(card_title(
            tr(
                lang,
                "Bundle & signature",
                "بسته و امضا",
                "الحزمة والتوقيع",
                "应用包与签名",
            ),
            p,
            lang,
        ))
        .child(
            label()
                .text(identity_text)
                .font_family("Menlo")
                .font_size(10.5)
                .color(p.text)
                .max_lines(5)
                .text_align(align)
                .width(Size::fill()),
        );
    if !warnings.is_empty() {
        identity_card = identity_card.child(
            label()
                .text(warnings.join("\n"))
                .font_family(ui_font(lang))
                .font_size(11.)
                .color(p.signal)
                .max_lines(4)
                .text_align(align)
                .width(Size::fill()),
        );
    }
    let mut out = rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Permissions", "دسترسی‌ها", "الأذونات", "权限"),
            tr(
                lang,
                "These checks and probes run in the AlterC.app process itself. Use Grant to make macOS list AlterC; then return here. Screen Recording takes effect after Relaunch AlterC.",
                "این بررسی‌ها و پروب‌ها داخل خود پردازش AlterC.app اجرا می‌شوند. با Grant، AlterC در macOS ثبت می‌شود؛ بعد به همین صفحه برگرد. Screen Recording بعد از Relaunch AlterC اعمال می‌شود.",
                "تُنفَّذ هذه الفحوص والاختبارات داخل عملية AlterC.app نفسها. استخدم Grant لإضافة AlterC في macOS ثم ارجع هنا. يسري تسجيل الشاشة بعد إعادة تشغيل AlterC.",
                "这些检查和探针直接在 AlterC.app 进程里运行。点“授权”让 macOS 列出 AlterC，然后回到这里。屏幕录制需要重启 AlterC 后生效。",
            ),
            p,
            lang,
        ))
        .child(identity_card)
        .child(
            rect()
                .width(Size::fill())
                .spacing(8.)
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Screen Recording, Accessibility and Microphone refresh automatically while this page is open and whenever AlterC becomes active.",
                            "Screen Recording، Accessibility و Microphone تا وقتی این صفحه باز است و هر بار AlterC فعال شود خودکار به‌روز می‌شوند.",
                            "يتحدّث تسجيل الشاشة وإمكانية الوصول والميكروفون تلقائيًا ما دامت هذه الصفحة مفتوحة وعند تنشيط AlterC.",
                            "只要此页面打开，屏幕录制、辅助功能和麦克风状态就会自动刷新，AlterC 回到前台时也会刷新。",
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.)
                        .color(p.faint)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(action_row(
                    rtl,
                    8.,
                    vec![
                        action_button(
                            tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                            false,
                            p,
                            move |_| refresh_header(),
                        ),
                        action_button(
                            tr(
                                lang,
                                "Relaunch AlterC",
                                "اجرای مجدد AlterC",
                                "إعادة تشغيل AlterC",
                                "重启 AlterC",
                            ),
                            true,
                            p,
                            relaunch_click,
                        ),
                    ],
                )),
        );
    if let Some((ok, text)) = hint.read().clone() {
        out = out.child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(9., 12., 9., 12.))
                .spacing(8.)
                .background(if ok { p.signal_soft } else { p.surface_2 })
                .corner_radius(squircle(9., 0.3))
                .child(
                    label()
                        .text(bidi_ui_text(&text, lang))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                ),
        );
    }
    out = out
        .child(permission_row(
            "Screen Recording",
            format!(
                "{} · probe {}",
                permission_word_ok(screen, lang),
                if screen_probe { "ok" } else { "failed" }
            ),
            screen && screen_probe,
            p,
            lang,
            screen_button,
        ))
        .child(permission_row(
            "Accessibility",
            format!(
                "{} · probe {}",
                permission_word_ok(ax, lang),
                if ax_probe { "ok" } else { "failed" }
            ),
            ax && ax_probe,
            p,
            lang,
            ax_button,
        ))
        .child(permission_row(
            "Microphone",
            format!(
                "{} · probe {}",
                mic_label,
                if mic_probe { "ok" } else { "not run" }
            ),
            mic_raw == 3 && mic_probe,
            p,
            lang,
            mic_button,
        ))
        .child(permission_row(
            "Input Monitoring",
            format!(
                "{} · probe {}",
                permission_word_ok(input_ok, lang),
                if input_probe { "ok" } else { "failed" }
            ),
            input_ok && input_probe,
            p,
            lang,
            input_button,
        ))
        .child(permission_row(
            "Reminders",
            reminders_label,
            matches!(reminders_raw, 3 | 4),
            p,
            lang,
            reminders_button,
        ))
        .child(reset_row)
        .child(reminder_reset_row)
        .child(
            card(p).spacing(4.).child(
                label()
                    .text(bidi_ui_text(
                        &format!(
                            "accessibility: {}\nscreen_recording: {}\nmicrophone: {}\ninput_monitoring: {}\nreminders: {}",
                            probe_detail("accessibility"),
                            probe_detail("screen_recording"),
                            probe_detail("microphone"),
                            probe_detail("input_monitoring"),
                            value
                                .pointer("/permissions/reminders/detail")
                                .and_then(Value::as_str)
                                .unwrap_or(""),
                        ),
                        lang,
                    ))
                    .font_family("Menlo")
                    .font_size(10.0)
                    .color(p.faint)
                    .max_lines(6)
                    .text_align(align)
                    .width(Size::fill()),
            ),
        )
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Autonomy", "خودمختاری", "الاستقلالية", "自主执行"),
                    p,
                    lang,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "Fully autonomous. After you send a prompt, the planner calls tools directly without per-step confirmation. Press Stop in the composer or on the mini puck to interrupt; permission failures stop the run and appear in the report.",
                        "کاملاً خودمختار. بعد از فرستادن درخواست، پلنر بدون تأیید مرحله‌به‌مرحله ابزارها را صدا می‌زند. برای قطع، دکمهٔ Stop در ورودی یا روی قرص کوچک را بزن؛ خطای دسترسی اجرا را متوقف و در گزارش نشان می‌دهد.",
                        "مستقل بالكامل. بعد إرسال الطلب يستدعي المخطط الأدوات مباشرة دون تأكيد لكل خطوة. اضغط إيقاف في مربع الإدخال أو على القرص المصغّر للمقاطعة؛ أخطاء الأذونات توقف التنفيذ وتظهر في التقرير.",
                        "完全自主。发送提示后，规划模型会直接调用工具，无需逐步确认。按输入框或迷你胶囊上的停止键可中断；权限失败会中止任务并显示在报告里。",
                    ),
                    p,
                    lang,
                )),
        );
    out
}

// --- MCP ----------------------------------------------------------------------

fn mcp_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let enabled = config.mcp.enabled;
    let mut copied = use_state(|| false);
    let command_path = sidecars::mcp_binary_path()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/path/to/AlterC.app/Contents/MacOS/alterc-mcp".to_owned());
    let snippet = format!(
        "{{\n  \"mcpServers\": {{\n    \"alterc\": {{\n      \"command\": \"{}\",\n      \"args\": []\n    }}\n  }}\n}}",
        command_path.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let snippet_for_copy = snippet.clone();
    let mut snippet_box = rect()
        .width(Size::fill())
        .background(p.code_bg)
        .corner_radius(10.)
        .padding(Gaps::new(12., 14., 12., 14.))
        .spacing(3.);
    for (i, line) in snippet.lines().enumerate() {
        snippet_box = snippet_box.child(
            label()
                .key(i)
                .text(line.to_owned())
                .font_family("Menlo")
                .font_size(11.)
                .color(p.code_text)
                .text_align(TextAlign::Left)
                .width(Size::fill()),
        );
    }

    let enable_content = rect()
        .spacing(3.)
        .child(card_title(
            tr(
                lang,
                "Enable MCP server",
                "فعال‌سازی سرور MCP",
                "تفعيل خادم MCP",
                "启用 MCP 服务",
            ),
            p,
            lang,
        ))
        .child(card_note(
            if enabled {
                tr(
                    lang,
                    "Enabled — alterc-mcp answers initialize/tools/list/tools/call.",
                    "فعال است — alterc-mcp به initialize/tools/list/tools/call جواب می‌دهد.",
                    "مفعّل — يجيب alterc-mcp على initialize/tools/list/tools/call.",
                    "已启用 — alterc-mcp 会响应 initialize/tools/list/tools/call。",
                )
            } else {
                tr(
                    lang,
                    "Disabled — harnesses get a clear refusal until this is on.",
                    "خاموش است — هارنس‌ها تا روشن‌شدن پاسخ رد روشن می‌گیرند.",
                    "متوقف — تتلقى المنصّات رفضًا واضحًا حتى التفعيل.",
                    "已关闭 — 代理框架会收到明确的拒绝。",
                )
            },
            p,
            lang,
        ))
        .into_element();

    let harness_content = card_title(
        tr(
            lang,
            "Harness configuration",
            "پیکربندی هارنس",
            "إعداد المنصّة",
            "代理配置",
        ),
        p,
        lang,
    )
    .into_element();

    rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Agents & MCP", "ایجنت‌ها و MCP", "الوكلاء و MCP", "代理与 MCP"),
            tr(
                lang,
                "AlterC can serve agent harnesses through the local alterc-mcp stdio server. It is off until you enable it here; while off, the server refuses requests.",
                "AlterC می‌تواند از طریق سرور محلی alterc-mcp روی stdio به هارنس‌های ایجنت سرویس بدهد. تا اینجا روشن نکنی خاموش است و درخواست‌ها را رد می‌کند.",
                "يستطيع AlterC خدمة منصّات الوكلاء عبر خادم alterc-mcp المحلي على stdio. يظل متوقفًا حتى تفعّله هنا؛ وحينها يرفض الطلبات.",
                "AlterC 可以通过本地 alterc-mcp（stdio）服务代理框架。默认关闭；关闭时会明确拒绝请求。",
            ),
            p,
            lang,
        ))
        .child(
            card(p).child(split_row(
                rtl,
                10.,
                enable_content,
                pill_button(
                    if enabled {
                        tr(lang, "On", "روشن", "مفعّل", "开")
                    } else {
                        tr(lang, "Off", "خاموش", "متوقف", "关")
                    },
                    enabled,
                    p,
                    move |_| {
                        config_store::update(move |cfg| cfg.mcp.enabled = !enabled);
                    },
                )
                .into_element(),
            )),
        )
        .child(
            card(p)
                .child(split_row(
                    rtl,
                    8.,
                    harness_content,
                    action_button(
                        if *copied.read() {
                            tr(lang, "Copied", "کپی شد", "تم النسخ", "已复制")
                        } else {
                            tr(lang, "Copy JSON", "کپی JSON", "نسخ JSON", "复制 JSON")
                        },
                        false,
                        p,
                        move |_| {
                            let _ = sidecars::copy_to_clipboard(&snippet_for_copy);
                            copied.set(true);
                        },
                    )
                    .into_element(),
                ))
                .child(snippet_box)
                .child(card_note(
                    tr(
                        lang,
                        "Tools: scan_window, ax_windows, app_launch, click_text, type_text, press_key, wait_text, open_url, open_settings, set_appearance, list_recipes. The server runs on demand over stdio; nothing is exposed on a network port.",
                        "ابزارها: scan_window، ax_windows، app_launch، click_text، type_text، press_key، wait_text، open_url، open_settings، set_appearance، list_recipes. سرور به‌صورت on-demand روی stdio اجرا می‌شود و هیچ پورتی باز نیست.",
                        "الأدوات: scan_window، ax_windows، app_launch، click_text، type_text، press_key، wait_text، open_url، open_settings، set_appearance، list_recipes. يعمل الخادم عند الطلب عبر stdio؛ لا منفذ شبكي مفتوح.",
                        "工具：scan_window、ax_windows、app_launch、click_text、type_text、press_key、wait_text、open_url、open_settings、set_appearance、list_recipes。服务按需通过 stdio 运行，不开放任何网络端口。",
                    ),
                    p,
                    lang,
                )),
        )
}

// --- Privacy ------------------------------------------------------------------

fn content_copy(text: &str, _lang: Lang) -> String {
    if text.chars().any(is_rtl_char) && content_align(text, _lang) == TextAlign::Right {
        isolate_latin_runs(text)
    } else if text.chars().any(is_rtl_char) && text.starts_with(|c: char| c.is_ascii_alphabetic()) {
        // Mixed technical prefixes (`ALTREC:`, `TOOL ...`) keep the LTR base,
        // but isolate RTL sentence content after the prefix when needed.
        isolate_latin_runs(text)
    } else {
        text.to_owned()
    }
}

/// Add zero-width break opportunities inside very long unbroken tokens so a
/// log line wraps instead of clipping past the card edge.
fn soft_break_tokens(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut run = 0usize;
    for ch in line.chars() {
        if ch.is_whitespace() {
            run = 0;
            out.push(ch);
        } else {
            if run >= 44 {
                out.push('\u{200B}');
                run = 0;
            }
            out.push(ch);
            run += 1;
        }
    }
    out
}

fn log_line_element(raw: String, p: Palette, lang: Lang) -> Element {
    let rtl_ui = is_rtl(lang);
    // Transcript lines with a Latin role prefix and an RTL sentence are laid
    // out as [role][paragraph] so the Persian body is properly right-aligned
    // instead of inheriting an LTR base from `ALTREC:` / `YOU:`.
    let split_prefix = |prefix: &str| -> Option<(String, String)> {
        let rest = raw.strip_prefix(prefix)?;
        let body = rest.trim_start_matches(':').trim().to_owned();
        if body.chars().any(is_rtl_char) {
            Some((prefix.trim_end_matches(':').to_owned(), body))
        } else {
            None
        }
    };
    if let Some((prefix, body)) = split_prefix("ALTREC:").or_else(|| split_prefix("YOU:")) {
        let role = label()
            .text(prefix)
            .font_family("Menlo")
            .font_size(9.5)
            .line_height(15.0 / 9.5)
            .color(p.faint)
            .into_element();
        let body_label = label()
            .text(soft_break_tokens(&isolate_latin_runs(&body)))
            .font_family(ui_font(lang))
            .font_size(11.5)
            .line_height(18.0 / 11.5)
            .color(p.text)
            .text_align(TextAlign::Right)
            .max_lines(2)
            .text_overflow(TextOverflow::Ellipsis)
            .width(Size::fill())
            .into_element();
        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Start)
            .spacing(8.);
        if rtl_ui {
            row = row
                .child(rect().width(Size::flex(1.)).child(body_label))
                .child(role);
        } else {
            row = row
                .child(role)
                .child(rect().width(Size::flex(1.)).child(body_label));
        }
        return row.into_element();
    }
    let text = content_copy(&raw, lang);
    let rtl_content = content_align(&text, lang) == TextAlign::Right;
    let font = if text.chars().any(is_rtl_char) {
        ui_font(lang)
    } else {
        "Menlo"
    };
    let color = if text.starts_with("ALTREC:") || text.starts_with("YOU:") {
        p.text
    } else {
        p.muted
    };
    label()
        .text(soft_break_tokens(&text))
        .font_family(font)
        .font_size(10.5)
        .line_height(16.0 / 10.5)
        .color(color)
        .text_align(if rtl_content {
            TextAlign::Right
        } else {
            TextAlign::Left
        })
        .max_lines(2)
        .text_overflow(TextOverflow::Ellipsis)
        .width(Size::fill())
        .into_element()
}

fn history_timeline(session: &config_store::HistorySession, lang: Lang) -> Option<String> {
    let mut events: Vec<String> = session
        .lines
        .iter()
        .filter(|line| {
            line.starts_with("WAIT ")
                || line.starts_with("WAKE ")
                || line.starts_with("CHANGE ")
                || line.starts_with("PAUSED")
                || line.starts_with("ROUTE ")
        })
        .map(|line| sidecars::truncate(line, 96))
        .collect();
    if events.is_empty() {
        if let Some(wait) = &session.interaction.wait {
            events.push(format!("WAIT {}", wait.reason));
        }
        if let Some(wake) = &session.interaction.last_wake {
            events.push(format!("WAKE {}", wake.reason.label()));
        }
    }
    if events.is_empty() {
        return None;
    }
    let label = tr(lang, "Timeline", "خط زمانی", "الخط الزمني", "时间线");
    Some(format!("{label}: {}", events.join(" → ")))
}

fn session_meta(session: &config_store::HistorySession, lang: Lang) -> String {
    let tool_calls = session
        .lines
        .iter()
        .filter(|l| l.starts_with("TOOL "))
        .count();
    let planner_steps = session
        .lines
        .iter()
        .filter(|l| l.starts_with("STEP "))
        .count();
    let time = isolate_ltr(&format!("{:.2}s", session.elapsed_ms as f64 / 1000.0));
    let tools = isolate_ltr(&tool_calls.to_string());
    let steps = isolate_ltr(&planner_steps.to_string());
    let base = crate::catalog::t("history.meta", lang)
        .replace("{time}", &time)
        .replace("{tools}", &tools)
        .replace("{steps}", &steps);
    match &session.state {
        Some(state) => {
            let mut extra = format!("{base} · state={}", state.label());
            if let Some(skill) = &session.skill_id {
                extra.push_str(&format!(" · skill={skill}"));
            }
            extra
        }
        None => base,
    }
}

fn privacy_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let mut history_count = use_state(|| config_store::load_history().sessions.len());
    let mut revision = use_state(|| 0u32);
    let _rev = *revision.read();
    let save = config.privacy.save_history;
    let show_logs = config.privacy.show_logs;
    let history = config_store::load_history();
    let sessions: Vec<config_store::HistorySession> = history.sessions.into_iter().rev().collect();
    let data_path = config_store::data_dir().to_string_lossy().into_owned();

    let save_content = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(3.)
        .child(card_title(
            tr(
                lang,
                "Save local session history",
                "ذخیرهٔ تاریخچهٔ محلی",
                "حفظ سجل الجلسات المحلي",
                "保存本地会话历史",
            ),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "Stores prompts, replies, and tool logs locally. Nothing is uploaded.",
                "درخواست‌ها، پاسخ‌ها و لاگ ابزارها را محلی ذخیره می‌کند. چیزی آپلود نمی‌شود.",
                "يحفظ الطلبات والردود وسجلات الأدوات محليًا. لا يُرفع شيء.",
                "在本地保存提示、回复和工具日志，不上传任何内容。",
            ),
            p,
            lang,
        ))
        .into_element();
    let save_row = setting_block(p, true).child(split_row(
        rtl,
        12.,
        save_content,
        pill_button(
            if save {
                tr(lang, "On", "روشن", "مفعّل", "开")
            } else {
                tr(lang, "Off", "خاموش", "متوقف", "关")
            },
            save,
            p,
            move |_| {
                config_store::update(move |cfg| cfg.privacy.save_history = !save);
            },
        )
        .into_element(),
    ));

    let logs_content = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(3.)
        .child(card_title(
            tr(
                lang,
                "Show request logs",
                "نمایش لاگ درخواست‌ها",
                "عرض سجلات الطلبات",
                "显示请求日志",
            ),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "When on, each saved request is listed below with its reply and step-by-step tool log. Off by default; the floating panel shows only the final human-readable report. Requires session history.",
                "وقتی روشن باشد، هر درخواست ذخیره‌شده با پاسخ و لاگ گام‌به‌گام ابزارها پایین همین بخش نمایش داده می‌شود. پیش‌فرض خاموش است؛ پنل شناور فقط گزارش نهایی و قابل‌فهم را نشان می‌دهد. به ذخیرهٔ تاریخچه نیاز دارد.",
                "عند التفعيل، يظهر كل طلب محفوظ أدناه مع ردّه وسجل الأدوات خطوة بخطوة. متوقف افتراضيًا؛ اللوح العائم يعرض التقرير النهائي فقط. يتطلب حفظ السجل.",
                "开启后，下方会列出每个已保存请求及其回复和逐步工具日志。默认关闭；浮动面板只显示最终报告。需要开启会话历史。",
            ),
            p,
            lang,
        ))
        .into_element();
    let logs_row = setting_block(p, true).child(split_row(
        rtl,
        12.,
        logs_content,
        pill_button(
            if show_logs {
                tr(lang, "On", "روشن", "مفعّل", "开")
            } else {
                tr(lang, "Off", "خاموش", "متوقف", "关")
            },
            show_logs,
            p,
            move |_| {
                config_store::update(move |cfg| cfg.privacy.show_logs = !show_logs);
            },
        )
        .into_element(),
    ));

    let count_path = rect()
        .width(Size::fill())
        .min_width(Size::px(0.))
        .spacing(3.)
        .child(
            label()
                .text(crate::i18n::format_count(*history_count.read(), lang))
                .font_family(ui_font(lang))
                .font_size(12.5)
                .line_height(19.0 / 12.5)
                .font_weight(FontWeight::MEDIUM)
                .color(p.text)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(
            label()
                .text(isolate_ltr(&data_path))
                .font_family("Menlo")
                .font_size(10.)
                .line_height(15.0 / 10.)
                .color(p.faint)
                .text_align(align)
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .width(Size::fill()),
        )
        .into_element();
    let clear_history = action_button(
        tr(
            lang,
            "Clear history",
            "پاک کردن تاریخچه",
            "مسح السجل",
            "清除历史",
        ),
        false,
        p,
        move |_| {
            config_store::clear_history();
            history_count.set(0);
            let next = revision.read().wrapping_add(1);
            revision.set(next);
        },
    )
    .into_element();
    let meta_row =
        setting_block(p, !show_logs).child(split_row(rtl, 12., count_path, clear_history));

    let mut out = rect()
        .spacing(0.)
        .child(section_header(
            tr(
                lang,
                "History & logs",
                "تاریخچه و لاگ‌ها",
                "السجل والسجلات",
                "历史与日志",
            ),
            tr(
                lang,
                "Local history, request logs, clear controls, and where AlterC keeps its files.",
                "تاریخچهٔ محلی، لاگ درخواست‌ها، کنترل‌های پاک‌سازی و مسیر فایل‌های AlterC.",
                "سجل محلي وسجلات الطلبات وأدوات مسح واضحة ومواقع ملفات AlterC.",
                "本地历史、请求日志、清除按钮，以及 AlterC 文件存放位置。",
            ),
            p,
            lang,
        ))
        .child(save_row)
        .child(logs_row)
        .child(meta_row);

    if !show_logs && !sessions.is_empty() {
        let mut recent = rect().width(Size::fill()).vertical().spacing(0.);
        for (i, session) in sessions.iter().take(4).enumerate() {
            let prompt = summarize_prompt(&session.prompt);
            let summary = session.summary.clone();
            let mut item = rect()
                .width(Size::fill())
                .vertical()
                .spacing(3.)
                .padding(Gaps::new(10., 0., 10., 0.))
                .child(
                    label()
                        .text(crate::i18n::format_date(session.at_epoch, lang))
                        .font_family(ui_font(lang))
                        .font_size(10.5)
                        .line_height(16.0 / 10.5)
                        .color(p.faint)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(soft_break_tokens(&content_copy(&prompt, lang)))
                        .font_family(text_font(&prompt, lang))
                        .font_size(12.)
                        .line_height(19.0 / 12.)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.text)
                        .text_align(content_align(&prompt, lang))
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(soft_break_tokens(&content_copy(&summary, lang)))
                        .font_family(text_font(&summary, lang))
                        .font_size(11.5)
                        .line_height(18.0 / 11.5)
                        .color(p.muted)
                        .text_align(content_align(&summary, lang))
                        .max_lines(3)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill()),
                );
            if let Some(timeline) = history_timeline(session, lang) {
                item = item.child(
                    label()
                        .text(bidi_ui_text(&timeline, lang))
                        .font_family(ui_font(lang))
                        .font_size(10.5)
                        .line_height(16.0 / 10.5)
                        .color(if session.can_resume() {
                            p.signal
                        } else {
                            p.faint
                        })
                        .text_align(align)
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill()),
                );
            }
            {
                let prompt_for_run = prompt.clone();
                let resume_id = session.id.clone();
                let resume_prompt = session.prompt.clone();
                let mut run_buttons = Vec::new();
                if session.can_resume() && !resume_id.is_empty() {
                    run_buttons.push(action_button(
                        tr(lang, "Resume", "ادامه", "استئناف", "继续"),
                        false,
                        p,
                        move |_| {
                            crate::request_resume_session(resume_id.clone(), resume_prompt.clone());
                        },
                    ));
                }
                run_buttons.push(action_button(
                    tr(lang, "Run again", "اجرای دوباره", "تشغيل مجددًا", "再次运行"),
                    false,
                    p,
                    move |_| {
                        crate::request_run_again(prompt_for_run.clone());
                    },
                ));
                if session.can_teach() {
                    run_buttons.push(action_button(
                        tr(
                            lang,
                            "Teach from this",
                            "آموزش از این",
                            "علّم من هذا",
                            "据此示教",
                        ),
                        false,
                        p,
                        move |_| match start_settings_teach() {
                            Ok(()) => {}
                            Err(err) => set_skill_notice(false, err),
                        },
                    ));
                }
                item = item.child(action_row(rtl, 8., run_buttons));
            }
            if i + 1 < sessions.len().min(4) {
                item = item.border(
                    Border::new()
                        .fill(p.border)
                        .width(BorderWidth {
                            top: 0.,
                            right: 0.,
                            bottom: 1.,
                            left: 0.,
                        })
                        .alignment(BorderAlignment::Inner),
                );
            }
            recent = recent.child(item.key(i));
        }
        out = out.child(
            rect()
                .width(Size::fill())
                .vertical()
                .spacing(0.)
                .padding(Gaps::new(14., 0., 4., 0.))
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Recent replies",
                            "پاسخ‌های اخیر",
                            "الردود الأخيرة",
                            "最近回复",
                        ))
                        .font_family(ui_font(lang))
                        .font_size(12.)
                        .line_height(18.0 / 12.)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(recent),
        );
    }

    if show_logs {
        let logs_panel = if !save {
            setting_block(p, false).child(card_note(
                tr(
                    lang,
                    "Session history is off, so new requests are not logged. Turn on “Save local session history” to collect logs.",
                    "تاریخچه خاموش است، پس درخواست‌های جدید لاگ نمی‌شوند. برای جمع‌آوری لاگ «ذخیرهٔ تاریخچهٔ محلی» را روشن کن.",
                    "سجل الجلسات متوقف، لذا لا تُسجَّل الطلبات الجديدة. شغّل «حفظ سجل الجلسات المحلي» لجمع السجلات.",
                    "会话历史已关闭，新请求不会记录日志。开启“保存本地会话历史”后才会收集日志。",
                ),
                p,
                lang,
            ))
        } else if sessions.is_empty() {
            setting_block(p, false).child(card_note(
                tr(
                    lang,
                    "No saved requests yet. The next prompt will appear here with its full tool log.",
                    "هنوز درخواست ذخیره‌شده‌ای نیست. درخواست بعدی با لاگ کامل ابزارها اینجا نمایش داده می‌شود.",
                    "لا طلبات محفوظة بعد. سيظهر الطلب التالي هنا مع سجل الأدوات الكامل.",
                    "还没有已保存的请求。下一次提示会连同完整工具日志显示在这里。",
                ),
                p,
                lang,
            ))
        } else {
            let mut list = rect()
                .width(Size::fill())
                .vertical()
                .spacing(10.)
                .padding(Gaps::new(14., 0., 4., 0.))
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Request logs",
                            "لاگ درخواست‌ها",
                            "سجلات الطلبات",
                            "请求日志",
                        ))
                        .font_family(ui_font(lang))
                        .font_size(13.)
                        .line_height(20.0 / 13.)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                );
            for (idx, session) in sessions.iter().take(30).enumerate() {
                let meta = session_meta(session, lang);
                let summary = session.summary.clone();
                let prompt = session.prompt.clone();
                let mut entry = rect()
                    .key(idx)
                    .width(Size::fill())
                    .background(p.surface)
                    .border(
                        Border::new()
                            .fill(p.border)
                            .width(1.)
                            .alignment(BorderAlignment::Inner),
                    )
                    .corner_radius(10.)
                    .padding(Gaps::new(12., 14., 12., 14.))
                    .spacing(6.)
                    .child(
                        label()
                            .text(crate::i18n::format_date(session.at_epoch, lang))
                            .font_family(ui_font(lang))
                            .font_size(10.5)
                            .line_height(16.0 / 10.5)
                            .color(p.faint)
                            .text_align(align)
                            .width(Size::fill()),
                    )
                    .child(
                        label()
                            .text(soft_break_tokens(&content_copy(&prompt, lang)))
                            .font_family(text_font(&prompt, lang))
                            .font_size(13.)
                            .line_height(20.0 / 13.)
                            .font_weight(FontWeight::MEDIUM)
                            .color(p.text)
                            .text_align(content_align(&prompt, lang))
                            .width(Size::fill()),
                    )
                    .child(
                        label()
                            .text(soft_break_tokens(&content_copy(&summary, lang)))
                            .font_family(text_font(&summary, lang))
                            .font_size(12.)
                            .line_height(19.0 / 12.)
                            .color(p.muted)
                            .text_align(content_align(&summary, lang))
                            .max_lines(4)
                            .text_overflow(TextOverflow::Ellipsis)
                            .width(Size::fill()),
                    )
                    .child({
                        let prompt_for_run = session.prompt.clone();
                        let resume_id = session.id.clone();
                        let resume_prompt = session.prompt.clone();
                        let mut buttons = Vec::new();
                        if session.can_resume() && !resume_id.is_empty() {
                            buttons.push(action_button(
                                tr(lang, "Resume", "ادامه", "استئناف", "继续"),
                                false,
                                p,
                                move |_| {
                                    crate::request_resume_session(
                                        resume_id.clone(),
                                        resume_prompt.clone(),
                                    );
                                },
                            ));
                        }
                        buttons.push(action_button(
                            tr(lang, "Run again", "اجرای دوباره", "تشغيل مجددًا", "再次运行"),
                            false,
                            p,
                            move |_| {
                                crate::request_run_again(prompt_for_run.clone());
                            },
                        ));
                        if session.can_teach() {
                            buttons.push(action_button(
                                tr(
                                    lang,
                                    "Teach from this",
                                    "آموزش از این",
                                    "علّم من هذا",
                                    "据此示教",
                                ),
                                false,
                                p,
                                move |_| match start_settings_teach() {
                                    Ok(()) => {}
                                    Err(err) => set_skill_notice(false, err),
                                },
                            ));
                        }
                        action_row(rtl, 8., buttons)
                    })
                    .child(
                        label()
                            .text(bidi_ui_text(&meta, lang))
                            .font_family(ui_font(lang))
                            .font_size(10.5)
                            .line_height(16.0 / 10.5)
                            .color(p.faint)
                            .text_align(align)
                            .width(Size::fill()),
                    );
                if let Some(timeline) = history_timeline(session, lang) {
                    entry = entry.child(
                        label()
                            .text(bidi_ui_text(&timeline, lang))
                            .font_family(ui_font(lang))
                            .font_size(10.5)
                            .line_height(16.0 / 10.5)
                            .color(if session.can_resume() {
                                p.signal
                            } else {
                                p.faint
                            })
                            .text_align(align)
                            .max_lines(2)
                            .text_overflow(TextOverflow::Ellipsis)
                            .width(Size::fill()),
                    );
                }
                let max_lines = 120usize;
                let mut log_box = rect()
                    .width(Size::fill())
                    .vertical()
                    .spacing(4.)
                    .padding(Gaps::new(10., 12., 10., 12.))
                    .background(p.bg)
                    .border(
                        Border::new()
                            .fill(p.border)
                            .width(1.)
                            .alignment(BorderAlignment::Inner),
                    )
                    .corner_radius(8.);
                for (line_idx, line) in session.lines.iter().take(max_lines).enumerate() {
                    log_box = log_box.child(
                        rect()
                            .key(1000 + line_idx)
                            .width(Size::fill())
                            .child(log_line_element(line.clone(), p, lang)),
                    );
                }
                if session.lines.len() > max_lines {
                    let n = isolate_ltr(&(session.lines.len() - max_lines).to_string());
                    log_box = log_box.child(
                        label()
                            .text(bidi_ui_text(
                                &crate::catalog::t("history.more_lines", lang).replace("{n}", &n),
                                lang,
                            ))
                            .font_family(ui_font(lang))
                            .font_size(10.5)
                            .line_height(16.0 / 10.5)
                            .color(p.faint)
                            .text_align(align)
                            .width(Size::fill()),
                    );
                }
                entry = entry.child(log_box);
                list = list.child(entry);
            }
            list
        };
        out = out.child(logs_panel);
    }

    let path_text = isolate_ltr(&format!("{data_path}/config.json"));
    let secrets_line = format!(
        "{} · {} · {}",
        bidi_ui_text(
            tr(
                lang,
                "Secrets: macOS Keychain service",
                "کلیدها: سرویس Keychain مک",
                "الأسرار: خدمة Keychain على macOS",
                "密钥：macOS Keychain 服务",
            ),
            lang,
        ),
        isolate_ltr("xyz.altermode.alterc"),
        bidi_ui_text(
            tr(
                lang,
                "No telemetry, no cookies, no auto model downloads.",
                "بدون تله‌متری، بدون کوکی، بدون دانلود خودکار مدل.",
                "لا تتبّع ولا كوكيز ولا تنزيل تلقائي للنماذج.",
                "无遥测、无 Cookie、不自动下载模型。",
            ),
            lang,
        )
    );
    out.child(
        setting_block(p, false)
            .child(card_title(
                tr(lang, "Other data", "سایر داده‌ها", "بيانات أخرى", "其他数据"),
                p,
                lang,
            ))
            .child(
                label()
                    .text(path_text)
                    .font_family("Menlo")
                    .font_size(10.5)
                    .line_height(16.0 / 10.5)
                    .color(p.muted)
                    .text_align(align)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .width(Size::fill()),
            )
            .child(
                label()
                    .text(secrets_line)
                    .font_family(ui_font(lang))
                    .font_size(12.)
                    .line_height(18.0 / 12.)
                    .color(p.muted)
                    .text_align(align)
                    .width(Size::fill()),
            ),
    )
}

fn summarize_prompt(prompt: &str) -> String {
    alterc_core::summarize(prompt, 60)
}

// --- About --------------------------------------------------------------------

const TOTAL_ROUTER_BYTES_FALLBACK: u64 = 86 + 11_647_800 + 64_000_088;

fn skills_section(_config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let mut revision = use_state(|| 0u32);
    let _rev = *revision.read();
    let (store, load_errors) = config_store::load_skills();
    let (profile, profile_warning) = config_store::load_chess_profile();
    let recording = TEACH_RECORDER
        .lock()
        .ok()
        .map(|slot| slot.is_some())
        .unwrap_or(false);
    let notice = SKILL_NOTICE.lock().ok().and_then(|slot| slot.clone());
    let notice_body = notice.clone();
    let skills_root = config_store::skills_dir().to_string_lossy().into_owned();
    let traces_root = config_store::data_dir().join("traces");

    let mut rev_start = revision;
    let start_button = action_button(
        tr(
            lang,
            "Start Teach",
            "شروع ضبط آموزش",
            "بدء التعليم",
            "开始示教录制",
        ),
        true,
        p,
        move |_| {
            if let Err(err) = start_settings_teach() {
                set_skill_notice(false, err);
            }
            let next = rev_start.read().wrapping_add(1);
            rev_start.set(next);
        },
    );
    let mut rev_stop = revision;
    let stop_button = action_button_enabled(
        tr(
            lang,
            "Stop & save demo",
            "توقف و ذخیرهٔ دمو",
            "إيقاف وحفظ العرض",
            "停止并保存演示",
        ),
        false,
        recording,
        p,
        move |_| {
            match stop_settings_teach() {
                Ok(_) => {}
                Err(err) => set_skill_notice(false, err),
            }
            let next = rev_stop.read().wrapping_add(1);
            rev_stop.set(next);
        },
    );
    let mut rev_compile = revision;
    let compile_button = action_button(
        tr(
            lang,
            "Compile demo to Draft",
            "کامپایل دمو به پیش‌نویس",
            "تجميع العرض إلى مسودة",
            "编译演示为草稿",
        ),
        false,
        p,
        move |_| {
            if let Err(err) = compile_latest_demo() {
                set_skill_notice(false, err);
            }
            let next = rev_compile.read().wrapping_add(1);
            rev_compile.set(next);
        },
    );
    let mut rev_refresh = revision;
    let refresh_button = action_button(
        tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
        false,
        p,
        move |_| {
            let next = rev_refresh.read().wrapping_add(1);
            rev_refresh.set(next);
        },
    );

    let teach_card = card(p)
        .spacing(8.)
        .child(card_title(
            tr(lang, "Teach by demo", "آموزش با دمو", "التعليم بعرض", "通过演示示教"),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "Records global clicks/keys/app switches in AlterC.app (Accessibility + Input Monitoring), enriches them with AX role/label/identifier, and never stores secure-field characters or screenshots. A Demo starts as a redacted JSON trace; compile creates a Draft; only an independent Test & verify run with all-passing evidence promotes it to Verified.",
                "کلیک‌ها/کلیدها/تعویض اپ را داخل AlterC.app ضبط می‌کند (Accessibility + Input Monitoring)، با نقش/برچسب/شناسهٔ AX غنی می‌کند و هیچ کاراکتر فیلد امن یا اسکرین‌شاتی ذخیره نمی‌کند. دمو به‌صورت JSON redacted شروع می‌شود؛ کامپایل یک Draft می‌سازد و فقط اجرای مستقل Test & verify با شواهد کامل آن را Verified می‌کند.",
                "يسجّل النقرات/المفاتيح/تبديل التطبيقات داخل AlterC.app (إمكانية الوصول + مراقبة الإدخال)، ويثريه بنوع/عنوان/معرّف AX، ولا يحفظ أحرف الحقول الآمنة أو لقطات الشاشة. يبدأ العرض كـ JSON محرّر؛ والتجميع ينشئ مسودة، والتحقق المستقل الناجح فقط يرقّيها إلى Verified.",
                "在 AlterC.app 内录制全局点击/按键/应用切换（辅助功能 + 输入监控），补充 AX 角色/标签/标识符，绝不保存安全字段字符或截图。演示为脱敏 JSON；编译生成草稿，只有独立 Test & verify 且证据全部通过才变为 Verified。",
            ),
            p,
            lang,
        ))
        .child(card_note(
            format!("skills={} · traces={}", skills_root, traces_root.display()),
            p,
            lang,
        ))
        .child(action_row(
            rtl,
            8.,
            vec![start_button, stop_button, compile_button, refresh_button],
        ));

    if let Some((ok, text)) = notice_body.as_ref().cloned() {
        let note = label()
            .text(bidi_ui_text(&text, lang))
            .font_family(ui_font(lang))
            .font_size(11.5)
            .color(if ok { p.text } else { p.signal })
            .text_align(align)
            .width(Size::fill());
        // Stored as a card below.
        let _ = note;
    }

    let calibration_text = if profile.calibrated() {
        format!(
            "chess board calibration: {:.3},{:.3},{:.3},{:.3} (calibrated)",
            profile.regions.board.unwrap_or_default().x,
            profile.regions.board.unwrap_or_default().y,
            profile.regions.board.unwrap_or_default().w,
            profile.regions.board.unwrap_or_default().h,
        )
    } else {
        tr(
            lang,
            "chess board calibration: not set. Run `AlterC --calibrate-chess <x> <y> <w> <h>` once with the measured window-relative board rect; no coordinates are guessed.",
            "کالیبراسیون صفحهٔ شطرنج: تنظیم نشده. یک بار `AlterC --calibrate-chess <x> <y> <w> <h>` را با مستطیل نسبی اندازه‌گیری‌شدهٔ صفحه اجرا کن؛ هیچ مختصاتی حدس زده نمی‌شود.",
            "معايرة لوحة الشطرنج: غير مضبوطة. شغّل مرة `AlterC --calibrate-chess <x> <y> <w> <h>` بمستطيل اللوحة المقاس نسبيًا للنافذة؛ لا تُخمَّن الإحداثيات.",
            "国际象棋棋盘校准：未设置。请按实测的窗口内棋盘矩形运行一次 `AlterC --calibrate-chess <x> <y> <w> <h>`；不会猜测坐标。",
        )
        .to_owned()
    };

    let mut out = rect()
        .spacing(14.)
        .child(section_header(
            crate::catalog::t("section.skills", lang),
            tr(
                lang,
                "Declarative JSON skills with Draft/Verified status, Teach-by-demo recording, verify-before-store, and data-only built-in profiles. No model weights are bundled.",
                "مهارت‌های داده‌ای JSON با وضعیت Draft/Verified، ضبط Teach-by-demo، verify-before-store و پروفایل‌های داده‌محور داخلی. هیچ وزن مدلی در بسته نیست.",
                "مهارات JSON تصريحية بحالة مسودة/موثّق، تسجيل التعليم بعرض، التحقق قبل الحفظ، وملفات تعريف مبنية على البيانات فقط. لا توجد أوزان نماذج مضمّنة.",
                "声明式 JSON 技能（草稿/已验证）、演示示教录制、先验证后保存，以及纯数据内置配置。不捆绑模型权重。",
            ),
            p,
            lang,
        ))
        .child(teach_card);

    if let Some((ok, text)) = notice {
        out = out.child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(9., 12., 9., 12.))
                .background(if ok { p.signal_soft } else { p.surface_2 })
                .corner_radius(squircle(9., 0.3))
                .child(
                    label()
                        .text(bidi_ui_text(&text, lang))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                ),
        );
    }

    out = out.child(
        card(p)
            .spacing(6.)
            .child(card_title(
                tr(
                    lang,
                    "App profiles",
                    "پروفایل‌های اپ",
                    "ملفات التطبيقات",
                    "应用配置",
                ),
                p,
                lang,
            ))
            .child(card_note(calibration_text, p, lang))
            .child(card_note(
                profile_warning.unwrap_or_else(|| {
                    format!("profile: {} ({})", profile.name, profile.bundle_id)
                }),
                p,
                lang,
            )),
    );

    if !load_errors.is_empty() {
        out = out.child(card(p).child(card_note(
            format!(
                "{}: {}",
                tr(
                    lang,
                    "Skill load errors",
                    "خطاهای بارگذاری مهارت",
                    "أخطاء تحميل المهارات",
                    "技能加载错误"
                ),
                load_errors.join(" | ")
            ),
            p,
            lang,
        )));
    }
    if store.skills.is_empty() {
        out = out.child(card(p).child(card_note(
            tr(
                lang,
                "No skills installed yet. Start Teach, record a short task, stop, then compile.",
                "هنوز مهارتی نصب نشده. Teach را شروع کن، یک کار کوتاه ضبط کن، متوقف کن و بعد کامپایل کن.",
                "لا مهارات مثبتة بعد. ابدأ التعليم وسجّل مهمة قصيرة ثم أوقف وجمّع.",
                "尚未安装技能。开始示教录制，记录一个短任务，停止后编译。",
            ),
            p,
            lang,
        )));
    }

    for (index, skill) in store.skills.iter().enumerate() {
        let skill_id = skill.id.clone();
        let is_builtin = skill.source == alterc_core::skill::SkillSource::Builtin;
        let status_label = match skill.status {
            alterc_core::skill::SkillStatus::Draft => tr(lang, "DRAFT", "پیش‌نویس", "مسودة", "草稿"),
            alterc_core::skill::SkillStatus::Verified => {
                tr(lang, "VERIFIED", "تأییدشده", "موثّق", "已验证")
            }
            alterc_core::skill::SkillStatus::Disabled => {
                tr(lang, "DISABLED", "غیرفعال", "معطّل", "已停用")
            }
        };
        let params_label = if skill.params.is_empty() {
            tr(lang, "no parameters", "بدون پارامتر", "بلا معاملات", "无参数").to_owned()
        } else {
            skill
                .params
                .iter()
                .map(|param| format!("{}:{}", param.name, param.ty))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let meta = format!(
            "id={} · source={:?} · status={} · version={} · params={} · last_verified={}",
            skill.id,
            skill.source,
            status_label,
            skill.version,
            params_label,
            skill
                .last_verified_at
                .map(|t| t.to_string())
                .unwrap_or_else(|| "never".to_owned())
        );
        let mut card_node = card(p)
            .key(index)
            .spacing(6.)
            .child(card_title(
                format!("{} — {}", skill.name, status_label),
                p,
                lang,
            ))
            .child(card_note(skill.description.clone(), p, lang))
            .child(
                label()
                    .text(bidi_ui_text(&meta, lang))
                    .font_family("Menlo")
                    .font_size(10.)
                    .color(p.faint)
                    .text_align(align)
                    .width(Size::fill()),
            );

        let mut buttons: Vec<Button> = Vec::new();
        let mut rev_export = revision;
        let export_result = store.export_json(&skill_id);
        buttons.push(action_button(
            tr(lang, "Export", "خروجی", "تصدير", "导出"),
            false,
            p,
            {
                let id = skill_id.clone();
                move |_| {
                    let written = export_result.clone().and_then(|json| {
                        let dir = config_store::data_dir().join("exports");
                        std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
                        let path = dir.join(format!("AlterC-skill-{id}.json"));
                        std::fs::write(&path, json).map_err(|err| err.to_string())?;
                        Ok(path.to_string_lossy().into_owned())
                    });
                    match written {
                        Ok(path) => set_skill_notice(true, format!("Exported skill to {path}")),
                        Err(err) => set_skill_notice(false, err),
                    }
                    let next = rev_export.read().wrapping_add(1);
                    rev_export.set(next);
                }
            },
        ));
        if !is_builtin {
            let mut rev_verify = revision;
            buttons.push(action_button(
                tr(
                    lang,
                    "Test & verify",
                    "تست و تأیید",
                    "اختبار وتحقق",
                    "测试并验证",
                ),
                true,
                p,
                {
                    let id = skill_id.clone();
                    move |_| {
                        match verify_skill_now(&id) {
                            Ok(msg) => set_skill_notice(true, msg),
                            Err(err) => set_skill_notice(false, err),
                        }
                        let next = rev_verify.read().wrapping_add(1);
                        rev_verify.set(next);
                    }
                },
            ));
            let mut rev_toggle = revision;
            buttons.push(action_button(
                if skill.status == alterc_core::skill::SkillStatus::Disabled {
                    tr(
                        lang,
                        "Enable as Draft",
                        "فعال‌سازی به‌عنوان پیش‌نویس",
                        "تفعيل كمسودة",
                        "启用为草稿",
                    )
                } else {
                    tr(lang, "Disable", "غیرفعال‌سازی", "تعطيل", "停用")
                },
                false,
                p,
                {
                    let id = skill_id.clone();
                    let target = if skill.status == alterc_core::skill::SkillStatus::Disabled {
                        alterc_core::skill::SkillStatus::Draft
                    } else {
                        alterc_core::skill::SkillStatus::Disabled
                    };
                    move |_| {
                        let (mut store, _) = config_store::load_skills();
                        match store.set_status(&config_store::skills_dir(), &id, target) {
                            Ok(()) => {
                                set_skill_notice(true, format!("Skill `{id}` status updated."))
                            }
                            Err(err) => set_skill_notice(false, err),
                        }
                        let next = rev_toggle.read().wrapping_add(1);
                        rev_toggle.set(next);
                    }
                },
            ));
            let mut rev_delete = revision;
            buttons.push(action_button(
                tr(lang, "Delete", "حذف", "حذف", "删除"),
                false,
                p,
                {
                    let id = skill_id.clone();
                    move |_| {
                        let (mut store, _) = config_store::load_skills();
                        match store.delete(&config_store::skills_dir(), &id) {
                            Ok(()) => set_skill_notice(true, format!("Deleted skill `{id}`.")),
                            Err(err) => set_skill_notice(false, err),
                        }
                        let next = rev_delete.read().wrapping_add(1);
                        rev_delete.set(next);
                    }
                },
            ));
        }
        card_node = card_node.child(action_row(rtl, 8., buttons));
        out = out.child(card_node);
    }
    out
}

fn recipes_section(_config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let mut revision = use_state(|| 0u32);
    let _rev = *revision.read();
    let mut notice = use_state(|| None::<(bool, String)>);
    let mut notice_set = notice;
    let mut notice_id = use_state(|| None::<String>);
    let mut notice_id_set = notice_id;
    let mut router_msg = use_state(|| None::<(bool, String)>);
    let mut router_msg_set = router_msg;
    let mut edit_id = use_state(|| None::<String>);
    let mut edit_triggers = use_state(String::new);
    let mut edit_params = use_state(String::new);
    let import_path = use_state(String::new);
    let router_rx = crate::router::subscribe_progress();
    use_track_watcher(&router_rx);
    let router_progress = { router_rx.borrow().clone() };
    let active_notice = notice.read().clone();
    let active_notice_id = notice_id.read().clone();
    let active_router_msg = router_msg.read().clone();
    let (registry, load_errors) = orchestrator::load_registry();

    let mut list = rect().width(Size::fill()).spacing(0.);
    for workflow in &registry.workflows {
        let wf = workflow.clone();
        let source = match wf.source {
            RecipeSource::Builtin => tr(lang, "Built-in", "داخلی", "مدمج", "内置"),
            RecipeSource::User => tr(lang, "User", "کاربر", "مستخدم", "用户"),
            RecipeSource::Learned => tr(lang, "Learned", "یادگرفته", "متعلم", "已学习"),
            RecipeSource::DocsPack => tr(
                lang,
                "Docs pack",
                "بستهٔ مستندات",
                "حزمة المستندات",
                "文档包",
            ),
        };
        let side = match wf.policy.side_effect {
            alterc_core::SideEffect::ReadOnly => {
                tr(lang, "Read only", "فقط خواندن", "قراءة فقط", "只读")
            }
            alterc_core::SideEffect::Ui => tr(lang, "UI", "رابط", "واجهة", "界面"),
            alterc_core::SideEffect::System => tr(lang, "System", "سیستم", "النظام", "系统"),
            alterc_core::SideEffect::Destructive => {
                tr(lang, "Destructive", "تخریبی", "متلف", "破坏性")
            }
        };
        let status = if wf.enabled {
            tr(lang, "Enabled", "فعال", "مفعّل", "已启用")
        } else {
            tr(lang, "Disabled", "غیرفعال", "معطّل", "已停用")
        };
        let meta = format!(
            "{source} · {status} · {side} · {} {} · {} {}",
            wf.triggers.len(),
            tr(lang, "triggers", "trigger", "محفزات", "触发词"),
            wf.steps.len(),
            tr(lang, "steps", "گام", "خطوات", "步骤")
        );
        let title = label()
            .text(wf.id.clone())
            .font_family("Instrument Sans")
            .font_size(13.)
            .line_height(20.0 / 13.0)
            .font_weight(FontWeight::MEDIUM)
            .color(p.text)
            .text_align(align)
            .width(Size::fill());
        let meta_label = label()
            .text(bidi_ui_text(&meta, lang))
            .font_family(ui_font(lang))
            .font_size(12.)
            .line_height(18.0 / 12.0)
            .color(p.muted)
            .text_align(align)
            .width(Size::fill());
        let content = rect()
            .width(Size::fill())
            .min_width(Size::px(0.))
            .spacing(2.)
            .child(title)
            .child(meta_label)
            .into_element();

        let test_wf = wf.clone();
        let mut test_notice = notice_set;
        let mut test_notice_id = notice_id_set;
        let test_id = wf.id.clone();
        let test = action_button(
            tr(lang, "Test", "آزمایش", "اختبار", "测试"),
            false,
            p,
            move |_| {
                test_notice_id.set(Some(test_id.clone()));
                match test_wf.validate() {
                    Ok(()) => test_notice.set(Some((
                        true,
                        format!(
                            "{}: {} ({} triggers, {} steps)",
                            tr(
                                lang,
                                "Workflow valid",
                                "گردش‌کار معتبر است",
                                "المسار صالح",
                                "工作流有效"
                            ),
                            test_wf.id,
                            test_wf.triggers.len(),
                            test_wf.steps.len()
                        ),
                    ))),
                    Err(errors) => test_notice.set(Some((false, errors.join("; ")))),
                }
            },
        );
        let mut actions: Vec<Button> = vec![test];
        if wf.source != RecipeSource::Builtin {
            let mut edit_id_state = edit_id;
            let mut edit_triggers_state = edit_triggers;
            let mut edit_params_state = edit_params;
            let edit_trigger_text = wf.triggers.join(", ");
            let edit_param_text =
                serde_json::to_string_pretty(&wf.params).unwrap_or_else(|_| "{}".to_owned());
            let edit_ref = wf.id.clone();
            actions.push(action_button(
                tr(lang, "Edit", "ویرایش", "تعديل", "编辑"),
                false,
                p,
                move |_| {
                    edit_id_state.set(Some(edit_ref.clone()));
                    edit_triggers_state.set(edit_trigger_text.clone());
                    edit_params_state.set(edit_param_text.clone());
                },
            ));
            let toggle_id = wf.id.clone();
            let mut rev = revision;
            let mut toggle_notice = notice_set;
            let mut toggle_notice_id = notice_id_set;
            let toggle_label = if wf.enabled {
                tr(lang, "Disable", "غیرفعال کن", "تعطيل", "停用")
            } else {
                tr(lang, "Enable", "فعال کن", "تفعيل", "启用")
            };
            actions.push(action_button(toggle_label, false, p, move |_| {
                let (mut reg, _) = orchestrator::load_registry();
                if let Some(item) = reg.workflows.iter_mut().find(|item| item.id == toggle_id) {
                    item.enabled = !item.enabled;
                    let saved = orchestrator::save_registry(&reg);
                    toggle_notice_id.set(Some(toggle_id.clone()));
                    toggle_notice.set(Some(match saved {
                        Ok(()) => (
                            true,
                            format!(
                                "{}: {}",
                                tr(lang, "Saved", "ذخیره شد", "تم الحفظ", "已保存"),
                                toggle_id
                            ),
                        ),
                        Err(err) => (false, err),
                    }));
                    let next = rev.read().wrapping_add(1);
                    rev.set(next);
                }
            }));
            if wf.source == RecipeSource::Learned && wf.policy.requires_confirmation {
                let confirm_id = wf.id.clone();
                let mut rev = revision;
                let mut confirm_notice = notice_set;
                let mut confirm_notice_id = notice_id_set;
                actions.push(action_button(
                    tr(lang, "Confirm", "تأیید", "تأكيد", "确认"),
                    false,
                    p,
                    move |_| {
                        let (mut reg, _) = orchestrator::load_registry();
                        if let Some(item) =
                            reg.workflows.iter_mut().find(|item| item.id == confirm_id)
                        {
                            item.policy.requires_confirmation = false;
                            item.enabled = true;
                            item.status = Some("confirmed".to_owned());
                            let saved = orchestrator::save_registry(&reg);
                            confirm_notice_id.set(Some(confirm_id.clone()));
                            confirm_notice.set(Some(match saved {
                                Ok(()) => (
                                    true,
                                    format!(
                                        "{}: {}",
                                        tr(lang, "Confirmed", "تأیید شد", "تم التأكيد", "已确认"),
                                        confirm_id
                                    ),
                                ),
                                Err(err) => (false, err),
                            }));
                            let next = rev.read().wrapping_add(1);
                            rev.set(next);
                        }
                    },
                ));
            }
            if matches!(wf.source, RecipeSource::User | RecipeSource::Learned) {
                let export_wf = wf.clone();
                let mut export_notice = notice_set;
                let mut export_notice_id = notice_id_set;
                actions.push(action_button(
                    tr(lang, "Export", "خروجی", "تصدير", "导出"),
                    false,
                    p,
                    move |_| {
                        export_notice_id.set(Some(export_wf.id.clone()));
                        match orchestrator::export_recipe_file(&export_wf) {
                            Ok(path) => export_notice.set(Some((
                                true,
                                format!(
                                    "{}: {}",
                                    tr(lang, "Exported", "خروجی ذخیره شد", "تم التصدير", "已导出"),
                                    path.display()
                                ),
                            ))),
                            Err(err) => export_notice.set(Some((false, err))),
                        }
                    },
                ));
            }
            let delete_id = wf.id.clone();
            let mut rev = revision;
            let mut delete_notice = notice_set;
            let mut delete_notice_id = notice_id_set;
            actions.push(action_button(
                tr(lang, "Remove", "حذف", "إزالة", "移除"),
                false,
                p,
                move |_| {
                    let path = orchestrator::recipes_dir()
                        .join(orchestrator::recipe_file_name(&delete_id));
                    delete_notice_id.set(None);
                    delete_notice.set(Some(match std::fs::remove_file(&path) {
                        Ok(()) => (
                            true,
                            format!(
                                "{}: {}",
                                tr(lang, "Removed", "حذف شد", "تمت الإزالة", "已移除"),
                                delete_id
                            ),
                        ),
                        Err(err) => (false, err.to_string()),
                    }));
                    let next = rev.read().wrapping_add(1);
                    rev.set(next);
                },
            ));
        }
        let row_body: Element = if actions.len() <= 1 {
            split_row(
                rtl,
                12.,
                content,
                button_group(rtl, 6., actions).into_element(),
            )
            .into_element()
        } else {
            rect()
                .width(Size::fill())
                .vertical()
                .spacing(8.)
                .child(content)
                .child(action_row(rtl, 6., actions))
                .into_element()
        };
        let mut row_stack = rect()
            .width(Size::fill())
            .vertical()
            .spacing(6.)
            .child(row_body);
        if active_notice_id.as_deref() == Some(wf.id.as_str()) {
            if let Some((ok, text)) = active_notice.clone() {
                row_stack = row_stack.child(
                    label()
                        .text(bidi_ui_text(&text, lang))
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .line_height(17.0 / 11.5)
                        .color(if ok { p.muted } else { p.signal })
                        .text_align(align)
                        .width(Size::fill()),
                );
            }
        }
        let row = rect()
            .width(Size::fill())
            .padding(Gaps::new(12., 0., 12., 0.))
            .border(
                Border::new()
                    .fill(p.border)
                    .width(BorderWidth {
                        top: 0.,
                        right: 0.,
                        bottom: 1.,
                        left: 0.,
                    })
                    .alignment(BorderAlignment::Inner),
            )
            .child(row_stack);
        list = list.child(row);
        if edit_id.read().as_deref() == Some(wf.id.as_str()) {
            let save_id = wf.id.clone();
            let mut rev = revision;
            let mut save_notice = notice_set;
            let mut save_notice_id = notice_id_set;
            let mut close_edit = edit_id;
            let triggers_state = edit_triggers;
            let params_state = edit_params;
            let save = move |_: Event<PressEventData>| {
                let raw_triggers = triggers_state.read().clone();
                let triggers: Vec<String> = raw_triggers
                    .split([',', '\n'])
                    .map(|part| part.trim().to_owned())
                    .filter(|part| !part.is_empty())
                    .collect();
                let raw_params = params_state.read().clone();
                let parsed_params: Result<
                    std::collections::BTreeMap<String, alterc_core::ParamSpec>,
                    _,
                > = if raw_params.trim().is_empty() {
                    Ok(std::collections::BTreeMap::new())
                } else {
                    serde_json::from_str(&raw_params)
                };
                let result: Result<String, String> = (|| {
                    let params = parsed_params.map_err(|err| format!("params JSON: {err}"))?;
                    let (mut reg, _) = orchestrator::load_registry();
                    let item = reg
                        .workflows
                        .iter_mut()
                        .find(|item| item.id == save_id)
                        .ok_or("workflow not found")?;
                    if item.source == RecipeSource::Builtin {
                        return Err("built-in workflows are read-only".to_owned());
                    }
                    item.replace_triggers(triggers).map_err(|e| e.join("; "))?;
                    item.replace_params(params).map_err(|e| e.join("; "))?;
                    item.validate().map_err(|e| e.join("; "))?;
                    orchestrator::save_registry(&reg)?;
                    let next = rev.read().wrapping_add(1);
                    rev.set(next);
                    Ok(format!(
                        "{}: {}",
                        tr(lang, "Saved", "ذخیره شد", "تم الحفظ", "已保存"),
                        save_id
                    ))
                })();
                save_notice_id.set(Some(save_id.clone()));
                match result {
                    Ok(msg) => {
                        save_notice.set(Some((true, msg)));
                        close_edit.set(None);
                    }
                    Err(err) => save_notice.set(Some((false, err))),
                }
            };
            let mut cancel_edit = edit_id;
            let cancel = move |_: Event<PressEventData>| cancel_edit.set(None);
            let mut form = rect()
                .width(Size::fill())
                .padding(Gaps::new(8., 0., 12., 0.))
                .spacing(6.)
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Triggers (comma separated)",
                            "triggerها (با ویرگول جدا کن)",
                            "المحفزات (مفصولة بفواصل)",
                            "触发词（逗号分隔）",
                        ))
                        .font_size(12.)
                        .line_height(18.0 / 12.0)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(settings_input(
                    edit_triggers,
                    "trigger 1, trigger 2",
                    p,
                    lang,
                ))
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Params JSON",
                            "پارامترها به‌صورت JSON",
                            "المعاملات JSON",
                            "参数 JSON",
                        ))
                        .font_size(12.)
                        .line_height(18.0 / 12.0)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(settings_input(edit_params, "{}", p, lang).text_align(TextAlign::Left))
                .child(action_row(
                    rtl,
                    6.,
                    vec![
                        action_button(
                            tr(lang, "Cancel", "انصراف", "إلغاء", "取消"),
                            false,
                            p,
                            cancel,
                        ),
                        action_button(tr(lang, "Save", "ذخیره", "حفظ", "保存"), true, p, save),
                    ],
                ));
            list = list.child(form);
        }
    }

    let mut view = rect().spacing(8.).child(section_header(
        tr(lang, "Recipes", "دستورها", "الوصفات", "配方"),
        tr(
            lang,
            "Local workflows stored as Workflow IR. Built-in and Docs Pack recipes ship with the app; user and learned recipes live in Application Support/AlterC/recipes. Nothing is uploaded.",
            "گردش‌کارهای محلی به‌صورت Workflow IR. دستورهای داخلی و بستهٔ مستندات همراه اپ می‌آیند؛ دستورهای کاربر و یادگرفته در Application Support/AlterC/recipes می‌مانند. چیزی آپلود نمی‌شود.",
            "مسارات عمل محلية بصيغة Workflow IR. الوصفات المدمجة وحزمة المستندات تأتي مع التطبيق؛ وصفات المستخدم والمتعلمة في Application Support/AlterC/recipes. لا يُرفع شيء.",
            "本地工作流以 Workflow IR 保存。内置和文档包配方随应用发布；用户和已学习配方位于 Application Support/AlterC/recipes。不会上传任何内容。",
        ),
        p,
        lang,
    ));
    // Optional T1 router: never bundled, explicit Install/Remove only. This
    // was already the top of `view`; its download now reports live progress.
    let _ = &router_progress;
    let router_installed = crate::router::is_installed();
    let mut router_rev = revision;
    let router_busy = crate::router::is_installing() || router_progress.is_active();
    let router_label = if router_installed {
        tr(
            lang,
            "Remove router model",
            "حذف مدل روتر",
            "إزالة نموذج الموجّه",
            "移除路由模型",
        )
    } else if router_busy {
        tr(
            lang,
            "Installing…",
            "در حال نصب…",
            "جارٍ التثبيت…",
            "正在安装…",
        )
    } else {
        tr(
            lang,
            "Install router model",
            "نصب مدل روتر",
            "تثبيت نموذج الموجّه",
            "安装路由模型",
        )
    };
    let mut router_msg_state = router_msg_set;
    let router_action = action_button_enabled(
        router_label,
        !router_installed && !router_busy,
        !router_busy,
        p,
        move |_| {
            if crate::router::is_installing() {
                return;
            }
            let mut rev = router_rev;
            let mut msg_state = router_msg_state;
            if router_installed {
                msg_state.set(Some(match crate::router::remove() {
                    Ok(()) => (
                        true,
                        tr(
                            lang,
                            "Router model removed.",
                            "مدل روتر حذف شد.",
                            "تمت إزالة نموذج الموجّه.",
                            "路由模型已移除。",
                        )
                        .to_owned(),
                    ),
                    Err(err) => (false, err),
                }));
                let next = rev.read().wrapping_add(1);
                rev.set(next);
            } else {
                msg_state.set(None);
                let mut progress_rev = router_rev;
                spawn_in_window(async move {
                    if crate::router::install().await.is_ok() {
                        let next = progress_rev.read().wrapping_add(1);
                        progress_rev.set(next);
                    }
                });
            }
        },
    );
    let router_state = if router_installed {
        tr(
            lang,
            "Installed · MIT · 64 MB int8 + 11.6 MB tokenizer",
            "نصب‌شده · MIT · ۶۴MB int8 + ۱۱٫۶MB توکنایزر",
            "مثبّت · MIT · 64MB int8 + 11.6 MB tokenizer",
            "已安装 · MIT · 64 MB int8 + 11.6 MB tokenizer",
        )
    } else if router_busy {
        tr(
            lang,
            "Downloading the optional model with live byte progress and SHA-256 verification…",
            "در حال دانلود مدل اختیاری با پیشرفت واقعی بایت‌ها و بررسی SHA-256…",
            "جارٍ تنزيل النموذج الاختياري بتقدّم فعلي للبايتات والتحقق من SHA-256…",
            "正在下载可选模型，实时显示字节进度并校验 SHA-256…",
        )
    } else {
        tr(
            lang,
            "Not installed · optional · MIT · ~76 MB · pinned revision, SHA-256 checked",
            "نصب نشده · اختیاری · MIT · حدود ۷۶MB · revision ثابت و SHA-256 بررسی می‌شود",
            "غير مثبّت · اختياري · MIT · ‏~76MB · مراجعة مثبتة وفحص SHA-256",
            "未安装 · 可选 · MIT · 约 76 MB · 固定 revision 并校验 SHA-256",
        )
    };
    let mut router_block = rect()
        .width(Size::fill())
        .vertical()
        .spacing(8.)
        .padding(Gaps::new(10., 0., 10., 0.))
        .border(
            Border::new()
                .fill(p.border)
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: 1.,
                    left: 0.,
                })
                .alignment(BorderAlignment::Inner),
        )
        .child(split_row(
            rtl,
            12.,
            rect()
                .width(Size::fill())
                .min_width(Size::px(0.))
                .spacing(2.)
                .child(
                    label()
                        .text(tr(
                            lang,
                            "T1 optional router",
                            "روتر اختیاری T1",
                            "موجّه T1 اختياري",
                            "可选 T1 路由",
                        ))
                        .font_family(ui_font(lang))
                        .font_size(13.)
                        .line_height(20.0 / 13.0)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(
                    label()
                        .text(bidi_ui_text(router_state, lang))
                        .font_family(ui_font(lang))
                        .font_size(12.)
                        .line_height(18.0 / 12.0)
                        .color(p.muted)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .into_element(),
            router_action.into_element(),
        ));
    let router_progress_el: Option<Element> = match router_progress.phase {
        crate::router::RouterPhase::Idle => None,
        crate::router::RouterPhase::Downloading => {
            let total = router_progress.total.unwrap_or(TOTAL_ROUTER_BYTES_FALLBACK);
            let percent = router_progress
                .percent
                .unwrap_or_else(|| ((router_progress.done.min(total) * 100) / total.max(1)) as u8);
            let detail = isolate_ltr(&format!(
                "{} / {} MB · {}%",
                progress_ui::mb(router_progress.done.min(total)),
                progress_ui::mb(total),
                percent
            ));
            Some(
                progress_ui::progress_message(
                    tr(
                        lang,
                        "Downloading router model…",
                        "در حال دانلود مدل روتر…",
                        "جارٍ تنزيل نموذج الموجّه…",
                        "正在下载路由模型…",
                    ),
                    &detail,
                    router_progress.done as f32 / total.max(1) as f32,
                    false,
                    p,
                    lang,
                    rtl,
                )
                .into_element(),
            )
        }
        crate::router::RouterPhase::Verifying => Some(
            progress_ui::progress_message(
                tr(
                    lang,
                    "Verifying router model…",
                    "در حال بررسی مدل روتر…",
                    "جارٍ التحقق من نموذج الموجّه…",
                    "正在校验路由模型…",
                ),
                "",
                1.0,
                false,
                p,
                lang,
                rtl,
            )
            .into_element(),
        ),
        crate::router::RouterPhase::Installed => Some(
            progress_ui::progress_message(
                tr(
                    lang,
                    "Router model installed and verified ✓",
                    "مدل روتر نصب و بررسی شد ✓",
                    "تم تثبيت نموذج الموجّه والتحقق منه ✓",
                    "路由模型已安装并验证 ✓",
                ),
                "",
                1.0,
                false,
                p,
                lang,
                rtl,
            )
            .into_element(),
        ),
        crate::router::RouterPhase::Failed => Some(
            progress_ui::progress_message(
                &router_progress.error.clone().unwrap_or_else(|| {
                    tr(
                        lang,
                        "Router model download failed.",
                        "دانلود مدل روتر ناموفق بود.",
                        "فشل تنزيل نموذج الموجّه.",
                        "路由模型下载失败。",
                    )
                    .to_owned()
                }),
                "",
                0.0,
                true,
                p,
                lang,
                rtl,
            )
            .into_element(),
        ),
        crate::router::RouterPhase::Cancelled => Some(
            label()
                .text(tr(
                    lang,
                    "Router model download cancelled.",
                    "دانلود مدل روتر لغو شد.",
                    "أُلغي تنزيل نموذج الموجّه.",
                    "路由模型下载已取消。",
                ))
                .font_family(ui_font(lang))
                .font_size(11.5)
                .line_height(17.0 / 11.5)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill())
                .into_element(),
        ),
    };
    if let Some(el) = router_progress_el {
        router_block = router_block.child(el);
    }
    if router_busy {
        router_block = router_block.child(action_row(
            rtl,
            8.,
            vec![action_button(
                tr(
                    lang,
                    "Cancel download",
                    "لغو دانلود",
                    "إلغاء التنزيل",
                    "取消下载",
                ),
                false,
                p,
                |_| crate::router::cancel_install(),
            )],
        ));
    }
    if let Some((ok, text)) = active_router_msg.clone() {
        router_block = router_block.child(
            label()
                .text(bidi_ui_text(&text, lang))
                .font_family(ui_font(lang))
                .font_size(11.5)
                .line_height(17.0 / 11.5)
                .color(if ok { p.muted } else { p.signal })
                .text_align(align)
                .width(Size::fill()),
        );
    }
    view = view.child(router_block);
    // Import an exported workflow JSON file as a pending learned recipe (local
    // file only; explicit Import click; confirmation still required).
    let mut import_path_state = import_path;
    let mut import_rev = revision;
    let mut import_notice = notice_set;
    let mut import_notice_id = notice_id_set;
    let import_click = move |_: Event<PressEventData>| {
        let path = import_path_state.read().clone();
        match orchestrator::import_recipe_file(&path) {
            Ok(workflow) => {
                import_notice_id.set(None);
                import_notice.set(Some((
                    true,
                    format!(
                        "{}: {} — {}",
                        tr(lang, "Imported", "ورود شد", "تم الاستيراد", "已导入"),
                        workflow.id,
                        tr(
                            lang,
                            "pending confirmation in Recipes",
                            "در انتظار تأیید در دستورها",
                            "بانتظار التأكيد في الوصفات",
                            "等待在配方中确认"
                        )
                    ),
                )));
                import_path_state.set(String::new());
                let next = import_rev.read().wrapping_add(1);
                import_rev.set(next);
            }
            Err(err) => {
                import_notice_id.set(None);
                import_notice.set(Some((false, err)));
            }
        }
    };
    let import_row = rect()
        .width(Size::fill())
        .padding(Gaps::new(10., 0., 10., 0.))
        .spacing(6.)
        .child(
            label()
                .text(tr(
                    lang,
                    "Import recipe JSON (local file path; imported recipes stay disabled until Confirm)",
                    "ورود JSON دستور (مسیر فایل محلی؛ دستور واردشده تا Confirm غیرفعال می‌ماند)",
                    "استيراد JSON للوصفة (مسار ملف محلي؛ تبقى الوصفة المستوردة معطّلة حتى التأكيد)",
                    "导入配方 JSON（本地文件路径；导入后保持停用直到确认）",
                ))
                .font_size(12.)
                .line_height(18.0 / 12.0)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        )
        .child(split_row(
            rtl,
            8.,
            rect()
                .width(Size::fill())
                .min_width(Size::px(0.))
                .child(settings_input(
                    import_path,
                    "~/Downloads/AlterC-recipe-learned-....json",
                    p,
                    lang,
                ))
                .into_element(),
            action_button(
                tr(lang, "Import", "ورود", "استيراد", "导入"),
                false,
                p,
                import_click,
            )
            .into_element(),
        ));
    view = view.child(import_row);
    if active_notice_id.is_none() {
        if let Some((ok, text)) = active_notice.clone() {
            view = view.child(
                label()
                    .text(bidi_ui_text(&text, lang))
                    .font_family(font_for(lang))
                    .font_size(12.)
                    .line_height(18.0 / 12.0)
                    .color(if ok { p.text } else { p.signal })
                    .text_align(align)
                    .width(Size::fill()),
            );
        }
    }
    for err in load_errors {
        view = view.child(
            label()
                .text(err)
                .font_family("Menlo")
                .font_size(11.)
                .line_height(16.0 / 11.0)
                .color(p.signal)
                .text_align(TextAlign::Left)
                .width(Size::fill()),
        );
    }
    view.child(list)
}

fn font_for(lang: Lang) -> &'static str {
    ui_font(lang)
}

fn about_section(p: Palette, lang: Lang) -> Rect {
    let rtl = is_rtl(lang);
    let align = align_for(lang);
    let quit_content = rect()
        .spacing(3.)
        .child(card_title(
            tr(
                lang,
                "Quit AlterC",
                "بستن AlterC",
                "إنهاء AlterC",
                "退出 AlterC",
            ),
            p,
            lang,
        ))
        .child(card_note(
            tr(
                lang,
                "Closes all AlterC windows and exits the app.",
                "همهٔ پنجره‌های AlterC را می‌بندد و از برنامه خارج می‌شود.",
                "يغلق كل نوافذ AlterC ويخرج من التطبيق.",
                "关闭所有 AlterC 窗口并退出应用。",
            ),
            p,
            lang,
        ))
        .into_element();
    let mut links = rect().width(Size::fill()).spacing(6.);
    let mut row_one = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(8.);
    let mut row_two = rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(8.);
    let website = action_button(crate::catalog::t("about.website", lang), false, p, |_| {
        let _ = sidecars::open_url("https://altermode.xyz");
    });
    let app_version: &'static str = env!("CARGO_PKG_VERSION");
    let release = action_button(
        crate::catalog::t("about.release", lang),
        false,
        p,
        move |_| {
            let _ = sidecars::open_url(&format!(
                "https://github.com/AlterMode/alterc/releases/tag/v{app_version}"
            ));
        },
    );
    let changelog = action_button(
        crate::catalog::t("about.changelog", lang),
        false,
        p,
        move |_| {
            let _ = sidecars::open_url(&format!(
                "https://github.com/AlterMode/alterc/blob/main/docs/RELEASE-v{app_version}.md"
            ));
        },
    );
    let licenses = action_button(crate::catalog::t("about.licenses", lang), false, p, |_| {
        let _ = sidecars::open_url("https://github.com/AlterMode/alterc/blob/main/LICENSE");
    });
    let third_party = action_button(
        crate::catalog::t("about.third_party", lang),
        false,
        p,
        |_| {
            let _ = sidecars::open_url(
                "https://github.com/AlterMode/alterc/blob/main/THIRD_PARTY_NOTICES.md",
            );
        },
    );
    let source = action_button(
        crate::catalog::t("about.source", lang),
        false,
        p,
        move |_| {
            let _ = sidecars::open_url(&format!(
                "https://github.com/AlterMode/alterc/tree/v{app_version}"
            ));
        },
    );
    if rtl {
        for button in [changelog, release, website] {
            row_one = row_one.child(button);
        }
        for button in [source, third_party, licenses] {
            row_two = row_two.child(button);
        }
        row_one = row_one.main_align(Alignment::End);
        row_two = row_two.main_align(Alignment::End);
    } else {
        for button in [website, release, changelog] {
            row_one = row_one.child(button);
        }
        for button in [licenses, third_party, source] {
            row_two = row_two.child(button);
        }
    }
    links = links.child(row_one).child(row_two);

    rect()
        .spacing(14.)
        .child(section_header(
            crate::catalog::t("section.about", lang),
            crate::catalog::t("about.subtitle", lang),
            p,
            lang,
        ))
        .child(
            card(p)
                .padding(Gaps::new(0., 0., 14., 0.))
                .spacing(8.)
                .child(
                    rect()
                        .width(Size::fill())
                        .horizontal()
                        .content(Content::Flex)
                        .main_align(if rtl {
                            Alignment::End
                        } else {
                            Alignment::Start
                        })
                        .child(settings_mark(64., p)),
                )
                .child(
                    label()
                        .text(format!("AlterC {}", env!("CARGO_PKG_VERSION")))
                        .font_size(15.)
                        .line_height(22.0 / 15.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(p.text)
                        .text_align(align)
                        .width(Size::fill()),
                )
                .child(card_note(
                    crate::catalog::t("about.paragraph", lang),
                    p,
                    lang,
                ))
                .child(card_note(
                    crate::catalog::t("about.copyright", lang),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Links", "پیوندها", "روابط", "链接"),
                    p,
                    lang,
                ))
                .child(links),
        )
        .child(
            card(p).child(split_row(
                rtl,
                10.,
                quit_content,
                action_button(
                    tr(lang, "Quit", "خروج", "خروج", "退出"),
                    false,
                    p,
                    |_| {
                        std::process::exit(0);
                    },
                )
                .into_element(),
            )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_has_nine_numbered_sections_and_three_separators() {
        assert_eq!(Section::ALL.len(), 9);
        assert_eq!(
            Section::ALL,
            [
                Section::General,
                Section::Providers,
                Section::Voice,
                Section::Recipes,
                Section::Skills,
                Section::Permissions,
                Section::Mcp,
                Section::Privacy,
                Section::About,
            ]
        );
        assert_eq!(Section::ALL[3], Section::Recipes);
        assert_eq!(Section::ALL[4], Section::Skills);
        assert_eq!(Section::ALL[8], Section::About);
        let separator_count = (0..Section::ALL.len())
            .filter(|index| section_has_separator(*index))
            .count();
        assert_eq!(separator_count, 3);
        let labels: std::collections::BTreeSet<&str> = Section::ALL
            .iter()
            .flat_map(|section| {
                [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh].map(|lang| section.label(lang))
            })
            .collect();
        assert_eq!(labels.len(), 9 * 4);
    }

    #[test]
    fn recipes_label_is_localized_in_four_languages() {
        assert_eq!(Section::Recipes.label(Lang::En), "Recipes");
        assert_eq!(Section::Recipes.label(Lang::Fa), "دستورها");
        assert_eq!(Section::Recipes.label(Lang::Ar), "الوصفات");
        assert_eq!(Section::Recipes.label(Lang::Zh), "配方");
    }

    #[test]
    fn sidebar_separators_are_after_01_04_06_and_labels_use_glossary() {
        assert!(section_has_separator(0));
        assert!(!section_has_separator(1));
        assert!(!section_has_separator(2));
        assert!(section_has_separator(3));
        assert!(!section_has_separator(4));
        assert!(!section_has_separator(5));
        assert!(section_has_separator(6));
        assert!(!section_has_separator(7));
        assert!(!section_has_separator(8));
        for lang in [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh] {
            assert_eq!(
                Section::Providers.label(lang),
                crate::catalog::glossary("models").unwrap().text(lang)
            );
            assert_eq!(
                Section::Recipes.label(lang),
                crate::catalog::glossary("recipes").unwrap().text(lang)
            );
        }
    }
}
