//! Separate AlterC Settings window (launched dynamically from the gear button).

use std::sync::atomic::{AtomicBool, Ordering};

use alterc_core::{AppConfig, ProviderConfig, ThemeMode, VoiceEngine};
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use serde_json::{Value, json};

use crate::config_store;
use crate::palette::{Palette, palette};
use crate::sidecars;

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    General,
    Providers,
    Voice,
    Permissions,
    Mcp,
    Privacy,
    About,
}

impl Section {
    const ALL: [Section; 7] = [
        Section::General,
        Section::Providers,
        Section::Voice,
        Section::Permissions,
        Section::Mcp,
        Section::Privacy,
        Section::About,
    ];

    const fn label(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Providers => "Models & Providers",
            Section::Voice => "Voice",
            Section::Permissions => "Permissions & Safety",
            Section::Mcp => "Agents & MCP",
            Section::Privacy => "History & Privacy",
            Section::About => "About",
        }
    }
}

pub fn open_settings_window(main_window_id: freya::winit::window::WindowId) {
    if SETTINGS_OPEN.swap(true, Ordering::SeqCst) {
        Platform::get().with_window(main_window_id, |window| {
            window.set_visible(true);
            window.focus_window();
        });
        return;
    }
    // A settings window replaces the panel on screen; the main window is hidden
    // until Settings closes so the two never overlap.
    Platform::get().with_window(main_window_id, |window| window.set_visible(false));
    spawn(async move {
        let _ = Platform::get()
            .launch_window(
                WindowConfig::new(settings_app)
                    .with_title("AlterC Settings")
                    .with_size(880., 620.)
                    .with_min_size(760., 500.)
                    .with_on_close(move |_, _| {
                        SETTINGS_OPEN.store(false, Ordering::SeqCst);
                        Platform::get().with_window(main_window_id, |window| {
                            window.set_visible(true);
                            window.focus_window();
                        });
                        CloseDecision::Close
                    }),
            )
            .await;
    });
}

fn settings_app() -> impl IntoElement {
    use_init_theme(light_theme);
    let rx = config_store::subscribe();
    use_track_watcher(&rx);
    let config = {
        let guard = rx.borrow();
        guard.clone()
    };
    let p = palette(config.theme);
    let mut section = use_state(|| Section::General);
    let active = *section.read();

    rect()
        .expanded()
        .horizontal()
        .content(Content::Flex)
        .background(p.bg)
        .color(p.text)
        .font_family("Helvetica Neue")
        .font_size(13.)
        .child(
            rect()
                .width(Size::px(188.))
                .height(Size::fill())
                .background(if p.dark {
                    (17, 19, 22)
                } else {
                    (239, 240, 237)
                })
                .padding(Gaps::new(14., 10., 12., 10.))
                .spacing(4.)
                .child(
                    rect()
                        .padding(Gaps::new(0., 6., 10., 6.))
                        .spacing(2.)
                        .child(
                            label()
                                .text("AlterC")
                                .font_size(14.)
                                .font_weight(FontWeight::BOLD)
                                .color(p.text),
                        )
                        .child(label().text("Settings").font_size(11.).color(p.faint)),
                )
                .children(Section::ALL.into_iter().map(|item| {
                    let selected = item == active;
                    Button::new()
                        .flat()
                        .background(if selected {
                            if p.dark {
                                (40, 44, 50)
                            } else {
                                (224, 227, 223)
                            }
                        } else {
                            if p.dark {
                                (17, 19, 22)
                            } else {
                                (239, 240, 237)
                            }
                        })
                        .hover_background(if p.dark {
                            (29, 32, 37)
                        } else {
                            (231, 233, 229)
                        })
                        .border_fill(if selected {
                            if p.dark {
                                (40, 44, 50)
                            } else {
                                (224, 227, 223)
                            }
                        } else {
                            if p.dark {
                                (17, 19, 22)
                            } else {
                                (239, 240, 237)
                            }
                        })
                        .corner_radius(7.)
                        .width(Size::fill())
                        .height(Size::px(32.))
                        .padding(Gaps::new(0., 10., 0., 10.))
                        .on_press(move |_| section.set(item))
                        .child(
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .main_align(Alignment::Start)
                                .padding(Gaps::new(0., 2., 0., 2.))
                                .child(
                                    label()
                                        .text(item.label())
                                        .font_size(13.)
                                        .font_weight(if selected {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .color(if selected {
                                            if p.dark { (190, 202, 255) } else { p.accent }
                                        } else {
                                            p.muted
                                        }),
                                ),
                        )
                }))
                .child(
                    label()
                        .text(format!("AlterC {}", env!("CARGO_PKG_VERSION")))
                        .font_family("Menlo")
                        .font_size(10.)
                        .color(p.faint)
                        .padding(Gaps::new(14., 6., 0., 6.)),
                ),
        )
        .child(
            rect()
                .width(Size::px(1.))
                .height(Size::fill())
                .background(p.border),
        )
        .child(
            ScrollView::new()
                .width(Size::flex(1.))
                .height(Size::fill())
                .spacing(16.)
                .show_scrollbar(true)
                .child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(24., 26., 24., 26.))
                        .child(section_view(active, &config, p)),
                ),
        )
}

// Each section is its own component so its hooks live in an independent scope;
// switching sidebar sections unmounts one component and mounts another cleanly.

#[derive(PartialEq)]
struct GeneralSection {
    config: AppConfig,
    p: Palette,
}
impl Component for GeneralSection {
    fn render(&self) -> impl IntoElement {
        general_section(&self.config, self.p)
    }
}

#[derive(PartialEq)]
struct ProvidersSection {
    config: AppConfig,
    p: Palette,
}
impl Component for ProvidersSection {
    fn render(&self) -> impl IntoElement {
        providers_section(&self.config, self.p)
    }
}

#[derive(PartialEq)]
struct VoiceSection {
    config: AppConfig,
    p: Palette,
}
impl Component for VoiceSection {
    fn render(&self) -> impl IntoElement {
        voice_section(&self.config, self.p)
    }
}

#[derive(PartialEq)]
struct PermissionsSection {
    p: Palette,
}
impl Component for PermissionsSection {
    fn render(&self) -> impl IntoElement {
        permissions_section(self.p)
    }
}

#[derive(PartialEq)]
struct McpSection {
    config: AppConfig,
    p: Palette,
}
impl Component for McpSection {
    fn render(&self) -> impl IntoElement {
        mcp_section(&self.config, self.p)
    }
}

#[derive(PartialEq)]
struct PrivacySection {
    config: AppConfig,
    p: Palette,
}
impl Component for PrivacySection {
    fn render(&self) -> impl IntoElement {
        privacy_section(&self.config, self.p)
    }
}

#[derive(PartialEq)]
struct AboutSection {
    config: AppConfig,
    p: Palette,
}
impl Component for AboutSection {
    fn render(&self) -> impl IntoElement {
        about_section(&self.config, self.p)
    }
}

fn section_view(section: Section, config: &AppConfig, p: Palette) -> Element {
    match section {
        Section::General => GeneralSection {
            config: config.clone(),
            p,
        }
        .into_element(),
        Section::Providers => ProvidersSection {
            config: config.clone(),
            p,
        }
        .into_element(),
        Section::Voice => VoiceSection {
            config: config.clone(),
            p,
        }
        .into_element(),
        Section::Permissions => PermissionsSection { p }.into_element(),
        Section::Mcp => McpSection {
            config: config.clone(),
            p,
        }
        .into_element(),
        Section::Privacy => PrivacySection {
            config: config.clone(),
            p,
        }
        .into_element(),
        Section::About => AboutSection {
            config: config.clone(),
            p,
        }
        .into_element(),
    }
}

// --- Shared helpers -----------------------------------------------------------

fn section_header(title: &str, subtitle: &str, p: Palette) -> Rect {
    rect()
        .spacing(4.)
        .child(
            label()
                .text(title.to_owned())
                .font_size(26.)
                .font_weight(FontWeight::BOLD)
                .color(p.text),
        )
        .child(
            label()
                .text(subtitle.to_owned())
                .font_size(13.5)
                .color(p.muted),
        )
}

fn card(p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .background(p.surface)
        .border(Border::new().width(1.).fill(p.border))
        .corner_radius(10.)
        .padding(Gaps::new(12., 14., 12., 14.))
        .spacing(8.)
}

fn settings_input(state: State<String>, placeholder: &'static str, p: Palette) -> Input {
    Input::new(state)
        .placeholder(placeholder)
        .flat()
        .width(Size::fill())
        .height(Size::px(34.))
        .background(p.surface_2)
        .focus_background(p.surface_2)
        .border_fill(p.border)
        .focus_border_fill(p.accent)
        .color(p.text)
        .placeholder_color(p.faint)
        .corner_radius(8.)
        .padding(Gaps::new(0., 10., 0., 10.))
}

fn pill_button(
    text: &str,
    selected: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    Button::new()
        .flat()
        .background(if selected { p.accent } else { p.surface_2 })
        .hover_background(if selected { p.accent } else { p.border })
        .border_fill(if selected { p.accent } else { p.border })
        .corner_radius(14.)
        .height(Size::px(28.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(12.5)
                .font_weight(if selected {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .color(if selected { p.on_accent } else { p.muted }),
        )
}

fn action_button(
    text: &str,
    primary: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg) = if primary {
        (p.accent, p.accent_hover, p.on_accent)
    } else {
        (p.surface_2, p.border, p.text)
    };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(hover)
        .border_fill(bg)
        .corner_radius(7.)
        .height(Size::px(30.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(12.5)
                .font_weight(FontWeight::BOLD)
                .color(fg),
        )
}

fn status_dot(ok: bool, p: Palette) -> Rect {
    rect()
        .width(Size::px(8.))
        .height(Size::px(8.))
        .corner_radius(4.)
        .background(if ok { p.success } else { p.danger })
}

fn permission_word_ok(ok: bool, _p: Palette) -> String {
    if ok {
        "Granted".to_owned()
    } else {
        "Not granted".to_owned()
    }
}

// --- General ------------------------------------------------------------------

fn general_section(config: &AppConfig, p: Palette) -> Rect {
    let mut launch_msg = use_state(|| None::<(bool, String)>);
    let current_theme = config.theme;
    let launch_enabled = config.launch_at_login;

    rect()
        .spacing(16.)
        .child(section_header("General", "Appearance and how AlterC starts on this Mac.", p))
        .child(
            card(p)
                .child(label().text("Appearance").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .children(ThemeMode::ALL.into_iter().map(|theme| {
                            let selected = theme == current_theme;
                            pill_button(theme.label(), selected, p, move |_| {
                                config_store::update(move |cfg| cfg.theme = theme);
                            })
                        })),
                )
                .child(label().text("System follows macOS appearance when AlterC starts. Light and Dark apply immediately across open windows.").font_size(12.5).color(p.muted)),
        )
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .spacing(3.)
                                .child(label().text("Launch at login").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                                .child(label().text("Starts AlterC when you sign in. It writes ~/Library/LaunchAgents/xyz.altermode.alterc.plist.").font_size(12.5).color(p.muted).max_width(Size::px(520.))),
                        )
                        .child(pill_button(if launch_enabled { "On" } else { "Off" }, launch_enabled, p, move |_| {
                            let enable = !launch_enabled;
                            match config_store::apply_launch_at_login(enable) {
                                Ok(()) => {
                                    config_store::update(move |cfg| cfg.launch_at_login = enable);
                                    launch_msg.set(Some((true, if enable { "Launch at login enabled.".to_owned() } else { "Launch at login disabled.".to_owned() })));
                                }
                                Err(err) => launch_msg.set(Some((false, err))),
                            }
                        })),
                )
                .maybe(launch_msg.read().is_some(), |el| {
                    let msg = launch_msg.read().clone().unwrap_or((true, String::new()));
                    el.child(label().text(msg.1).font_size(12.5).color(if msg.0 { p.success } else { p.danger_text }))
                }),
        )
        .child(
            card(p)
                .child(label().text("Composer").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(label().text("Enter sends a prompt, Shift+Enter adds a new line, and Persian/Arabic text aligns right automatically. The composer grows up to six lines and the panel widens while you type or add model/voice controls.").font_size(12.5).color(p.muted)),
        )
}

// --- Providers ----------------------------------------------------------------

#[derive(PartialEq)]
struct ProviderEditor {
    provider: ProviderConfig,
    active: bool,
    palette: Palette,
}

impl Component for ProviderEditor {
    fn render(&self) -> impl IntoElement {
        let p = self.palette;
        let provider = self.provider.clone();
        let active = self.active;

        let mut base_url = use_state(|| provider.base_url.clone());
        let mut model = use_state(|| provider.model.clone());
        let mut key_input = use_state(String::new);
        let mut key_stored = use_state(|| config_store::keychain_has(&provider.id));
        let mut status = use_state(|| None::<(bool, String)>);

        let id = provider.id.clone();
        let protocol = provider.protocol;
        let provider_label = provider.label.clone();
        let id_use = id.clone();
        let base_for_save = base_url;
        let model_for_save = model;
        let mut key_for_save = key_input;
        let mut key_stored_for_save = key_stored;
        let mut status_for_save = status;

        let id_test = id.clone();
        let label_test = provider_label.clone();
        let base_for_test = base_url;
        let model_for_test = model;
        let key_for_test = key_input;
        let mut status_for_test = status;

        let id_remove = id.clone();
        let mut key_stored_for_remove = key_stored;
        let mut status_for_remove = status;

        let is_active = active;
        let mut block = rect()
            .width(Size::fill())
            .background(p.surface)
            .border(
                Border::new()
                    .width(1.)
                    .fill(if is_active { p.accent } else { p.border }),
            )
            .corner_radius(12.)
            .padding(Gaps::new(14., 16., 14., 16.))
            .spacing(9.);

        // Header
        let mut header = rect()
            .horizontal()
            .width(Size::fill())
            .main_align(Alignment::SpaceBetween)
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .horizontal()
                    .spacing(8.)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .text(provider_label.clone())
                            .font_size(16.)
                            .font_weight(FontWeight::BOLD)
                            .color(p.text),
                    )
                    .child(
                        label()
                            .text(protocol.label())
                            .font_family("Menlo")
                            .font_size(10.)
                            .color(p.faint),
                    )
                    .maybe(is_active, |el| {
                        el.child(
                            label()
                                .text("ACTIVE PLANNER")
                                .font_family("Menlo")
                                .font_size(9.5)
                                .color(if p.dark { (190, 202, 255) } else { p.accent }),
                        )
                    }),
            );
        if !is_active {
            let id_set = id.clone();
            header = header.child(action_button("Use for planning", false, p, move |_| {
                let value = id_set.clone();
                config_store::update(move |cfg| cfg.active_provider = value.clone());
            }));
        }
        block = block.child(header);

        block = block.child(
            label()
                .text("Base URL")
                .font_size(11.)
                .font_weight(FontWeight::BOLD)
                .color(p.muted),
        );
        block = block.child(settings_input(base_url, "https://…", p));
        block = block.child(
            label()
                .text("Model")
                .font_size(11.)
                .font_weight(FontWeight::BOLD)
                .color(p.muted),
        );
        block = block.child(settings_input(model, "model id", p));
        block = block.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text("API key")
                        .font_size(11.)
                        .font_weight(FontWeight::BOLD)
                        .color(p.muted),
                )
                .child(
                    label()
                        .text(if *key_stored.read() {
                            "Stored in Keychain"
                        } else {
                            "No key stored"
                        })
                        .font_family("Menlo")
                        .font_size(10.)
                        .color(if *key_stored.read() {
                            p.success
                        } else {
                            p.faint
                        }),
                ),
        );
        block = block.child(settings_input(
            key_input,
            "Paste a new key to store in macOS Keychain",
            p,
        ));

        // Actions + status
        block = block.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .spacing(8.)
                .cross_align(Alignment::Center)
                .child(action_button("Save", true, p, move |_| {
                    let id_save = id_use.clone();
                    let base = base_for_save.read().clone();
                    let model_value = model_for_save.read().clone();
                    config_store::update(move |cfg| {
                        if let Some(entry) = cfg.provider_mut(&id_save) {
                            entry.base_url = base.clone();
                            entry.model = model_value.clone();
                        }
                    });
                    let key = key_for_save.read().clone();
                    let mut message = "Saved.".to_owned();
                    let mut ok = true;
                    if !key.trim().is_empty() {
                        match config_store::keychain_set(&id_use, &key) {
                            Ok(()) => {
                                key_stored_for_save.set(true);
                                key_for_save.set(String::new());
                                message = "Saved and stored key in Keychain.".to_owned();
                            }
                            Err(err) => {
                                ok = false;
                                message = err;
                            }
                        }
                    }
                    status_for_save.set(Some((ok, message)));
                }))
                .child(action_button("Test connection", false, p, move |_| {
                    let id_t = id_test.clone();
                    let label_t = label_test.clone();
                    let base = base_for_test.read().clone();
                    let model_value = model_for_test.read().clone();
                    let typed_key = key_for_test.read().clone();
                    let key = if typed_key.trim().is_empty() {
                        match config_store::keychain_get(&id_t) {
                            Ok(Some(key)) => Some(key),
                            Ok(None) => None,
                            Err(err) => {
                                status_for_test.set(Some((false, format!("Keychain: {err}"))));
                                return;
                            }
                        }
                    } else {
                        Some(typed_key)
                    };
                    let Some(key) = key else {
                        status_for_test.set(Some((
                            false,
                            "Add an API key first (or save one).".to_owned(),
                        )));
                        return;
                    };
                    status_for_test.set(Some((
                        true,
                        format!("Testing {} · {}…", label_t, model_value),
                    )));
                    spawn(async move {
                        let result =
                            alterc_llm::test_connection(protocol, &id_t, &base, &key, &model_value)
                                .await;
                        match result {
                            Ok(msg) => status_for_test.set(Some((true, msg))),
                            Err(err) => status_for_test.set(Some((false, err))),
                        }
                    });
                }))
                .maybe(*key_stored.read(), |el| {
                    el.child(action_button("Remove key", false, p, move |_| {
                        match config_store::keychain_set(&id_remove, "") {
                            Ok(()) => {
                                key_stored_for_remove.set(false);
                                status_for_remove
                                    .set(Some((true, "Removed key from Keychain.".to_owned())));
                            }
                            Err(err) => status_for_remove.set(Some((false, err))),
                        }
                    }))
                }),
        );
        if let Some((ok, message)) = status.read().clone() {
            block = block.child(label().text(message).font_size(12.).color(if ok {
                p.muted
            } else {
                p.danger_text
            }));
        }
        block
    }
}

fn providers_section(config: &AppConfig, p: Palette) -> Rect {
    let active_line = match config.active_provider() {
        Some(provider) => format!("Active planner: {} · {}", provider.label, provider.model),
        None => "No active planner selected.".to_owned(),
    };
    let mut info = rect()
        .spacing(16.)
        .child(section_header(
            "Models & Providers",
            "Bring your own API keys. Keys live in macOS Keychain, never in config files or logs. The planner runs tools autonomously through the active provider.",
            p,
        ))
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(label().text(active_line.clone()).font_size(13.).font_weight(FontWeight::BOLD).color(p.text)),
                )
                .child(label().text("OpenAI-compatible Chat Completions covers OpenAI, OpenRouter, OpenCode, CommandCode and any custom endpoint. Anthropic uses the Messages API. Select one provider as planner; its model field is editable above.").font_size(12.5).color(p.muted)),
        );
    for provider in &config.providers {
        info = info.child(ProviderEditor {
            provider: provider.clone(),
            active: provider.id == config.active_provider,
            palette: p,
        });
    }
    info
}

// --- Voice --------------------------------------------------------------------

fn voice_section(config: &AppConfig, p: Palette) -> Rect {
    let mut cloud_model = use_state(|| config.voice.cloud_model.clone());
    let mut status =
        use_state(|| sidecars::system_status().unwrap_or_else(|_| json!({"error": "unavailable"})));
    let engine = config.voice.engine;
    let language = config.voice.language.clone();
    let status_value = status.read().clone();
    let apple_fa = status_value
        .get("apple_fa")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let apple_en = status_value
        .get("apple_en")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let on_device_en = status_value
        .get("on_device_en")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    rect()
        .spacing(16.)
        .child(section_header(
            "Voice",
            "Speak a command; the transcript lands in the composer (not auto-sent) so you can fix words before pressing Enter.",
            p,
        ))
        .child(
            card(p)
                .child(label().text("Engine").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .children(VoiceEngine::ALL.into_iter().map(|value| {
                            let selected = value == engine;
                            pill_button(value.label(), selected, p, move |_| {
                                config_store::update(move |cfg| cfg.voice.engine = value);
                            })
                        })),
                )
                .child(label().text("Auto uses Apple Speech when the selected language is supported on this Mac. For unsupported locales (Persian on this macOS), choose Cloud transcription explicitly below.").font_size(12.5).color(p.muted))
                .child(label().text("Language").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .children([("auto", "Auto"), ("fa-IR", "فارسی"), ("en-US", "English")].into_iter().map(|(value, title)| {
                            let selected = language == value;
                            let value = value.to_owned();
                            pill_button(title, selected, p, move |_| {
                                let value = value.clone();
                                config_store::update(move |cfg| cfg.voice.language = value.clone());
                            })
                        })),
                ),
        )
        .child(
            card(p)
                .child(label().text("Cloud transcription provider").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .spacing(6.)
                        .children(config.providers.iter().map(|provider| {
                            let selected = provider.id == config.voice.cloud_provider;
                            let id = provider.id.clone();
                            pill_button(&provider.label, selected, p, move |_| {
                                let value = id.clone();
                                config_store::update(move |cfg| cfg.voice.cloud_provider = value.clone());
                            })
                        })),
                )
                .child(label().text("Cloud transcription model").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect().width(Size::flex(1.)).child(settings_input(cloud_model, "whisper-1", p)),
                        )
                        .child(action_button("Save", false, p, move |_| {
                            let value = cloud_model.read().clone();
                            config_store::update(move |cfg| cfg.voice.cloud_model = value.clone());
                        })),
                )
                .child(label().text("Independent from the planner: uses this provider's own Base URL and Keychain key with POST /audio/transcriptions. Pick an audio-capable OpenAI-compatible provider (for example OpenAI with whisper-1).").font_size(12.5).color(p.muted)),
        )
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(label().text("Apple Speech on this Mac").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                        .child(action_button("Refresh", false, p, move |_| {
                            status.set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
                        })),
                )
                .child(
                    label()
                        .text(format!("Persian (fa-IR): {}   ·   English (en-US): {}   ·   on-device English: {}", if apple_fa { "supported" } else { "not supported" }, if apple_en { "supported" } else { "not supported" }, if on_device_en { "yes" } else { "no" }))
                        .font_size(12.5)
                        .color(if apple_fa { p.success } else { p.danger_text }),
                )
                .child(label().text("macOS Apple Speech does not currently list fa-IR, so Persian voice input uses the cloud transcription path when the active provider supports it. Recordings stay in the system temporary directory until transcribed (or immediately deleted when cancelled).").font_size(12.5).color(p.muted)),
        )
}

// --- Permissions --------------------------------------------------------------

fn permissions_section(p: Palette) -> Rect {
    let mut status =
        use_state(|| sidecars::system_status().unwrap_or_else(|_| json!({"error": "unavailable"})));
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
    let speech_raw = value.get("speech").and_then(Value::as_i64).unwrap_or(0);
    let mic_label = match mic_raw {
        3 => "Granted",
        2 => "Denied",
        1 => "Restricted",
        -1 => "Unknown",
        _ => "Not requested yet",
    };
    let speech_label = match speech_raw {
        3 => "Granted",
        2 => "Restricted",
        1 => "Denied",
        -1 => "Unknown",
        _ => "Not requested yet",
    };

    let row = |title: &'static str, state_text: &str, ok: bool, anchor: &'static str| {
        let mut card_el = card(p).child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .horizontal()
                        .spacing(10.)
                        .cross_align(Alignment::Center)
                        .child(status_dot(ok, p))
                        .child(
                            label()
                                .text(title)
                                .font_size(14.5)
                                .font_weight(FontWeight::BOLD)
                                .color(p.text),
                        )
                        .child(
                            label()
                                .text(state_text.to_owned())
                                .font_family("Menlo")
                                .font_size(11.)
                                .color(if ok { p.success } else { p.danger_text }),
                        ),
                )
                .child(action_button("Open System Settings", false, p, move |_| {
                    let _ = sidecars::open_system_settings(anchor);
                })),
        );
        card_el = card_el.spacing(0.);
        card_el
    };

    rect()
        .spacing(16.)
        .child(section_header(
            "Permissions & Safety",
            "Live checks run in AlterC.app itself. macOS applies Screen Recording and Accessibility changes to this app after it is relaunched.",
            p,
        ))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(if value.get("helper_missing").and_then(Value::as_bool).unwrap_or(false) {
                            "Voice helper missing from this build — microphone/speech status unavailable."
                        } else {
                            "Screen Recording & Accessibility are checked directly in this window."
                        })
                        .font_size(11.5)
                        .color(p.faint),
                )
                .child(
                    rect()
                        .horizontal()
                        .spacing(6.)
                        .child(action_button("Refresh", false, p, move |_| {
                            status.set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
                        }))
                        .child(action_button("Relaunch AlterC", true, p, move |_| {
                            let _ = sidecars::relaunch_current_bundle();
                        })),
                ),
        )
        .child(row("Screen Recording", &permission_word_ok(screen, p), screen, "Privacy_ScreenCapture"))
        .child(row("Accessibility", &permission_word_ok(ax, p), ax, "Privacy_Accessibility"))
        .child(row("Microphone", mic_label, mic_raw == 3, "Privacy_Microphone"))
        .child(row("Speech Recognition", speech_label, speech_raw == 3, "Privacy_SpeechRecognition"))
        .child(
            card(p)
                .child(label().text("Autonomy").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(label().text("Fully autonomous. After you send a prompt, AlterC's planner calls tools directly without per-step confirmation. Press the stop button in the composer to interrupt after the current action; permission failures stop the run and appear in the session log.").font_size(12.5).color(p.muted)),
        )
}

// --- MCP ----------------------------------------------------------------------

fn mcp_section(config: &AppConfig, p: Palette) -> Rect {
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
                .font_size(11.5)
                .color(p.code_text),
        );
    }

    rect()
        .spacing(16.)
        .child(section_header(
            "Agents & MCP",
            "AlterC can serve agent harnesses through the local alterc-mcp stdio server. It is off until you enable it here; while off, the server refuses requests.",
            p,
        ))
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .spacing(3.)
                                .child(label().text("Enable MCP server").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                                .child(label().text(if enabled { "Enabled — alterc-mcp answers initialize/tools/list/tools/call." } else { "Disabled — harnesses get a clear refusal until this is on." }).font_size(12.5).color(if enabled { p.success } else { p.muted })),
                        )
                        .child(pill_button(if enabled { "On" } else { "Off" }, enabled, p, move |_| {
                            config_store::update(move |cfg| cfg.mcp.enabled = !enabled);
                        })),
                ),
        )
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(label().text("Harness configuration").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                        .child(action_button(if *copied.read() { "Copied" } else { "Copy JSON" }, false, p, move |_| {
                            let _ = sidecars::copy_to_clipboard(&snippet_for_copy);
                            copied.set(true);
                        })),
                )
                .child(snippet_box)
                .child(label().text("Tools: scan_window, ax_windows, app_launch, click_text, type_text, press_key, wait_text, open_url, list_recipes. The server runs on demand over stdio; nothing is exposed on a network port.").font_size(12.5).color(p.muted)),
        )
}

// --- Privacy ------------------------------------------------------------------

fn privacy_section(config: &AppConfig, p: Palette) -> Rect {
    let mut history_count = use_state(|| config_store::load_history().sessions.len());
    let save = config.privacy.save_history;
    let history = config_store::load_history();
    let recent: Vec<String> = history
        .sessions
        .iter()
        .rev()
        .take(4)
        .map(|s| format!("{} — {}", summarize_prompt(&s.prompt), s.summary))
        .collect();
    let data_path = config_store::data_dir().to_string_lossy().into_owned();

    let mut card_el = card(p)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .spacing(3.)
                        .child(label().text("Save local session history").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                        .child(label().text("Stores prompts, assistant replies, and tool summaries locally. Nothing is uploaded.").font_size(12.5).color(p.muted)),
                )
                .child(pill_button(if save { "On" } else { "Off" }, save, p, move |_| {
                    config_store::update(move |cfg| cfg.privacy.save_history = !save);
                })),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(label().text(format!("{} saved sessions · {}", *history_count.read(), data_path)).font_family("Menlo").font_size(11.).color(p.faint))
                .child(action_button("Clear history", false, p, move |_| {
                    config_store::clear_history();
                    history_count.set(0);
                })),
        );
    if !recent.is_empty() {
        card_el = card_el.child(
            label()
                .text("Recent")
                .font_size(12.)
                .font_weight(FontWeight::BOLD)
                .color(p.muted),
        );
        for (i, line) in recent.iter().enumerate() {
            card_el = card_el.child(
                label()
                    .key(i)
                    .text(format!("• {line}"))
                    .font_size(12.)
                    .color(p.muted),
            );
        }
    }

    rect()
        .spacing(16.)
        .child(section_header(
            "History & Privacy",
            "Local history, clear controls, and where AlterC keeps its files.",
            p,
        ))
        .child(card_el)
        .child(
            card(p)
                .child(label().text("Other data").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(label().text(format!("Config: {}/config.json  ·  Secrets: macOS Keychain service xyz.altermode.alterc  ·  No telemetry, no cookies, no auto model downloads.", data_path)).font_size(12.5).color(p.muted)),
        )
}

fn summarize_prompt(prompt: &str) -> String {
    alterc_core::summarize(prompt, 60)
}

// --- About --------------------------------------------------------------------

fn about_section(_config: &AppConfig, p: Palette) -> Rect {
    rect()
        .spacing(16.)
        .child(section_header("About", "AlterC — a local-first desktop command layer by AlterMode.", p))
        .child(
            card(p)
                .child(label().text(format!("AlterC {}", env!("CARGO_PKG_VERSION"))).font_size(22.).font_weight(FontWeight::BOLD).color(p.text))
                .child(label().text("Private preview for macOS (Apple silicon). Built with Rust + Freya 0.5, Swift sidecars, and Apple Vision/CoreML on-device helpers.").font_size(13.).color(p.muted))
                .child(label().text("License: AlterC Restricted Commercial License 1.0 (ACRCL-1.0), interim. Speech models are not bundled; API keys stay in macOS Keychain.").font_size(12.5).color(p.muted)),
        )
        .child(
            card(p)
                .child(label().text("Links").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .child(action_button("altermode.xyz", false, p, |_| {
                            let _ = sidecars::open_url("https://altermode.xyz");
                        }))
                        .child(action_button("GitHub org", false, p, |_| {
                            let _ = sidecars::open_url("https://github.com/AlterMode");
                        }))
                        .child(action_button("mortezaa.com", false, p, |_| {
                            let _ = sidecars::open_url("https://mortezaa.com");
                        })),
                ),
        )
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .spacing(3.)
                                .child(label().text("Quit AlterC").font_size(13.5).font_weight(FontWeight::BOLD).color(p.text))
                                .child(label().text("Closes all AlterC windows and exits the app.").font_size(12.5).color(p.muted)),
                        )
                        .child(action_button("Quit", false, p, |_| {
                            std::process::exit(0);
                        })),
                ),
        )
}
