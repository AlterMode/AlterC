// SPDX-License-Identifier: AGPL-3.0-or-later
//! In-process Reminders creation. EventKit is the primary adapter; a
//! user-invoked AppleScript fallback (arguments passed via argv, never string
//! interpolation) is used only when EventKit cannot save and permission was
//! not denied. Unit tests use the fake `ReminderStore` trait and never touch
//! real Reminders/TCC.

use alterc_core::reminder::ReminderRequest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderAuth {
    NotDetermined,
    Restricted,
    Denied,
    FullAccess,
    WriteOnly,
    Unknown,
}

impl ReminderAuth {
    pub fn raw_value(self) -> i64 {
        match self {
            Self::NotDetermined => 0,
            Self::Restricted => 1,
            Self::Denied => 2,
            Self::FullAccess => 3,
            Self::WriteOnly => 4,
            Self::Unknown => -1,
        }
    }

    pub fn from_raw(value: i64) -> Self {
        match value {
            0 => Self::NotDetermined,
            1 => Self::Restricted,
            2 => Self::Denied,
            3 => Self::FullAccess,
            4 => Self::WriteOnly,
            _ => Self::Unknown,
        }
    }

    pub fn can_write(self) -> bool {
        matches!(self, Self::FullAccess | Self::WriteOnly)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReminderError {
    Denied,
    Restricted,
    RequestFailed(String),
    NoDefaultList,
    SaveFailed(String),
    Other(String),
}

impl ReminderError {
    pub fn user_message(&self) -> String {
        match self {
            Self::Denied => "Reminders access is denied. Enable AlterC in System Settings → Privacy & Security → Reminders, then try again.".to_owned(),
            Self::Restricted => "Reminders access is restricted by this Mac's policy. Check System Settings → Privacy & Security → Reminders.".to_owned(),
            Self::RequestFailed(err) => format!("Could not request Reminders access: {err}"),
            Self::NoDefaultList => "No default Reminders list is available. Create or enable a list in the Reminders app, then retry.".to_owned(),
            Self::SaveFailed(err) => format!("Reminders refused to save the reminder: {err}"),
            Self::Other(err) => format!("Reminders request failed: {err}"),
        }
    }

    pub fn is_permission_error(&self) -> bool {
        matches!(self, Self::Denied | Self::Restricted)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedReminder {
    pub identifier: String,
    pub title: String,
    pub due_in_minutes: u64,
}

pub trait ReminderStore {
    fn authorization_status(&mut self) -> ReminderAuth;
    fn request_access(&mut self) -> Result<ReminderAuth, String>;
    fn create(&mut self, request: &ReminderRequest) -> Result<CreatedReminder, ReminderError>;
}

/// Validate permission once (requesting only from NotDetermined) and create
/// through the injected store. Never loops or clicks GUI.
pub fn execute_reminder_request(
    request: &ReminderRequest,
    store: &mut dyn ReminderStore,
) -> Result<CreatedReminder, ReminderError> {
    let status = store.authorization_status();
    let status = match status {
        ReminderAuth::NotDetermined => store
            .request_access()
            .map_err(ReminderError::RequestFailed)?,
        other => other,
    };
    match status {
        ReminderAuth::FullAccess | ReminderAuth::WriteOnly => store.create(request),
        ReminderAuth::Denied => Err(ReminderError::Denied),
        ReminderAuth::Restricted => Err(ReminderError::Restricted),
        ReminderAuth::NotDetermined => Err(ReminderError::RequestFailed(
            "permission prompt did not finish".to_owned(),
        )),
        ReminderAuth::Unknown => Err(ReminderError::Other(
            "EventKit authorization status is unavailable".to_owned(),
        )),
    }
}

pub fn authorization_raw() -> i64 {
    #[cfg(target_os = "macos")]
    {
        eventkit::authorization_status().raw_value()
    }
    #[cfg(not(target_os = "macos"))]
    {
        ReminderAuth::Unknown.raw_value()
    }
}

/// EventKit + optional AppleScript fallback backend.
pub struct MacReminderStore;

impl Default for MacReminderStore {
    fn default() -> Self {
        Self
    }
}

impl ReminderStore for MacReminderStore {
    fn authorization_status(&mut self) -> ReminderAuth {
        #[cfg(target_os = "macos")]
        {
            eventkit::authorization_status()
        }
        #[cfg(not(target_os = "macos"))]
        {
            ReminderAuth::Unknown
        }
    }

    fn request_access(&mut self) -> Result<ReminderAuth, String> {
        #[cfg(target_os = "macos")]
        {
            eventkit::request_access()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(ReminderAuth::Unknown)
        }
    }

    fn create(&mut self, request: &ReminderRequest) -> Result<CreatedReminder, ReminderError> {
        #[cfg(target_os = "macos")]
        {
            match eventkit::create(request) {
                Ok(created) => Ok(created),
                Err(ReminderError::Denied) | Err(ReminderError::Restricted) => {
                    // Permission denial is terminal; do not loop through a
                    // second automation prompt or any GUI clicks.
                    Err(ReminderError::Denied)
                }
                Err(eventkit_err) => {
                    // Fallback uses argv so user title cannot inject script.
                    match applescript::create(request) {
                        Ok(created) => Ok(created),
                        Err(fallback_err) => Err(ReminderError::SaveFailed(format!(
                            "EventKit: {eventkit_err:?}; AppleScript fallback: {fallback_err}"
                        ))),
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = request;
            Err(ReminderError::Other(
                "Reminders is only available on macOS".to_owned(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
mod eventkit {
    use super::{CreatedReminder, ReminderAuth, ReminderError};
    use alterc_core::reminder::ReminderRequest;
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_event_kit::{EKAuthorizationStatus, EKEntityType, EKEventStore, EKReminder};
    use objc2_foundation::{NSCalendar, NSCalendarUnit, NSDate, NSError, NSString, NSTimeZone};

    pub fn authorization_status() -> ReminderAuth {
        // SAFETY: framework class method for a fixed enum value.
        let status =
            unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Reminder) };
        if status == EKAuthorizationStatus::NotDetermined {
            ReminderAuth::NotDetermined
        } else if status == EKAuthorizationStatus::Restricted {
            ReminderAuth::Restricted
        } else if status == EKAuthorizationStatus::Denied {
            ReminderAuth::Denied
        } else if status == EKAuthorizationStatus::FullAccess {
            ReminderAuth::FullAccess
        } else if status == EKAuthorizationStatus::WriteOnly {
            ReminderAuth::WriteOnly
        } else {
            ReminderAuth::Unknown
        }
    }

    pub fn request_access() -> Result<ReminderAuth, String> {
        // SAFETY: called off the main thread by spawn_blocking; EventKit
        // copies the completion block; wait bounded by 60s.
        unsafe {
            let store = EKEventStore::new();
            let (tx, rx) = std::sync::mpsc::channel::<bool>();
            let tx = std::sync::Mutex::new(Some(tx));
            let callback: RcBlock<dyn Fn(Bool, *mut NSError)> =
                RcBlock::new(move |granted: Bool, _error: *mut NSError| {
                    if let Ok(mut guard) = tx.lock()
                        && let Some(tx) = guard.take()
                    {
                        let _ = tx.send(granted.as_bool());
                    }
                });
            let ptr = RcBlock::as_ptr(&callback);
            store.requestFullAccessToRemindersWithCompletion(ptr);
            match rx.recv_timeout(std::time::Duration::from_secs(60)) {
                Ok(_) => Ok(authorization_status()),
                Err(_) => Err("Timed out waiting for Reminders permission prompt.".to_owned()),
            }
        }
    }

    pub fn create(request: &ReminderRequest) -> Result<CreatedReminder, ReminderError> {
        let status = authorization_status();
        if !status.can_write() {
            return Err(match status {
                ReminderAuth::Denied => ReminderError::Denied,
                ReminderAuth::Restricted => ReminderError::Restricted,
                _ => ReminderError::Other(
                    "Reminders permission is not determined or writable".to_owned(),
                ),
            });
        }
        // SAFETY: all calls run in this app process; values are retained by
        // the automatic reference counting wrappers until this scope ends.
        unsafe {
            let store = EKEventStore::new();
            let Some(calendar) = store.defaultCalendarForNewReminders() else {
                return Err(ReminderError::NoDefaultList);
            };
            let reminder = EKReminder::reminderWithEventStore(&store);
            reminder.setTitle(Some(&NSString::from_str(&request.title)));
            reminder.setCalendar(Some(&calendar));

            let calendar_obj = NSCalendar::currentCalendar();
            let due =
                NSDate::date().dateByAddingTimeInterval((request.due_in_minutes as f64) * 60.0);
            let units = NSCalendarUnit::Year
                | NSCalendarUnit::Month
                | NSCalendarUnit::Day
                | NSCalendarUnit::Hour
                | NSCalendarUnit::Minute
                | NSCalendarUnit::Second
                | NSCalendarUnit::Calendar
                | NSCalendarUnit::TimeZone;
            let components = calendar_obj.components_fromDate(units, &due);
            components.setCalendar(Some(&calendar_obj));
            components.setTimeZone(Some(&NSTimeZone::localTimeZone()));
            reminder.setDueDateComponents(Some(&components));

            match store.saveReminder_commit_error(&reminder, true) {
                Ok(()) => {
                    let id = reminder.calendarItemIdentifier().to_string();
                    Ok(CreatedReminder {
                        identifier: id,
                        title: request.title.clone(),
                        due_in_minutes: request.due_in_minutes,
                    })
                }
                Err(error) => Err(ReminderError::SaveFailed(
                    error.localizedDescription().to_string(),
                )),
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod applescript {
    use super::CreatedReminder;
    use alterc_core::reminder::ReminderRequest;
    use std::process::Command;

    const SCRIPT: &str = r#"
on run argv
  set reminderTitle to item 1 of argv
  set dueMinutes to (item 2 of argv) as integer
  set dueDate to (current date) + (dueMinutes * minutes)
  tell application "Reminders"
    make new reminder with properties {name:reminderTitle, due date:dueDate}
  end tell
  return "created"
end run
"#;

    /// Arguments are passed through argv, never interpolated into the script.
    pub fn create(request: &ReminderRequest) -> Result<CreatedReminder, String> {
        let output = Command::new("/usr/bin/osascript")
            .args([
                "-e",
                SCRIPT,
                &request.title,
                &request.due_in_minutes.to_string(),
            ])
            .output()
            .map_err(|err| format!("could not run osascript: {err}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if detail.is_empty() {
                format!("osascript exited with {}", output.status)
            } else {
                detail
            });
        }
        Ok(CreatedReminder {
            identifier: "applescript".to_owned(),
            title: request.title.clone(),
            due_in_minutes: request.due_in_minutes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeStore {
        status: ReminderAuth,
        requested: bool,
        requests: Vec<ReminderRequest>,
    }

    impl ReminderStore for FakeStore {
        fn authorization_status(&mut self) -> ReminderAuth {
            self.status
        }
        fn request_access(&mut self) -> Result<ReminderAuth, String> {
            self.requested = true;
            self.status = ReminderAuth::FullAccess;
            Ok(self.status)
        }
        fn create(&mut self, request: &ReminderRequest) -> Result<CreatedReminder, ReminderError> {
            self.requests.push(request.clone());
            Ok(CreatedReminder {
                identifier: "fake-1".to_owned(),
                title: request.title.clone(),
                due_in_minutes: request.due_in_minutes,
            })
        }
    }

    fn req() -> ReminderRequest {
        ReminderRequest {
            title: "call Ali".to_owned(),
            due_in_minutes: 15,
        }
    }

    #[test]
    fn not_determined_requests_once_then_creates() {
        let mut store = FakeStore {
            status: ReminderAuth::NotDetermined,
            requested: false,
            requests: Vec::new(),
        };
        let created = execute_reminder_request(&req(), &mut store).unwrap();
        assert!(store.requested);
        assert_eq!(created.identifier, "fake-1");
        assert_eq!(store.requests, vec![req()]);
    }

    #[test]
    fn denied_and_restricted_return_actionable_permission_errors_without_create() {
        for (status, expected) in [
            (ReminderAuth::Denied, ReminderError::Denied),
            (ReminderAuth::Restricted, ReminderError::Restricted),
        ] {
            let mut store = FakeStore {
                status,
                requested: false,
                requests: Vec::new(),
            };
            let err = execute_reminder_request(&req(), &mut store).unwrap_err();
            assert_eq!(err, expected);
            assert!(!store.requested);
            assert!(store.requests.is_empty());
            assert!(err.is_permission_error());
            assert!(err.user_message().contains("Reminders"));
        }
    }

    #[test]
    fn write_only_or_full_access_creates_without_prompt() {
        for status in [ReminderAuth::FullAccess, ReminderAuth::WriteOnly] {
            let mut store = FakeStore {
                status,
                requested: false,
                requests: Vec::new(),
            };
            let created = execute_reminder_request(&req(), &mut store).unwrap();
            assert_eq!(created.due_in_minutes, 15);
            assert!(!store.requested);
            assert_eq!(store.requests.len(), 1);
        }
    }

    #[test]
    fn auth_raw_roundtrips_and_unknown_does_not_write() {
        for (value, auth) in [
            (0, ReminderAuth::NotDetermined),
            (1, ReminderAuth::Restricted),
            (2, ReminderAuth::Denied),
            (3, ReminderAuth::FullAccess),
            (4, ReminderAuth::WriteOnly),
            (-1, ReminderAuth::Unknown),
        ] {
            assert_eq!(ReminderAuth::from_raw(value), auth);
            assert_eq!(auth.raw_value(), value);
        }
        assert!(!ReminderAuth::Unknown.can_write());
        assert!(!ReminderAuth::NotDetermined.can_write());
        assert!(ReminderAuth::WriteOnly.can_write());
    }
}
