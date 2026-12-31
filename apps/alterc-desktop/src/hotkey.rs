// SPDX-License-Identifier: AGPL-3.0-or-later
//! Global shortcut registration (Carbon `RegisterEventHotKey`) and keyboard
//! capture helpers used by onboarding and Settings → General.
//!
//! Only keycode + modifier bits are stored. Capture uses `KeyboardEventData`
//! physical `code`, so C stays keycode 8 under Persian/Arabic layouts.

use std::os::raw::c_void;
use std::sync::{Mutex, OnceLock};

use alterc_core::{
    AppConfig, HotkeyConfig, InputEnvelope, InputSource, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT,
};
use freya::prelude::KeyboardEventData;
use keyboard_types::{Code, Modifiers};
use tokio::sync::{Notify, watch};

use crate::i18n::Lang;

/// Map a physical `keyboard_types::Code` to a macOS virtual keycode. Returns
/// None for modifier-only/unknown keys.
pub fn code_to_keycode(code: Code) -> Option<u32> {
    Some(match code {
        Code::KeyA => 0,
        Code::KeyS => 1,
        Code::KeyD => 2,
        Code::KeyF => 3,
        Code::KeyH => 4,
        Code::KeyG => 5,
        Code::KeyZ => 6,
        Code::KeyX => 7,
        Code::KeyC => 8,
        Code::KeyV => 9,
        Code::KeyB => 11,
        Code::KeyQ => 12,
        Code::KeyW => 13,
        Code::KeyE => 14,
        Code::KeyR => 15,
        Code::KeyY => 16,
        Code::KeyT => 17,
        Code::Digit1 => 18,
        Code::Digit2 => 19,
        Code::Digit3 => 20,
        Code::Digit4 => 21,
        Code::Digit6 => 22,
        Code::Digit5 => 23,
        Code::Equal => 24,
        Code::Digit9 => 25,
        Code::Digit7 => 26,
        Code::Minus => 27,
        Code::Digit8 => 28,
        Code::Digit0 => 29,
        Code::BracketRight => 30,
        Code::KeyO => 31,
        Code::KeyU => 32,
        Code::BracketLeft => 33,
        Code::KeyI => 34,
        Code::KeyP => 35,
        Code::Enter => 36,
        Code::KeyL => 37,
        Code::KeyJ => 38,
        Code::Quote => 39,
        Code::KeyK => 40,
        Code::Semicolon => 41,
        Code::Backslash => 42,
        Code::Comma => 43,
        Code::Slash => 44,
        Code::KeyN => 45,
        Code::KeyM => 46,
        Code::Period => 47,
        Code::Tab => 48,
        Code::Space => 49,
        Code::Backquote => 50,
        Code::Backspace => 51,
        Code::Escape => 53,
        Code::F1 => 122,
        Code::F2 => 120,
        Code::F3 => 99,
        Code::F4 => 118,
        Code::F5 => 96,
        Code::F6 => 97,
        Code::F7 => 98,
        Code::F8 => 100,
        Code::F9 => 101,
        Code::F10 => 109,
        Code::F11 => 103,
        Code::F12 => 111,
        Code::F13 => 105,
        Code::F14 => 107,
        Code::F15 => 113,
        Code::F16 => 106,
        Code::F17 => 64,
        Code::F18 => 79,
        Code::F19 => 80,
        Code::F20 => 90,
        Code::ArrowLeft => 123,
        Code::ArrowRight => 124,
        Code::ArrowDown => 125,
        Code::ArrowUp => 126,
        Code::Home => 115,
        Code::PageUp => 116,
        Code::Delete => 117,
        Code::End => 119,
        Code::PageDown => 121,
        _ => return None,
    })
}

pub fn modifiers_from(modifiers: Modifiers) -> u8 {
    let mut bits = 0u8;
    if modifiers.contains(Modifiers::META) || modifiers.contains(Modifiers::SUPER) {
        bits |= MOD_CMD;
    }
    if modifiers.contains(Modifiers::CONTROL) {
        bits |= MOD_CTRL;
    }
    if modifiers.contains(Modifiers::ALT) {
        bits |= MOD_ALT;
    }
    if modifiers.contains(Modifiers::SHIFT) {
        bits |= MOD_SHIFT;
    }
    bits
}

/// Convert a key event into a candidate shortcut. Returns None for a bare key
/// with no modifiers or for a modifier-only press. Reserved macOS combos are
/// returned too; callers check `is_reserved()` and reject/warn.
pub fn from_key_event(event: &KeyboardEventData) -> Option<HotkeyConfig> {
    let keycode = code_to_keycode(event.code)?;
    let modifiers = modifiers_from(event.modifiers);
    if modifiers == 0 {
        return None;
    }
    Some(HotkeyConfig {
        enabled: true,
        keycode,
        modifiers,
    })
}

/// Individual modifier/key caps in reading order (LTR even in RTL UIs).
pub fn keycap_parts(config: &HotkeyConfig) -> Vec<String> {
    if !config.is_set() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    if config.modifiers & MOD_CTRL != 0 {
        parts.push("⌃".to_owned());
    }
    if config.modifiers & MOD_ALT != 0 {
        parts.push("⌥".to_owned());
    }
    if config.modifiers & MOD_SHIFT != 0 {
        parts.push("⇧".to_owned());
    }
    if config.modifiers & MOD_CMD != 0 {
        parts.push("⌘".to_owned());
    }
    parts.push(alterc_core::key_label(config.keycode).to_owned());
    parts
}

/// Backend abstraction for the hotkey manager; production uses Carbon and
/// tests use a recording mock to verify register/unregister/dedup behavior.
pub trait HotkeyBackend {
    fn register(&mut self, keycode: u32, modifiers: u32) -> Result<(), String>;
    fn unregister(&mut self);
}

pub struct HotkeyManager<B: HotkeyBackend> {
    backend: B,
    active: Option<(u32, u32)>,
}

impl<B: HotkeyBackend> HotkeyManager<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active: None,
        }
    }

    pub fn active(&self) -> Option<(u32, u32)> {
        self.active
    }

    /// Apply a config. Re-applying the same combo does not register twice;
    /// disabling, clearing or a reserved combo unregisters. If the new
    /// registration fails, the previous combo is restored when possible.
    pub fn apply(&mut self, config: &HotkeyConfig) -> Result<(), String> {
        if !config.is_set() || config.is_reserved() {
            self.clear();
            return Ok(());
        }
        let target = (config.keycode, config.carbon_modifiers());
        if self.active == Some(target) {
            return Ok(());
        }
        let previous = self.active;
        if previous.is_some() {
            self.backend.unregister();
        }
        match self.backend.register(target.0, target.1) {
            Ok(()) => {
                self.active = Some(target);
                Ok(())
            }
            Err(err) => {
                self.active = None;
                if let Some(prev) = previous {
                    if self.backend.register(prev.0, prev.1).is_ok() {
                        self.active = Some(prev);
                    }
                }
                Err(err)
            }
        }
    }

    pub fn clear(&mut self) {
        if self.active.take().is_some() {
            self.backend.unregister();
        }
    }
}

// --- Carbon backend ---------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

type EventHandlerCallRef = *mut c_void;
type EventRef = *mut c_void;
type EventHandlerProcPtr = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn RegisterEventHotKey(
        in_hot_key: u32,
        in_modifiers: u32,
        in_hot_key_id: EventHotKeyID,
        in_target: *mut c_void,
        in_options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
    fn InstallEventHandler(
        in_target: *mut c_void,
        in_handler: EventHandlerProcPtr,
        in_num_types: usize,
        in_types: *const EventTypeSpec,
        in_user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn RemoveEventHandler(in_handler_ref: *mut c_void) -> i32;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn GetEventParameter(
        in_event: EventRef,
        in_name: u32,
        in_desired_type: u32,
        out_actual_type: *mut u32,
        in_buffer_size: usize,
        out_actual_size: *mut usize,
        out_data: *mut c_void,
    ) -> i32;
}

const EVENT_CLASS_KEYBOARD: u32 = 0x6b65_7962; // 'keyb'
const EVENT_HOTKEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = 0x2d2d_2d2d; // '----'
const TYPE_EVENT_HOTKEY_ID: u32 = 0x686b_6964; // 'hkid'
const HOTKEY_SIGNATURE: u32 = 0x414c_5443; // 'ALTC'
const HOTKEY_ID: u32 = 1;

pub fn hotkey_notify() -> &'static Notify {
    static NOTIFY: OnceLock<Notify> = OnceLock::new();
    NOTIFY.get_or_init(Notify::new)
}

extern "C" fn hotkey_handler(
    _call_ref: EventHandlerCallRef,
    event: EventRef,
    _user_data: *mut c_void,
) -> i32 {
    let mut hotkey_id = EventHotKeyID::default();
    let mut actual_type = 0u32;
    let mut actual_size = 0usize;
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOTKEY_ID,
            &mut actual_type,
            std::mem::size_of::<EventHotKeyID>(),
            &mut actual_size,
            &mut hotkey_id as *mut EventHotKeyID as *mut c_void,
        )
    };
    if status == 0 && hotkey_id.signature == HOTKEY_SIGNATURE && hotkey_id.id == HOTKEY_ID {
        hotkey_notify().notify_one();
    }
    0
}

#[derive(Default)]
pub struct CarbonBackend {
    hotkey_ref: usize,
    handler_ref: usize,
}

impl HotkeyBackend for CarbonBackend {
    fn register(&mut self, keycode: u32, modifiers: u32) -> Result<(), String> {
        self.unregister();
        unsafe {
            let mut handler_ref: *mut c_void = std::ptr::null_mut();
            let spec = EventTypeSpec {
                event_class: EVENT_CLASS_KEYBOARD,
                event_kind: EVENT_HOTKEY_PRESSED,
            };
            let status = InstallEventHandler(
                GetEventDispatcherTarget(),
                hotkey_handler,
                1,
                &spec,
                std::ptr::null_mut(),
                &mut handler_ref,
            );
            if status != 0 || handler_ref.is_null() {
                return Err(format!(
                    "Could not install hotkey handler (OSStatus {status})."
                ));
            }
            let mut hotkey_ref: *mut c_void = std::ptr::null_mut();
            let id = EventHotKeyID {
                signature: HOTKEY_SIGNATURE,
                id: HOTKEY_ID,
            };
            let status = RegisterEventHotKey(
                keycode,
                modifiers,
                id,
                GetEventDispatcherTarget(),
                0,
                &mut hotkey_ref,
            );
            if status != 0 || hotkey_ref.is_null() {
                RemoveEventHandler(handler_ref);
                return Err(format!(
                    "Could not register the global shortcut (OSStatus {status}); another app may already use it."
                ));
            }
            self.handler_ref = handler_ref as usize;
            self.hotkey_ref = hotkey_ref as usize;
        }
        Ok(())
    }

    fn unregister(&mut self) {
        unsafe {
            if self.hotkey_ref != 0 {
                UnregisterEventHotKey(self.hotkey_ref as *mut c_void);
                self.hotkey_ref = 0;
            }
            if self.handler_ref != 0 {
                RemoveEventHandler(self.handler_ref as *mut c_void);
                self.handler_ref = 0;
            }
        }
    }
}

impl Drop for CarbonBackend {
    fn drop(&mut self) {
        self.unregister();
    }
}

static HOTKEY_ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn hotkey_error_slot() -> &'static Mutex<Option<String>> {
    HOTKEY_ERROR.get_or_init(|| Mutex::new(None))
}

/// Last global-shortcut registration error, if any. Settings and onboarding
/// show this instead of silently swallowing a failed registration.
pub fn hotkey_error() -> Option<String> {
    hotkey_error_slot()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

pub fn apply_global_hotkey(config: &HotkeyConfig) -> Result<(), String> {
    static MANAGER: OnceLock<Mutex<HotkeyManager<CarbonBackend>>> = OnceLock::new();
    let manager = MANAGER.get_or_init(|| Mutex::new(HotkeyManager::new(CarbonBackend::default())));
    let mut guard = manager
        .lock()
        .map_err(|_| "Hotkey manager lock poisoned.".to_owned())?;
    let result = guard.apply(config);
    if let Ok(mut slot) = hotkey_error_slot().lock() {
        *slot = result.as_ref().err().cloned();
    }
    result
}

/// Keep the Carbon registration in sync with config even while the owner
/// window is hidden by onboarding or the app was revived from the background.
pub fn watch_config(mut rx: watch::Receiver<AppConfig>) {
    tokio::spawn(async move {
        loop {
            let config = rx.borrow_and_update().hotkey.clone();
            let _ = apply_global_hotkey(&config);
            if rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Last envelope recorded by a global-shortcut summon. InputEnvelope carries
/// `source = hotkey` for structured routing/tests.
static LAST_HOTKEY_ENVELOPE: OnceLock<Mutex<Option<InputEnvelope>>> = OnceLock::new();

pub fn lang_code(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "en",
        Lang::Fa => "fa",
        Lang::Ar => "ar",
        Lang::Zh => "zh",
    }
}

pub fn build_hotkey_envelope(config: &AppConfig, lang: Lang) -> InputEnvelope {
    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    InputEnvelope {
        source: InputSource::Hotkey,
        text: String::new(),
        locale: Some(lang_code(lang).to_owned()),
        timestamp_ms,
        context: alterc_core::ContextPack::default(),
    }
}

pub fn note_hotkey_summon(config: &AppConfig, lang: Lang) -> InputEnvelope {
    let envelope = build_hotkey_envelope(config, lang);
    let slot = LAST_HOTKEY_ENVELOPE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(envelope.clone());
    }
    envelope
}

pub fn last_hotkey_envelope() -> Option<InputEnvelope> {
    LAST_HOTKEY_ENVELOPE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct MockBackend {
        calls: Arc<Mutex<Vec<String>>>,
        fail_register: bool,
    }

    impl HotkeyBackend for MockBackend {
        fn register(&mut self, keycode: u32, modifiers: u32) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("register:{keycode}:{modifiers}"));
            if self.fail_register {
                Err("conflict".to_owned())
            } else {
                Ok(())
            }
        }

        fn unregister(&mut self) {
            self.calls.lock().unwrap().push("unregister".to_owned());
        }
    }

    #[test]
    fn capture_maps_physical_code_and_modifiers_not_characters() {
        let event = KeyboardEventData::new(
            keyboard_types::Key::Character("ث".into()),
            Code::KeyC,
            Modifiers::CONTROL | Modifiers::ALT,
        );
        let hotkey = from_key_event(&event).unwrap();
        assert_eq!(hotkey.keycode, 8);
        assert_eq!(hotkey.modifiers, MOD_CTRL | MOD_ALT);
        assert_eq!(hotkey.display(), "⌃⌥C");
        assert!(!hotkey.is_reserved());
        // Bare key and modifier-only codes are ignored.
        let bare = KeyboardEventData::new(
            keyboard_types::Key::Character("c".into()),
            Code::KeyC,
            Modifiers::empty(),
        );
        assert!(from_key_event(&bare).is_none());
        let only_ctrl = KeyboardEventData::new(
            keyboard_types::Key::Character("Control".into()),
            Code::ControlLeft,
            Modifiers::CONTROL,
        );
        assert!(from_key_event(&only_ctrl).is_none());
        assert_eq!(code_to_keycode(Code::Space), Some(49));
        assert_eq!(code_to_keycode(Code::Tab), Some(48));
    }

    #[test]
    fn manager_registers_updates_clears_and_never_registers_twice() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let backend = MockBackend {
            calls: calls.clone(),
            fail_register: false,
        };
        let mut manager = HotkeyManager::new(backend);
        let combo = HotkeyConfig::control_option_c();
        manager.apply(&combo).unwrap();
        manager.apply(&combo).unwrap();
        assert_eq!(
            calls.lock().unwrap().as_slice(),
            ["register:8:6144".to_owned()]
        );
        assert_eq!(manager.active(), Some((8, 0x1800)));

        // Change to Option+C: unregister old, register new.
        let option_c = HotkeyConfig::option_c();
        manager.apply(&option_c).unwrap();
        assert_eq!(
            calls.lock().unwrap().as_slice(),
            [
                "register:8:6144".to_owned(),
                "unregister".to_owned(),
                "register:8:2048".to_owned()
            ]
        );

        // Reserved combo is ignored and clears any active registration.
        let reserved = HotkeyConfig {
            enabled: true,
            keycode: 49,
            modifiers: MOD_CMD,
        };
        manager.apply(&reserved).unwrap();
        assert!(manager.active().is_none());
        assert_eq!(calls.lock().unwrap().last().unwrap(), "unregister");

        // Disabled config clears without registering.
        let before = calls.lock().unwrap().len();
        manager.apply(&HotkeyConfig::default()).unwrap();
        assert_eq!(calls.lock().unwrap().len(), before);
    }

    #[test]
    fn manager_restores_previous_combo_when_new_registration_fails() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        struct FlakyBackend {
            calls: Arc<Mutex<Vec<String>>>,
            fail_next: bool,
        }
        impl HotkeyBackend for FlakyBackend {
            fn register(&mut self, keycode: u32, modifiers: u32) -> Result<(), String> {
                self.calls
                    .lock()
                    .unwrap()
                    .push(format!("register:{keycode}:{modifiers}"));
                if self.fail_next {
                    self.fail_next = false;
                    Err("busy".to_owned())
                } else {
                    Ok(())
                }
            }
            fn unregister(&mut self) {
                self.calls.lock().unwrap().push("unregister".to_owned());
            }
        }
        let mut manager = HotkeyManager::new(FlakyBackend {
            calls: calls.clone(),
            fail_next: false,
        });
        manager.apply(&HotkeyConfig::option_c()).unwrap();
        // Force next register failure by mutating backend through a new manager.
        let mut failing = HotkeyManager::new(FlakyBackend {
            calls: calls.clone(),
            fail_next: true,
        });
        assert!(failing.apply(&HotkeyConfig::option_c()).is_err());
        assert!(failing.active().is_none());

        // Previous combo restore path: add a public simulation through apply
        // on a manager that fails only on the second combo.
        struct SecondFailsBackend {
            calls: Arc<Mutex<Vec<String>>>,
            count: usize,
        }
        impl HotkeyBackend for SecondFailsBackend {
            fn register(&mut self, keycode: u32, modifiers: u32) -> Result<(), String> {
                self.count += 1;
                self.calls.lock().unwrap().push(format!(
                    "{count}:register:{keycode}:{modifiers}",
                    count = self.count
                ));
                if self.count == 2 {
                    Err("conflict".to_owned())
                } else {
                    Ok(())
                }
            }
            fn unregister(&mut self) {
                self.calls.lock().unwrap().push("unregister".to_owned());
            }
        }
        let calls2 = Arc::new(Mutex::new(Vec::new()));
        let mut manager2 = HotkeyManager::new(SecondFailsBackend {
            calls: calls2.clone(),
            count: 0,
        });
        manager2.apply(&HotkeyConfig::option_c()).unwrap();
        let err = manager2
            .apply(&HotkeyConfig::control_option_c())
            .unwrap_err();
        assert_eq!(err, "conflict");
        // Third call restores previous Option+C (register:8:2048).
        assert_eq!(manager2.active(), Some((8, 0x0800)));
        assert_eq!(
            calls2.lock().unwrap().as_slice(),
            [
                "1:register:8:2048".to_owned(),
                "unregister".to_owned(),
                "2:register:8:6144".to_owned(),
                "3:register:8:2048".to_owned()
            ]
        );
        let _ = manager;
    }

    #[test]
    fn hotkey_envelope_has_source_hotkey_and_locale() {
        let mut config = AppConfig::default();
        config.hotkey = HotkeyConfig::control_option_c();
        let envelope = note_hotkey_summon(&config, Lang::Fa);
        assert_eq!(envelope.source, InputSource::Hotkey);
        assert_eq!(envelope.locale.as_deref(), Some("fa"));
        assert_eq!(last_hotkey_envelope().unwrap().source, InputSource::Hotkey);
        assert!(envelope.timestamp_ms > 0);
        let envelope = build_hotkey_envelope(&config, Lang::En);
        assert_eq!(envelope.locale.as_deref(), Some("en"));
    }
    /// Manual local check: real Carbon RegisterEventHotKey on this Mac's GUI
    /// session. Ignored in CI because headless runners may lack an event
    /// dispatcher target.
    #[test]
    #[ignore]
    fn carbon_backend_registers_and_unregisters_on_gui_session() {
        let mut backend = CarbonBackend::default();
        backend.register(8, 0x1800).unwrap();
        backend.unregister();
        backend.unregister(); // idempotent
    }
}
