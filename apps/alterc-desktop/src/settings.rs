//! Separate AlterC Settings window (launched dynamically from the gear button).

use std::sync::atomic::{AtomicBool, Ordering};

use alterc_core::{
    AppConfig, MiniCorner, ProviderConfig, ProviderKey, ThemeMode, UiLanguage, VoiceEngine,
};
use freya::prelude::*;
use freya::sdk::use_track_watcher;
use serde_json::{Value, json};

use crate::config_store;
use crate::i18n::{Lang, is_rtl, resolve, tr, ui_font};
use crate::icons;
use crate::palette::{Palette, alpha, palette};
use crate::sidecars;
use crate::voice_models;

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
static ADD_KEY_OPEN: AtomicBool = AtomicBool::new(false);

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

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Section::General => tr(lang, "General", "عمومی", "عام", "通用"),
            Section::Providers => tr(lang, "Models", "مدل‌ها", "النماذج", "模型"),
            Section::Voice => tr(lang, "Voice", "صدا", "الصوت", "语音"),
            Section::Permissions => tr(lang, "Permissions", "دسترسی‌ها", "الأذونات", "权限"),
            Section::Mcp => tr(
                lang,
                "Agents & MCP",
                "ایجنت‌ها و MCP",
                "الوكلاء و MCP",
                "代理与 MCP",
            ),
            Section::Privacy => tr(lang, "Privacy", "حریم خصوصی", "الخصوصية", "隐私"),
            Section::About => tr(lang, "About", "درباره", "حول", "关于"),
        }
    }
}

pub fn open_settings_window(main_window_id: freya::winit::window::WindowId, _config: AppConfig) {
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
    spawn_in_window(async move {
        let _ = Platform::get()
            .launch_window(
                WindowConfig::new(settings_app)
                    .with_title("AlterC Settings")
                    .with_size(880., 640.)
                    .with_min_size(780., 540.)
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
                    .with_title("AlterC — Add key")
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

fn settings_app() -> impl IntoElement {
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

    let mut section_state = use_state(|| Section::General);
    let active = *section_state.read();

    let sidebar = render_sidebar(active, p, lang, rtl, font, section_state);
    let content = rect().width(Size::flex(1.)).height(Size::fill()).child(
        ScrollView::new()
            .width(Size::fill())
            .height(Size::fill())
            .spacing(0.)
            .show_scrollbar(true)
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(30., 34., 32., 34.))
                    .child(section_view(active, &config, p, lang)),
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

    let mut root = rect()
        .expanded()
        .background(p.bg)
        .font_family(font)
        .font_size(13.)
        .color(p.text)
        .child(shell);

    root
}

fn render_sidebar(
    active: Section,
    p: Palette,
    lang: Lang,
    rtl: bool,
    font: &'static str,
    mut section_state: State<Section>,
) -> Rect {
    let side_bg = if p.dark {
        (22, 20, 18)
    } else {
        (243, 238, 228)
    };
    let selected_bg = if p.dark { p.surface_2 } else { p.surface };
    rect()
        .width(Size::px(202.))
        .height(Size::fill())
        .background(side_bg)
        .padding(Gaps::new(22., 14., 0., 14.))
        .spacing(3.)
        .child(
            rect()
                .padding(Gaps::new(0., 8., 14., 8.))
                .spacing(2.)
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(7.)
                        .child(
                            rect()
                                .width(Size::px(20.))
                                .height(Size::px(20.))
                                .corner_radius(6.)
                                .background(p.logo_bg)
                                .center()
                                .child(
                                    SvgViewer::new(icons::LOGO_ON_INK)
                                        .width(Size::px(15.))
                                        .height(Size::px(15.))
                                        .show_loader(false),
                                ),
                        )
                        .child(
                            label()
                                .text("AlterC")
                                .font_family("Instrument Sans")
                                .font_size(14.)
                                .font_weight(FontWeight::BOLD)
                                .color(p.text),
                        ),
                )
                .child(
                    label()
                        .text(tr(lang, "Settings", "تنظیمات", "الإعدادات", "设置"))
                        .font_family(font)
                        .font_size(11.)
                        .color(p.faint),
                ),
        )
        .children(Section::ALL.into_iter().map(|item| {
            let selected = item == active;
            let mut indicator = rect()
                .horizontal()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .spacing(8.);
            if selected {
                indicator = indicator.child(
                    rect()
                        .width(Size::px(3.))
                        .height(Size::px(13.))
                        .corner_radius(1.5)
                        .background(p.accent),
                );
            }
            indicator = indicator.child(
                label()
                    .text(item.label(lang))
                    .font_family(font)
                    .font_size(12.5)
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .color(if selected { p.text } else { p.muted }),
            );
            Button::new()
                .flat()
                .background(if selected { selected_bg } else { side_bg })
                .hover_background(if p.dark {
                    (30, 27, 24)
                } else {
                    (236, 230, 218)
                })
                .border_fill(if selected { selected_bg } else { side_bg })
                .corner_radius(squircle(8., 0.3))
                .width(Size::fill())
                .height(Size::px(33.))
                .padding(Gaps::new(0., 10., 0., 10.))
                .on_press(move |_| section_state.set(item))
                .child(indicator)
        }))
        .child(rect().width(Size::fill()).height(Size::flex(1.)))
        .child(
            label()
                .text(format!(
                    "AlterC {}  ·  {}",
                    env!("CARGO_PKG_VERSION"),
                    if rtl { "RTL" } else { "LTR" }
                ))
                .font_family("Menlo")
                .font_size(9.5)
                .color(p.faint)
                .padding(Gaps::new(8., 8., 10., 8.)),
        )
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
    }
}

// --- Shared helpers -----------------------------------------------------------

fn squircle(radius: f32, smoothing: f32) -> CornerRadius {
    CornerRadius::new_all(radius).with_smoothing(smoothing)
}

fn align_for(lang: Lang) -> TextAlign {
    if is_rtl(lang) {
        TextAlign::Right
    } else {
        TextAlign::Left
    }
}

fn section_header(title: &str, subtitle: &str, p: Palette, lang: Lang) -> Rect {
    let align = align_for(lang);
    rect()
        .spacing(4.)
        .child(
            label()
                .text(title.to_owned())
                .font_size(22.)
                .font_weight(FontWeight::BOLD)
                .color(p.text)
                .text_align(align),
        )
        .child(
            label()
                .text(subtitle.to_owned())
                .font_size(12.5)
                .color(p.muted)
                .text_align(align),
        )
}

fn card(p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .background(if p.dark { p.surface } else { (255, 255, 253) })
        .corner_radius(squircle(14., 0.3))
        .padding(Gaps::new(16., 18., 16., 18.))
        .spacing(9.)
}

fn list_surface(p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .background(if p.dark { p.surface } else { (255, 255, 253) })
        .corner_radius(squircle(14., 0.3))
        .spacing(0.)
}

fn card_title(text: &str, p: Palette) -> Label {
    label()
        .text(text.to_owned())
        .font_size(13.5)
        .font_weight(FontWeight::BOLD)
        .color(p.text)
}

fn card_note(text: &str, p: Palette, lang: Lang) -> Label {
    label()
        .text(text.to_owned())
        .font_size(12.)
        .color(p.muted)
        .text_align(align_for(lang))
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
        .height(Size::px(35.))
        .background(p.surface_2)
        .focus_background(p.surface_2)
        .border_fill(alpha(p.surface_2, 0))
        .focus_border_fill(p.accent)
        .color(p.text)
        .placeholder_color(p.faint)
        .corner_radius(8.)
        .padding(Gaps::new(0., 10., 0., 10.))
        .text_align(align_for(lang))
}

fn field_label(text: &str, p: Palette) -> Label {
    label()
        .text(text.to_owned())
        .font_size(11.)
        .font_weight(FontWeight::BOLD)
        .color(p.muted)
}

fn pill_button(
    text: &str,
    selected: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    // Ink selected segment on a quiet surface track: one accent (vermilion) is
    // reserved for primary actions, not for every selected option.
    let selected_bg = alpha(p.text, 255);
    let unselected_bg = alpha(p.surface_2, 255);
    let unselected_hover = alpha(p.surface_3, 255);
    Button::new()
        .flat()
        .background(if selected { selected_bg } else { unselected_bg })
        .hover_background(if selected {
            selected_bg
        } else {
            unselected_hover
        })
        .border_fill(if selected {
            selected_bg
        } else {
            alpha(p.surface_2, 255)
        })
        .corner_radius(squircle(8., 0.25))
        .height(Size::px(28.))
        .padding(Gaps::new(0., 11., 0., 11.))
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(11.5)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .color(if selected { p.bg } else { p.muted }),
        )
}

fn segmented_track(p: Palette) -> Rect {
    rect()
        .horizontal()
        .spacing(2.)
        .padding(Gaps::new_all(3.))
        .background(p.surface_2)
        .corner_radius(squircle(10., 0.3))
}

fn action_button(
    text: &str,
    primary: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg) = if primary {
        (
            alpha(p.accent, 255),
            alpha(p.accent_hover, 255),
            alpha(p.on_accent, 255),
        )
    } else {
        (
            alpha(p.surface_2, 255),
            alpha(p.surface_3, 255),
            alpha(p.text, 255),
        )
    };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(hover)
        .border_fill(bg)
        .corner_radius(squircle(8., 0.3))
        .height(Size::px(30.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(12.)
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
}

fn icon_text_button(
    svg: &'static [u8],
    text: &str,
    primary: bool,
    p: Palette,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Button {
    let (bg, hover, fg) = if primary {
        (
            alpha(p.accent, 255),
            alpha(p.accent_hover, 255),
            alpha(p.on_accent, 255),
        )
    } else {
        (
            alpha(p.surface_2, 255),
            alpha(p.surface_3, 255),
            alpha(p.text, 255),
        )
    };
    Button::new()
        .flat()
        .background(bg)
        .hover_background(hover)
        .border_fill(bg)
        .corner_radius(squircle(8., 0.3))
        .height(Size::px(30.))
        .padding(Gaps::new(0., 11., 0., 9.))
        .on_press(on_press)
        .child(
            rect()
                .horizontal()
                .spacing(5.)
                .cross_align(Alignment::Center)
                .child(icons::icon(svg, 12., (fg.0, fg.1, fg.2)))
                .child(
                    label()
                        .text(text.to_owned())
                        .font_size(12.)
                        .font_weight(FontWeight::MEDIUM)
                        .color(fg),
                ),
        )
}

fn status_dot(ok: bool, p: Palette) -> Rect {
    rect()
        .width(Size::px(8.))
        .height(Size::px(8.))
        .corner_radius(4.)
        .background(if ok { p.success } else { p.danger })
}

fn permission_word_ok(ok: bool, lang: Lang) -> String {
    if ok {
        tr(lang, "Granted", "داده شده", "ممنوح", "已授权").to_owned()
    } else {
        tr(lang, "Not granted", "داده نشده", "غير ممنوح", "未授权").to_owned()
    }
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

fn general_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let mut launch_msg = use_state(|| None::<(bool, String)>);
    let current_theme = config.theme;
    let launch_enabled = config.launch_at_login;
    let ui_language = config.language;
    let corner = config.mini.corner;
    let has_drag_pos = config.mini.position.is_some();

    rect()
        .spacing(14.)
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
        .child(
            card(p)
                .child(card_title(tr(lang, "Appearance", "ظاهر", "المظهر", "外观"), p))
                .child(
                    segmented_track(p)
                        .children(ThemeMode::ALL.into_iter().map(|theme| {
                            let selected = theme == current_theme;
                            pill_button(theme_label(theme, lang), selected, p, move |_| {
                                config_store::update(move |cfg| cfg.theme = theme);
                            })
                        })),
                )
                .child(card_note(
                    tr(
                        lang,
                        "Paper and ink by default; System follows macOS appearance when AlterC starts. Light and dark apply across open windows immediately.",
                        "کاغذ و جوهر به‌صورت پیش‌فرض؛ حالت سیستم هنگام شروع از macOS پیروی می‌کند. روشن و تیره فوراً روی همهٔ پنجره‌ها اعمال می‌شود.",
                        "ورق وحبر افتراضيًا؛ يتبع النظام مظهر macOS عند البدء. يُطبَّق الفاتح والداكن فورًا على كل النوافذ.",
                        "默认使用纸张与墨色；跟随系统会在启动时读取 macOS 外观。浅色和深色会立即应用到已打开的窗口。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .child(card_title(tr(lang, "Language", "زبان", "اللغة", "语言"), p))
                .child(
                    segmented_track(p)
                        .children(UiLanguage::ALL.into_iter().map(|choice| {
                            let selected = choice == ui_language;
                            pill_button(choice.label(), selected, p, move |_| {
                                config_store::update(move |cfg| cfg.language = choice);
                            })
                        })),
                )
                .child(card_note(
                    tr(
                        lang,
                        "System rotates composer prompts across Persian, English, Arabic, and Chinese. Picking a language locks the interface and its prompts to that language; the chosen prompt language before you set it is kept even after you start typing.",
                        "حالت سیستم پیام‌های ورودی را بین فارسی، انگلیسی، عربی و چینی می‌چرخاند. با انتخاب یک زبان، رابط و پیام‌های ورودی به همان زبان قفل می‌شوند و تا وقتی زبان را عوض نکنی همان زبان می‌ماند.",
                        "النظام يبدّل عبارات الإدخال بين الفارسية والإنجليزية والعربية والصينية. اختيار لغة يثبّت الواجهة وعبارات الإدخال عليها حتى تغيّرها.",
                        "“跟随系统”会让输入框提示在波斯语、英语、阿拉伯语和中文之间轮换。选定语言后，界面与提示都会固定在该语言，直到你再次更改。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Mini mode corner", "گوشهٔ حالت کوچک", "زاوية الوضع المصغّر", "迷你模式角落"),
                    p,
                ))
                .child(
                    segmented_track(p)
                        .children(MiniCorner::ALL.into_iter().map(|choice| {
                            let selected = choice == corner;
                            pill_button(corner_label(choice, lang), selected, p, move |_| {
                                config_store::set_mini_corner(choice);
                            })
                        })),
                )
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
                    el.child(label().text(tr(
                        lang,
                        "Using your dragged position instead of the corner preset.",
                        "در حال استفاده از موقعیت کشیده‌شدهٔ تو به‌جای گوشهٔ پیش‌فرض.",
                        "يُستخدم الموضع الذي سحبته بدلًا من الزاوية المحددة.",
                        "当前使用你拖动保存的位置，而不是角落预设。",
                    )).font_size(11.5).color(p.accent_text))
                }),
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
                                .child(card_title(
                                    tr(lang, "Launch at login", "اجرا در شروع ورود", "التشغيل عند تسجيل الدخول", "登录时启动"),
                                    p,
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
                                )),
                        )
                        .child(pill_button(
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
                        )),
                )
                .maybe(launch_msg.read().is_some(), |el| {
                    let msg = launch_msg.read().clone().unwrap_or((true, String::new()));
                    el.child(label().text(msg.1).font_size(12.).color(if msg.0 { p.success } else { p.danger_text }))
                }),
        )
        .child(
            card(p)
                .child(card_title(tr(lang, "Composer", "ورودی متن", "مربع الإدخال", "输入框"), p))
                .child(card_note(
                    tr(
                        lang,
                        "The empty composer starts as one compact line and grows line by line into a text area (up to seven visible lines). Enter sends, Shift+Enter adds a line. Persian/Arabic text aligns and orders right-to-left automatically, and the placeholder fades to the next prompt every few seconds.",
                        "ورودی خالی یک خط کوتاه است و با تایپ خط‌به‌خط به textarea تبدیل می‌شود (حداکثر هفت خط دیده می‌شود). Enter می‌فرستد و Shift+Enter خط جدید می‌زند. متن فارسی/عربی خودکار راست‌چین و راست‌به‌چپ می‌شود و placeholder هر چند ثانیه با محوشدگی به پیام بعدی می‌رود.",
                        "يبدأ الإدخال الفارغ سطرًا واحدًا قصيرًا ثم يكبر سطرًا بسطر إلى منطقة نص (حتى سبعة أسطر ظاهرة). Enter يرسل و Shift+Enter يضيف سطرًا. النص الفارسي/العربي يُحاذى ويُرتَّب من اليمين لليسار تلقائيًا، وتتلاشى العبارة الإرشادية إلى التالية كل بضع ثوانٍ.",
                        "空输入框默认只占一行，输入时逐行变高成为多行文本域（最多显示七行）。Enter 发送，Shift+Enter 换行。波斯语/阿拉伯语会自动右对齐并按从右到左排版；占位提示每隔几秒淡入切换。",
                    ),
                    p,
                    lang,
                )),
        )
}

// --- Providers ----------------------------------------------------------------

fn providers_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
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
            "No active planner yet. Pick an Ollama model below or add a cloud key.",
            "هنوز پلنر فعالی نداری. از پایین یک مدل Ollama انتخاب کن یا کلید ابری اضافه کن.",
            "لا يوجد مخطط نشط بعد. اختر نموذج Ollama أدناه أو أضف مفتاحًا سحابيًا.",
            "还没有主力模型。在下面选一个 Ollama 模型，或添加云端密钥。",
        )
        .to_owned(),
    };
    let align = align_for(lang);
    let mut info = rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Models", "مدل‌ها", "النماذج", "模型"),
            tr(
                lang,
                "Ollama runs local models without an API key. Cloud models need a key: press Add on a provider, paste one key, and choose it with Use.",
                "Ollama مدل‌های محلی را بدون کلید API اجرا می‌کند. مدل‌های ابری کلید می‌خواهند: روی افزودن یک ارائه‌دهنده بزن، کلید را وارد کن و با Use انتخابش کن.",
                "يشغّل Ollama النماذج المحلية دون مفتاح API. تحتاج النماذج السحابية مفتاحًا: اضغط إضافة لدى مزوّد وألصق المفتاح ثم اختره بـ Use.",
                "Ollama 无需 API 密钥即可运行本地模型。云端模型需要密钥：在提供方旁点“添加”，粘贴密钥后用“使用”选中。",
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
                        .text_align(align),
                ),
        )
        .child(
            OllamaCard {
                config: config.clone(),
                p,
                lang,
            }
            .into_element(),
        );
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

/// Ollama is the one local-LLM path: AlterC talks to its local server and lists
/// installed models; no API key is involved.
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
        let provider = self.config.provider("ollama").cloned().unwrap_or_else(|| {
            alterc_core::default_providers()
                .into_iter()
                .find(|x| x.id == "ollama")
                .expect("ollama preset")
        });
        let initial_url = provider.base_url.clone();
        let active = self.config.active_provider == "ollama";
        let active_model = provider.model.clone();
        let mut server_url = use_state(|| initial_url.clone());
        let mut result = use_state(|| None::<Result<Vec<String>, String>>);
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
        let mut url_for_list = server_url;

        let mut card_el = rect()
            .width(Size::fill())
            .background(p.surface)
            .corner_radius(squircle(12., 0.3))
            .padding(Gaps::new(14., 16., 14., 16.))
            .spacing(9.)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .main_align(Alignment::SpaceBetween)
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .spacing(3.)
                            .child(
                                rect()
                                    .horizontal()
                                    .spacing(7.)
                                    .cross_align(Alignment::Center)
                                    .child(card_title("Ollama (local)", p))
                                    .maybe(active, |el| {
                                        el.child(
                                            label()
                                                .text(tr(lang, "ACTIVE", "فعال", "نشط", "当前").to_ascii_uppercase())
                                                .font_family("Menlo")
                                                .font_size(9.)
                                                .color(p.accent_text),
                                        )
                                    }),
                            )
                            .child(card_note(
                                tr(
                                    lang,
                                    "Local text models through Ollama. No API key; models stay on this Mac.",
                                    "مدل‌های متنی محلی از طریق Ollama. بدون کلید API؛ مدل‌ها روی همین مک می‌مانند.",
                                    "نماذج نصية محلية عبر Ollama. بلا مفتاح API؛ تبقى النماذج على هذا الـ Mac.",
                                    "通过 Ollama 使用本地文本模型，不需要 API 密钥，模型只在这台 Mac 上。",
                                ),
                                p,
                                lang,
                            )),
                    )
                    .child(action_button(
                        tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                        false,
                        p,
                        move |_| reload_for_button(),
                    )),
            );

        // Server URL is the only address exposed in Settings, because this is
        // the local-model case; default stays http://127.0.0.1:11434/v1.
        card_el = card_el.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Server URL (local)",
                            "آدرس سرور (محلی)",
                            "رابط الخادم (محلي)",
                            "服务地址（本地）",
                        ))
                        .font_family("Menlo")
                        .font_size(10.)
                        .color(p.faint)
                        .width(Size::px(150.)),
                )
                .child(rect().width(Size::flex(1.)).child(settings_input(
                    server_url,
                    "http://127.0.0.1:11434/v1",
                    p,
                    lang,
                )))
                .child(action_button(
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
                                });
                            }
                        });
                        reload_for_save();
                    },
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
                    .into_element(),
                Some(Ok(models)) => {
                    let url_value = url_for_list.read().clone();
                    let mut list = rect().width(Size::fill()).spacing(4.);
                    for name in models {
                        let is_active = active && active_model == name;
                        let model_name = name.clone();
                        let model_url = url_value.clone();
                        let mut row = rect()
                            .horizontal()
                            .width(Size::fill())
                            .content(Content::Flex)
                            .padding(Gaps::new(8., 10., 8., 10.))
                            .spacing(8.)
                            .cross_align(Alignment::Center)
                            .background(if is_active { p.accent_soft } else { p.surface_2 })
                            .corner_radius(squircle(8., 0.25))
                            .child(
                                label()
                                    .text(name.clone())
                                    .font_family("Menlo")
                                    .font_size(11.5)
                                    .color(p.text)
                                    .width(Size::flex(1.)),
                            );
                        if is_active {
                            row = row.child(
                                label()
                                    .text(tr(lang, "ACTIVE", "فعال", "نشط", "当前").to_ascii_uppercase())
                                    .font_family("Menlo")
                                    .font_size(9.)
                                    .color(p.accent_text),
                            );
                        } else {
                            row = row.child(action_button(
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
                                            });
                                        }
                                        cfg.active_provider = "ollama".to_owned();
                                        cfg.active_key = String::new();
                                    });
                                },
                            ));
                        }
                        list = list.child(row);
                    }
                    list.into_element()
                }
                Some(Err(_err)) => rect()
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
                            .color(p.muted),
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
                None => rect().into_element(),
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
        let provider = self.provider.clone();
        let target = provider.clone();
        let has_keys = !provider.keys.is_empty();
        let mut head = rect()
            .horizontal()
            .width(Size::fill())
            .main_align(Alignment::SpaceBetween)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(
                rect()
                    .horizontal()
                    .spacing(8.)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .text(provider.label.clone())
                            .font_size(15.5)
                            .font_weight(FontWeight::BOLD)
                            .color(p.text),
                    )
                    .child(
                        label()
                            .text(provider.protocol.label())
                            .font_family("Menlo")
                            .font_size(9.5)
                            .color(p.faint),
                    )
                    .maybe(self.active_provider && self.active_key_id.is_some(), |el| {
                        el.child(
                            label()
                                .text(
                                    tr(lang, "PLANNER", "پلنر", "المخطط", "主力")
                                        .to_ascii_uppercase(),
                                )
                                .font_family("Menlo")
                                .font_size(9.)
                                .color(p.accent_text),
                        )
                    }),
            )
            .child(icon_text_button(
                icons::PLUS,
                tr(lang, "Add", "افزودن", "إضافة", "添加"),
                false,
                p,
                move |_| open_add_key_window(target.clone()),
            ));
        let mut block = rect()
            .width(Size::fill())
            .background(p.surface)
            .border(
                Border::new()
                    .width(1.)
                    .fill(if self.active_provider && has_keys {
                        p.border_strong
                    } else {
                        p.border
                    }),
            )
            .corner_radius(squircle(12., 0.3))
            .padding(Gaps::new(14., 16., 14., 16.))
            .spacing(8.)
            .child(head);
        if has_keys {
            for key in &provider.keys {
                let active =
                    self.active_provider && self.active_key_id.as_deref() == Some(key.id.as_str());
                block = block.child(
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
        } else {
            block = block.child(
                label()
                    .text(tr(
                        lang,
                        "No keys yet. Press Add to save the first API key for this provider.",
                        "هنوز کلیدی نیست. افزودن را بزن تا اولین کلید API این ارائه‌دهنده ذخیره شود.",
                        "لا مفاتيح بعد. اضغط إضافة لحفظ أول مفتاح API لهذا المزوّد.",
                        "还没有密钥。点“添加”保存这个提供方的第一个 API 密钥。",
                    ))
                    .font_size(12.)
                    .color(p.faint)
                    .text_align(align_for(lang)),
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
        let key = self.key.clone();
        let provider_id = self.provider_id.clone();
        let protocol = self.protocol;
        let mut status = use_state(|| None::<(bool, String)>);

        let account_remove = config_store::keychain_account(&self.provider_id, &key.id);
        let remove_id = key.id.clone();
        let remove_title = key.title.clone();

        // Use
        let use_key = key.id.clone();
        let use_provider = provider_id.clone();

        // Test
        let test_provider_id = provider_id.clone();
        let test_account = config_store::keychain_account(&self.provider_id, &key.id);
        let test_base = key.base_url.clone();
        let test_model = key.model.clone();
        let mut status_for_test = status;
        let mut status_for_use = status;

        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .padding(Gaps::new(10., 10., 10., 10.))
            .spacing(10.)
            .cross_align(Alignment::Center)
            .background(if self.active {
                p.accent_soft
            } else {
                p.surface_2
            })
            .border(
                Border::new()
                    .width(1.)
                    .fill(if self.active { p.accent } else { p.border }),
            )
            .corner_radius(squircle(9., 0.3))
            .child(
                rect()
                    .width(Size::px(28.))
                    .height(Size::px(28.))
                    .corner_radius(squircle(8., 0.3))
                    .background(if self.active { p.surface } else { p.surface_3 })
                    .center()
                    .child(icons::icon(
                        icons::KEY,
                        13.,
                        if self.active { p.accent_text } else { p.muted },
                    )),
            )
            .child(
                rect()
                    .width(Size::flex(1.))
                    .min_width(Size::px(0.))
                    .spacing(2.)
                    .child(
                        rect()
                            .horizontal()
                            .spacing(6.)
                            .cross_align(Alignment::Center)
                            .child(
                                label()
                                    .text(key.title.clone())
                                    .font_size(13.)
                                    .font_weight(FontWeight::BOLD)
                                    .color(p.text)
                                    .max_width(Size::px(250.)),
                            )
                            .maybe(self.active, |el| {
                                el.child(
                                    label()
                                        .text(
                                            tr(lang, "ACTIVE", "فعال", "نشط", "当前")
                                                .to_ascii_uppercase(),
                                        )
                                        .font_family("Menlo")
                                        .font_size(9.)
                                        .color(p.accent_text),
                                )
                            }),
                    )
                    .child(
                        label()
                            .text(format!(
                                "{}  ·  {}",
                                key.masked_label(),
                                sidecars::truncate(&key.model, 22)
                            ))
                            .font_family("Menlo")
                            .font_size(10.)
                            .color(p.muted)
                            .max_width(Size::px(320.)),
                    )
                    .child(
                        label()
                            .text(sidecars::truncate(&key.base_url, 46))
                            .font_family("Menlo")
                            .font_size(9.5)
                            .color(p.faint)
                            .max_width(Size::px(320.)),
                    ),
            );
        if !self.active {
            row = row.child(action_button(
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
        row = row.child(action_button(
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
        row = row.child(
            Button::new()
                .flat()
                .background(alpha(p.surface, 0))
                .hover_background(alpha(p.danger, 28))
                .border_fill(alpha(p.surface, 0))
                .corner_radius(squircle(8., 0.3))
                .width(Size::px(30.))
                .height(Size::px(30.))
                .padding(Gaps::new_all(0.))
                .on_press(move |_| {
                    let account = account_remove.clone();
                    let key_id = remove_id.clone();
                    let _ = &remove_title;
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
                .child(icons::icon(icons::TRASH, 13., p.faint)),
        );

        let mut out = rect().width(Size::fill()).spacing(4.).child(row);
        if let Some((ok, message)) = status.read().clone() {
            out = out.child(
                label()
                    .text(message)
                    .font_size(11.)
                    .color(if ok { p.muted } else { p.danger_text })
                    .padding(Gaps::new(0., 6., 2., 6.)),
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
    let font = ui_font(lang);
    let provider_label = target.label.clone();
    let provider_id = target.id.clone();
    let protocol = target.protocol;
    let mut title = use_state(String::new);
    let mut key_input = use_state(String::new);
    let mut base_url = use_state(|| target.base_url.clone());
    let mut model = use_state(|| target.model.clone());
    let mut status = use_state(|| None::<(bool, String)>);
    let mut save_status = status;
    let mut save_title = title;
    let mut save_key = key_input;
    let mut save_base = base_url;
    let mut save_model = model;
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
                        .font_size(19.)
                        .font_weight(FontWeight::BOLD)
                        .color(p.text),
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
                        .color(p.faint),
                ),
        )
        .child(field_label(tr(lang, "Title", "عنوان", "العنوان", "标题"), p))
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
        .child(field_label("API key", p))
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
        .child(field_label("Base URL", p))
        .child(settings_input(base_url, "https://…", p, lang))
        .child(field_label(tr(lang, "Model", "مدل", "النموذج", "模型"), p))
        .child(settings_input(model, "model id", p, lang))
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
                .max_width(Size::px(500.)),
        )
        .maybe(status.read().is_some(), |el| {
            let msg = status.read().clone().unwrap_or((true, String::new()));
            el.child(
                label()
                    .text(msg.1)
                    .font_family(font)
                    .font_size(11.5)
                    .color(p.danger_text),
            )
        })
        .child(rect().width(Size::fill()).height(Size::px(6.)))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::End)
                .spacing(8.)
                .child(action_button(
                    tr(lang, "Cancel", "انصراف", "إلغاء", "取消"),
                    false,
                    p,
                    move |_| {
                        ADD_KEY_OPEN.store(false, Ordering::SeqCst);
                        Platform::get().close_window(close_window_id);
                    },
                ))
                .child(action_button(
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
                )),
        )
}

// --- Voice --------------------------------------------------------------------

fn engine_label(engine: VoiceEngine, lang: Lang) -> &'static str {
    match engine {
        VoiceEngine::Auto => tr(lang, "Auto", "خودکار", "تلقائي", "自动"),
        VoiceEngine::Apple => tr(
            lang,
            "Apple Speech",
            "Apple Speech",
            "Apple Speech",
            "Apple Speech",
        ),
        VoiceEngine::Cloud => tr(lang, "Cloud", "ابر", "سحابي", "云端"),
        VoiceEngine::Local => tr(
            lang,
            "Local · Nemotron Farsi",
            "محلی · Nemotron فارسی",
            "محلي · Nemotron فارسي",
            "本地 · Nemotron Farsi",
        ),
    }
}

fn radio_dot(selected: bool, p: Palette) -> Rect {
    rect()
        .width(Size::px(17.))
        .height(Size::px(17.))
        .corner_radius(9.)
        .background(p.surface)
        .border(
            Border::new()
                .width(1.5)
                .fill(if selected { p.accent } else { p.border }),
        )
        .center()
        .maybe_child(selected.then(|| {
            rect()
                .width(Size::px(8.))
                .height(Size::px(8.))
                .corner_radius(4.)
                .background(p.accent)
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
    let align = align_for(lang);
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .padding(Gaps::new(12., 14., 12., 14.))
        .spacing(11.)
        .cross_align(Alignment::Center)
        .child(radio_dot(selected, p))
        .child(
            rect()
                .width(Size::flex(1.))
                .min_width(Size::px(0.))
                .spacing(2.)
                .child(
                    label()
                        .text(title.to_owned())
                        .font_size(13.5)
                        .font_weight(FontWeight::BOLD)
                        .color(p.text)
                        .text_align(align),
                )
                .child(
                    label()
                        .text(subtitle.to_owned())
                        .font_size(11.5)
                        .color(p.muted)
                        .text_align(align),
                )
                .child(
                    label()
                        .text(meta.to_owned())
                        .font_family("Menlo")
                        .font_size(9.5)
                        .color(if meta_ok { p.success } else { p.faint })
                        .text_align(align),
                ),
        )
        .child(if selected {
            label()
                .text(tr(lang, "SELECTED", "انتخاب‌شده", "محدّد", "已选").to_ascii_uppercase())
                .font_family("Menlo")
                .font_size(9.)
                .color(p.accent_text)
                .into_element()
        } else {
            action_button(
                tr(lang, "Use", "استفاده", "استخدام", "使用"),
                false,
                p,
                on_press,
            )
            .into_element()
        })
        .key(id)
}

fn thin_rule(p: Palette) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(1.))
        .background(p.border)
}

#[derive(PartialEq)]
struct VoiceModelRow {
    id: &'static str,
    /// false = speech-to-text input model, true = text-to-speech output model.
    output: bool,
    selected: bool,
    installed: bool,
    p: Palette,
    lang: Lang,
    revision: State<u32>,
}

impl Component for VoiceModelRow {
    fn render(&self) -> impl IntoElement {
        let p = self.p;
        let lang = self.lang;
        let model = voice_models::spec(self.id).expect("voice model spec");
        let mut busy = use_state(|| false);
        let mut message = use_state(|| None::<(bool, String)>);
        let mut revision = self.revision;
        let busy_now = *busy.read();

        // Install
        let install_id = self.id;
        let mut install_busy = busy;
        let mut install_msg = message;
        // Remove
        let remove_id = self.id;
        let mut remove_busy = busy;
        let mut remove_msg = message;
        // Use
        let use_id = self.id;
        let output = self.output;

        let mut row = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .padding(Gaps::new(12., 14., 12., 14.))
            .spacing(11.)
            .cross_align(Alignment::Center)
            .child(radio_dot(self.selected, p))
            .child(
                rect()
                    .width(Size::flex(1.))
                    .min_width(Size::px(0.))
                    .spacing(2.)
                    .child(
                        rect()
                            .horizontal()
                            .spacing(7.)
                            .cross_align(Alignment::Center)
                            .child(
                                label()
                                    .text(model.title.to_owned())
                                    .font_size(13.5)
                                    .font_weight(FontWeight::BOLD)
                                    .color(p.text),
                            )
                            .maybe(self.selected, |el| {
                                el.child(
                                    label()
                                        .text(
                                            if self.output {
                                                tr(lang, "ON", "روشن", "مفعّل", "开")
                                            } else {
                                                tr(lang, "SELECTED", "انتخاب‌شده", "محدّد", "已选")
                                            }
                                            .to_ascii_uppercase(),
                                        )
                                        .font_family("Menlo")
                                        .font_size(9.)
                                        .color(p.accent_text),
                                )
                            })
                            .maybe(self.installed && !self.selected, |el| {
                                el.child(
                                    label()
                                        .text(
                                            tr(lang, "INSTALLED", "نصب‌شده", "مثبّت", "已安装")
                                                .to_ascii_uppercase(),
                                        )
                                        .font_family("Menlo")
                                        .font_size(9.)
                                        .color(p.success),
                                )
                            }),
                    )
                    .child(
                        label()
                            .text(model.subtitle.to_owned())
                            .font_size(11.5)
                            .color(p.muted)
                            .text_align(align_for(lang)),
                    )
                    .child(
                        label()
                            .text(format!("{} · {}", model.size_label, model.license))
                            .font_family("Menlo")
                            .font_size(9.5)
                            .color(p.faint)
                            .text_align(align_for(lang)),
                    ),
            );

        if self.installed {
            if !self.selected {
                row = row.child(action_button(
                    tr(lang, "Use", "استفاده", "استخدام", "使用"),
                    false,
                    p,
                    move |_| {
                        config_store::update(move |cfg| {
                            if output {
                                cfg.voice.tts_model = use_id.to_owned();
                            } else {
                                cfg.voice.input_model = use_id.to_owned();
                            }
                        });
                    },
                ));
            }
            row = row.child(
                Button::new()
                    .flat()
                    .background(alpha(p.surface, 0))
                    .hover_background(alpha(p.danger, 26))
                    .border_fill(alpha(p.surface, 0))
                    .corner_radius(squircle(8., 0.3))
                    .width(Size::px(30.))
                    .height(Size::px(30.))
                    .padding(Gaps::new_all(0.))
                    .enabled(!busy_now)
                    .on_press(move |_| {
                        let id = remove_id;
                        let remove_output = output;
                        remove_busy.set(true);
                        remove_msg.set(None);
                        spawn_in_window(async move {
                            let res = voice_models::remove_model(id);
                            remove_busy.set(false);
                            match res {
                                Ok(()) => {
                                    config_store::update(move |cfg| {
                                        if remove_output {
                                            if cfg.voice.tts_model == id {
                                                cfg.voice.tts_model.clear();
                                            }
                                        } else if cfg.voice.input_model == id {
                                            cfg.voice.input_model = "auto".to_owned();
                                        }
                                    });
                                    let next = revision.read().wrapping_add(1);
                                    revision.set(next);
                                }
                                Err(err) => remove_msg.set(Some((false, err))),
                            }
                        });
                    })
                    .child(icons::icon(
                        icons::TRASH,
                        13.,
                        if busy_now { p.faint } else { p.muted },
                    )),
            );
        } else {
            let label_text = if busy_now {
                tr(
                    lang,
                    "Installing…",
                    "در حال نصب…",
                    "جارٍ التثبيت…",
                    "正在安装…",
                )
                .to_owned()
            } else {
                tr(lang, "Install", "نصب", "تثبيت", "安装").to_owned()
            };
            row = row.child(
                Button::new()
                    .flat()
                    .background(if busy_now {
                        alpha(p.surface_2, 255)
                    } else {
                        alpha(p.accent, 255)
                    })
                    .hover_background(if busy_now {
                        alpha(p.surface_2, 255)
                    } else {
                        alpha(p.accent_hover, 255)
                    })
                    .border_fill(if busy_now {
                        alpha(p.border, 255)
                    } else {
                        alpha(p.accent, 255)
                    })
                    .corner_radius(squircle(8., 0.3))
                    .height(Size::px(30.))
                    .padding(Gaps::new(0., 12., 0., 12.))
                    .enabled(!busy_now)
                    .on_press(move |_| {
                        if *install_busy.read() {
                            return;
                        }
                        let id = install_id;
                        let install_output = output;
                        install_busy.set(true);
                        install_msg.set(None);
                        spawn_in_window(async move {
                            let res = voice_models::install_model(id).await;
                            install_busy.set(false);
                            match res {
                                Ok(()) => {
                                    // First install of a speech model becomes the active one when
                                    // nothing local/built-in was explicitly chosen yet.
                                    if !install_output {
                                        config_store::update(move |cfg| {
                                            let current = cfg.voice.input_model.trim();
                                            if current.is_empty() || current == "auto" {
                                                cfg.voice.input_model = id.to_owned();
                                            }
                                        });
                                    }
                                    let next = revision.read().wrapping_add(1);
                                    revision.set(next);
                                }
                                Err(err) => install_msg.set(Some((false, err))),
                            }
                        });
                    })
                    .child(
                        label()
                            .text(label_text)
                            .font_size(12.)
                            .font_weight(FontWeight::MEDIUM)
                            .color(if busy_now { p.muted } else { p.on_accent }),
                    ),
            );
        }

        let mut out = rect().width(Size::fill()).spacing(0.).child(row);
        if busy_now {
            out = out.child(
                label()
                    .text(format!(
                        "{} ({})",
                        tr(
                            lang,
                            "Downloading and preparing the local runtime. Keep AlterC open; this can take a few minutes the first time.",
                            "در حال دانلود و آماده‌سازی رانتایم محلی. AlterC را باز نگه دار؛ بار اول ممکن است چند دقیقه طول بکشد.",
                            "جارٍ التنزيل وتجهيز بيئة التشغيل المحلية. أبقِ AlterC مفتوحًا؛ قد يستغرق ذلك دقائق أول مرة.",
                            "正在下载并准备本地运行环境。请保持 AlterC 打开；首次可能需要几分钟。",
                        ),
                        model.size_label
                    ))
                    .font_family(ui_font(lang))
                    .font_size(11.)
                    .color(p.muted)
                    .padding(Gaps::new(0., 14., 10., 44.)),
            );
        }
        if let Some((ok, text)) = message.read().clone() {
            out = out.child(
                label()
                    .text(text)
                    .font_family(ui_font(lang))
                    .font_size(11.)
                    .color(if ok { p.success } else { p.danger_text })
                    .padding(Gaps::new(0., 14., 10., 44.)),
            );
        }
        out
    }
}

fn voice_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let mut revision = use_state(|| 0u32);
    let _revision_value = *revision.read();
    let mut status =
        use_state(|| sidecars::system_status().unwrap_or_else(|_| json!({"error": "unavailable"})));
    let status_value = status.read().clone();
    let apple_fa = status_value
        .get("apple_fa")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let apple_en = status_value
        .get("apple_en")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let selected_model = config.voice.effective_input_model();
    let language = config.voice.language.clone();
    let apple_supported = match language.as_str() {
        "fa-IR" => apple_fa,
        "en-US" => apple_en,
        _ => apple_fa || apple_en,
    };
    let apple_meta = if apple_supported {
        tr(
            lang,
            "Supported for the current spoken language",
            "برای زبان گفتار فعلی پشتیبانی می‌شود",
            "مدعوم للغة الكلام الحالية",
            "支持当前口语语言",
        )
    } else if language == "fa-IR" || language == "auto" {
        tr(
            lang,
            "English only on this Mac — no Persian",
            "روی این مک فقط انگلیسی — بدون فارسی",
            "الإنجليزية فقط على هذا الـ Mac — لا فارسية",
            "这台 Mac 仅支持英语 — 不支持波斯语",
        )
    } else {
        tr(
            lang,
            "Not supported for this language on this Mac",
            "برای این زبان روی این مک پشتیبانی نمی‌شود",
            "غير مدعوم لهذه اللغة على هذا الـ Mac",
            "这台 Mac 不支持该语言",
        )
    };

    // Cloud entry is useful only when a cloud provider has a saved key.
    let cloud_provider_id = if config.voice.cloud_provider.trim().is_empty() {
        "openai"
    } else {
        config.voice.cloud_provider.as_str()
    };
    let has_cloud_key = config
        .provider(cloud_provider_id)
        .map(|provider| !provider.local && config.key_entry(&provider.id, None).is_some())
        .unwrap_or(false);
    let cloud_meta = if has_cloud_key {
        tr(
            lang,
            "OpenAI-compatible key found in Models",
            "کلید سازگار OpenAI در مدل‌ها پیدا شد",
            "وُجد مفتاح متوافق مع OpenAI في النماذج",
            "在“模型”里找到了 OpenAI 兼容密钥",
        )
    } else {
        tr(
            lang,
            "Needs an OpenAI-compatible key in Models",
            "به کلید سازگار OpenAI در بخش مدل‌ها نیاز دارد",
            "يحتاج مفتاحًا متوافقًا مع OpenAI في النماذج",
            "需要在“模型”里添加 OpenAI 兼容密钥",
        )
    };
    let mut auto_model = selected_model == "auto";
    let mut apple_model = selected_model == "apple";
    let mut cloud_model = selected_model == "cloud";
    let select_auto = move |_: Event<PressEventData>| {
        auto_model = auto_model;
        config_store::update(|cfg| cfg.voice.input_model = "auto".to_owned());
    };
    let select_apple = move |_: Event<PressEventData>| {
        apple_model = apple_model;
        config_store::update(|cfg| cfg.voice.input_model = "apple".to_owned());
    };
    let select_cloud = move |_: Event<PressEventData>| {
        cloud_model = cloud_model;
        config_store::update(|cfg| cfg.voice.input_model = "cloud".to_owned());
    };

    let mut list = rect()
        .width(Size::fill())
        .background(p.surface)
        .corner_radius(squircle(13., 0.3))
        .spacing(0.)
        .child(voice_builtin_row(
            "auto",
            tr(lang, "Automatic", "خودکار", "تلقائي", "自动"),
            tr(
                lang,
                "Apple Speech when the language is supported; otherwise the first installed local model.",
                "Apple Speech وقتی زبان پشتیبانی شود؛ در غیر این صورت اولین مدل محلی نصب‌شده.",
                "Apple Speech عندما تكون اللغة مدعومة؛ وإلا فأول نموذج محلي مثبّت.",
                "语言受支持时用 Apple Speech，否则使用第一个已安装的本地模型。",
            ),
            tr(lang, "No download needed", "بدون نیاز به دانلود", "لا حاجة للتنزيل", "无需下载"),
            true,
            selected_model == "auto",
            p,
            lang,
            select_auto,
        ))
        .child(thin_rule(p))
        .child(voice_builtin_row(
            "apple",
            "Apple Speech",
            tr(
                lang,
                "Built into macOS; on-device recognition for supported locales.",
                "داخل macOS؛ تشخیص روی دستگاه برای زبان‌های پشتیبانی‌شده.",
                "مدمج في macOS؛ تعرّف على الجهاز للغات المدعومة.",
                "macOS 内置；对受支持的语言在本机识别。",
            ),
            apple_meta,
            apple_supported,
            selected_model == "apple",
            p,
            lang,
            select_apple,
        ))
        .child(thin_rule(p))
        .child(voice_builtin_row(
            "cloud",
            tr(lang, "Cloud transcription", "رونویسی ابری", "النسخ السحابي", "云端转录"),
            tr(
                lang,
                "Sends a short WAV to an OpenAI-compatible /audio/transcriptions endpoint with your key.",
                "یک WAV کوتاه را با کلید تو به endpoint سازگار OpenAI با ‏/audio/transcriptions می‌فرستد.",
                "يرسل WAV قصيرًا إلى نقطة /audio/transcriptions متوافقة مع OpenAI بمفتاحك.",
                "使用你的密钥把短 WAV 发到 OpenAI 兼容的 /audio/transcriptions 接口。",
            ),
            cloud_meta,
            has_cloud_key,
            selected_model == "cloud",
            p,
            lang,
            select_cloud,
        ));

    for model in voice_models::LOCAL_MODELS {
        let installed = voice_models::is_installed(model.id);
        list = list.child(thin_rule(p)).child(
            VoiceModelRow {
                id: model.id,
                output: false,
                selected: selected_model == model.id,
                installed,
                p,
                lang,
                revision,
            }
            .into_element(),
        );
    }

    let mut tts_list = rect()
        .width(Size::fill())
        .background(p.surface)
        .corner_radius(squircle(13., 0.3))
        .spacing(0.);
    for model in voice_models::TTS_MODELS {
        let installed = voice_models::is_installed(model.id);
        let tts_selected = config.voice.tts_model.trim() == model.id;
        tts_list = tts_list.child(
            VoiceModelRow {
                id: model.id,
                output: true,
                selected: tts_selected,
                installed,
                p,
                lang,
                revision,
            }
            .into_element(),
        );
    }

    let align = align_for(lang);
    rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Voice", "صدا", "الصوت", "语音"),
            tr(
                lang,
                "Pick a speech-to-text model. Downloadable models are installed here and can be removed at any time; no ports or URLs to manage.",
                "یک مدل تبدیل گفتار به متن انتخاب کن. مدل‌های قابل‌دانلود از همین‌جا نصب و هر وقت بخواهی حذف می‌شوند؛ هیچ پورت یا آدرسی دست تو نیست.",
                "اختر نموذج تحويل الكلام إلى نص. النماذج القابلة للتنزيل تُثبَّت هنا ويمكن حذفها متى شئت؛ لا منافذ أو روابط لإدارتها.",
                "选择语音转文字模型。可下载模型在这里安装，也可以随时移除；不需要管理端口或地址。",
            ),
            p,
            lang,
        ))
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(card_title(
                            tr(lang, "Spoken language", "زبان گفتار", "لغة الكلام", "口语语言"),
                            p,
                        ))
                        .child(
                            segmented_track(p).children(
                                [
                                    ("auto", tr(lang, "Auto", "خودکار", "تلقائي", "自动")),
                                    ("fa-IR", "فارسی"),
                                    ("en-US", "English"),
                                ]
                                .into_iter()
                                .map(|(value, title)| {
                                    let selected = language == value;
                                    let value = value.to_owned();
                                    pill_button(title, selected, p, move |_| {
                                        let value = value.clone();
                                        config_store::update(move |cfg| {
                                            cfg.voice.language = value.clone()
                                        });
                                    })
                                }),
                            ),
                        ),
                )
                .child(card_note(
                    tr(
                        lang,
                        "The transcript lands in the composer and is not sent automatically; click the mic again to cancel recording.",
                        "متن گفتار داخل ورودی می‌آید و خودکار ارسال نمی‌شود؛ برای لغو ضبط دوباره روی میکروفون بزن.",
                        "يظهر النص في مربع الإدخال ولا يُرسل تلقائيًا؛ اضغط الميكروفون مجددًا لإلغاء التسجيل.",
                        "转写会放进输入框，不会自动发送；再次点麦克风可取消录音。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            rect()
                .spacing(4.)
                .child(
                    rect()
                        .padding(Gaps::new(0., 3., 4., 3.))
                        .child(
                            label()
                                .text(tr(lang, "SPEECH-TO-TEXT MODELS", "مدل‌های گفتار به متن", "نماذج تحويل الكلام إلى نص", "语音转文字模型")
                                    .to_ascii_uppercase())
                                .font_family("Menlo")
                                .font_size(9.5)
                                .color(p.faint),
                        ),
                )
                .child(list),
        )
        .child(
            rect()
                .spacing(4.)
                .child(
                    rect()
                        .padding(Gaps::new(0., 3., 4., 3.))
                        .child(
                            label()
                                .text(tr(
                                    lang,
                                    "SPEECH OUTPUT · TEXT-TO-SPEECH",
                                    "خروجی صدا · متن به گفتار",
                                    "إخراج الصوت · تحويل النص إلى كلام",
                                    "语音输出 · 文字转语音",
                                )
                                .to_ascii_uppercase())
                                .font_family("Menlo")
                                .font_size(9.5)
                                .color(p.faint),
                        ),
                )
                .child(tts_list),
        )
        .child(card_note(
            tr(
                lang,
                "آوا (tiny-ava v2) is Mehdi Allahyari's 49 MB ONNX voice model for Persian and English. Turn it on with Use and completed reports are spoken locally through afplay using Parisa for Persian and Maya for English; no server or port is involved.",
                "آوا (tiny-ava v2) مدل صوتی ۴۹ مگابایتی ONNX از مهدی اللهیاری برای فارسی و انگلیسی است. با Use روشنش کن تا گزارش‌های تمام‌شده محلی با afplay خوانده شوند؛ برای فارسی پریسا و برای انگلیسی مایا. هیچ سرور یا پورتی در کار نیست.",
                "آوا (tiny-ava v2) هو نموذج صوتي ONNX بحجم 49MB من Mehdi Allahyari للفارسية والإنجليزية. فعّله بـ Use لتُقرأ التقارير المكتملة محليًا عبر afplay بصوت Parisa للفارسية وMaya للإنجليزية؛ بلا خادم أو منفذ.",
                "آوا（tiny-ava v2）是 Mehdi Allahyari 的 49 MB ONNX 语音模型，支持波斯语和英语。用“使用”开启后，已完成的报告会在本机通过 afplay 朗读：波斯语用 Parisa，英语用 Maya；不需要服务器或端口。",
            ),
            p,
            lang,
        ))
        .child(
            card(p)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .cross_align(Alignment::Center)
                        .child(card_title(
                            tr(lang, "Model notes", "نکته‌های مدل‌ها", "ملاحظات النماذج", "模型说明"),
                            p,
                        ))
                        .child(action_button(
                            tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                            false,
                            p,
                            move |_| {
                                status.set(
                                    sidecars::system_status().unwrap_or_else(|err| json!({"error": err})),
                                );
                            },
                        )),
                )
                .child(card_note(
                    tr(
                        lang,
                        "Apple Speech ships with macOS. Shenava Koochik (Apache-2.0), Whisper Small (MIT), Nemotron Farsi (Mehdi Allahyari; Apache-2.0 training repo, NVIDIA base terms) and آوا/tiny-ava (code Apache-2.0, weights CC BY 4.0) download only when you press Install with uv and run entirely on this Mac. Removing a model deletes its files from Application Support/AlterC/models.",
                        "Apple Speech همراه macOS است. Shenava Koochik (‏Apache-2.0)، Whisper Small (‏MIT) و Nemotron Farsi (مهدی اللهیاری؛ ریپوی آموزشی Apache-2.0 با شرایط مدل پایهٔ NVIDIA) فقط وقتی Install را بزنی با uv دانلود می‌شوند و کاملاً روی همین مک اجرا می‌شوند. حذف مدل فایل‌هایش را از Application Support/AlterC/models پاک می‌کند.",
                        "Apple Speech مدمج في macOS. تُنزَّل Shenava Koochik (Apache-2.0) وWhisper Small (MIT) وNemotron Farsi (Mehdi Allahyari؛ مستودع Apache-2.0 وشروط قاعدة NVIDIA) فقط عند الضغط على Install عبر uv وتعمل كليًا على هذا الـ Mac. حذف النموذج يمسح ملفاته من Application Support/AlterC/models.",
                        "Apple Speech 随 macOS 提供。Shenava Koochik（Apache-2.0）、Whisper Small（MIT）和 Nemotron Farsi（Mehdi Allahyari；训练仓库 Apache-2.0，底层 NVIDIA 条款）只在你点“安装”后通过 uv 下载，并完全在本机运行。移除模型会删除 Application Support/AlterC/models 里的文件。",
                    ),
                    p,
                    lang,
                )),
        )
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
    card(p).spacing(0.).child(
        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .main_align(Alignment::SpaceBetween)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(
                rect()
                    .horizontal()
                    .spacing(9.)
                    .cross_align(Alignment::Center)
                    .width(Size::flex(1.))
                    .min_width(Size::px(0.))
                    .child(status_dot(ok, p))
                    .child(
                        label()
                            .text(title)
                            .font_family(ui_font(lang))
                            .font_size(13.)
                            .font_weight(FontWeight::BOLD)
                            .color(p.text),
                    )
                    .child(
                        label()
                            .text(state_text)
                            .font_family("Menlo")
                            .font_size(10.)
                            .color(if ok { p.success } else { p.danger_text }),
                    ),
            )
            .child(button),
    )
}

fn permissions_section(p: Palette, lang: Lang) -> Rect {
    let mut status =
        use_state(|| sidecars::system_status().unwrap_or_else(|_| json!({"error": "unavailable"})));
    let mut hint = use_state(|| None::<(bool, String)>);
    let mut status_for_focus = status;
    let window = Platform::get().current_window();
    let focused = *window.is_app_focused.read();
    use_side_effect_with_deps(&focused, move |is_focused| {
        if *is_focused {
            status_for_focus
                .set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
        }
    });
    let refresh = {
        let mut status = status;
        move || {
            status.set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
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
    let speech_raw = value.get("speech").and_then(Value::as_i64).unwrap_or(0);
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
    let speech_label = match speech_raw {
        3 => tr(lang, "Granted", "داده شده", "ممنوح", "已授权").to_owned(),
        2 => tr(lang, "Restricted", "محدود", "مقيّث", "受限").replace("مقيّث", "مقيّد"),
        1 => tr(lang, "Denied", "رد شده", "مرفوض", "已拒绝").to_owned(),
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
                let _ = sidecars::open_system_settings("Privacy_ScreenCapture");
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
                status_after_request
                    .set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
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
                    let _ = sidecars::open_system_settings("Privacy_ScreenCapture");
                    hint_state.set(Some((
                        false,
                        tr(
                            lang,
                            "Turn on AlterC in System Settings → Screen & System Audio Recording, then come back and press Relaunch AlterC (macOS needs a fresh process to apply it).",
                            "در تنظیمات سیستم → ضبط صفحه و صدای سیستم، AlterC را روشن کن، برگرد و Relaunch AlterC را بزن (macOS برای اعمالش به اجرای مجدد نیاز دارد).",
                            "شغّل AlterC في إعدادات النظام ← تسجيل الشاشة والصوت系统工程， ثم ارجع واضغط إعادة تشغيل AlterC (يحتاج macOS إلى عملية جديدة لتطبيقه).",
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
                let _ = sidecars::open_system_settings("Privacy_Accessibility");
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
                let _ = sidecars::open_system_settings("Privacy_Accessibility");
                status_after_request
                    .set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
                hint_state.set(Some((
                    false,
                    tr(
                        lang,
                        "Turn on AlterC under Accessibility in System Settings. macOS usually applies it immediately; this page refreshes when you come back.",
                        "در تنظیمات سیستم بخش دسترس‌پذیری AlterC را روشن کن. macOS معمولاً فوراً اعمال می‌کند؛ با برگشتن به این پنجره وضعیت به‌روز می‌شود.",
                        "شغّل AlterC ضمن إمكانية الوصول في إعدادات النظام. يطبّقه macOS عادةً فورًا؛ تتحدّث هذه الصفحة عند العودة.",
                        "在系统设置的“辅助功能”里打开 AlterC，macOS 通常立即生效；回到此窗口会自动刷新。",
                    )
                    .to_owned(),
                )));
            },
        )
    };
    let mic_button = action_button(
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
            let _ = sidecars::open_system_settings("Privacy_Microphone");
        },
    );
    let speech_button = action_button(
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
            let _ = sidecars::open_system_settings("Privacy_SpeechRecognition");
        },
    );

    let mut refresh_header = refresh;
    let mut relaunch_click = |_: Event<PressEventData>| {
        let _ = sidecars::relaunch_current_bundle();
    };

    let mut out = rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Permissions & Safety", "دسترسی‌ها و امنیت", "الأذونات والأمان", "权限与安全"),
            tr(
                lang,
                "These checks run in the AlterC.app process itself. Use Grant to make macOS list AlterC; then return here. Screen Recording takes effect after Relaunch AlterC.",
                "این بررسی‌ها داخل خود پردازش AlterC.app اجرا می‌شوند. با Grant، AlterC در macOS ثبت می‌شود؛ بعد به همین صفحه برگرد. Screen Recording بعد از Relaunch AlterC اعمال می‌شود.",
                "تُنفَّذ هذه الفحوص داخل عملية AlterC.app نفسها. استخدم Grant لإضافة AlterC في macOS ثم ارجع هنا. يسري تسجيل الشاشة بعد إعادة تشغيل AlterC.",
                "这些检查直接在 AlterC.app 进程里运行。点“授权”让 macOS 列出 AlterC，然后回到这里。屏幕录制需要重启 AlterC 后生效。",
            ),
            p,
            lang,
        ))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(
                    label()
                        .text(tr(
                            lang,
                            "Screen Recording and Accessibility are checked directly in this window and refresh when AlterC becomes active.",
                            "Screen Recording و Accessibility مستقیم در همین پنجره چک می‌شوند و با فعال‌شدن AlterC به‌روز می‌شوند.",
                            "يُفحص تسجيل الشاشة وإمكانية الوصول مباشرة في هذه النافذة ويتحدّثان عند تنشيط AlterC.",
                            "屏幕录制与辅助功能直接在此窗口检测，AlterC 回到前台时自动刷新。",
                        ))
                        .font_family(ui_font(lang))
                        .font_size(11.)
                        .color(p.faint)
                        .width(Size::flex(1.)),
                )
                .child(action_button(
                    tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                    false,
                    p,
                    move |_| refresh_header(),
                ))
                .child(action_button(
                    tr(lang, "Relaunch AlterC", "اجرای مجدد AlterC", "إعادة تشغيل AlterC", "重启 AlterC"),
                    true,
                    p,
                    move |e| relaunch_click(e),
                )),
        );
    if let Some((ok, text)) = hint.read().clone() {
        out = out.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .padding(Gaps::new(9., 12., 9., 12.))
                .spacing(8.)
                .cross_align(Alignment::Center)
                .background(if ok { p.accent_soft } else { p.surface_2 })
                .border(
                    Border::new()
                        .width(1.)
                        .fill(if ok { p.accent } else { p.border }),
                )
                .corner_radius(squircle(9., 0.3))
                .child(
                    label()
                        .text(if ok { "●" } else { "!" })
                        .font_size(10.)
                        .color(if ok { p.success } else { p.accent_text }),
                )
                .child(
                    label()
                        .text(text)
                        .font_family(ui_font(lang))
                        .font_size(11.5)
                        .color(p.text)
                        .width(Size::flex(1.)),
                ),
        );
    }
    out = out
        .child(permission_row(
            "Screen Recording",
            permission_word_ok(screen, lang),
            screen,
            p,
            lang,
            screen_button,
        ))
        .child(permission_row(
            "Accessibility",
            permission_word_ok(ax, lang),
            ax,
            p,
            lang,
            ax_button,
        ))
        .child(permission_row(
            "Microphone",
            mic_label,
            mic_raw == 3,
            p,
            lang,
            mic_button,
        ))
        .child(permission_row(
            "Speech Recognition",
            speech_label,
            speech_raw == 3,
            p,
            lang,
            speech_button,
        ))
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Autonomy", "خودمختاری", "الاستقلالية", "自主执行"),
                    p,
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
                .color(p.code_text),
        );
    }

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
                                .child(card_title(tr(lang, "Enable MCP server", "فعال‌سازی سرور MCP", "تفعيل خادم MCP", "启用 MCP 服务"), p))
                                .child(card_note(
                                    if enabled {
                                        tr(lang, "Enabled — alterc-mcp answers initialize/tools/list/tools/call.", "فعال است — alterc-mcp به initialize/tools/list/tools/call جواب می‌دهد.", "مفعّل — يجيب alterc-mcp على initialize/tools/list/tools/call.", "已启用 — alterc-mcp 会响应 initialize/tools/list/tools/call。")
                                    } else {
                                        tr(lang, "Disabled — harnesses get a clear refusal until this is on.", "خاموش است — هارنس‌ها تا روشن‌شدن پاسخ رد روشن می‌گیرند.", "متوقف — تتلقى المنصّات رفضًا واضحًا حتى التفعيل.", "已关闭 — 代理框架会收到明确的拒绝。")
                                    },
                                    p,
                                    lang,
                                )),
                        )
                        .child(pill_button(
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
                        )),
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
                        .child(card_title(tr(lang, "Harness configuration", "پیکربندی هارنس", "إعداد المنصّة", "代理配置"), p))
                        .child(action_button(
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
                        )),
                )
                .child(snippet_box)
                .child(card_note(
                    tr(
                        lang,
                        "Tools: scan_window, ax_windows, app_launch, click_text, type_text, press_key, wait_text, open_url, list_recipes. The server runs on demand over stdio; nothing is exposed on a network port.",
                        "ابزارها: scan_window، ax_windows، app_launch، click_text، type_text، press_key، wait_text، open_url، list_recipes. سرور به‌صورت on-demand روی stdio اجرا می‌شود و هیچ پورتی باز نیست.",
                        "الأدوات: scan_window، ax_windows، app_launch، click_text، type_text، press_key، wait_text، open_url، list_recipes. يعمل الخادم عند الطلب عبر stdio؛ لا منفذ شبكي مفتوح.",
                        "工具：scan_window、ax_windows、app_launch、click_text、type_text、press_key、wait_text、open_url、list_recipes。服务按需通过 stdio 运行，不开放任何网络端口。",
                    ),
                    p,
                    lang,
                )),
        )
}

// --- Privacy ------------------------------------------------------------------

fn privacy_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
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
                        .child(card_title(tr(lang, "Save local session history", "ذخیرهٔ تاریخچهٔ محلی", "حفظ سجل الجلسات المحلي", "保存本地会话历史"), p))
                        .child(card_note(
                            tr(
                                lang,
                                "Stores prompts, assistant replies, and tool summaries locally. Nothing is uploaded.",
                                "درخواست‌ها، پاسخ‌ها و خلاصهٔ ابزارها را محلی ذخیره می‌کند. چیزی آپلود نمی‌شود.",
                                "يحفظ الطلبات وردود المساعد وملخصات الأدوات محليًا. لا يُرفع شيء.",
                                "在本地保存提示、助手回复和工具摘要，不上传任何内容。",
                            ),
                            p,
                            lang,
                        )),
                )
                .child(pill_button(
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
                )),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(format!("{} · {}", *history_count.read(), data_path))
                        .font_family("Menlo")
                        .font_size(10.)
                        .color(p.faint),
                )
                .child(action_button(
                    tr(lang, "Clear history", "پاک کردن تاریخچه", "مسح السجل", "清除历史"),
                    false,
                    p,
                    move |_| {
                        config_store::clear_history();
                        history_count.set(0);
                    },
                )),
        );
    if !recent.is_empty() {
        card_el = card_el.child(
            label()
                .text(tr(lang, "Recent", "اخیر", "الأخيرة", "最近"))
                .font_size(11.5)
                .font_weight(FontWeight::BOLD)
                .color(p.muted),
        );
        for (i, line) in recent.iter().enumerate() {
            card_el = card_el.child(
                label()
                    .key(i)
                    .text(format!("• {line}"))
                    .font_size(11.5)
                    .color(p.muted),
            );
        }
    }

    rect()
        .spacing(14.)
        .child(section_header(
            tr(
                lang,
                "History & Privacy",
                "تاریخچه و حریم خصوصی",
                "السجل والخصوصية",
                "历史与隐私",
            ),
            tr(
                lang,
                "Local history, clear controls, and where AlterC keeps its files.",
                "تاریخچهٔ محلی، کنترل‌های پاک‌سازی و مسیر فایل‌های AlterC.",
                "سجل محلي وأدوات مسح واضحة ومواقع ملفات AlterC.",
                "本地历史、清除按钮，以及 AlterC 文件存放位置。",
            ),
            p,
            lang,
        ))
        .child(card_el)
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Other data", "سایر داده‌ها", "بيانات أخرى", "其他数据"),
                    p,
                ))
                .child(card_note(
                    &format!(
                        "{} config.json · {} xyz.altermode.alterc · {}",
                        data_path,
                        tr(
                            lang,
                            "Secrets: macOS Keychain service",
                            "کلیدها: سرویس Keychain مک",
                            "الأسرار: خدمة Keychain على macOS",
                            "密钥：macOS Keychain 服务"
                        ),
                        tr(
                            lang,
                            "No telemetry, no cookies, no auto model downloads.",
                            "بدون تله‌متری، بدون کوکی، بدون دانلود خودکار مدل.",
                            "لا تتبّع ولا كوكيز ولا تنزيل تلقائي للنماذج.",
                            "无遥测、无 Cookie、不自动下载模型。"
                        )
                    ),
                    p,
                    lang,
                )),
        )
}

fn summarize_prompt(prompt: &str) -> String {
    alterc_core::summarize(prompt, 60)
}

// --- About --------------------------------------------------------------------

fn about_section(p: Palette, lang: Lang) -> Rect {
    rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "About", "درباره", "حول", "关于"),
            tr(
                lang,
                "AlterC — a local-first desktop command layer by AlterMode.",
                "AlterC — لایهٔ فرمان دسکتاپ محلی‌محور از AlterMode.",
                "AlterC — طبقة أوامر سطح مكتب محلية أولًا من AlterMode.",
                "AlterC — AlterMode 出品的本地优先桌面指令层。",
            ),
            p,
            lang,
        ))
        .child(
            card(p)
                .child(
                    label()
                        .text(format!("AlterC {}", env!("CARGO_PKG_VERSION")))
                        .font_size(24.)
                        .font_weight(FontWeight::BOLD)
                        .color(p.text),
                )
                .child(card_note(
                    tr(
                        lang,
                        "Private preview for macOS (Apple silicon). Built with Rust + Freya 0.5, Swift sidecars, and Apple Vision/CoreML on-device helpers. Vazirmatn and Instrument Sans are bundled under the SIL Open Font License.",
                        "پیش‌نمایش خصوصی برای macOS (Apple silicon). ساخته‌شده با Rust + Freya 0.5، هلپرهای Swift و Apple Vision/CoreML روی دستگاه. فونت‌های Vazirmatn و Instrument Sans با لایسنس SIL OFL همراه برنامه‌اند.",
                        "معاينة خاصة لـ macOS (Apple silicon). مبني بـ Rust + Freya 0.5 وأدوات Swift وApple Vision/CoreML على الجهاز. خطوط Vazirmatn و Instrument Sans مضمّنة تحت SIL OFL.",
                        "macOS（Apple silicon）私有预览版。使用 Rust + Freya 0.5、Swift 辅助程序以及 Apple Vision/CoreML 本机能力。内置 Vazirmatn 与 Instrument Sans（SIL OFL）。",
                    ),
                    p,
                    lang,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "License: AlterC Restricted Commercial License 1.0 (ACRCL-1.0), interim. No model weights are bundled; API keys stay in macOS Keychain. Speech models (Shenava, Whisper, Nemotron Farsi) download only from Settings → Voice and can be removed there. Ollama is the local text-model path; see docs/LICENSING.md.",
                        "لایسنس: AlterC Restricted Commercial License 1.0 (ACRCL-1.0) به‌صورت موقت. هیچ وزن مدلی همراه برنامه نیست و کلیدها در Keychain مک می‌مانند. مدل‌های گفتار (Shenava، Whisper، Nemotron Farsi) فقط از تنظیمات → صدا دانلود و از همان‌جا حذف می‌شوند. Ollama مسیر مدل‌های متنی محلی است؛ docs/LICENSING.md را ببین.",
                        "الرخصة: AlterC Restricted Commercial License 1.0 (ACRCL-1.0) مؤقتًا. لا تُضمَّن أي أوزان نماذج؛ المفاتيح في Keychain. تُنزَّل نماذج الكلام (Shenava وWhisper وNemotron Farsi) فقط من الإعدادات ← الصوت ويمكن حذفها هناك. Ollama هو مسار النماذج النصية المحلية؛ انظر docs/LICENSING.md.",
                        "许可证：AlterC Restricted Commercial License 1.0（ACRCL-1.0，临时）。不内置任何模型权重，密钥只存于 macOS Keychain。语音模型（Shenava、Whisper、Nemotron Farsi）只从设置 → 语音下载，也可在那里移除。本地文本模型通过 Ollama 使用；详见 docs/LICENSING.md。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .child(card_title(tr(lang, "Links", "پیوندها", "روابط", "链接"), p))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .child(action_button("altermode.xyz", false, p, |_| {
                            let _ = sidecars::open_url("https://altermode.xyz");
                        }))
                        .child(action_button("GitHub", false, p, |_| {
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
                                .child(card_title(tr(lang, "Quit AlterC", "بستن AlterC", "إنهاء AlterC", "退出 AlterC"), p))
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
                                )),
                        )
                        .child(action_button(tr(lang, "Quit", "خروج", "خروج", "退出"), false, p, |_| {
                            std::process::exit(0);
                        })),
                ),
        )
}
