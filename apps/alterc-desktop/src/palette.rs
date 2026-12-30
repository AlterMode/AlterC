// SPDX-License-Identifier: AGPL-3.0-or-later
//! AlterC role-based colour tokens.
//!
//! Two physical palettes live here:
//! - the ink host (dock, puck, peek, live panel, report, menu, recording),
//!   which is the same in light and dark mode;
//! - Settings, the only surface that follows `config.theme`.
//!
//! Values match `docs/design/TOKENS.md`. Do not add colours outside this table.

use std::process::Command;
use std::sync::OnceLock;

use alterc_core::ThemeMode;

pub type Rgb = (u8, u8, u8);

// --- Ink host (always) -------------------------------------------------------

pub const INK: Rgb = (12, 20, 21); // #0C1415
pub const BONE: Rgb = (233, 240, 234); // #E9F0EA
pub const SIGNAL: Rgb = (255, 122, 61); // #FF7A3D
pub const DIM: Rgb = (143, 160, 155); // #8FA09B
pub const COBALT: Rgb = (43, 70, 255); // #2B46FF (icon/brand only)
pub const HOST_HOVER: Rgb = (24, 37, 39); // #182527
pub const TICK_OFF_ALPHA: u8 = 51; // bone @ 20%
pub const HINT_ALPHA: u8 = 102; // bone @ 40%
pub const HOVER_ALPHA: u8 = 20; // bone @ 8%
pub const SECONDARY_HOVER_ALPHA: u8 = 26; // bone @ 10%

// --- Settings: light ---------------------------------------------------------

pub const LIGHT_BG: Rgb = (241, 245, 241); // #F1F5F1
pub const LIGHT_SURFACE: Rgb = (255, 255, 255); // #FFFFFF
pub const LIGHT_TEXT: Rgb = INK;
pub const LIGHT_MUTED: Rgb = (92, 107, 104); // #5C6B68
pub const LIGHT_BORDER: Rgb = (213, 221, 217); // #D5DDD9
pub const LIGHT_SIGNAL: Rgb = (178, 58, 18); // #B23A12
pub const LIGHT_ON_SIGNAL: Rgb = (255, 255, 255);

// --- Settings: dark ----------------------------------------------------------

pub const DARK_BG: Rgb = INK;
pub const DARK_SURFACE: Rgb = (20, 31, 33); // #141F21
pub const DARK_SURFACE_2: Rgb = HOST_HOVER; // #182527
pub const DARK_BORDER: Rgb = (34, 48, 50); // #223032
pub const DARK_TEXT: Rgb = BONE;
pub const DARK_MUTED: Rgb = DIM;
pub const DARK_SIGNAL: Rgb = SIGNAL;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,

    // Ink host: identical in both themes. `host_signal` is always #FF7A3D,
    // even when `config.theme` is light.
    pub ink: Rgb,
    pub bone: Rgb,
    pub dim: Rgb,
    pub cobalt: Rgb,
    pub host_hover: Rgb,
    pub host_signal: Rgb,
    pub host_on_signal: Rgb,

    // Settings: follows `config.theme`.
    pub bg: Rgb,
    pub surface: Rgb,
    pub surface_2: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub border: Rgb,
    pub border_strong: Rgb,
    pub signal: Rgb,
    pub signal_hover: Rgb,
    pub signal_soft: Rgb,
    pub on_signal: Rgb,
    pub code_bg: Rgb,
    pub code_text: Rgb,
    pub code_muted: Rgb,
    pub logo_bg: Rgb,
}

const LIGHT: Palette = Palette {
    dark: false,
    ink: INK,
    bone: BONE,
    dim: DIM,
    cobalt: COBALT,
    host_hover: HOST_HOVER,
    host_signal: SIGNAL,
    host_on_signal: INK,
    bg: LIGHT_BG,
    surface: LIGHT_SURFACE,
    surface_2: LIGHT_SURFACE,
    text: LIGHT_TEXT,
    muted: LIGHT_MUTED,
    faint: LIGHT_MUTED,
    border: LIGHT_BORDER,
    border_strong: LIGHT_BORDER,
    signal: LIGHT_SIGNAL,
    signal_hover: LIGHT_SIGNAL,
    signal_soft: LIGHT_BG,
    on_signal: LIGHT_ON_SIGNAL,
    code_bg: LIGHT_BG,
    code_text: LIGHT_TEXT,
    code_muted: LIGHT_MUTED,
    logo_bg: INK,
};

const DARK: Palette = Palette {
    dark: true,
    ink: INK,
    bone: BONE,
    dim: DIM,
    cobalt: COBALT,
    host_hover: HOST_HOVER,
    host_signal: SIGNAL,
    host_on_signal: INK,
    bg: DARK_BG,
    surface: DARK_SURFACE,
    surface_2: DARK_SURFACE_2,
    text: DARK_TEXT,
    muted: DARK_MUTED,
    faint: DARK_MUTED,
    border: DARK_BORDER,
    border_strong: DARK_BORDER,
    signal: DARK_SIGNAL,
    signal_hover: DARK_SIGNAL,
    signal_soft: DARK_SURFACE_2,
    on_signal: INK,
    code_bg: DARK_SURFACE_2,
    code_text: DARK_TEXT,
    code_muted: DARK_MUTED,
    logo_bg: INK,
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

pub fn alpha(color: Rgb, a: u8) -> (u8, u8, u8, u8) {
    (color.0, color.1, color.2, a)
}

/// WCAG 2.x relative luminance for an opaque sRGB colour.
pub fn relative_luminance(color: Rgb) -> f64 {
    fn channel(v: u8) -> f64 {
        let c = v as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
}

/// WCAG 2.x contrast ratio, order-independent.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_the_design_table() {
        assert_eq!(INK, (12, 20, 21));
        assert_eq!(BONE, (233, 240, 234));
        assert_eq!(SIGNAL, (255, 122, 61));
        assert_eq!(DIM, (143, 160, 155));
        assert_eq!(COBALT, (43, 70, 255));
        assert_eq!(LIGHT.bg, (241, 245, 241));
        assert_eq!(LIGHT.surface, (255, 255, 255));
        assert_eq!(LIGHT.text, (12, 20, 21));
        assert_eq!(LIGHT.muted, (92, 107, 104));
        assert_eq!(LIGHT.border, (213, 221, 217));
        assert_eq!(LIGHT.signal, (178, 58, 18));
        assert_eq!(DARK.bg, (12, 20, 21));
        assert_eq!(DARK.surface, (20, 31, 33));
        assert_eq!(DARK.surface_2, (24, 37, 39));
        assert_eq!(DARK.border, (34, 48, 50));
        assert_eq!(DARK.text, (233, 240, 234));
        assert_eq!(DARK.muted, (143, 160, 155));
        assert_eq!(DARK.signal, (255, 122, 61));
    }

    #[test]
    fn ink_host_is_identical_in_both_themes() {
        for key in [
            LIGHT.ink,
            LIGHT.bone,
            LIGHT.dim,
            LIGHT.cobalt,
            LIGHT.host_hover,
            LIGHT.host_signal,
            LIGHT.host_on_signal,
        ] {
            assert!(
                DARK.ink == key
                    || DARK.bone == key
                    || DARK.dim == key
                    || DARK.cobalt == key
                    || DARK.host_hover == key
                    || DARK.host_signal == key
                    || DARK.host_on_signal == key
            );
        }
        assert_eq!(LIGHT.host_signal, SIGNAL);
        assert_eq!(DARK.host_signal, SIGNAL);
        assert_eq!(LIGHT.host_on_signal, INK);
        assert_eq!(DARK.host_on_signal, INK);
        // The light Settings signal must never leak into the ink host.
        assert_ne!(LIGHT.signal, LIGHT.host_signal);
    }

    #[test]
    fn contrast_floors_hold() {
        let checks: &[(&str, Rgb, Rgb, f64)] = &[
            ("bone on ink", BONE, INK, 15.0),
            ("signal on ink", SIGNAL, INK, 7.0),
            ("dim on ink", DIM, INK, 6.5),
            ("light text on bg", LIGHT_TEXT, LIGHT_BG, 15.0),
            ("light muted on bg", LIGHT_MUTED, LIGHT_BG, 4.5),
            ("light muted on surface", LIGHT_MUTED, LIGHT_SURFACE, 4.5),
            ("light signal on bg", LIGHT_SIGNAL, LIGHT_BG, 4.5),
            ("light signal on surface", LIGHT_SIGNAL, LIGHT_SURFACE, 4.5),
            ("white on light signal", LIGHT_ON_SIGNAL, LIGHT_SIGNAL, 4.5),
            ("dark text on bg", DARK_TEXT, DARK_BG, 15.0),
            ("dark text on surface", DARK_TEXT, DARK_SURFACE, 12.0),
            ("dark muted on bg", DARK_MUTED, DARK_BG, 6.0),
            ("dark muted on surface", DARK_MUTED, DARK_SURFACE, 6.0),
            ("dark muted on surface-2", DARK_MUTED, DARK_SURFACE_2, 5.5),
            ("dark signal on surface", DARK_SIGNAL, DARK_SURFACE, 6.0),
            ("dark signal on surface-2", DARK_SIGNAL, DARK_SURFACE_2, 6.0),
            ("ink on dark signal", INK, DARK_SIGNAL, 7.0),
        ];
        for (name, fg, bg, floor) in checks {
            let ratio = contrast_ratio(*fg, *bg);
            assert!(
                ratio >= *floor,
                "{name}: contrast {ratio:.2} is below {floor:.1}"
            );
        }
    }
}
