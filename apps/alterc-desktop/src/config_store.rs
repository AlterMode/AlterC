// SPDX-License-Identifier: AGPL-3.0-or-later
//! Configuration, Keychain secrets, and local history storage.

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use alterc_core::{AppConfig, MiniCorner, MiniPosition, ProviderKey};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

const KEYCHAIN_SERVICE: &str = "xyz.altermode.alterc";
/// Keychain account used before v0.2.2 existed: the bare provider id.
/// New keys live under `provider_id::key_id`; this id maps back to the old account.
pub const LEGACY_KEY_ID: &str = "legacy";

static CONFIG_SENDER: OnceLock<watch::Sender<AppConfig>> = OnceLock::new();

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    // Bench and test modes point this at a temporary directory so they never
    // read or write the user's recipes, history or selector memory.
    if let Some(dir) = std::env::var_os("ALTERC_DATA_DIR") {
        let path = PathBuf::from(dir);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    home_dir()
        .join("Library")
        .join("Application Support")
        .join("AlterC")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn load_config() -> AppConfig {
    load_config_with_migration().0
}

/// Read config.json and migrate the removed 0.2.x voice engine fields without
/// resetting the rest of the file. The bool reports whether the raw file
/// changed and should be rewritten.
fn load_config_with_migration() -> (AppConfig, bool) {
    match fs::read_to_string(config_path()) {
        Ok(raw) => {
            let (migrated, changed) = alterc_core::migrate_legacy_config(&raw);
            let config = serde_json::from_str(&migrated).unwrap_or_default();
            (config, changed)
        }
        Err(_) => (AppConfig::default(), false),
    }
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|err| format!("Could not create {}: {err}", dir.display()))?;
    let json = serde_json::to_string_pretty(config).map_err(|err| err.to_string())?;
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|err| format!("Could not write {}: {err}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|err| format!("Could not replace {}: {err}", path.display()))
}

/// Load config and create the cross-window watch channel. Call once in `main`.
pub fn init() -> AppConfig {
    let existed = config_path().is_file();
    let (mut config, voice_migrated) = load_config_with_migration();
    let migrated =
        migrate_legacy_keys(&mut config) | ensure_default_providers(&mut config) | voice_migrated;
    if !existed || migrated {
        let _ = save_config(&config);
    }
    let (tx, _rx) = watch::channel(config.clone());
    let _ = CONFIG_SENDER.set(tx);
    config
}

/// Add provider presets introduced by newer builds (for example Ollama) to an
/// existing config without touching the user's saved keys or active choice.
fn ensure_default_providers(config: &mut AppConfig) -> bool {
    let mut changed = false;
    for preset in alterc_core::default_providers() {
        if !config
            .providers
            .iter()
            .any(|provider| provider.id == preset.id)
        {
            config.providers.push(preset);
            changed = true;
        }
    }
    changed
}

/// Older builds kept a single key at Keychain account `<provider_id>`. Fold
/// each such key into the provider's key list (secret stays where it is), so
/// the new list UI shows it and active planner resolution keeps working.
fn migrate_legacy_keys(config: &mut AppConfig) -> bool {
    if std::env::var_os("ALTERC_SKIP_KEYCHAIN_MIGRATION").is_some()
        || std::env::var_os("ALTERC_DATA_DIR").is_some()
    {
        // Bench/test runs point ALTERC_DATA_DIR at a temp directory and must
        // never trigger a user Keychain prompt or read the real legacy keys.
        return false;
    }
    let mut changed = false;
    for provider in &mut config.providers {
        if !provider.keys.is_empty() {
            continue;
        }
        if let Ok(Some(secret)) = keychain_get_account(&provider.id) {
            provider.keys.push(ProviderKey {
                id: LEGACY_KEY_ID.to_owned(),
                title: "Primary key".to_owned(),
                base_url: provider.base_url.clone(),
                model: provider.model.clone(),
                hint: key_tail(&secret),
            });
            if config.active_provider == provider.id && config.active_key.is_empty() {
                config.active_key = LEGACY_KEY_ID.to_owned();
            }
            changed = true;
        }
    }
    changed
}

fn sender() -> &'static watch::Sender<AppConfig> {
    CONFIG_SENDER
        .get()
        .expect("config_store::init must be called first")
}

pub fn subscribe() -> watch::Receiver<AppConfig> {
    sender().subscribe()
}

pub fn snapshot() -> AppConfig {
    sender().borrow().clone()
}

/// Update the in-memory config, broadcast it to all windows, and persist it.
pub fn update(mutate: impl FnOnce(&mut AppConfig)) {
    let mut next = snapshot();
    mutate(&mut next);
    let _ = sender().send(next.clone());
    let _ = save_config(&next);
}

// --- Keychain secrets -------------------------------------------------------

/// Keychain account for a saved provider key.
pub fn keychain_account(provider_id: &str, key_id: &str) -> String {
    if key_id == LEGACY_KEY_ID {
        provider_id.to_owned()
    } else {
        format!("{provider_id}::{key_id}")
    }
}

/// Last four characters of a secret for the masked hint in Settings.
pub fn key_tail(secret: &str) -> String {
    let trimmed = secret.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let start = chars.len().saturating_sub(4);
    chars[start..].iter().collect()
}

/// Read any Keychain account. `Ok(None)` means no item is stored; `Err` carries
/// a real Keychain failure (denied prompt, locked keychain, etc.) so the UI does
/// not misreport it as "no key".
pub fn keychain_get_account(account: &str) -> Result<Option<String>, String> {
    #[cfg(debug_assertions)]
    if let Ok(dev) = std::env::var("ALTERC_DEV_API_KEY") {
        if !dev.trim().is_empty() {
            return Ok(Some(dev));
        }
    }
    let entry = Entry::new(KEYCHAIN_SERVICE, account)
        .map_err(|err| format!("Keychain unavailable: {err}"))?;
    match entry.get_password() {
        Ok(value) => {
            let trimmed = value.trim().to_owned();
            Ok(if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            })
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(format!("{err}")),
    }
}

pub fn keychain_set_account(account: &str, secret: &str) -> Result<(), String> {
    let entry = Entry::new(KEYCHAIN_SERVICE, account)
        .map_err(|err| format!("Keychain unavailable: {err}"))?;
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(format!("Could not remove key from Keychain: {err}")),
        }
    } else {
        entry
            .set_password(trimmed)
            .map_err(|err| format!("Could not save key in Keychain: {err}"))
    }
}

pub fn keychain_get_for(provider_id: &str, key_id: &str) -> Result<Option<String>, String> {
    keychain_get_account(&keychain_account(provider_id, key_id))
}

pub fn keychain_set_for(provider_id: &str, key_id: &str, secret: &str) -> Result<(), String> {
    keychain_set_account(&keychain_account(provider_id, key_id), secret)
}

/// Generate a stable, collision-resistant id for a new saved key.
pub fn new_key_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("k{nanos:x}")
}

/// Persist the last mini-mode position without touching anything when equal.
pub fn set_mini_position(position: Option<MiniPosition>) {
    update(move |cfg| cfg.mini.position = position);
}

/// Choose a mini corner and drop the custom dragged position so it snaps there.
pub fn set_mini_corner(corner: MiniCorner) {
    update(move |cfg| {
        cfg.mini.corner = corner;
        cfg.mini.position = None;
    });
}

// --- Local history / sessions -----------------------------------------------

pub use alterc_core::{HistoryFile, HistorySession};

pub fn load_history() -> HistoryFile {
    fs::read_to_string(history_path())
        .ok()
        .map(|raw| alterc_core::session::parse_history(&raw))
        .unwrap_or_default()
}

pub fn save_history(file: &HistoryFile) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(file) {
        let path = history_path();
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

/// Legacy append path (kept for callers/tests): records a completed task as a
/// rich history session with migrated defaults. Respects privacy.save_history.
pub fn append_history(prompt: &str, summary: &str, lines: Vec<String>, elapsed_ms: u64) {
    if !snapshot().privacy.save_history {
        return;
    }
    let mut file = load_history();
    let at_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let session = HistorySession {
        at_epoch,
        prompt: prompt.to_owned(),
        summary: summary.to_owned(),
        lines,
        elapsed_ms,
        id: format!("task-{at_epoch}-{}", file.sessions.len() + 1),
        state: Some(alterc_core::SessionState::Done(
            alterc_core::OutcomeStatus::Partial,
        )),
        ..Default::default()
    };
    file.sessions.push(session);
    if file.sessions.len() > alterc_core::HISTORY_LIMIT {
        let drop = file.sessions.len() - alterc_core::HISTORY_LIMIT;
        file.sessions.drain(0..drop);
    }
    save_history(&file);
}

/// Persist or update a TaskSession record. No-op when privacy.save_history is
/// false; secrets/secure field values are never in SessionTurn by design.
pub fn upsert_task_session(session: &alterc_core::TaskSession, summary: &str, lines: Vec<String>) {
    if !snapshot().privacy.save_history {
        return;
    }
    let mut file = load_history();
    file.upsert_task(session, summary, lines);
    save_history(&file);
}

pub fn find_task_session(id: &str) -> Option<alterc_core::TaskSession> {
    load_history().find_task(id)
}

pub fn clear_history() {
    save_history(&HistoryFile::default());
}

pub fn new_session_id(now_epoch: u64) -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("session-{now_epoch}-{}-{n}", std::process::id())
}

// --- Skills / profiles / AppMaps --------------------------------------------

pub fn skills_dir() -> PathBuf {
    alterc_core::skill::skills_dir(&data_dir())
}

pub fn load_skills() -> (alterc_core::skill::SkillStore, Vec<String>) {
    alterc_core::skill::SkillStore::load_dir(&skills_dir())
}

pub fn save_skill(store: &alterc_core::skill::SkillStore, id: &str) -> Result<PathBuf, String> {
    store.save(&skills_dir(), id)
}

pub fn appmaps_dir() -> PathBuf {
    data_dir().join("appmaps")
}

pub fn load_appmap(bundle_id: &str) -> Option<alterc_core::appmap::AppMap> {
    let path = alterc_core::appmap::appmap_path(&appmaps_dir(), bundle_id);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_appmap(map: &alterc_core::appmap::AppMap) -> Result<PathBuf, String> {
    let dir = appmaps_dir();
    fs::create_dir_all(&dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let path = alterc_core::appmap::appmap_path(&dir, &map.bundle_id);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(map).map_err(|err| err.to_string())?;
    fs::write(&tmp, json).map_err(|err| format!("write {}: {err}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|err| format!("replace {}: {err}", path.display()))?;
    Ok(path)
}

pub fn load_chess_profile() -> (alterc_core::chess::AppProfile, Option<String>) {
    alterc_core::chess::load_chess_profile(&data_dir())
}

pub fn save_chess_profile(profile: &alterc_core::chess::AppProfile) -> Result<PathBuf, String> {
    alterc_core::chess::save_profile(&data_dir(), profile)
}

// --- Launch at login --------------------------------------------------------

pub fn apply_launch_at_login(enabled: bool) -> Result<(), String> {
    let launch_agents = home_dir().join("Library").join("LaunchAgents");
    let plist_path = launch_agents.join("xyz.altermode.alterc.plist");
    if !enabled {
        let _ = fs::remove_file(&plist_path);
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|err| format!("current_exe failed: {err}"))?;
    fs::create_dir_all(&launch_agents)
        .map_err(|err| format!("Could not create LaunchAgents directory: {err}"))?;
    let exe_xml = xml_escape(&exe.to_string_lossy());
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>xyz.altermode.alterc</string>
  <key>ProgramArguments</key>
  <array><string>{exe_xml}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#
    );
    fs::write(&plist_path, plist)
        .map_err(|err| format!("Could not write {}: {err}", plist_path.display()))?;
    Ok(())
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escape_handles_paths() {
        assert_eq!(xml_escape("/A&B/<C>"), "/A&amp;B/&lt;C&gt;");
    }
}
