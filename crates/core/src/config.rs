// SPDX-License-Identifier: AGPL-3.0-or-later
//! Persisted application settings. Secrets never live here; API keys are
//! stored separately in the macOS Keychain.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub const fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        }
    }
}

/// Interface and placeholder language. `Auto` follows the macOS preferred
/// language; the other variants lock the interface and rotate only that
/// language's composer prompts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    Auto,
    English,
    Persian,
    Arabic,
    Chinese,
}

impl Default for UiLanguage {
    fn default() -> Self {
        Self::Auto
    }
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 5] = [
        UiLanguage::Auto,
        UiLanguage::English,
        UiLanguage::Persian,
        UiLanguage::Arabic,
        UiLanguage::Chinese,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            UiLanguage::Auto => "System",
            UiLanguage::English => "English",
            UiLanguage::Persian => "فارسی",
            UiLanguage::Arabic => "العربية",
            UiLanguage::Chinese => "中文",
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            UiLanguage::Auto => "auto",
            UiLanguage::English => "en",
            UiLanguage::Persian => "fa",
            UiLanguage::Arabic => "ar",
            UiLanguage::Chinese => "zh",
        }
    }
}

/// Screen corner used when AlterC shrinks into mini mode while a task runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MiniCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Default for MiniCorner {
    fn default() -> Self {
        Self::TopRight
    }
}

impl MiniCorner {
    pub const ALL: [MiniCorner; 4] = [
        MiniCorner::TopLeft,
        MiniCorner::TopRight,
        MiniCorner::BottomLeft,
        MiniCorner::BottomRight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            MiniCorner::TopLeft => "Top left",
            MiniCorner::TopRight => "Top right",
            MiniCorner::BottomLeft => "Bottom left",
            MiniCorner::BottomRight => "Bottom right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiniPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniConfig {
    pub corner: MiniCorner,
    /// Last dragged position while in mini mode. Cleared when the corner preset changes.
    pub position: Option<MiniPosition>,
}

impl Default for MiniConfig {
    fn default() -> Self {
        Self {
            corner: MiniCorner::default(),
            position: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    OpenAi,
    Anthropic,
}

impl Protocol {
    pub const fn label(self) -> &'static str {
        match self {
            Protocol::OpenAi => "OpenAI-compatible",
            Protocol::Anthropic => "Anthropic Messages",
        }
    }
}

/// One saved credential for a provider. The secret lives in Keychain under
/// `keychain_account(provider_id, key.id)`; this record only keeps the public
/// metadata shown in Settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderKey {
    pub id: String,
    pub title: String,
    pub base_url: String,
    pub model: String,
    /// Last few characters for a harmless visual hint (never the whole key).
    #[serde(default)]
    pub hint: String,
}

impl ProviderKey {
    pub fn masked_label(&self) -> String {
        if self.hint.trim().is_empty() {
            "••••••••".to_owned()
        } else {
            format!("•••• {}", self.hint.trim())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub keys: Vec<ProviderKey>,
    /// Local runtimes such as Ollama do not need an API key; a key never gates them.
    #[serde(default)]
    pub local: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceEngine {
    Auto,
    Apple,
    Cloud,
    Local,
}

impl Default for VoiceEngine {
    fn default() -> Self {
        Self::Auto
    }
}

impl VoiceEngine {
    pub const ALL: [VoiceEngine; 4] = [
        VoiceEngine::Auto,
        VoiceEngine::Apple,
        VoiceEngine::Cloud,
        VoiceEngine::Local,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            VoiceEngine::Auto => "Auto",
            VoiceEngine::Apple => "Apple Speech",
            VoiceEngine::Cloud => "Cloud transcription",
            VoiceEngine::Local => "Local · Nemotron Farsi",
        }
    }
}

fn default_local_asr_url() -> String {
    "http://127.0.0.1:8765/transcribe".to_owned()
}

fn default_local_tts_url() -> String {
    "http://127.0.0.1:8766/speak".to_owned()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// Selected speech-to-text model id: `auto`, `apple`, `cloud`, or an id from
    /// the local model catalog (for example `shenava-koochik`, `whisper-small`,
    /// `nemotron-farsi`). Empty in older configs; `effective_input_model` maps
    /// the legacy `engine` field for those.
    pub input_model: String,
    /// Selected text-to-speech model (`tiny-ava`), or empty when read-aloud is off.
    pub tts_model: String,
    /// `auto`, `fa-IR`, or `en-US`.
    pub language: String,
    pub engine: VoiceEngine,
    /// Model name sent to an OpenAI-compatible `/audio/transcriptions` endpoint.
    pub cloud_model: String,
    /// Provider id used for cloud transcription (independent from the planner).
    pub cloud_provider: String,
    /// Local HTTP endpoint for the optional Mehdi Allahyari / Nemotron Farsi ASR server.
    pub local_asr_url: String,
    /// Speak completed replies through the optional tiny-ava local TTS server.
    pub speak_replies: bool,
    /// Local HTTP endpoint for the tiny-ava TTS server.
    pub local_tts_url: String,
}

impl VoiceConfig {
    pub fn effective_input_model(&self) -> String {
        if !self.input_model.trim().is_empty() {
            return self.input_model.trim().to_owned();
        }
        match self.engine {
            VoiceEngine::Auto => "auto",
            VoiceEngine::Apple => "apple",
            VoiceEngine::Cloud => "cloud",
            VoiceEngine::Local => "nemotron-farsi",
        }
        .to_owned()
    }
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            input_model: String::new(),
            tts_model: String::new(),
            language: "auto".to_owned(),
            engine: VoiceEngine::Auto,
            cloud_model: "whisper-1".to_owned(),
            cloud_provider: "openai".to_owned(),
            local_asr_url: default_local_asr_url(),
            speak_replies: false,
            local_tts_url: default_local_tts_url(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpConfig {
    pub enabled: bool,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self { enabled: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    pub save_history: bool,
    /// When true, Settings → History & Privacy shows the per-request tool/step
    /// log saved with history. Off by default; the floating panel never shows it.
    pub show_logs: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            save_history: true,
            show_logs: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub language: UiLanguage,
    pub providers: Vec<ProviderConfig>,
    /// Provider chosen as planner.
    pub active_provider: String,
    /// Credential id inside the provider (`ProviderKey.id`). Empty selects the first key.
    pub active_key: String,
    pub voice: VoiceConfig,
    pub mini: MiniConfig,
    pub mcp: McpConfig,
    pub privacy: PrivacyConfig,
    pub launch_at_login: bool,
    /// Ollama is opt-in; while off Settings hides its connection details and
    /// AlterC never probes the local server.
    pub ollama_enabled: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            language: UiLanguage::Auto,
            providers: default_providers(),
            active_provider: "openai".to_owned(),
            active_key: String::new(),
            voice: VoiceConfig::default(),
            mini: MiniConfig::default(),
            mcp: McpConfig::default(),
            privacy: PrivacyConfig::default(),
            launch_at_login: false,
            ollama_enabled: false,
        }
    }
}

pub fn default_providers() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig {
            id: "openai".to_owned(),
            label: "OpenAI".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            keys: vec![],
            local: false,
        },
        ProviderConfig {
            id: "openrouter".to_owned(),
            label: "OpenRouter".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://openrouter.ai/api/v1".to_owned(),
            model: "openai/gpt-4o-mini".to_owned(),
            keys: vec![],
            local: false,
        },
        ProviderConfig {
            id: "opencode".to_owned(),
            label: "OpenCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://opencode.ai/inference/openai/v1".to_owned(),
            model: "deepseek-v4.1-flash".to_owned(),
            keys: vec![],
            local: false,
        },
        ProviderConfig {
            id: "commandcode".to_owned(),
            label: "CommandCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://api.commandcode.ai/provider/v1".to_owned(),
            model: "deepseek/deepseek-v4-flash".to_owned(),
            keys: vec![],
            local: false,
        },
        ProviderConfig {
            id: "anthropic".to_owned(),
            label: "Anthropic".to_owned(),
            protocol: Protocol::Anthropic,
            base_url: "https://api.anthropic.com".to_owned(),
            model: "claude-sonnet-4-5".to_owned(),
            keys: vec![],
            local: false,
        },
        ProviderConfig {
            id: "ollama".to_owned(),
            label: "Ollama (local)".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "llama3.2".to_owned(),
            keys: vec![],
            local: true,
        },
        ProviderConfig {
            id: "custom".to_owned(),
            label: "Custom".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "local-model".to_owned(),
            keys: vec![],
            local: false,
        },
    ]
}

/// Everything the planner needs for one run: provider transport, optional
/// credential metadata used for Keychain lookup, and the concrete base URL/model.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannerTarget {
    pub provider: ProviderConfig,
    pub key: Option<ProviderKey>,
    pub base_url: String,
    pub model: String,
}

impl AppConfig {
    pub fn active_provider(&self) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == self.active_provider)
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn provider_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {
        self.providers.iter_mut().find(|p| p.id == id)
    }

    /// The credential id that should be treated as active for a provider.
    pub fn selected_key_id(&self, provider: &ProviderConfig) -> Option<String> {
        if provider.keys.iter().any(|k| k.id == self.active_key) {
            return Some(self.active_key.clone());
        }
        provider.keys.first().map(|k| k.id.clone())
    }

    /// Resolve the active planner: local runtimes (Ollama) need no key entry;
    /// cloud providers use the selected saved key.
    pub fn planner_target(&self) -> Option<PlannerTarget> {
        let provider = self.active_provider()?.clone();
        if provider.id == "ollama" && !self.ollama_enabled {
            return None;
        }
        if provider.local {
            if provider.base_url.trim().is_empty() || provider.model.trim().is_empty() {
                return None;
            }
            return Some(PlannerTarget {
                base_url: provider.base_url.clone(),
                model: provider.model.clone(),
                provider,
                key: None,
            });
        }
        let key_id = self.selected_key_id(&provider)?;
        let key = provider.keys.iter().find(|k| k.id == key_id)?.clone();
        Some(PlannerTarget {
            base_url: key.base_url.clone(),
            model: key.model.clone(),
            provider,
            key: Some(key),
        })
    }

    pub fn active_key_entry(&self) -> Option<(ProviderConfig, ProviderKey)> {
        let provider = self.active_provider()?.clone();
        let key_id = self.selected_key_id(&provider)?;
        let key = provider.keys.iter().find(|k| k.id == key_id)?.clone();
        Some((provider, key))
    }

    /// First credential for the given provider (or a specific key if it exists).
    pub fn key_entry(
        &self,
        provider_id: &str,
        key_id: Option<&str>,
    ) -> Option<(ProviderConfig, ProviderKey)> {
        let provider = self.provider(provider_id)?.clone();
        let key = match key_id {
            Some(id) => provider.keys.iter().find(|k| k.id == id).cloned(),
            None => {
                if provider.id == self.active_provider {
                    let chosen = self.selected_key_id(&provider);
                    chosen.and_then(|id| provider.keys.iter().find(|k| k.id == id).cloned())
                } else {
                    provider.keys.first().cloned()
                }
            }
        }?;
        Some((provider, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_requested_providers() {
        let cfg = AppConfig::default();
        for id in [
            "openai",
            "openrouter",
            "opencode",
            "commandcode",
            "anthropic",
            "ollama",
            "custom",
        ] {
            assert!(cfg.provider(id).is_some(), "missing {id}");
        }
        assert!(cfg.active_provider().is_some());
        assert_eq!(cfg.language, UiLanguage::Auto);
        assert_eq!(cfg.mini.corner, MiniCorner::TopRight);
        assert_eq!(cfg.voice.engine, VoiceEngine::Auto);
        assert!(!cfg.ollama_enabled);
        assert!(!cfg.privacy.show_logs);
    }

    #[test]
    fn config_roundtrips_and_fills_missing_fields() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);

        // Older or partial files pick up defaults for new fields.
        let partial: AppConfig = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(partial.theme, ThemeMode::Dark);
        assert_eq!(partial.language, UiLanguage::Auto);
        assert_eq!(partial.mini.corner, MiniCorner::TopRight);
        assert_eq!(partial.providers.len(), 7);
        assert!(!partial.mcp.enabled);
        assert_eq!(
            partial.voice.local_asr_url,
            "http://127.0.0.1:8765/transcribe"
        );
    }

    #[test]
    fn old_provider_without_keys_deserializes() {
        let raw = r#"{"providers":[{"id":"openai","label":"OpenAI","protocol":"openai","base_url":"https://api.openai.com/v1","model":"gpt-4o-mini"}],"active_provider":"openai"}"#;
        let cfg: AppConfig = serde_json::from_str(raw).unwrap();
        assert!(cfg.provider("openai").unwrap().keys.is_empty());
        assert_eq!(cfg.language, UiLanguage::Auto);
    }

    #[test]
    fn ollama_is_keyless_planner() {
        let mut cfg = AppConfig::default();
        cfg.active_provider = "ollama".to_owned();
        cfg.ollama_enabled = true;
        cfg.provider_mut("ollama").unwrap().model = "qwen2.5:7b".to_owned();
        let target = cfg.planner_target().unwrap();
        assert!(target.key.is_none());
        assert_eq!(target.model, "qwen2.5:7b");
        assert_eq!(target.base_url, "http://127.0.0.1:11434/v1");
    }

    #[test]
    fn api_fields_are_editable_and_keys_select() {
        let mut cfg = AppConfig::default();
        cfg.provider_mut("custom").unwrap().base_url = "http://127.0.0.1:9999/v1".to_owned();
        cfg.provider_mut("custom").unwrap().keys.push(ProviderKey {
            id: "work".to_owned(),
            title: "Work key".to_owned(),
            base_url: "http://127.0.0.1:9999/v1".to_owned(),
            model: "qwen".to_owned(),
            hint: "9f2a".to_owned(),
        });
        cfg.active_provider = "custom".to_owned();
        assert_eq!(
            cfg.selected_key_id(cfg.provider("custom").unwrap()),
            Some("work".to_owned())
        );
        let (_, key) = cfg.active_key_entry().unwrap();
        assert_eq!(key.title, "Work key");
        assert_eq!(key.masked_label(), "•••• 9f2a");
    }

    #[test]
    fn old_config_without_new_fields_keeps_user_language() {
        // v0.2.4 config.json predates `privacy.show_logs` and `ollama_enabled`.
        // A missing field inside PrivacyConfig used to fail the whole AppConfig
        // deserialization and silently reset the UI to defaults.
        let json = r#"{
            "theme": "system",
            "language": "persian",
            "providers": [{
                "id": "commandcode", "label": "CommandCode", "protocol": "openai",
                "base_url": "https://api.commandcode.ai/provider/v1",
                "model": "deepseek/deepseek-v4-flash",
                "keys": [{"id": "legacy", "title": "Primary key",
                    "base_url": "https://api.commandcode.ai/provider/v1",
                    "model": "deepseek/deepseek-v4-flash", "hint": "Do9X"}],
                "local": false
            }],
            "active_provider": "commandcode",
            "active_key": "legacy",
            "voice": {"input_model": "shenava-koochik", "tts_model": "", "language": "fa-IR", "engine": "auto"},
            "mini": {"corner": "top_right", "position": null},
            "mcp": {"enabled": false},
            "privacy": {"save_history": true},
            "launch_at_login": false
        }"#;
        let cfg: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.language, UiLanguage::Persian);
        assert_eq!(cfg.active_provider, "commandcode");
        assert_eq!(cfg.active_key, "legacy");
        assert!(cfg.privacy.save_history);
        assert!(!cfg.privacy.show_logs);
        assert!(!cfg.ollama_enabled);
        assert!(
            !cfg.planner_target().is_none(),
            "active key from old config stays usable"
        );
    }
}
