// SPDX-License-Identifier: AGPL-3.0-or-later
//! Global shortcut model: macOS keycode + modifier bitmask (never a
//! character, so it works under Persian/Arabic keyboard layouts).

use serde::{Deserialize, Serialize};

pub const MOD_CMD: u8 = 1 << 0;
pub const MOD_CTRL: u8 = 1 << 1;
pub const MOD_ALT: u8 = 1 << 2;
pub const MOD_SHIFT: u8 = 1 << 3;

/// Persisted global shortcut. `enabled == false` means the user skipped or
/// cleared it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub enabled: bool,
    /// macOS virtual keycode (Carbon kVK_*), e.g. 8 for C.
    pub keycode: u32,
    /// Bitmask of `MOD_*` values.
    pub modifiers: u8,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            keycode: 8,
            modifiers: MOD_CTRL | MOD_ALT,
        }
    }
}

/// Key label for a macOS virtual keycode (US layout legends; physical code
/// keeps the shortcut layout-independent).
pub fn key_label(keycode: u32) -> &'static str {
    match keycode {
        0 => "A",
        1 => "S",
        2 => "D",
        3 => "F",
        4 => "H",
        5 => "G",
        6 => "Z",
        7 => "X",
        8 => "C",
        9 => "V",
        10 => "§",
        11 => "B",
        12 => "Q",
        13 => "W",
        14 => "E",
        15 => "R",
        16 => "Y",
        17 => "T",
        18 => "1",
        19 => "2",
        20 => "3",
        21 => "4",
        22 => "6",
        23 => "5",
        24 => "=",
        25 => "9",
        26 => "7",
        27 => "-",
        28 => "8",
        29 => "0",
        30 => "]",
        31 => "O",
        32 => "U",
        33 => "[",
        34 => "I",
        35 => "P",
        36 => "↩",
        37 => "L",
        38 => "J",
        39 => "'",
        40 => "K",
        41 => ";",
        42 => "\\",
        43 => ",",
        44 => "/",
        45 => "N",
        46 => "M",
        47 => ".",
        48 => "⇥",
        49 => "Space",
        50 => "`",
        51 => "⌫",
        53 => "Esc",
        64 => "F17",
        79 => "F18",
        80 => "F19",
        90 => "F20",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        99 => "F3",
        100 => "F8",
        101 => "F9",
        103 => "F11",
        105 => "F13",
        106 => "F16",
        107 => "F14",
        109 => "F10",
        111 => "F12",
        113 => "F15",
        115 => "Home",
        116 => "PgUp",
        117 => "⌦",
        118 => "F4",
        119 => "End",
        120 => "F2",
        121 => "PgDn",
        122 => "F1",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        _ => "?",
    }
}

impl HotkeyConfig {
    pub fn is_set(&self) -> bool {
        self.enabled && self.modifiers != 0
    }

    /// macOS-style display, e.g. `⌃⌥C` or `⌥C`.
    pub fn display(&self) -> String {
        if !self.is_set() {
            return String::new();
        }
        let mut out = String::new();
        if self.modifiers & MOD_CTRL != 0 {
            out.push('⌃');
        }
        if self.modifiers & MOD_ALT != 0 {
            out.push('⌥');
        }
        if self.modifiers & MOD_SHIFT != 0 {
            out.push('⇧');
        }
        if self.modifiers & MOD_CMD != 0 {
            out.push('⌘');
        }
        out.push_str(key_label(self.keycode));
        out
    }

    /// Reserved macOS shortcuts that must never be registered as AlterC's
    /// global shortcut: ⌘Space, ⌃Space, ⌥⌘Space and ⌘Tab.
    pub fn is_reserved(&self) -> bool {
        let cmd = self.modifiers & MOD_CMD != 0;
        let ctrl = self.modifiers & MOD_CTRL != 0;
        let alt = self.modifiers & MOD_ALT != 0;
        let shift = self.modifiers & MOD_SHIFT != 0;
        match self.keycode {
            49 => {
                // Space: Cmd+Space (Spotlight), Ctrl+Space (input source),
                // Option+Cmd+Space (Finder search).
                (cmd && !ctrl && !alt && !shift)
                    || (ctrl && !cmd && !alt && !shift)
                    || (alt && cmd && !ctrl && !shift)
            }
            48 => cmd && !ctrl && !alt && !shift, // Cmd+Tab (app switcher)
            _ => false,
        }
    }

    /// Option+C can type `ç` or a dead-key character on some keyboard layouts.
    pub fn is_option_c(&self) -> bool {
        self.keycode == 8 && self.modifiers == MOD_ALT
    }

    /// Carbon modifier mask for RegisterEventHotKey.
    pub fn carbon_modifiers(&self) -> u32 {
        let mut mask = 0u32;
        if self.modifiers & MOD_CMD != 0 {
            mask |= 0x0100; // cmdKey
        }
        if self.modifiers & MOD_SHIFT != 0 {
            mask |= 0x0200; // shiftKey
        }
        if self.modifiers & MOD_ALT != 0 {
            mask |= 0x0800; // optionKey
        }
        if self.modifiers & MOD_CTRL != 0 {
            mask |= 0x1000; // controlKey
        }
        mask
    }

    pub fn option_c() -> Self {
        Self {
            enabled: true,
            keycode: 8,
            modifiers: MOD_ALT,
        }
    }

    pub fn control_option_c() -> Self {
        Self {
            enabled: true,
            keycode: 8,
            modifiers: MOD_CTRL | MOD_ALT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_uses_macos_symbols_in_canonical_order() {
        assert_eq!(HotkeyConfig::option_c().display(), "⌥C");
        assert_eq!(HotkeyConfig::control_option_c().display(), "⌃⌥C");
        let all = HotkeyConfig {
            enabled: true,
            keycode: 0,
            modifiers: MOD_CMD | MOD_SHIFT | MOD_ALT | MOD_CTRL,
        };
        assert_eq!(all.display(), "⌃⌥⇧⌘A");
        let unset = HotkeyConfig {
            enabled: false,
            ..HotkeyConfig::default()
        };
        assert_eq!(unset.display(), "");
    }

    #[test]
    fn reserved_macos_combinations_are_detected() {
        for (keycode, modifiers) in [
            (49, MOD_CMD),           // Cmd+Space
            (49, MOD_CTRL),          // Ctrl+Space
            (49, MOD_ALT | MOD_CMD), // Option+Cmd+Space
            (48, MOD_CMD),           // Cmd+Tab
        ] {
            let hotkey = HotkeyConfig {
                enabled: true,
                keycode,
                modifiers,
            };
            assert!(
                hotkey.is_reserved(),
                "{} should be reserved",
                hotkey.display()
            );
        }
        assert!(!HotkeyConfig::option_c().is_reserved());
        assert!(!HotkeyConfig::control_option_c().is_reserved());
        assert!(HotkeyConfig::option_c().is_option_c());
        assert!(!HotkeyConfig::control_option_c().is_option_c());
        // Option+Space is not in the reserved list.
        let option_space = HotkeyConfig {
            enabled: true,
            keycode: 49,
            modifiers: MOD_ALT,
        };
        assert!(!option_space.is_reserved());
    }

    #[test]
    fn hotkey_roundtrips_keycode_and_modifiers_not_characters() {
        let cfg = HotkeyConfig {
            enabled: true,
            keycode: 8,
            modifiers: MOD_CTRL | MOD_ALT,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"keycode\":8"));
        assert!(json.contains("\"modifiers\":6"));
        assert!(!json.contains('C'));
        let back: HotkeyConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);
        // A Persian-layout C still maps to physical keycode 8, no character stored.
        assert_eq!(key_label(8), "C");
        assert_eq!(cfg.carbon_modifiers(), 0x1800);
        assert_eq!(HotkeyConfig::option_c().carbon_modifiers(), 0x0800);
    }
}
