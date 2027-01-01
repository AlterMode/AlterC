// SPDX-License-Identifier: AGPL-3.0-or-later
//! Local Reminders intent parser. The actual creation is an in-process
//! EventKit adapter in the desktop app; this module only parses explicit
//! create-reminder requests so the planner is never called for them.

use serde::{Deserialize, Serialize};

use crate::slot::{normalize_text, parse_number};

pub const DEFAULT_REMINDER_MINUTES: u64 = 15;
pub const MAX_REMINDER_MINUTES: u64 = 60 * 24 * 30;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderRequest {
    pub title: String,
    /// Relative due time from "now" in minutes (local timezone).
    pub due_in_minutes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReminderParse {
    NotReminder,
    Ready(ReminderRequest),
    Clarify(String),
}

fn is_reminder_word(text: &str) -> bool {
    text.contains("reminder")
        || text.contains("remind me")
        || text.contains("ریمایندر")
        || text.contains("ریمایند")
        || text.contains("یادآور")
        || text.contains("یاداوری")
        || text.contains("تذكير")
        || text.contains("ذكرني")
        || text.contains("提醒")
}

fn is_create_word(text: &str) -> bool {
    [
        "create",
        "make",
        "add",
        "set",
        "new",
        "remind me",
        "ایجاد",
        "بساز",
        "درست کن",
        "ثبت",
        "اضافه",
        "تنظیم",
        "بگذار",
        "بذار",
        "بزار",
        "یادآوری کن",
        "یاداور کن",
        "أنشئ",
        "انشئ",
        "أضف",
        "اضف",
        "أضف",
        "اضف",
        "ذكرني",
        "创建",
        "新建",
        "添加",
        "设定",
        "设个",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn is_open_existing(text: &str) -> bool {
    text.contains("open reminders")
        || text.contains("show reminders")
        || text.contains("reminders app")
        || text.contains("باز کن") && text.contains("reminders")
        || text.contains("باز کردن") && text.contains("reminders")
        || text.contains("رفتن به برنامه") && text.contains("reminders")
}

fn is_ambiguous_time(text: &str) -> bool {
    [
        "tomorrow",
        "next week",
        "next month",
        "tonight",
        "فردا",
        "هفته بعد",
        "هفته دیگر",
        "ماه بعد",
        "امشب",
        "غدا",
        "غدًا",
        "بكرة",
        "明天",
        "下周",
        "下个月",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn parse_relative_minutes(text: &str) -> Result<Option<u64>, String> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let cleaned = token.trim_matches(|c: char| {
            !c.is_ascii_digit() && !('۰'..='۹').contains(&c) && !('٠'..='٩').contains(&c)
        });
        let Some(number) = parse_number(cleaned) else {
            continue;
        };
        let next = tokens.get(index + 1).copied().unwrap_or("");
        let prev = if index > 0 { tokens[index - 1] } else { "" };
        let hour = next.starts_with("hour")
            || next.starts_with("ساعت")
            || next.starts_with("ساع")
            || next.starts_with("ساعة")
            || next.starts_with("小时")
            || next.starts_with("ساعات")
            || prev == "ساعت"
            || prev == "ساعات";
        let minute = next.starts_with("min")
            || next.starts_with("دقیقه")
            || next.starts_with("دقيقه")
            || next.starts_with("دقيقة")
            || next.starts_with("دقائق")
            || next.starts_with("分钟")
            || prev == "دقیقه"
            || prev == "دقيقه";
        if hour {
            let minutes = number.saturating_mul(60);
            return validate_minutes(minutes);
        }
        if minute {
            return validate_minutes(number);
        }
        // Numeric "in N" / "بعد از N" without unit defaults to minutes only
        // when an explicit timing connector is nearby; "ساعت 5" is ambiguous.
        if (prev == "in" || prev == "بعد" || next == "دقیقه") && !text.contains("ساعت")
        {
            return validate_minutes(number);
        }
        if text.contains("ساعت ") && (prev == "ساعت" || next == "ساعت") {
            return Err("The requested reminder time is ambiguous (clock time vs relative duration). Say how many minutes or hours from now.".to_owned());
        }
    }
    Ok(None)
}

fn validate_minutes(minutes: u64) -> Result<Option<u64>, String> {
    if minutes == 0 {
        return Err("Reminder time must be greater than zero.".to_owned());
    }
    if minutes > MAX_REMINDER_MINUTES {
        return Err("Reminder time is too far in the future (max 30 days).".to_owned());
    }
    Ok(Some(minutes))
}

fn extract_title(raw: &str, normalized: &str) -> Option<String> {
    // Prefer explicit "to ..." after the time phrase for English.
    for marker in [" to ", " titled ", " with title ", " about "] {
        if let Some(pos) = normalized.rfind(marker) {
            let title = normalized[pos + marker.len()..].trim();
            if !title.is_empty() {
                return Some(title.to_owned());
            }
        }
    }
    for marker in [
        "با عنوان ",
        "به عنوان ",
        "که ",
        "برای اینکه ",
        "برای این که ",
        "عنوان:",
    ] {
        if let Some(pos) = normalized.find(marker) {
            let title = normalized[pos + marker.len()..].trim();
            if !title.is_empty() && !title.contains("ایجاد کن") {
                return Some(title.to_owned());
            }
        }
    }
    // Colon-prefixed title: "Reminder: buy milk" / "یادآور: ...".
    if let Some(pos) = raw.find(':') {
        let title = raw[pos + 1..].trim().trim_matches('"');
        if !title.is_empty() {
            return Some(title.chars().take(180).collect());
        }
    }
    None
}

/// Parse an explicit relative reminder create request. Ambiguous absolute
/// times or unsupported instructions return `Clarify`, never a guessed date.
pub fn parse_reminder_request(input: &str) -> ReminderParse {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return ReminderParse::NotReminder;
    }
    let normalized = normalize_text(trimmed);
    if !is_reminder_word(&normalized) {
        return ReminderParse::NotReminder;
    }
    if is_open_existing(&normalized) {
        return ReminderParse::NotReminder;
    }
    if !is_create_word(&normalized) && !trimmed.contains(':') {
        return ReminderParse::NotReminder;
    }
    if is_ambiguous_time(&normalized)
        && parse_relative_minutes(&normalized).ok().flatten().is_none()
    {
        return ReminderParse::Clarify(
            "I need a relative time from now, such as “in 15 minutes” or “برای ۱۵ دقیقه”. Absolute dates like tomorrow are not parsed locally yet.".to_owned(),
        );
    }
    let minutes = match parse_relative_minutes(&normalized) {
        Ok(Some(minutes)) => minutes,
        Ok(None) => DEFAULT_REMINDER_MINUTES,
        Err(err) => return ReminderParse::Clarify(err),
    };
    let title = extract_title(trimmed, &normalized).unwrap_or_else(|| "Reminder".to_owned());
    if title.chars().count() > 180 {
        return ReminderParse::Clarify(
            "Reminder title is too long. Keep it under 180 characters.".to_owned(),
        );
    }
    ReminderParse::Ready(ReminderRequest {
        title,
        due_in_minutes: minutes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_persian_reminder_for_15_minutes() {
        let parsed = parse_reminder_request("یه ریمایندر برای ۱۵ دقیقه برام ایجاد کن");
        assert_eq!(
            parsed,
            ReminderParse::Ready(ReminderRequest {
                title: "Reminder".to_owned(),
                due_in_minutes: 15,
            })
        );
    }

    #[test]
    fn parses_english_reminder_with_title_and_hours() {
        let parsed = parse_reminder_request("Remind me in 30 minutes to call Ali");
        assert_eq!(
            parsed,
            ReminderParse::Ready(ReminderRequest {
                title: "call ali".to_owned(),
                due_in_minutes: 30,
            })
        );
        let parsed = parse_reminder_request("Create a reminder for 2 hours to water plants");
        match parsed {
            ReminderParse::Ready(req) => {
                assert_eq!(req.due_in_minutes, 120);
                assert!(req.title.contains("water plants"));
            }
            other => panic!("expected reminder, got {other:?}"),
        }
    }

    #[test]
    fn defaults_to_15_minutes_and_extracts_titles() {
        assert_eq!(
            parse_reminder_request("add a reminder for buy milk"),
            ReminderParse::Ready(ReminderRequest {
                title: "Reminder".to_owned(),
                due_in_minutes: 15,
            })
        );
        match parse_reminder_request("یادآور: زنگ زدن به علی") {
            ReminderParse::Ready(req) => {
                assert_eq!(req.title, "زنگ زدن به علی");
                assert_eq!(req.due_in_minutes, 15);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn does_not_steal_open_reminders_or_unrelated_prompts() {
        assert_eq!(
            parse_reminder_request("open Reminders"),
            ReminderParse::NotReminder
        );
        assert_eq!(
            parse_reminder_request("show reminders app"),
            ReminderParse::NotReminder
        );
        assert_eq!(
            parse_reminder_request("set volume to 30"),
            ReminderParse::NotReminder
        );
        assert_eq!(
            parse_reminder_request("remind me tomorrow to call Ali"),
            ReminderParse::Clarify(
                "I need a relative time from now, such as “in 15 minutes” or “برای ۱۵ دقیقه”. Absolute dates like tomorrow are not parsed locally yet.".to_owned()
            )
        );
    }
}
