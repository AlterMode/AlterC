// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text direction and composer growth helpers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

/// Detect the base direction from the first strong alphabetic character.
/// Persian/Arabic/Hebrew letters select RTL; Latin and other left-to-right
/// scripts select LTR. If there is no strong character, default to LTR.
pub fn detect_direction(text: &str) -> TextDirection {
    for ch in text.chars() {
        if let Some(dir) = strong_direction(ch) {
            return dir;
        }
    }
    TextDirection::Ltr
}

fn strong_direction(ch: char) -> Option<TextDirection> {
    if !ch.is_alphabetic() {
        return None;
    }
    let c = ch as u32;
    let rtl = matches!(
        c,
        0x0590..=0x08FF      // Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, etc.
            | 0xFB1D..=0xFDFF // Hebrew/Arabic presentation forms
            | 0xFE70..=0xFEFF // Arabic presentation forms-B
            | 0x10800..=0x10FFF // historic RTL scripts
            | 0x1E800..=0x1EFFF // Mende Kikakui, etc.
    );
    Some(if rtl {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    })
}

/// Estimate the rendered line count in a composer that fits about
/// `chars_per_line` characters per row. Explicit newlines always start a new
/// row.
pub fn estimate_lines(text: &str, chars_per_line: usize) -> usize {
    let per_line = chars_per_line.max(1);
    if text.is_empty() {
        return 1;
    }
    let mut lines = 0usize;
    for raw_line in text.split('\n') {
        let chars = raw_line.chars().count();
        if chars == 0 {
            lines += 1;
        } else {
            lines += chars.div_ceil(per_line);
        }
    }
    lines.max(1)
}

/// A compact one-line summary of prompt text for history lists.
pub fn summarize(text: &str, max_chars: usize) -> String {
    let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() <= max_chars {
        single
    } else {
        let mut s: String = single.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_persian_and_english() {
        assert_eq!(detect_direction("سلام حالت چطوره"), TextDirection::Rtl);
        assert_eq!(detect_direction("open altermode.xyz"), TextDirection::Ltr);
        assert_eq!(detect_direction("123 ! سلام"), TextDirection::Rtl);
        assert_eq!(detect_direction("12345 ..."), TextDirection::Ltr);
        assert_eq!(detect_direction(""), TextDirection::Ltr);
    }

    #[test]
    fn estimates_lines_with_wrapping_and_newlines() {
        assert_eq!(estimate_lines("", 10), 1);
        assert_eq!(estimate_lines("hello", 10), 1);
        assert_eq!(estimate_lines("hello world again", 10), 2);
        assert_eq!(estimate_lines("one\n\ntwo", 10), 3);
    }

    #[test]
    fn summarizes_for_history() {
        assert_eq!(summarize("  hello   world  ", 20), "hello world");
        assert_eq!(summarize("abcdefghij", 6), "abcde…");
    }
}
