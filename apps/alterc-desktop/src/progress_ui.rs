// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shared 4 px capsule progress bar for TinyASR downloads (onboarding and
//! Settings → Voice). Shows real bytes and percent; indeterminate only while
//! content-length is unknown. No gradients and no extra animation, so Reduce
//! Motion needs no special path.

use freya::prelude::*;

use crate::i18n::{Lang, text_font, tr, ui_font};
use crate::palette::{Palette, alpha};
use crate::voice_models::{InstallProgress, TinyAsrPhase};

/// Format bytes as decimal MB with one decimal (matches "12.4 / 42.3 MB").
pub fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000.0)
}

pub fn percent_of(progress: &InstallProgress) -> Option<u8> {
    progress.percent.or_else(|| {
        progress
            .total
            .filter(|total| *total > 0)
            .map(|total| ((progress.done.min(total) * 100) / total).min(100) as u8)
    })
}

/// Human-readable phase + detail for a download. Internal archive/pack file
/// names (`en-fa.tzf.gz`, engine ids) are deliberately not shown here; the
/// Technical pack list stays in Settings → Voice.
pub fn progress_copy(progress: &InstallProgress, lang: Lang) -> (String, String) {
    let phase = match progress.phase {
        TinyAsrPhase::Idle => String::new(),
        TinyAsrPhase::Downloading => tr(
            lang,
            "Downloading voice models…",
            "در حال دانلود مدل‌های صوتی…",
            "جارٍ تنزيل نماذج الصوت…",
            "正在下载语音模型…",
        )
        .to_owned(),
        TinyAsrPhase::Verifying => tr(
            lang,
            "Verifying download…",
            "در حال بررسی دانلود…",
            "جارٍ التحقق من التنزيل…",
            "正在校验下载内容…",
        )
        .to_owned(),
        TinyAsrPhase::Installed => {
            tr(lang, "Installed ✓", "نصب شد ✓", "تم التثبيت ✓", "已安装 ✓").to_owned()
        }
        TinyAsrPhase::Failed => progress.error.clone().unwrap_or_else(|| {
            tr(
                lang,
                "Download failed",
                "دانلود ناموفق بود",
                "فشل التنزيل",
                "下载失败",
            )
            .to_owned()
        }),
        TinyAsrPhase::Cancelled => tr(
            lang,
            "Download cancelled",
            "دانلود لغو شد",
            "أُلغي التنزيل",
            "下载已取消",
        )
        .to_owned(),
    };
    let detail = match progress.phase {
        TinyAsrPhase::Downloading => match progress.total {
            Some(total) => {
                let bytes = format!("{} / {} MB", mb(progress.done.min(total)), mb(total));
                match percent_of(progress) {
                    Some(percent) => format!("{bytes} · {percent}%"),
                    None => bytes,
                }
            }
            None if progress.done == 0 => String::new(),
            None => format!("{} MB", mb(progress.done)),
        },
        _ => String::new(),
    };
    (phase, detail)
}

pub fn progress_layout(
    phase_text: String,
    detail_text: String,
    fraction: f32,
    is_error: bool,
    p: Palette,
    lang: Lang,
    rtl: bool,
) -> Rect {
    let align = if rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let fraction = fraction.clamp(0.0, 1.0);
    let mut track = rect()
        .width(Size::fill())
        .height(Size::px(4.))
        .corner_radius(CornerRadius::new_all(2.))
        .background(p.border)
        .overflow(Overflow::Clip)
        .horizontal();
    if fraction >= 1.0 {
        track = track.child(
            rect()
                .width(Size::fill())
                .height(Size::px(4.))
                .corner_radius(CornerRadius::new_all(2.))
                .background(p.signal),
        );
    } else if fraction > 0.0 {
        let fill = rect()
            .width(Size::flex(fraction))
            .height(Size::px(4.))
            .background(p.signal);
        let rest = rect()
            .width(Size::flex(1.0 - fraction))
            .height(Size::px(4.));
        if rtl {
            track = track.child(rest).child(fill);
        } else {
            track = track.child(fill).child(rest);
        }
    }

    let mut view = rect()
        .width(Size::fill())
        .spacing(7.)
        .child(
            label()
                .text(phase_text)
                .font_family(ui_font(lang))
                .font_size(12.5)
                .line_height(19.0 / 12.5)
                .font_weight(FontWeight::MEDIUM)
                .color(if is_error { p.signal } else { p.text })
                .text_align(align)
                .max_lines(3)
                .width(Size::fill()),
        )
        .child(track);
    if !detail_text.is_empty() {
        view = view.child(
            label()
                .text(detail_text)
                .font_family("Menlo")
                .font_size(10.5)
                .line_height(16.0 / 10.5)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
        );
    }
    view
}

/// Generic compact progress/message panel used by the optional router install.
pub fn progress_message(
    phase_text: &str,
    detail_text: &str,
    fraction: f32,
    is_error: bool,
    p: Palette,
    lang: Lang,
    rtl: bool,
) -> Rect {
    progress_layout(
        phase_text.to_owned(),
        detail_text.to_owned(),
        fraction,
        is_error,
        p,
        lang,
        rtl,
    )
}

pub fn progress_view(
    progress: &InstallProgress,
    p: Palette,
    lang: Lang,
    _width: f32,
    rtl: bool,
) -> Rect {
    let (phase_text, detail_text) = progress_copy(progress, lang);
    let fraction = if progress.phase == TinyAsrPhase::Verifying {
        1.0
    } else {
        match progress.total {
            Some(total) if total > 0 => {
                (progress.done.min(total) as f32 / total as f32).clamp(0.0, 1.0)
            }
            Some(_) => 1.0,
            // Indeterminate until content-length arrives: a static 35% bar.
            None => 0.35,
        }
    };
    progress_layout(
        phase_text,
        detail_text,
        fraction,
        progress.phase == TinyAsrPhase::Failed,
        p,
        lang,
        rtl,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mb_format_is_decimal_one_decimal() {
        assert_eq!(mb(12_400_000), "12.4");
        assert_eq!(mb(42_300_000), "42.3");
        assert_eq!(mb(6_529_683), "6.5");
    }

    #[test]
    fn percent_uses_real_bytes_and_none_until_total_arrives() {
        let progress = InstallProgress {
            phase: TinyAsrPhase::Downloading,
            label: "fa.tzf.gz".to_owned(),
            done: 10_000_000,
            total: None,
            percent: None,
            error: None,
        };
        assert_eq!(percent_of(&progress), None);
        let progress = InstallProgress {
            total: Some(40_000_000),
            percent: None,
            ..progress
        };
        assert_eq!(percent_of(&progress), Some(25));
    }

    #[test]
    fn download_copy_hides_internal_archive_names_and_keeps_real_bytes() {
        let progress = InstallProgress {
            phase: TinyAsrPhase::Downloading,
            label: "en-fa.tzf.gz".to_owned(),
            done: 6_500_000,
            total: Some(36_600_000),
            percent: Some(17),
            error: None,
        };
        for lang in [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh] {
            let (phase, detail) = progress_copy(&progress, lang);
            assert!(!phase.contains("tzf"), "{phase}");
            assert!(!phase.contains("TinyASR"), "{phase}");
            assert!(!detail.contains("tzf"), "{detail}");
            assert!(!detail.contains("TinyASR"), "{detail}");
        }
        let (phase, detail) = progress_copy(&progress, Lang::En);
        assert_eq!(phase, "Downloading voice models…");
        assert_eq!(detail, "6.5 / 36.6 MB · 17%");
        let pending = InstallProgress {
            phase: TinyAsrPhase::Downloading,
            label: "en-fa.tzf.gz".to_owned(),
            done: 10_000_000,
            total: None,
            percent: None,
            error: None,
        };
        assert_eq!(progress_copy(&pending, Lang::En).1, "10.0 MB");
    }
}
