//! Interface language, typography selection, and the rotating composer prompts.

use std::process::Command;
use std::sync::OnceLock;

use alterc_core::UiLanguage;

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

/// Prompts shown inside the empty composer. Locked languages show only their
/// own pool; `Auto` interleaves all four languages one at a time.
pub fn placeholder_sequence(ui: UiLanguage) -> Vec<&'static str> {
    match ui {
        UiLanguage::Auto => {
            let pools = [
                pool(Lang::Fa),
                pool(Lang::En),
                pool(Lang::Ar),
                pool(Lang::Zh),
            ];
            let count = pools.iter().map(|p| p.len()).max().unwrap_or(0);
            let mut out = Vec::with_capacity(count * 4);
            for i in 0..count {
                for p in &pools {
                    if let Some(line) = p.get(i) {
                        out.push(*line);
                    }
                }
            }
            out
        }
        other => pool(resolve(other)).to_vec(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_placeholder_sequence_interleaves_all_languages() {
        let seq = placeholder_sequence(UiLanguage::Auto);
        assert_eq!(seq.len(), 40);
        assert_eq!(placeholder_lang(seq[0]), Lang::Fa);
        assert_eq!(placeholder_lang(seq[1]), Lang::En);
        assert_eq!(placeholder_lang(seq[2]), Lang::Ar);
        assert_eq!(placeholder_lang(seq[3]), Lang::Zh);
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
}
