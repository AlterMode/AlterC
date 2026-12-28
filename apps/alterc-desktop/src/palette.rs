//! AlterC visual palette: warm paper, ink, and one vermilion signal colour.
//! Light and dark are separate physical palettes (not an inverted filter).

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
    pub logo_bg: (u8, u8, u8),
    pub pill_bg: (u8, u8, u8),
    pub pill_fg: (u8, u8, u8),
    /// Colors of the floating ink dock (solid, borderless, shadowless).
    pub dock_bg: (u8, u8, u8),
    pub dock_fg: (u8, u8, u8),
    pub dock_muted: (u8, u8, u8),
    pub dock_faint: (u8, u8, u8),
    pub dock_hover: (u8, u8, u8),
    pub dock_accent: (u8, u8, u8),
    pub dock_on_accent: (u8, u8, u8),
}

/// Light: warm paper (#FAF7F0), ink (#181613), signal vermilion (#E14A2B).
const LIGHT: Palette = Palette {
    dark: false,
    bg: (250, 247, 240),
    surface: (255, 252, 246),
    surface_2: (244, 239, 229),
    surface_3: (234, 227, 214),
    text: (24, 22, 19),
    muted: (99, 92, 81),
    faint: (148, 139, 124),
    border: (216, 207, 190),
    border_strong: (30, 27, 23),
    accent: (225, 74, 43),
    accent_hover: (194, 58, 30),
    accent_soft: (252, 229, 220),
    accent_text: (166, 48, 22),
    on_accent: (255, 249, 243),
    danger: (190, 48, 28),
    danger_text: (170, 42, 24),
    success: (34, 116, 84),
    code_bg: (24, 22, 19),
    code_text: (245, 239, 228),
    code_muted: (157, 146, 131),
    logo_bg: (24, 22, 19),
    pill_bg: (24, 22, 19),
    pill_fg: (250, 247, 240),
    dock_bg: (24, 22, 19),
    dock_fg: (247, 242, 233),
    dock_muted: (176, 165, 150),
    dock_faint: (127, 117, 104),
    dock_hover: (43, 39, 35),
    dock_accent: (244, 92, 54),
    dock_on_accent: (26, 15, 10),
};

/// Dark: warm ink (#13110F), cream type (#F6F0E7), hotter vermilion (#FF5E38).
const DARK: Palette = Palette {
    dark: true,
    bg: (19, 17, 15),
    surface: (27, 24, 21),
    surface_2: (38, 34, 29),
    surface_3: (52, 46, 39),
    text: (246, 240, 231),
    muted: (181, 169, 153),
    faint: (130, 119, 105),
    border: (58, 51, 43),
    border_strong: (232, 221, 206),
    accent: (255, 94, 56),
    accent_hover: (255, 120, 86),
    accent_soft: (70, 33, 22),
    accent_text: (255, 154, 122),
    on_accent: (26, 14, 9),
    danger: (255, 112, 80),
    danger_text: (255, 145, 113),
    success: (104, 203, 160),
    code_bg: (10, 9, 8),
    code_text: (242, 236, 226),
    code_muted: (155, 144, 130),
    logo_bg: (46, 40, 34),
    pill_bg: (246, 240, 231),
    pill_fg: (24, 22, 19),
    dock_bg: (35, 31, 27),
    dock_fg: (247, 242, 233),
    dock_muted: (176, 165, 150),
    dock_faint: (127, 117, 104),
    dock_hover: (54, 48, 42),
    dock_accent: (255, 102, 62),
    dock_on_accent: (26, 15, 10),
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
