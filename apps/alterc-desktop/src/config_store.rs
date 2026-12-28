//! Configuration, Keychain secrets, and local history storage.

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use alterc_core::AppConfig;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

const KEYCHAIN_SERVICE: &str = "xyz.altermode.alterc";

static CONFIG_SENDER: OnceLock<watch::Sender<AppConfig>> = OnceLock::new();

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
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
    match fs::read_to_string(config_path()) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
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
    let config = load_config();
    if !existed {
        let _ = save_config(&config);
    }
    let (tx, _rx) = watch::channel(config.clone());
    let _ = CONFIG_SENDER.set(tx);
    config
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

/// Read a provider key. `Ok(None)` means no item is stored; `Err` carries a
/// real Keychain failure (denied prompt, locked keychain, etc.) so the UI does
/// not misreport it as "no key".
pub fn keychain_get(provider_id: &str) -> Result<Option<String>, String> {
    let entry = Entry::new(KEYCHAIN_SERVICE, provider_id)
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

pub fn keychain_has(provider_id: &str) -> bool {
    matches!(keychain_get(provider_id), Ok(Some(_)))
}

pub fn keychain_set(provider_id: &str, secret: &str) -> Result<(), String> {
    let entry = Entry::new(KEYCHAIN_SERVICE, provider_id)
        .map_err(|err| format!("Keychain unavailable: {err}"))?;
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        let _ = entry.delete_credential();
        Ok(())
    } else {
        entry
            .set_password(trimmed)
            .map_err(|err| format!("Could not save key in Keychain: {err}"))
    }
}

// --- Local history ----------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistorySession {
    pub at_epoch: u64,
    pub prompt: String,
    pub summary: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HistoryFile {
    pub sessions: Vec<HistorySession>,
}

pub fn load_history() -> HistoryFile {
    fs::read_to_string(history_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<HistoryFile>(&raw).ok())
        .unwrap_or_default()
}

fn save_history(file: &HistoryFile) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(file) {
        let _ = fs::write(history_path(), json);
    }
}

pub fn append_history(prompt: &str, summary: &str, lines: Vec<String>) {
    if !snapshot().privacy.save_history {
        return;
    }
    let mut file = load_history();
    let at_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    file.sessions.push(HistorySession {
        at_epoch,
        prompt: prompt.to_owned(),
        summary: summary.to_owned(),
        lines,
    });
    // Keep the newest 100 sessions.
    if file.sessions.len() > 100 {
        let drop = file.sessions.len() - 100;
        file.sessions.drain(0..drop);
    }
    save_history(&file);
}

pub fn clear_history() {
    save_history(&HistoryFile::default());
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
