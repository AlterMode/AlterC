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

pub fn progress_view(
    progress: &InstallProgress,
    p: Palette,
    lang: Lang,
    width: f32,
    rtl: bool,
) -> Rect {
    let align = if rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let phase_text = match progress.phase {
        TinyAsrPhase::Idle => String::new(),
        TinyAsrPhase::Downloading => {
            let bytes = match progress.total {
                Some(total) => format!("{} / {} MB", mb(progress.done.min(total)), mb(total)),
                None => format!("{} MB", mb(progress.done)),
            };
            let percent = percent_of(progress)
                .map(|value| format!(" · {value}%"))
                .unwrap_or_default();
            format!("{} · {bytes}{percent}", progress.label)
        }
        TinyAsrPhase::Verifying => format!(
            "{} · {}",
            tr(
                lang,
                "Verifying…",
                "در حال بررسی…",
                "جارٍ التحقق…",
                "正在校验…"
            ),
            progress.label
        ),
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
    let fill_w = (width * fraction).max(if fraction > 0.0 { 4.0 } else { 0.0 });
    let fill_color = if progress.phase == TinyAsrPhase::Failed {
        p.signal
    } else {
        p.signal
    };
    let track = rect()
        .width(Size::px(width))
        .height(Size::px(4.))
        .corner_radius(CornerRadius::new_all(2.))
        .background(p.border)
        .overflow(Overflow::Clip)
        .horizontal()
        .main_align(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
        .child(
            rect()
                .width(Size::px(fill_w))
                .height(Size::px(4.))
                .corner_radius(CornerRadius::new_all(2.))
                .background(alpha(fill_color, 255)),
        );

    rect()
        .width(Size::px(width))
        .spacing(6.)
        .child(
            label()
                .text(phase_text)
                .font_family(text_font(&progress.label, lang))
                .font_size(12.)
                .line_height(18.0 / 12.0)
                .color(if progress.phase == TinyAsrPhase::Failed {
                    p.signal
                } else {
                    p.text
                })
                .text_align(align)
                .width(Size::fill()),
        )
        .child(track)
        .child(
            label()
                .text(format!(
                    "{} · {}",
                    tr(lang, "TinyASR", "TinyASR", "TinyASR", "TinyASR"),
                    progress
                        .total
                        .map(|total| format!("{} MB", mb(total)))
                        .unwrap_or_else(|| {
                            tr(
                                lang,
                                "size pending",
                                "در انتظار حجم",
                                "بانتظار الحجم",
                                "等待大小",
                            )
                            .to_owned()
                        })
                ))
                .font_family(ui_font(lang))
                .font_size(11.)
                .line_height(16.0 / 11.0)
                .color(p.muted)
                .text_align(align)
                .width(Size::fill()),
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
}
