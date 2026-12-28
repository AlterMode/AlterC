//! Light/dark palettes for the AlterMode design language.

use std::process::Command;
use std::sync::OnceLock;

use alterc_core::ThemeMode;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: (u8, u8, u8),
    pub surface: (u8, u8, u8),
    pub surface_2: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub faint: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub accent_hover: (u8, u8, u8),
    pub accent_soft: (u8, u8, u8),
    pub on_accent: (u8, u8, u8),
    pub danger: (u8, u8, u8),
    pub danger_text: (u8, u8, u8),
    pub success: (u8, u8, u8),
    pub code_bg: (u8, u8, u8),
    pub code_text: (u8, u8, u8),
    pub code_muted: (u8, u8, u8),
}

const LIGHT: Palette = Palette {
    dark: false,
    bg: (231, 236, 232),
    surface: (244, 247, 244),
    surface_2: (236, 241, 237),
    text: (12, 20, 21),
    muted: (61, 74, 75),
    faint: (111, 124, 122),
    border: (205, 213, 208),
    accent: (43, 70, 255),
    accent_hover: (26, 51, 216),
    accent_soft: (220, 227, 255),
    on_accent: (255, 255, 255),
    danger: (255, 122, 61),
    danger_text: (176, 67, 24),
    success: (30, 120, 85),
    code_bg: (12, 20, 21),
    code_text: (233, 240, 234),
    code_muted: (158, 171, 164),
};

const DARK: Palette = Palette {
    dark: true,
    bg: (12, 20, 21),
    surface: (19, 30, 31),
    surface_2: (25, 39, 40),
    text: (233, 240, 234),
    muted: (158, 171, 164),
    faint: (110, 127, 122),
    border: (37, 53, 54),
    accent: (43, 70, 255),
    accent_hover: (72, 95, 255),
    accent_soft: (29, 43, 92),
    on_accent: (255, 255, 255),
    danger: (255, 122, 61),
    danger_text: (255, 163, 126),
    success: (126, 224, 184),
    code_bg: (8, 14, 15),
    code_text: (233, 240, 234),
    code_muted: (158, 171, 164),
};

/// macOS system appearance, cached for the process lifetime.
pub fn system_is_dark() -> bool {
    static DARK: OnceLock<bool> = OnceLock::new();
    *DARK.get_or_init(|| {
        Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .eq_ignore_ascii_case("Dark")
            })
            .unwrap_or(false)
    })
}

pub fn palette(theme: ThemeMode) -> Palette {
    match theme {
        ThemeMode::Light => LIGHT,
        ThemeMode::Dark => DARK,
        ThemeMode::System => {
            if system_is_dark() {
                DARK
            } else {
                LIGHT
            }
        }
    }
}

pub fn alpha(color: (u8, u8, u8), a: u8) -> (u8, u8, u8, u8) {
    (color.0, color.1, color.2, a)
}
