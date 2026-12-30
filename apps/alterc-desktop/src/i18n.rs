// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interface language, typography selection, and the rotating composer prompts.

use std::process::Command;
use std::sync::OnceLock;

use alterc_core::{TextDirection, UiLanguage, detect_direction};

use crate::catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fa,
    Ar,
    Zh,
}

/// Resolve the interface language. `Auto` reads the first macOS preferred
/// language once (the process does not switch language mid-run).
pub fn resolve(ui: UiLanguage) -> Lang {
    match ui {
        UiLanguage::English => Lang::En,
        UiLanguage::Persian => Lang::Fa,
        UiLanguage::Arabic => Lang::Ar,
        UiLanguage::Chinese => Lang::Zh,
        UiLanguage::Auto => system_lang(),
    }
}

pub fn system_lang() -> Lang {
    static SYSTEM: OnceLock<Lang> = OnceLock::new();
    *SYSTEM.get_or_init(|| {
        let output = Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            .ok();
        let raw = output
            .map(|out| String::from_utf8_lossy(&out.stdout).to_lowercase())
            .unwrap_or_default();
        // AppleLanguages prints an ordered list; the first entry wins.
        let first = raw
            .split(|c: char| c == '"' || c == ',' || c == '(' || c == ')' || c.is_whitespace())
            .find(|part| !part.is_empty())
            .unwrap_or("en");
        if first.starts_with("fa") || first.starts_with("per") {
            Lang::Fa
        } else if first.starts_with("ar") {
            Lang::Ar
        } else if first.starts_with("zh") {
            Lang::Zh
        } else {
            Lang::En
        }
    })
}

pub fn is_rtl(lang: Lang) -> bool {
    matches!(lang, Lang::Fa | Lang::Ar)
}

/// Font for interface chrome in a language. Persian and Arabic need Vazirmatn;
/// Latin and Chinese chrome use Instrument Sans (CJK falls back to PingFang).
pub fn ui_font(lang: Lang) -> &'static str {
    if is_rtl(lang) {
        "Vazirmatn"
    } else {
        "Instrument Sans"
    }
}

/// Font for free text: Persian/Arabic script uses Vazirmatn, anything else uses
/// Instrument Sans. Mixed text takes the font that covers its strong script;
/// Skia falls back per glyph for the other script.
pub fn text_font(text: &str, ui: Lang) -> &'static str {
    if text.chars().any(is_rtl_char) {
        "Vazirmatn"
    } else {
        ui_font(ui)
    }
}

pub fn is_rtl_char(ch: char) -> bool {
    let c = ch as u32;
    matches!(
        c,
        0x0590..=0x08FF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x10800..=0x10FFF
            | 0x1E800..=0x1EFFF
    )
}

/// Script slot for a character: Latin, Arabic (Persian/Arabic), CJK, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Latin,
    Arabic,
    Cjk,
    Neutral,
}

pub fn script_of_char(ch: char) -> Script {
    if is_rtl_char(ch) {
        return Script::Arabic;
    }
    let c = ch as u32;
    if matches!(
        c,
        0x2E80..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FA1F
    ) {
        return Script::Cjk;
    }
    if ch.is_alphabetic() {
        return Script::Latin;
    }
    Script::Neutral
}

/// First strong script in the text (digits, punctuation and emoji are skipped).
pub fn script_of_text(text: &str) -> Option<Script> {
    text.chars()
        .map(script_of_char)
        .find(|script| *script != Script::Neutral)
}

/// Line height at 15 px: 22 px for Latin/Persian/Arabic, 24 px for CJK.
pub fn line_height_for_lang(lang: Lang) -> f32 {
    if lang == Lang::Zh { 24.0 } else { 22.0 }
}

/// Line height for free text, chosen from the text's strong script and falling
/// back to the interface language when the text has no strong character.
pub fn line_height_for_text(text: &str, ui: Lang) -> f32 {
    match script_of_text(text) {
        Some(Script::Cjk) => 24.0,
        Some(_) => 22.0,
        None => line_height_for_lang(ui),
    }
}

/// Layout direction of the interface chrome. Only this drives mirroring.
pub fn ui_dir(lang: Lang) -> TextDirection {
    if is_rtl(lang) {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    }
}

/// Direction of content from its first strong character. Text without a strong
/// character (empty, digits only, punctuation, emoji) falls back to `fallback`.
pub fn content_dir(text: &str, fallback: Lang) -> TextDirection {
    if text.chars().any(|c| c.is_alphabetic()) {
        detect_direction(text)
    } else {
        ui_dir(fallback)
    }
}

pub fn dir_rtl(dir: TextDirection) -> bool {
    dir == TextDirection::Rtl
}

/// Logical `start` alignment for a direction: right in RTL, left in LTR.
pub fn start_align(dir: TextDirection) -> freya::prelude::TextAlign {
    if dir == TextDirection::Rtl {
        freya::prelude::TextAlign::Right
    } else {
        freya::prelude::TextAlign::Left
    }
}

/// Wrap a Latin technical token in LRI…PDI so it keeps its order inside an
/// RTL sentence. Trailing punctuation must stay outside the isolate.
pub fn isolate_ltr(token: &str) -> String {
    format!("\u{2066}{token}\u{2069}")
}

/// Wrap an RTL token in RLI…PDI when it appears inside an LTR run.
pub fn isolate_rtl(token: &str) -> String {
    format!("\u{2067}{token}\u{2069}")
}

fn is_isolated_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '/' | ':' | '.' | '_' | '-' | '@' | '?' | '&' | '=' | '#' | '%' | '+' | '\\' | '~'
        )
}

/// Isolate Latin technical runs inside an RTL sentence so paths, app names,
/// shortcuts and units keep their internal order. Punctuation stays outside.
pub fn isolate_latin_runs(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.is_empty() {
            return;
        }
        let chars: Vec<char> = run.chars().collect();
        let mut cut = chars.len();
        while cut > 0 && matches!(chars[cut - 1], '.' | ',' | ';' | ':' | '!' | '?') {
            cut -= 1;
        }
        if cut > 0 {
            let head: String = chars[..cut].iter().collect();
            let tail: String = chars[cut..].iter().collect();
            out.push('\u{2066}');
            out.push_str(&head);
            out.push('\u{2069}');
            out.push_str(&tail);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for ch in text.chars() {
        if is_isolated_token_char(ch) {
            run.push(ch);
        } else {
            flush(&mut run, &mut out);
            out.push(ch);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// UI copy prepared for display: RTL copy isolates inline Latin tokens,
/// LTR copy is returned unchanged. Existing Unicode isolates are preserved.
pub fn bidi_ui_text(text: &str, lang: Lang) -> String {
    if is_rtl(lang) {
        isolate_latin_runs(text)
    } else {
        text.to_owned()
    }
}

// --- Four-language state copy ------------------------------------------------

pub fn copy_working(lang: Lang) -> &'static str {
    catalog::t("copy.working", lang)
}

pub fn copy_transcribing(lang: Lang) -> &'static str {
    catalog::t("copy.transcribing", lang)
}

pub fn copy_done(lang: Lang) -> &'static str {
    catalog::t("copy.done", lang)
}

pub fn copy_stopped(lang: Lang) -> &'static str {
    catalog::t("copy.stopped", lang)
}

pub fn copy_stopped_error(lang: Lang) -> &'static str {
    catalog::t("copy.stopped_error", lang)
}

pub fn copy_report_title(lang: Lang) -> &'static str {
    catalog::t("copy.report_title", lang)
}

pub fn copy_stop(lang: Lang) -> &'static str {
    catalog::t("copy.stop", lang)
}

pub fn copy_close(lang: Lang) -> &'static str {
    catalog::t("copy.close", lang)
}

pub fn copy_settings(lang: Lang) -> &'static str {
    catalog::t("copy.settings", lang)
}

/// Outcome-oriented capture menu copy (1.0.0).
pub fn copy_capture_text(lang: Lang) -> &'static str {
    catalog::t("copy.capture_text", lang)
}

pub fn copy_menu_tooltip(lang: Lang) -> &'static str {
    catalog::t("menu.capture_tooltip", lang)
}

pub fn copy_screen_chip(lang: Lang, lines: usize) -> String {
    catalog::t("copy.screen_chip", lang).replace("{n}", &lines.to_string())
}

pub fn copy_multiline_hint(lang: Lang) -> &'static str {
    catalog::t("copy.multiline_hint", lang)
}

/// `m:ss`, Latin digits, for timers and meta.
pub fn format_clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Meta line for peek/live/final puck. `step` is the completed planner step
/// count (0 means no step meta even after 10 seconds).
pub fn copy_step_meta(step: usize, elapsed_secs: u64, lang: Lang) -> String {
    let clock = format_clock(elapsed_secs);
    catalog::t("copy.step_meta", lang)
        .replace("{step}", &step.to_string())
        .replace("{total}", "18")
        .replace("{time}", &clock)
}

/// Pick the localized string for the resolved interface language.
/// Order is English, Persian, Arabic, Chinese.
pub fn tr(
    lang: Lang,
    en: &'static str,
    fa: &'static str,
    ar: &'static str,
    zh: &'static str,
) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Fa => fa,
        Lang::Ar => ar,
        Lang::Zh => zh,
    }
}

const FA_PROMPTS: &[&str] = &[
    "سوالی بپرس…",
    "سیستم‌عاملم رو آپدیت کن",
    "یه ایمیل حرفه‌ای بنویس",
    "این صفحه رو خلاصه کن",
    "پوشهٔ دانلودها رو مرتب کن",
    "یادم بنداز ساعت ۵ زنگ بزنم",
    "برنامهٔ امروزم رو مرور کن",
    "قیمت بیت‌کوین رو چک کن",
    "این خطا رو برام توضیح بده",
    "یه فایل پیدا کن و بازش کن",
];

const EN_PROMPTS: &[&str] = &[
    "Ask a question…",
    "Update my OS",
    "Draft a crisp email",
    "Summarize this page",
    "Tidy my Downloads folder",
    "Remind me at 5",
    "Review today's schedule",
    "Check the price of Bitcoin",
    "Explain this error",
    "Find a file and open it",
];

const AR_PROMPTS: &[&str] = &[
    "اسأل أي شيء…",
    "حدّث نظام التشغيل",
    "اكتب لي بريدًا رسميًا",
    "لخّص هذه الصفحة",
    "رتّب مجلد التنزيلات",
    "ذكّرني الساعة الخامسة",
    "راجع جدول اليوم",
    "تحقق من سعر البيتكوين",
    "اشرح هذا الخطأ",
    "ابحث عن ملف وافتحه",
];

const ZH_PROMPTS: &[&str] = &[
    "问点什么…",
    "帮我更新系统",
    "写一封简洁的邮件",
    "总结这个页面",
    "整理下载文件夹",
    "五点提醒我",
    "看一下今天的日程",
    "查一下比特币价格",
    "解释这个报错",
    "找个文件并打开",
];

fn pool(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En => EN_PROMPTS,
        Lang::Fa => FA_PROMPTS,
        Lang::Ar => AR_PROMPTS,
        Lang::Zh => ZH_PROMPTS,
    }
}

/// Prompts shown inside the empty composer. `Auto` follows the resolved
/// system language (English when unsupported) and rotates only that pool;
/// a locked language rotates only its own pool. No four-language mixing.
pub fn placeholder_sequence(ui: UiLanguage) -> Vec<&'static str> {
    pool(resolve(ui)).to_vec()
}

/// Dominant language of a report body by strong character counts. Returns
/// `None` when the text has no strong letters (so callers keep UI direction).
pub fn dominant_report_lang(text: &str, ui: Lang) -> Option<Lang> {
    let mut latin = 0usize;
    let mut cjk = 0usize;
    let mut arabic = 0usize;
    let mut persian_marker = false;
    for ch in text.chars() {
        match script_of_char(ch) {
            Script::Latin => latin += 1,
            Script::Cjk => cjk += 1,
            Script::Arabic => {
                arabic += 1;
                let code = ch as u32;
                if matches!(code, 0x067E | 0x0686 | 0x0698 | 0x06AF | 0x06A9 | 0x06CC) {
                    persian_marker = true;
                }
            }
            Script::Neutral => {}
        }
    }
    let max = latin.max(cjk).max(arabic);
    if max == 0 {
        return None;
    }
    if cjk == max {
        return Some(Lang::Zh);
    }
    if latin == max {
        return Some(Lang::En);
    }
    if persian_marker || matches!(ui, Lang::Fa) {
        Some(Lang::Fa)
    } else {
        Some(Lang::Ar)
    }
}

/// Report card language: dominant report language, falling back to the UI
/// language when the report has no strong characters.
pub fn report_card_lang(text: &str, ui: Lang) -> Lang {
    dominant_report_lang(text, ui).unwrap_or(ui)
}

/// Locale-aware count for history/items with ICU plural categories.
pub fn format_count(n: usize, lang: Lang) -> String {
    match lang {
        Lang::En => {
            if n == 1 {
                "1 item".to_owned()
            } else {
                format!("{n} items")
            }
        }
        Lang::Fa => format!("{n} مورد"),
        Lang::Ar => match n {
            0 => "لا عناصر".to_owned(),
            1 => "عنصر واحد".to_owned(),
            2 => "عنصران".to_owned(),
            3..=10 => format!("{n} عناصر"),
            11..=99 => format!("{n} عنصرًا"),
            _ => format!("{n} عنصر"),
        },
        Lang::Zh => format!("{n} 项"),
    }
}

fn days_to_civil(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m, d)
}

/// Locale date from Unix epoch seconds. Digits stay Latin/tabular.
pub fn format_date(epoch_secs: u64, lang: Lang) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let (year, month, day) = days_to_civil(days);
    let en_months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let fa_months = [
        "ژانویه",
        "فوریه",
        "مارس",
        "آوریل",
        "مه",
        "ژوئن",
        "ژوئیه",
        "اوت",
        "سپتامبر",
        "اکتبر",
        "نوامبر",
        "دسامبر",
    ];
    let ar_months = [
        "يناير",
        "فبراير",
        "مارس",
        "أبريل",
        "مايو",
        "يونيو",
        "يوليو",
        "أغسطس",
        "سبتمبر",
        "أكتوبر",
        "نوفمبر",
        "ديسمبر",
    ];
    let idx = (month.saturating_sub(1) as usize).min(11);
    match lang {
        Lang::En => format!("{day} {} {year}", en_months[idx]),
        Lang::Fa => format!("{day} {} {year}", fa_months[idx]),
        Lang::Ar => format!("{day} {} {year}", ar_months[idx]),
        Lang::Zh => format!("{year}年{month}月{day}日"),
    }
}

/// Best language for a placeholder string (used for alignment/font).
pub fn placeholder_lang(text: &str) -> Lang {
    match text.chars().find(|c| c.is_alphabetic()).map(|c| c as u32) {
        Some(c) if matches!(c, 0x0600..=0x06FF) => {
            if text.chars().any(|ch| {
                matches!(
                    ch as u32,
                    0x06A9 | 0x06CC | 0x06AF | 0x067E | 0x0686 | 0x0698
                )
            }) {
                Lang::Fa
            } else {
                Lang::Ar
            }
        }
        Some(c) if matches!(c, 0x4E00..=0x9FFF) => Lang::Zh,
        _ => Lang::En,
    }
}

/// Native display name for a TinyASR language code (its own script, per the
/// token spec). Unknown codes fall back to their uppercased code.
pub fn language_native_name(code: &str) -> &'static str {
    let base = code
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match base.as_str() {
        "af" => "Afrikaans",
        "am" => "አማርኛ",
        "ar" => "العربية",
        "as" => "অসমীয়া",
        "az" => "Azərbaycanca",
        "ba" => "Башҡортса",
        "be" => "Беларуская",
        "bg" => "Български",
        "bn" => "বাংলা",
        "bs" => "Bosanski",
        "cs" => "Čeština",
        "da" => "Dansk",
        "de" => "Deutsch",
        "el" => "Ελληνικά",
        "en" => "English",
        "es" => "Español",
        "et" => "Eesti",
        "fa" => "فارسی",
        "fi" => "Suomi",
        "fr" => "Français",
        "gu" => "ગુજરાતી",
        "he" => "עברית",
        "hi" => "हिन्दी",
        "hr" => "Hrvatski",
        "hu" => "Magyar",
        "hy" => "Հայերեն",
        "id" => "Bahasa Indonesia",
        "is" => "Íslenska",
        "it" => "Italiano",
        "ja" => "日本語",
        "ka" => "ქართული",
        "kk" => "Қазақша",
        "km" => "ខ្មែរ",
        "kn" => "ಕನ್ನಡ",
        "ko" => "한국어",
        "ku" => "Kurdî",
        "ky" => "Кыргызча",
        "lo" => "ລາວ",
        "lt" => "Lietuvių",
        "lv" => "Latviešu",
        "mk" => "Македонски",
        "ml" => "മലയാളം",
        "mn" => "Монгол",
        "mr" => "मराठी",
        "ms" => "Bahasa Melayu",
        "my" => "မြန်မာ",
        "nl" => "Nederlands",
        "no" => "Norsk",
        "or" => "ଓଡ଼ିଆ",
        "pa" => "ਪੰਜਾਬੀ",
        "pl" => "Polski",
        "pt" => "Português",
        "ro" => "Română",
        "ru" => "Русский",
        "si" => "සිංහල",
        "sk" => "Slovenčina",
        "sl" => "Slovenščina",
        "sq" => "Shqip",
        "sr" => "Српски",
        "sv" => "Svenska",
        "ta" => "தமிழ்",
        "te" => "తెలుగు",
        "tg" => "Тоҷикӣ",
        "th" => "ไทย",
        "tk" => "Türkmençe",
        "tr" => "Türkçe",
        "tt" => "Татар",
        "uk" => "Українська",
        "ur" => "اردو",
        "uz" => "Oʻzbekcha",
        "vi" => "Tiếng Việt",
        "yue" => "粵語",
        "zh" => "中文",
        _ => "",
    }
}

pub fn language_display(code: &str) -> String {
    let name = language_native_name(code);
    if name.is_empty() {
        code.to_ascii_uppercase()
    } else {
        name.to_owned()
    }
}

pub fn languages_display(codes: &[String]) -> String {
    codes
        .iter()
        .map(|code| language_display(code))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Languages offered as first-class chips in onboarding/Settings; all other
/// manifest languages remain available from the pack table and resolver.
pub const FEATURED_LANGUAGES: &[&str] = &[
    "fa", "en", "ar", "zh", "fr", "de", "es", "ru", "tr", "hi", "ur", "ja", "ko",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_placeholder_sequence_uses_only_the_resolved_system_language() {
        let seq = placeholder_sequence(UiLanguage::Auto);
        let expected = pool(resolve(UiLanguage::Auto)).len();
        assert_eq!(seq.len(), expected);
        let resolved = resolve(UiLanguage::Auto);
        assert!(seq.iter().all(|line| placeholder_lang(line) == resolved));
        assert!(seq.len() <= 10, "never mixes four-language pools");
    }

    #[test]
    fn report_card_language_follows_the_report_not_the_ui() {
        assert_eq!(
            report_card_lang("Open the appearance settings.", Lang::Fa),
            Lang::En
        );
        assert_eq!(
            report_card_lang("تنظیمات ظاهر باز شد و انجام شد.", Lang::En),
            Lang::Fa
        );
        assert_eq!(report_card_lang("تم فتح الإعدادات.", Lang::En), Lang::Ar);
        assert_eq!(report_card_lang("设置已打开。", Lang::En), Lang::Zh);
        assert_eq!(report_card_lang("42 !", Lang::Fa), Lang::Fa);
    }

    #[test]
    fn count_dates_and_glossary_copy_are_localized() {
        assert_eq!(format_count(1, Lang::En), "1 item");
        assert_eq!(format_count(3, Lang::En), "3 items");
        assert_eq!(format_count(2, Lang::Ar), "عنصران");
        assert_eq!(format_count(5, Lang::Ar), "5 عناصر");
        assert_eq!(format_count(3, Lang::Zh), "3 项");
        let date = format_date(1_767_225_600, Lang::En); // 2026-01-01 UTC
        assert!(date.contains("2026") || date.contains("2025"), "{date}");
        assert!(format_date(1_767_225_600, Lang::Zh).contains('年'));
        assert_eq!(copy_capture_text(Lang::En), "Capture text from screen…");
        assert_eq!(copy_capture_text(Lang::Fa), "گرفتن متن از صفحه…");
    }

    #[test]
    fn locked_language_uses_only_its_pool() {
        let fa = placeholder_sequence(UiLanguage::Persian);
        assert_eq!(fa.len(), FA_PROMPTS.len());
        assert!(fa.iter().all(|line| placeholder_lang(line) == Lang::Fa));
        let en = placeholder_sequence(UiLanguage::English);
        assert!(en.iter().all(|line| !line.is_empty()));
        assert_eq!(text_font("سلام", Lang::En), "Vazirmatn");
        assert_eq!(text_font("hello", Lang::En), "Instrument Sans");
        assert_eq!(ui_font(Lang::Fa), "Vazirmatn");
    }

    #[test]
    fn content_direction_uses_first_strong_char_with_ui_fallback() {
        // Rule 1/2/3/4 from TOKENS.md § Direction.
        assert_eq!(content_dir("سلام", Lang::En), TextDirection::Rtl);
        assert_eq!(content_dir("hello", Lang::Fa), TextDirection::Ltr);
        assert_eq!(content_dir("123", Lang::Fa), TextDirection::Rtl);
        assert_eq!(content_dir("123", Lang::En), TextDirection::Ltr);
        assert_eq!(content_dir("", Lang::Fa), TextDirection::Rtl);
        assert_eq!(content_dir("  42 !", Lang::En), TextDirection::Ltr);
        assert_eq!(content_dir("中文", Lang::Fa), TextDirection::Ltr);
        assert_eq!(
            content_dir("English then سلام", Lang::Fa),
            TextDirection::Ltr
        );
        assert_eq!(ui_dir(Lang::Fa), TextDirection::Rtl);
        assert_eq!(ui_dir(Lang::Ar), TextDirection::Rtl);
        assert_eq!(ui_dir(Lang::Zh), TextDirection::Ltr);
    }

    #[test]
    fn line_heights_follow_script() {
        assert_eq!(line_height_for_lang(Lang::En), 22.0);
        assert_eq!(line_height_for_lang(Lang::Fa), 22.0);
        assert_eq!(line_height_for_lang(Lang::Ar), 22.0);
        assert_eq!(line_height_for_lang(Lang::Zh), 24.0);
        assert_eq!(line_height_for_text("hello", Lang::Zh), 22.0);
        assert_eq!(line_height_for_text("سلام", Lang::Zh), 22.0);
        assert_eq!(line_height_for_text("中文", Lang::En), 24.0);
        assert_eq!(line_height_for_text("123", Lang::Zh), 24.0);
        assert_eq!(line_height_for_text("123", Lang::Fa), 22.0);
    }

    #[test]
    fn bidi_isolation_and_clock_copy() {
        assert_eq!(isolate_ltr("0:24"), "\u{2066}0:24\u{2069}");
        let mixed = isolate_latin_runs("از Settings → Voice استفاده کن.");
        assert!(mixed.contains("\u{2066}Settings\u{2069}"));
        assert!(mixed.contains("\u{2066}Voice\u{2069}"));
        assert!(mixed.ends_with("استفاده کن."));
        assert_eq!(bidi_ui_text("Settings", Lang::En), "Settings");
        assert!(bidi_ui_text("Settings", Lang::Fa).contains("\u{2066}Settings\u{2069}"));
        assert_eq!(format_clock(7), "0:07");
        assert_eq!(format_clock(65), "1:05");
        assert_eq!(copy_step_meta(3, 24, Lang::Fa), "گام 3 از 18 · 0:24");
        assert_eq!(copy_step_meta(3, 24, Lang::En), "Step 3 of 18 · 0:24");
        assert_eq!(copy_screen_chip(Lang::Fa, 12), "صفحه · 12");
        assert_eq!(copy_stopped_error(Lang::Zh), "已停止 — 出错");
    }
}
