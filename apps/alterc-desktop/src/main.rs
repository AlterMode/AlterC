//! AlterC desktop — initial macOS build.
//!
//! The UI is Freya 0.5; platform calls live in `sidecars` and shell out to the
//! bundled Swift helpers. The core crate owns parsing and content.

mod sidecars;

use alterc_core::{
    AppMode, Command, about_lines, find_recipe, help_lines, normalize_open_target, parse_command,
    recipe_lines, recipe_list_lines,
};
use freya::prelude::*;

const PAPER: (u8, u8, u8) = (231, 236, 232);
const CARD: (u8, u8, u8) = (241, 244, 241);
const INK: (u8, u8, u8) = (12, 20, 21);
const INK_SOFT: (u8, u8, u8) = (61, 74, 75);
const INK_MUTED: (u8, u8, u8) = (111, 124, 122);
const LINE: (u8, u8, u8) = (205, 213, 208);
const BLUE: (u8, u8, u8) = (43, 70, 255);
const BLUE_DEEP: (u8, u8, u8) = (26, 51, 216);
const BLUE_SOFT: (u8, u8, u8) = (168, 183, 255);
const TANGERINE: (u8, u8, u8) = (255, 122, 61);
const CREAM: (u8, u8, u8) = (233, 240, 234);
const CREAM_SOFT: (u8, u8, u8) = (158, 171, 164);
const DARK_LINE: (u8, u8, u8) = (31, 43, 44);
const DARK_KEY: (u8, u8, u8) = (19, 30, 31);
const DARK_KEY_HOVER: (u8, u8, u8) = (28, 43, 44);
const WHITE: (u8, u8, u8) = (255, 255, 255);

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(app)
                .with_title("AlterC")
                .with_size(1120., 760.),
        ),
    );
}

/// Run a parsed command and update the result panel. `mode` changes are also
/// reflected in the right-hand console.
fn run_command(
    raw: &str,
    mut mode: State<AppMode>,
    mut command: State<String>,
    mut result_title: State<String>,
    mut result_lines: State<Vec<String>>,
    mut result_ok: State<bool>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        result_title.set("Nothing to run".to_owned());
        result_lines.set(vec![
            "Type a command above, or click a suggestion.".to_owned(),
        ]);
        result_ok.set(true);
        return;
    }

    match parse_command(trimmed) {
        Command::Help => {
            result_title.set("Help".to_owned());
            result_lines.set(help_lines());
            result_ok.set(true);
        }
        Command::About => {
            result_title.set("About AlterC".to_owned());
            result_lines.set(about_lines());
            result_ok.set(true);
        }
        Command::Mode { mode: next_mode } => {
            mode.set(next_mode);
            result_title.set(next_mode.headline());
            result_lines.set(vec![next_mode.description().to_owned()]);
            result_ok.set(true);
        }
        Command::Recipe { name } => match name {
            None => {
                result_title.set("Built-in recipes".to_owned());
                result_lines.set(recipe_list_lines());
                result_ok.set(true);
            }
            Some(name) => match find_recipe(&name) {
                Some(recipe) => {
                    result_title.set(format!("Recipe / {}", recipe.name));
                    result_lines.set(recipe_lines(recipe));
                    result_ok.set(true);
                }
                None => {
                    result_title.set("Recipe not found".to_owned());
                    result_lines.set(vec![
                        format!("No built-in recipe named `{name}`."),
                        "Try `recipe list` to see what is available.".to_owned(),
                    ]);
                    result_ok.set(false);
                }
            },
        },
        Command::Open { target } => match normalize_open_target(&target) {
            Some(url) => match sidecars::open_url(&url) {
                Ok(()) => {
                    result_title.set("Opened in browser".to_owned());
                    result_lines.set(vec![url]);
                    result_ok.set(true);
                }
                Err(err) => {
                    result_title.set("Could not open URL".to_owned());
                    result_lines.set(vec![err]);
                    result_ok.set(false);
                }
            },
            None => {
                result_title.set("Not a web address".to_owned());
                result_lines.set(vec![
                    format!("`{target}` does not look like an http(s) URL."),
                    "Try `open altermode.xyz`.".to_owned(),
                ]);
                result_ok.set(false);
            }
        },
        Command::Scan { app } => {
            result_title.set(format!("Scanning {app}…"));
            result_lines.set(vec![
                "Calling the local ui-scan sidecar. The first run may prompt for Screen Recording permission."
                    .to_owned(),
            ]);
            result_ok.set(true);
            match sidecars::scan_app(&app) {
                Ok(outcome) => {
                    result_title.set(format!("Scan / {app}"));
                    result_lines.set(outcome.lines);
                    result_ok.set(outcome.ok);
                }
                Err(err) => {
                    result_title.set("Scan failed".to_owned());
                    result_lines.set(vec![err]);
                    result_ok.set(false);
                }
            }
        }
        Command::Unknown(raw) => {
            result_title.set("Unknown command".to_owned());
            let mut lines = vec![format!("I do not know `{raw}` yet.")];
            lines.extend(help_lines().into_iter().take(5));
            result_lines.set(lines);
            result_ok.set(false);
        }
    }

    command.set(String::new());
}

fn app() -> impl IntoElement {
    use_init_theme(light_theme);

    let mode = use_state(|| AppMode::Keys);
    let command = use_state(String::new);
    let result_title = use_state(|| "Ready when you are.".to_owned());
    let result_lines = use_state(|| {
        vec![
            "Type a command above, or pick one of the suggestions.".to_owned(),
            "Keys and recipes stay on this Mac. Speech models are opt-in later.".to_owned(),
        ]
    });
    let result_ok = use_state(|| true);

    let active_mode = *mode.read();

    rect()
        .expanded()
        .background(PAPER)
        .color(INK)
        .font_family("Avenir Next")
        .font_size(15.)
        .content(Content::Flex)
        // Header
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(64.))
                .padding(Gaps::new(0., 32., 0., 32.))
                .spacing(12.)
                .cross_align(Alignment::Center)
                .main_align(Alignment::SpaceBetween)
                .child(
                    rect()
                        .horizontal()
                        .spacing(10.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .width(Size::px(28.))
                                .height(Size::px(28.))
                                .corner_radius(14.)
                                .border(Border::new().width(4.).fill(INK))
                                .center()
                                .child(
                                    rect()
                                        .width(Size::px(6.))
                                        .height(Size::px(6.))
                                        .corner_radius(3.)
                                        .background(INK),
                                ),
                        )
                        .child(
                            label()
                                .text("AlterC")
                                .font_size(20.)
                                .font_weight(FontWeight::BOLD)
                                .color(INK),
                        )
                        .child(
                            label()
                                .text("by AlterMode")
                                .font_size(13.)
                                .color(INK_MUTED),
                        ),
                )
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .cross_align(Alignment::Center)
                        .child(
                            rect()
                                .width(Size::px(7.))
                                .height(Size::px(7.))
                                .corner_radius(4.)
                                .background(BLUE),
                        )
                        .child(
                            label()
                                .text("Private preview  ·  macOS arm64  ·  v0.1.0")
                                .font_size(12.5)
                                .color(INK_SOFT),
                        ),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(LINE),
        )
        // Main two-column area
        .child(
            rect()
                .horizontal()
                .expanded()
                .width(Size::fill())
                .content(Content::Flex)
                .padding(Gaps::new(26., 32., 26., 32.))
                .spacing(28.)
                .child(
                    // Left column
                    rect()
                        .width(Size::flex(1.))
                        .height(Size::fill())
                        .content(Content::Flex)
                        .spacing(13.)
                        .child(
                            rect()
                                .horizontal()
                                .spacing(10.)
                                .cross_align(Alignment::Center)
                                .child(
                                    rect()
                                        .width(Size::px(24.))
                                        .height(Size::px(2.))
                                        .background(BLUE),
                                )
                                .child(
                                    label()
                                        .text("Our first product")
                                        .font_size(13.)
                                        .font_weight(FontWeight::BOLD)
                                        .color(INK_SOFT),
                                ),
                        )
                        .child(
                            label()
                                .text("Command, in your own mode.")
                                .font_size(38.)
                                .font_weight(FontWeight::BOLD)
                                .color(INK)
                                .max_width(Size::px(620.)),
                        )
                        .child(
                            label()
                                .text("A local-first command layer for macOS. Type a command or pick a recipe; keys and recipes run on this Mac without an account.")
                                .font_size(14.5)
                                .color(INK_SOFT)
                                .max_width(Size::px(610.)),
                        )
                        // Command composer card
                        .child(
                            rect()
                                .width(Size::fill())
                                .background(CARD)
                                .corner_radius(12.)
                                .border(Border::new().width(1.).fill(LINE))
                                .padding(Gaps::new(14., 14., 14., 14.))
                                .spacing(11.)
                                .child(
                                    rect()
                                        .horizontal()
                                        .content(Content::Flex)
                                        .spacing(10.)
                                        .cross_align(Alignment::Center)
                                        .child(
                                            Input::new(command)
                                                .placeholder("Try: help, scan Finder, recipe list, open altermode.xyz")
                                                .filled()
                                                .width(Size::flex(1.))
                                                .height(Size::px(46.))
                                                .background(WHITE)
                                                .focus_background(WHITE)
                                                .border_fill(LINE)
                                                .focus_border_fill(BLUE)
                                                .color(INK)
                                                .placeholder_color(INK_MUTED)
                                                .corner_radius(8.)
                                                .padding(Gaps::new(0., 14., 0., 14.))
                                                .on_submit(move |event: String| {
                                                    // `event` is the submitted input; fall back to state if empty.
                                                    let raw = if event.trim().is_empty() {
                                                        command.read().clone()
                                                    } else {
                                                        event
                                                    };
                                                    run_command(
                                                        &raw,
                                                        mode,
                                                        command,
                                                        result_title,
                                                        result_lines,
                                                        result_ok,
                                                    );
                                                }),
                                        )
                                        .child(
                                            Button::new()
                                                .filled()
                                                .background(BLUE)
                                                .hover_background(BLUE_DEEP)
                                                .border_fill(BLUE)
                                                .color(WHITE)
                                                .corner_radius(8.)
                                                .height(Size::px(46.))
                                                .padding(Gaps::new(0., 22., 0., 22.))
                                                .on_press(move |_| {
                                                    let raw = command.read().clone();
                                                    run_command(
                                                        &raw,
                                                        mode,
                                                        command,
                                                        result_title,
                                                        result_lines,
                                                        result_ok,
                                                    );
                                                })
                                                .child("Run"),
                                        ),
                                )
                                .child(
                                    rect()
                                        .horizontal()
                                        .spacing(7.)
                                        .cross_align(Alignment::Center)
                                        .child(
                                            label()
                                                .text("Quick tries")
                                                .font_size(12.)
                                                .color(INK_MUTED),
                                        )
                                        .child(suggestion_button("help", mode, command, result_title, result_lines, result_ok))
                                        .child(suggestion_button("scan Finder", mode, command, result_title, result_lines, result_ok))
                                        .child(suggestion_button("recipe list", mode, command, result_title, result_lines, result_ok))
                                        .child(suggestion_button("about", mode, command, result_title, result_lines, result_ok)),
                                ),
                        )
                        // Result panel
                        .child(
                            rect()
                                .width(Size::fill())
                                .height(Size::flex(1.))
                                .background(CARD)
                                .corner_radius(12.)
                                .border(Border::new().width(1.).fill(LINE))
                                .padding(Gaps::new(14., 16., 14., 16.))
                                .spacing(9.)
                                .content(Content::Flex)
                                .child(
                                    rect()
                                        .horizontal()
                                        .width(Size::fill())
                                        .spacing(8.)
                                        .cross_align(Alignment::Center)
                                        .main_align(Alignment::SpaceBetween)
                                        .child(
                                            rect()
                                                .horizontal()
                                                .spacing(8.)
                                                .cross_align(Alignment::Center)
                                                .child(
                                                    rect()
                                                        .width(Size::px(8.))
                                                        .height(Size::px(8.))
                                                        .corner_radius(4.)
                                                        .background(if *result_ok.read() {
                                                            BLUE
                                                        } else {
                                                            TANGERINE
                                                        }),
                                                )
                                                .child(
                                                    label()
                                                        .text(result_title.read().clone())
                                                        .font_size(14.)
                                                        .font_weight(FontWeight::BOLD)
                                                        .color(INK),
                                                ),
                                        )
                                        .child(
                                            label()
                                                .text("LOCAL")
                                                .font_family("Menlo")
                                                .font_size(11.)
                                                .color(INK_MUTED),
                                        ),
                                )
                                .child(
                                    ScrollView::new()
                                        .width(Size::fill())
                                        .height(Size::flex(1.))
                                        .spacing(5.)
                                        .show_scrollbar(true)
                                        .children(result_lines.read().iter().enumerate().map(|(i, line)| {
                                            label()
                                                .key(i)
                                                .text(line.clone())
                                                .font_family("Menlo")
                                                .font_size(12.5)
                                                .color(INK_SOFT)
                                        })),
                                ),
                        ),
                )
                // Right mode console
                .child(mode_console(
                    active_mode,
                    mode,
                    result_title,
                    result_lines,
                    result_ok,
                )),
        )
}

fn suggestion_button(
    text: &'static str,
    mode: State<AppMode>,
    mut command: State<String>,
    result_title: State<String>,
    result_lines: State<Vec<String>>,
    result_ok: State<bool>,
) -> Button {
    Button::new()
        .flat()
        .background((244, 247, 244))
        .hover_background((225, 232, 227))
        .border_fill(LINE)
        .color(INK_SOFT)
        .corner_radius(6.)
        .height(Size::px(30.))
        .padding(Gaps::new(0., 11., 0., 11.))
        .on_press(move |_| {
            command.set(text.to_owned());
            run_command(text, mode, command, result_title, result_lines, result_ok);
        })
        .child(text)
}

fn mode_console(
    active_mode: AppMode,
    mut mode: State<AppMode>,
    mut result_title: State<String>,
    mut result_lines: State<Vec<String>>,
    mut result_ok: State<bool>,
) -> Rect {
    let console = rect()
        .width(Size::px(360.))
        .height(Size::fill())
        .background(INK)
        .corner_radius(22.)
        .padding(Gaps::new(20., 20., 20., 20.))
        .spacing(14.)
        .content(Content::Flex)
        // console header
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .child(
                    label()
                        .text("ALTERC / MODES")
                        .font_family("Menlo")
                        .font_size(11.)
                        .color(CREAM_SOFT),
                )
                .child(
                    label()
                        .text(active_mode.counter())
                        .font_family("Menlo")
                        .font_size(11.)
                        .color(BLUE_SOFT),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(DARK_LINE),
        )
        // mode display
        .child(
            rect()
                .width(Size::fill())
                .horizontal()
                .spacing(18.)
                .cross_align(Alignment::Center)
                .padding(Gaps::new(10., 4., 10., 4.))
                .child(
                    rect()
                        .width(Size::px(92.))
                        .height(Size::px(92.))
                        .corner_radius(46.)
                        .border(Border::new().width(8.).fill(BLUE))
                        .center()
                        .child(
                            label()
                                .text(format!("{:02}", active_mode.index() + 1))
                                .font_family("Menlo")
                                .font_size(26.)
                                .font_weight(FontWeight::BOLD)
                                .color(CREAM),
                        ),
                )
                .child(
                    rect()
                        .spacing(3.)
                        .child(
                            label()
                                .text("ALTERC")
                                .font_family("Menlo")
                                .font_size(10.)
                                .color(CREAM_SOFT),
                        )
                        .child(
                            label()
                                .text(active_mode.label())
                                .font_size(34.)
                                .font_weight(FontWeight::BOLD)
                                .color(CREAM),
                        ),
                ),
        )
        // mode keys
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(7.)
                .children(AppMode::ALL.into_iter().map(|m| {
                    let selected = m == active_mode;
                    Button::new()
                        .flat()
                        .background(if selected { BLUE } else { DARK_KEY })
                        .hover_background(if selected { BLUE } else { DARK_KEY_HOVER })
                        .border_fill(if selected { BLUE } else { DARK_LINE })
                        .color(if selected { WHITE } else { CREAM })
                        .corner_radius(8.)
                        .height(Size::px(40.))
                        .width(Size::flex(1.))
                        .padding(Gaps::new(0., 4., 0., 4.))
                        .on_press(move |_| {
                            mode.set(m);
                            result_title.set(m.headline());
                            result_lines.set(vec![m.description().to_owned()]);
                            result_ok.set(true);
                        })
                        .child(
                            label()
                                .text(m.label())
                                .font_size(13.)
                                .font_weight(FontWeight::BOLD),
                        )
                })),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(DARK_LINE),
        )
        // readout
        .child(
            rect()
                .width(Size::fill())
                .spacing(8.)
                .child(
                    label()
                        .text(active_mode.headline())
                        .font_family("Menlo")
                        .font_size(11.5)
                        .color(TANGERINE),
                )
                .child(
                    label()
                        .text(active_mode.description())
                        .font_size(13.5)
                        .color(CREAM),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(DARK_LINE),
        )
        // Push the hint + footer to the bottom of the console.
        .child(rect().height(Size::flex(1.)))
        .child(
            rect()
                .width(Size::fill())
                .background(DARK_KEY)
                .corner_radius(10.)
                .padding(Gaps::new(11., 12., 11., 12.))
                .spacing(5.)
                .child(
                    label()
                        .text("TRY IN THE COMMAND BAR")
                        .font_family("Menlo")
                        .font_size(9.5)
                        .color(TANGERINE),
                )
                .child(
                    label()
                        .text("scan Finder  /  recipe list  /  about")
                        .font_family("Menlo")
                        .font_size(10.5)
                        .color(CREAM_SOFT),
                ),
        )
        // small footer inside console
        .child(
            rect()
                .width(Size::fill())
                .horizontal()
                .main_align(Alignment::SpaceBetween)
                .child(
                    label()
                        .text("ui-scan 1.2.0")
                        .font_family("Menlo")
                        .font_size(11.)
                        .color(CREAM_SOFT),
                )
                .child(
                    label()
                        .text("local · no account")
                        .font_family("Menlo")
                        .font_size(11.)
                        .color(CREAM_SOFT),
                ),
        );

    console
}
