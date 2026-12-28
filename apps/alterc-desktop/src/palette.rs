//! Light/dark palettes tuned for the minimal floating panel.

use std::process::Command;
use std::sync::OnceLock;

use alterc_core::ThemeMode;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: (u8, u8, u8),
    pub surface: (u8, u8, u8),
    pub surface_2: (u8, u8, u8),
    pub surface_3: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub faint: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub border_strong: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub accent_hover: (u8, u8, u8),
    pub accent_soft: (u8, u8, u8),
    pub accent_text: (u8, u8, u8),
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
    bg: (244, 245, 242),
    surface: (255, 255, 253),
    surface_2: (238, 240, 236),
    surface_3: (225, 229, 223),
    text: (18, 21, 24),
    muted: (88, 95, 103),
    faint: (136, 143, 150),
    border: (220, 223, 219),
    border_strong: (181, 187, 183),
    accent: (48, 82, 255),
    accent_hover: (36, 66, 220),
    accent_soft: (228, 234, 255),
    accent_text: (36, 62, 202),
    on_accent: (255, 255, 255),
    danger: (240, 100, 56),
    danger_text: (176, 62, 24),
    success: (26, 122, 86),
    code_bg: (17, 19, 23),
    code_text: (238, 241, 245),
    code_muted: (150, 158, 168),
};

const DARK: Palette = Palette {
    dark: true,
    bg: (16, 18, 21),
    surface: (22, 24, 28),
    surface_2: (34, 37, 42),
    surface_3: (47, 51, 57),
    text: (246, 247, 249),
    muted: (163, 170, 179),
    faint: (115, 123, 133),
    border: (46, 50, 57),
    border_strong: (76, 83, 93),
    accent: (64, 102, 255),
    accent_hover: (86, 120, 255),
    accent_soft: (36, 46, 90),
    accent_text: (165, 180, 255),
    on_accent: (255, 255, 255),
    danger: (255, 122, 61),
    danger_text: (255, 157, 116),
    success: (112, 216, 168),
    code_bg: (11, 13, 16),
    code_text: (238, 241, 245),
    code_muted: (150, 158, 168),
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
