// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text normalization and deterministic slot parsing (no model, no OS).

/// Normalize Persian/Arabic variants, digits, ZWNJ, harakat, tatweel and Latin
/// case for matching only. Display text is never replaced by this form.
pub fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{064A}' | '\u{0649}' | '\u{0626}' => '\u{06CC}', // ي/ى/ئ -> ی
            '\u{0643}' => '\u{06A9}',                           // ك -> ک
            '\u{06BE}' | '\u{06D2}' => '\u{06C1}',
            '\u{06C0}' | '\u{0629}' => '\u{0647}',
            '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' => ' ',
            '\u{0640}' => continue,
            c if matches!(c as u32, 0x064B..=0x065F | 0x0670) => continue,
            '۰'..='۹' => char::from_u32('0' as u32 + (ch as u32 - '۰' as u32)).unwrap_or(ch),
            '٠'..='٩' => char::from_u32('0' as u32 + (ch as u32 - '٠' as u32)).unwrap_or(ch),
            c if c.is_ascii_uppercase() => c.to_ascii_lowercase(),
            c if c.is_whitespace() => ' ',
            c => c,
        };
        out.push(mapped);
    }
    // Collapse whitespace and trim light punctuation at the edges.
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c: char| matches!(c, '.' | ',' | '?' | '!' | '؟' | '،' | '؛' | ':' | ';'))
        .to_owned()
}

/// Parse a non-negative integer from ASCII or Persian/Arabic digits.
pub fn parse_number(input: &str) -> Option<u64> {
    let mut digits = String::new();
    for ch in input.trim().chars() {
        let d = match ch {
            '0'..='9' => ch,
            '۰'..='۹' => char::from_u32('0' as u32 + (ch as u32 - '۰' as u32))?,
            '٠'..='٩' => char::from_u32('0' as u32 + (ch as u32 - '٠' as u32))?,
            _ => return None,
        };
        digits.push(d);
    }
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Parse a percentage in 0..=100 (ASCII or Persian/Arabic digits, optional %).
pub fn parse_percent(input: &str) -> Option<u8> {
    let trimmed = input.trim().trim_end_matches(['%', '٪']).trim();
    let value = parse_number(trimmed)?;
    (value <= 100).then_some(value as u8)
}

/// True when the normalized input equals a normalized phrase.
pub fn matches_phrase(input: &str, phrase: &str) -> bool {
    normalize_text(input) == normalize_text(phrase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_persian_arabic_and_digits() {
        assert_eq!(normalize_text("  دارك مود؟ "), "دارک مود");
        assert_eq!(normalize_text("حالتِ روشن"), "حالت روشن");
        assert_eq!(normalize_text("می‌خواهم ۵۰٪ صدا"), "می خواهم 50٪ صدا");
        assert_eq!(
            normalize_text("Open   Appearance Settings!"),
            "open appearance settings"
        );
        assert_eq!(normalize_text("ي ك"), "ی ک");
    }

    #[test]
    fn parses_digits_and_percent() {
        assert_eq!(parse_number("42"), Some(42));
        assert_eq!(parse_number("۴۲"), Some(42));
        assert_eq!(parse_number("٤٢"), Some(42));
        assert_eq!(parse_number("4x"), None);
        assert_eq!(parse_percent("50%"), Some(50));
        assert_eq!(parse_percent("۵۰٪"), Some(50));
        assert_eq!(parse_percent("101"), None);
        assert!(matches_phrase("Dark  mode", "dark mode"));
    }
}
