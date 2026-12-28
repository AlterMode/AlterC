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
            Section::Providers => tr(lang, "Providers", "ارائه‌دهنده‌ها", "المزوّدون", "提供方"),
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
                    .padding(Gaps::new(26., 30., 30., 30.))
                    .child(section_view(active, &config, p, lang)),
            ),
    );
    let divider = rect()
        .width(Size::px(1.))
        .height(Size::fill())
        .background(p.border);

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
        shell = shell.child(content).child(divider).child(sidebar);
    } else {
        shell = shell.child(sidebar).child(divider).child(content);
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
        .width(Size::px(190.))
        .height(Size::fill())
        .background(side_bg)
        .padding(Gaps::new(18., 12., 14., 12.))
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
                .padding(Gaps::new(8., 8., 0., 8.)),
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
        .background(p.surface)
        .border(Border::new().width(1.).fill(p.border))
        .corner_radius(squircle(12., 0.3))
        .padding(Gaps::new(14., 16., 14., 16.))
        .spacing(8.)
        .shadow((
            0.,
            1.,
            0.,
            0.,
            alpha(
                if p.dark { (0, 0, 0) } else { p.text },
                if p.dark { 80 } else { 16 },
            ),
        ))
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
        .border_fill(p.border)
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
    Button::new()
        .flat()
        .background(if selected {
            alpha(p.accent, 255)
        } else {
            alpha(p.surface_2, 255)
        })
        .hover_background(if selected {
            alpha(p.accent_hover, 255)
        } else {
            alpha(p.surface_3, 255)
        })
        .border_fill(if selected {
            alpha(p.accent, 255)
        } else {
            alpha(p.border, 255)
        })
        .corner_radius(squircle(9., 0.3))
        .height(Size::px(29.))
        .padding(Gaps::new(0., 12., 0., 12.))
        .on_press(on_press)
        .child(
            label()
                .text(text.to_owned())
                .font_size(12.)
                .font_weight(if selected {
                    FontWeight::MEDIUM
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
        .border_fill(if primary { bg } else { alpha(p.border, 255) })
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
        .border_fill(if primary { bg } else { alpha(p.border, 255) })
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
                    rect()
                        .horizontal()
                        .spacing(8.)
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
                    rect()
                        .horizontal()
                        .spacing(8.)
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
                    rect()
                        .horizontal()
                        .spacing(8.)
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
    let active_line = match config.active_key_entry() {
        Some((provider, key)) => format!(
            "{} · {} · {}",
            tr(
                lang,
                "Active planner",
                "پلنر فعال",
                "المخطط النشط",
                "当前规划模型"
            ),
            provider.label,
            key.title
        ),
        None => tr(
            lang,
            "No active planner key yet. Add a key to any provider below.",
            "هنوز کلید پلنر فعالی نداری. برای یکی از ارائه‌دهنده‌های زیر کلید اضافه کن.",
            "لا يوجد مفتاح مخطط نشط بعد. أضف مفتاحًا لأي مزوّد أدناه.",
            "还没有可用的规划密钥，在下面任意提供方添加一个。",
        )
        .to_owned(),
    };
    let align = align_for(lang);
    let mut info = rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Providers", "ارائه‌دهنده‌ها", "المزوّدون", "提供方"),
            tr(
                lang,
                "Pick a provider, press Add, and paste one API key with its URL and model. Keys are listed by title with Use / Test / Remove; secrets stay in macOS Keychain.",
                "یک ارائه‌دهنده را انتخاب کن، افزودن را بزن و کلید API را همراه URL و مدل وارد کن. کلیدها با عنوان در فهرست می‌آیند و Use / Test / Remove دارند؛ خود کلید در Keychain مک می‌ماند.",
                "اختر مزوّدًا واضغط إضافة وأدخل مفتاح API مع الرابط والنموذج. تظهر المفاتيح بعناوينها مع Use / Test / Remove؛ يبقى السر في Keychain.",
                "选择提供方后点添加，填入 API 密钥、地址和模型。密钥按标题列出，可设为主力、测试或移除；密钥本身只保存在 macOS Keychain。",
            ),
            p,
            lang,
        ))
        .child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(10., 14., 10., 14.))
                .background(p.surface_2)
                .border(Border::new().width(1.).fill(p.border))
                .corner_radius(squircle(10., 0.3))
                .child(
                    label()
                        .text(active_line)
                        .font_size(12.5)
                        .font_weight(FontWeight::MEDIUM)
                        .color(p.text)
                        .text_align(align),
                ),
        );
    for provider in &config.providers {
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

fn voice_section(config: &AppConfig, p: Palette, lang: Lang) -> Rect {
    let mut cloud_model = use_state(|| config.voice.cloud_model.clone());
    let mut local_asr_url = use_state(|| config.voice.local_asr_url.clone());
    let mut local_tts_url = use_state(|| config.voice.local_tts_url.clone());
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
        .spacing(14.)
        .child(section_header(
            tr(lang, "Voice", "صدا", "الصوت", "语音"),
            tr(
                lang,
                "Speak a command; the transcript lands in the composer (not auto-sent) so you can fix words before pressing Enter.",
                "دستور را بگو؛ متن گفتار در ورودی می‌نشیند و خودکار ارسال نمی‌شود تا بتوانی اصلاحش کنی و بعد Enter بزنی.",
                "تحدّث بأمر؛ يظهر النص في مربع الإدخال (لا يُرسل تلقائيًا) لتعديله قبل Enter.",
                "说出指令后，转写会放进输入框而不会自动发送，方便先改词再按 Enter。",
            ),
            p,
            lang,
        ))
        .child(
            card(p)
                .child(card_title(tr(lang, "Engine", "موتور", "المحرّك", "引擎"), p))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .children(VoiceEngine::ALL.into_iter().map(|value| {
                            let selected = value == engine;
                            pill_button(engine_label(value, lang), selected, p, move |_| {
                                config_store::update(move |cfg| cfg.voice.engine = value);
                            })
                        })),
                )
                .child(card_note(
                    tr(
                        lang,
                        "Auto uses Apple Speech when the locale is supported; Local records a WAV, then posts it to your local Nemotron Farsi server. Cloud posts it to the chosen transcription provider's /audio/transcriptions endpoint.",
                        "حالت خودکار وقتی زبان پشتیبانی شود از Apple Speech استفاده می‌کند؛ Local یک WAV می‌گیرد و به سرور محلی Nemotron فارسی می‌فرستد؛ Cloud آن را به endpoint ‏/audio/transcriptions ارائه‌دهندهٔ رونویسی می‌فرستد.",
                        "يستخدم التلقائي Apple Speech عند دعم اللغة؛ المحلي يسجّل WAV ويرسله إلى خادم Nemotron الفارسي؛ السحابي يرسله إلى نقطة /audio/transcriptions لمزوّد النسخ.",
                        "自动模式在语言受支持时用 Apple Speech；本地模式录制 WAV 后发给本机 Nemotron Farsi 服务；云端模式发给所选转录提供方的 /audio/transcriptions。",
                    ),
                    p,
                    lang,
                ))
                .child(card_title(tr(lang, "Spoken language", "زبان گفتار", "لغة الكلام", "口语语言"), p))
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .children([("auto", tr(lang, "Auto", "خودکار", "تلقائي", "自动")), ("fa-IR", "فارسی"), ("en-US", "English")].into_iter().map(|(value, title)| {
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
                .child(card_title(
                    tr(lang, "Cloud transcription provider", "ارائه‌دهندهٔ رونویسی ابری", "مزوّد النسخ السحابي", "云端转录提供方"),
                    p,
                ))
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
                .child(card_title(
                    tr(lang, "Cloud transcription model", "مدل رونویسی ابری", "نموذج النسخ السحابي", "云端转录模型"),
                    p,
                ))
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect().width(Size::flex(1.)).child(settings_input(cloud_model, "whisper-1", p, lang)),
                        )
                        .child(action_button(
                            tr(lang, "Save", "ذخیره", "حفظ", "保存"),
                            false,
                            p,
                            move |_| {
                                let value = cloud_model.read().clone();
                                config_store::update(move |cfg| cfg.voice.cloud_model = value.clone());
                            },
                        )),
                )
                .child(card_note(
                    tr(
                        lang,
                        "Independent from the planner: uses this provider's own Base URL and Keychain key with POST /audio/transcriptions. Pick an audio-capable OpenAI-compatible provider (for example OpenAI with whisper-1).",
                        "مستقل از پلنر: از Base URL و کلید Keychain خود همان ارائه‌دهنده با POST /audio/transcriptions استفاده می‌کند. یک ارائه‌دهندهٔ سازگار OpenAI با قابلیت صدا انتخاب کن (مثلاً OpenAI با whisper-1).",
                        "مستقل عن المخطط: يستخدم رابط ومفتاح Keychain الخاصين بهذا المزوّد مع POST /audio/transcriptions. اختر مزوّدًا متوافقًا مع OpenAI يدعم الصوت (مثل OpenAI مع whisper-1).",
                        "与规划模型无关：使用该提供方自己的 Base URL 和 Keychain 密钥，调用 POST /audio/transcriptions。请选择支持音频的 OpenAI 兼容提供方（如 OpenAI + whisper-1）。",
                    ),
                    p,
                    lang,
                )),
        )
        .child(
            card(p)
                .child(card_title(
                    tr(lang, "Local · Nemotron Farsi", "محلی · Nemotron فارسی", "محلي · Nemotron فارسي", "本地 · Nemotron Farsi"),
                    p,
                ))
                .child(card_note(
                    tr(
                        lang,
                        "Mehdi Allahyari's Apache-2.0 streaming Persian ASR (nemotron-asr-streaming-farsi). Run scripts/mehdi/asr_server.py, then pick Local above. Nothing is downloaded automatically.",
                        "مدل ASR فارسیِ استریم Mehdi Allahyari با لایسنس Apache-2.0 (‏nemotron-asr-streaming-farsi). scripts/mehdi/asr_server.py را اجرا کن و بالا Local را انتخاب کن. هیچ مدلی خودکار دانلود نمی‌شود.",
                        "نموذج ASR الفارسي الانسيابي من Mehdi Allahyari برخصة Apache-2.0 ‏(nemotron-asr-streaming-farsi). شغّل scripts/mehdi/asr_server.py ثم اختر Local أعلاه. لا يُنزَّل أي شيء تلقائيًا.",
                        "Mehdi Allahyari 的 Apache-2.0 流式波斯语 ASR（nemotron-asr-streaming-farsi）。运行 scripts/mehdi/asr_server.py 后在上方选择“本地”。不会自动下载模型。",
                    ),
                    p,
                    lang,
                ))
                .child(field_label("Local ASR URL", p))
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .width(Size::flex(1.))
                                .child(settings_input(local_asr_url, "http://127.0.0.1:8765/transcribe", p, lang)),
                        )
                        .child(action_button(
                            tr(lang, "Save", "ذخیره", "حفظ", "保存"),
                            false,
                            p,
                            move |_| {
                                let value = local_asr_url.read().trim().to_owned();
                                config_store::update(move |cfg| cfg.voice.local_asr_url = value.clone());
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
                        .child(
                            rect()
                                .spacing(4.)
                                .child(card_title(
                                    tr(lang, "Read replies aloud · tiny-ava", "خواندن پاسخ‌ها · tiny-ava", "قراءة الردود صوتيًا · tiny-ava", "朗读回复 · tiny-ava"),
                                    p,
                                ))
                                .child(card_note(
                                    tr(
                                        lang,
                                        "Mehdi Allahyari's tiny-ava (Apache-2.0 code, CC BY 4.0 weights) speaks completed Persian and English replies through a local server. Off by default.",
                                        "مدل tiny-ava از Mehdi Allahyari (کد Apache-2.0، وزن‌ها CC BY 4.0) پاسخ‌های کامل فارسی و انگلیسی را از طریق سرور محلی می‌خواند. پیش‌فرض خاموش است.",
                                        "نموذج tiny-ava من Mehdi Allahyari (الشيفرة Apache-2.0 والأوزان CC BY 4.0) ينطق الردود الفارسية والإنجليزية المكتملة عبر خادم محلي. متوقف افتراضيًا.",
                                        "Mehdi Allahyari 的 tiny-ava（代码 Apache-2.0，权重 CC BY 4.0）通过本地服务朗读已完成的波斯语和英语回复。默认关闭。",
                                    ),
                                    p,
                                    lang,
                                )),
                        )
                        .child(pill_button(
                            if config.voice.speak_replies {
                                tr(lang, "On", "روشن", "مفعّل", "开")
                            } else {
                                tr(lang, "Off", "خاموش", "متوقف", "关")
                            },
                            config.voice.speak_replies,
                            p,
                            move |_| {
                                config_store::update(move |cfg| {
                                    cfg.voice.speak_replies = !cfg.voice.speak_replies
                                });
                            },
                        )),
                )
                .child(field_label("Local TTS URL", p))
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .width(Size::flex(1.))
                                .child(settings_input(local_tts_url, "http://127.0.0.1:8766/speak", p, lang)),
                        )
                        .child(action_button(
                            tr(lang, "Save", "ذخیره", "حفظ", "保存"),
                            false,
                            p,
                            move |_| {
                                let value = local_tts_url.read().trim().to_owned();
                                config_store::update(move |cfg| cfg.voice.local_tts_url = value.clone());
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
                        .child(card_title(
                            tr(lang, "Apple Speech on this Mac", "Apple Speech روی این مک", "Apple Speech على هذا الـ Mac", "这台 Mac 的 Apple Speech"),
                            p,
                        ))
                        .child(action_button(
                            tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                            false,
                            p,
                            move |_| {
                                status.set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
                            },
                        )),
                )
                .child(
                    label()
                        .text(format!(
                            "{} {} · {} {} · {} {}",
                            tr(lang, "Persian:", "فارسی:", "الفارسية:", "波斯语："),
                            if apple_fa {
                                tr(lang, "supported", "پشتیبانی می‌شود", "مدعومة", "支持")
                            } else {
                                tr(lang, "not supported", "پشتیبانی نمی‌شود", "غير مدعومة", "不支持")
                            },
                            tr(lang, "English:", "انگلیسی:", "الإنجليزية:", "英语："),
                            if apple_en {
                                tr(lang, "supported", "پشتیبانی می‌شود", "مدعومة", "支持")
                            } else {
                                tr(lang, "not supported", "پشتیبانی نمی‌شود", "غير مدعومة", "不支持")
                            },
                            tr(lang, "on-device English:", "انگلیسی روی دستگاه:", "الإنجليزية على الجهاز:", "设备端英语："),
                            if on_device_en {
                                tr(lang, "yes", "بله", "نعم", "是")
                            } else {
                                tr(lang, "no", "خیر", "لا", "否")
                            }
                        ))
                        .font_size(12.)
                        .color(if apple_fa { p.success } else { p.danger_text }),
                )
                .child(card_note(
                    tr(
                        lang,
                        "macOS Apple Speech does not list fa-IR, so Persian voice input needs Local (Nemotron Farsi) or Cloud transcription. Recordings stay in the system temporary directory until transcribed (or immediately deleted when cancelled).",
                        "Apple Speech روی macOS زبان fa-IR را ندارد؛ برای فارسی Local (Nemotron Farsi) یا Cloud را انتخاب کن. ضبط‌ها تا پایان رونویسی در پوشهٔ موقت می‌مانند و در صورت لغو فوراً حذف می‌شوند.",
                        "لا يدعم Apple Speech على macOS اللغة fa-IR؛ للفارسية اختر Local (Nemotron Farsi) أو Cloud. يبقى التسجيل في المجلد المؤقت حتى النسخ (ويُحذف فورًا عند الإلغاء).",
                        "macOS 的 Apple Speech 不支持 fa-IR，波斯语语音请输入需要选 Local（Nemotron Farsi）或云端转录。录音只留在系统临时目录，取消时立即删除。",
                    ),
                    p,
                    lang,
                )),
        )
}

// --- Permissions --------------------------------------------------------------

fn permissions_section(p: Palette, lang: Lang) -> Rect {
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
        2 => tr(lang, "Restricted", "محدود", "مقيّد", "受限").to_owned(),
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

    let row = |title: &'static str, state_text: &str, ok: bool, anchor: &'static str| {
        card(p).spacing(8.).child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .horizontal()
                        .spacing(9.)
                        .cross_align(Alignment::Center)
                        .child(status_dot(ok, p))
                        .child(
                            label()
                                .text(title)
                                .font_size(13.5)
                                .font_weight(FontWeight::BOLD)
                                .color(p.text),
                        )
                        .child(
                            label()
                                .text(state_text.to_owned())
                                .font_family("Menlo")
                                .font_size(10.)
                                .color(if ok { p.success } else { p.danger_text }),
                        ),
                )
                .child(action_button(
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
                        let _ = sidecars::open_system_settings(anchor);
                    },
                )),
        )
    };

    rect()
        .spacing(14.)
        .child(section_header(
            tr(lang, "Permissions & Safety", "دسترسی‌ها و امنیت", "الأذونات والأمان", "权限与安全"),
            tr(
                lang,
                "Live checks run in AlterC.app itself. macOS applies Screen Recording and Accessibility changes to this app after it is relaunched.",
                "بررسی‌ها مستقیم داخل خود AlterC.app اجرا می‌شوند. macOS تغییرات Screen Recording و Accessibility را بعد از اجرای مجدد اپ اعمال می‌کند.",
                "تُنفَّذ الفحوص داخل AlterC.app نفسه. يطبّق macOS تغييرات تسجيل الشاشة وإمكانية الوصول بعد إعادة تشغيل التطبيق.",
                "检查直接在 AlterC.app 进程里运行。macOS 对屏幕录制和辅助功能的更改通常要重启应用后生效。",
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
                .child(
                    label()
                        .text(if value.get("helper_missing").and_then(Value::as_bool).unwrap_or(false) {
                            tr(lang, "Voice helper missing from this build — microphone/speech status unavailable.", "هلپر صدا در این بیلد نیست — وضعیت میکروفون/گفتار معلوم نیست.", "أداة الصوت غير موجودة في هذا الإصدار — حالة الميكروفون/الكلام غير متاحة.", "此构建缺少语音助手，无法读取麦克风/语音权限状态。")
                        } else {
                            tr(lang, "Screen Recording & Accessibility are checked directly in this window.", "Screen Recording و Accessibility مستقیم در همین پنجره چک می‌شوند.", "يُفحص تسجيل الشاشة وإمكانية الوصول مباشرة في هذه النافذة.", "屏幕录制与辅助功能直接在此窗口内检测。")
                        })
                        .font_size(11.)
                        .color(p.faint),
                )
                .child(
                    rect()
                        .horizontal()
                        .spacing(6.)
                        .child(action_button(
                            tr(lang, "Refresh", "به‌روزرسانی", "تحديث", "刷新"),
                            false,
                            p,
                            move |_| {
                                status.set(sidecars::system_status().unwrap_or_else(|err| json!({"error": err})));
                            },
                        ))
                        .child(action_button(
                            tr(lang, "Relaunch AlterC", "اجرای مجدد AlterC", "إعادة تشغيل AlterC", "重启 AlterC"),
                            true,
                            p,
                            move |_| {
                                let _ = sidecars::relaunch_current_bundle();
                            },
                        )),
                ),
        )
        .child(row("Screen Recording", &permission_word_ok(screen, lang), screen, "Privacy_ScreenCapture"))
        .child(row("Accessibility", &permission_word_ok(ax, lang), ax, "Privacy_Accessibility"))
        .child(row("Microphone", &mic_label, mic_raw == 3, "Privacy_Microphone"))
        .child(row("Speech Recognition", &speech_label, speech_raw == 3, "Privacy_SpeechRecognition"))
        .child(
            card(p)
                .child(card_title(tr(lang, "Autonomy", "خودمختاری", "الاستقلالية", "自主执行"), p))
                .child(card_note(
                    tr(
                        lang,
                        "Fully autonomous. After you send a prompt, AlterC's planner calls tools directly without per-step confirmation. Press the stop button in the composer or on the mini puck to interrupt; permission failures stop the run and appear in the report.",
                        "کاملاً خودمختار. بعد از فرستادن درخواست، پلنر AlterC بدون تأیید مرحله‌به‌مرحله ابزارها را صدا می‌زند. برای قطع، دکمهٔ stop در ورودی یا روی قرص کوچک را بزن؛ خطای دسترسی اجرا را متوقف و در گزارش نشان می‌دهد.",
                        "مستقل بالكامل. بعد إرسال الطلب يستدعي مخطط AlterC الأدوات مباشرة دون تأكيد لكل خطوة. اضغط إيقاف في مربع الإدخال أو على القرص المصغّر للمقاطعة؛ أخطاء الأذونات توقف التنفيذ وتظهر في التقرير.",
                        "完全自主。发送提示后，规划模型会直接调用工具，无需逐步确认。按输入框或迷你胶囊上的停止键可中断；权限失败会中止任务并显示在报告里。",
                    ),
                    p,
                    lang,
                )),
        )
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
                        "License: AlterC Restricted Commercial License 1.0 (ACRCL-1.0), interim. Speech models are not bundled; API keys stay in macOS Keychain. Optional Mehdi Allahyari models (Nemotron Farsi ASR, tiny-ava TTS) run as separate local servers.",
                        "لایسنس: AlterC Restricted Commercial License 1.0 (ACRCL-1.0) به‌صورت موقت. مدل‌های گفتار همراه برنامه نیستند و کلیدها در Keychain مک می‌مانند. مدل‌های اختیاری Mehdi Allahyari (‏Nemotron Farsi ASR و tiny-ava TTS) به‌صورت سرور محلی جدا اجرا می‌شوند.",
                        "الرخصة: AlterC Restricted Commercial License 1.0 (ACRCL-1.0) مؤقتًا. لا تُضمَّن نماذج الكلام؛ المفاتيح في Keychain. نماذج Mehdi Allahyari الاختيارية (Nemotron Farsi ASR و tiny-ava TTS) تعمل كخوادم محلية منفصلة.",
                        "许可证：AlterC Restricted Commercial License 1.0（ACRCL-1.0，临时）。不内置语音模型，密钥只存于 macOS Keychain。可选的 Mehdi Allahyari 模型（Nemotron Farsi ASR、tiny-ava TTS）作为独立本地服务运行。",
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
