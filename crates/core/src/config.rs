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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceEngine {
    Auto,
    Apple,
    Cloud,
}

impl Default for VoiceEngine {
    fn default() -> Self {
        Self::Auto
    }
}

impl VoiceEngine {
    pub const ALL: [VoiceEngine; 3] = [VoiceEngine::Auto, VoiceEngine::Apple, VoiceEngine::Cloud];

    pub const fn label(self) -> &'static str {
        match self {
            VoiceEngine::Auto => "Auto",
            VoiceEngine::Apple => "Apple Speech",
            VoiceEngine::Cloud => "Cloud transcription",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// `auto`, `fa-IR`, or `en-US`.
    pub language: String,
    pub engine: VoiceEngine,
    /// Model name sent to an OpenAI-compatible `/audio/transcriptions` endpoint.
    pub cloud_model: String,
    /// Provider id used for cloud transcription (independent from the planner).
    pub cloud_provider: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            language: "auto".to_owned(),
            engine: VoiceEngine::Auto,
            cloud_model: "whisper-1".to_owned(),
            cloud_provider: "openai".to_owned(),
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
pub struct PrivacyConfig {
    pub save_history: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self { save_history: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub providers: Vec<ProviderConfig>,
    pub active_provider: String,
    pub voice: VoiceConfig,
    pub mcp: McpConfig,
    pub privacy: PrivacyConfig,
    pub launch_at_login: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            providers: default_providers(),
            active_provider: "openai".to_owned(),
            voice: VoiceConfig::default(),
            mcp: McpConfig::default(),
            privacy: PrivacyConfig::default(),
            launch_at_login: false,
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
        },
        ProviderConfig {
            id: "openrouter".to_owned(),
            label: "OpenRouter".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://openrouter.ai/api/v1".to_owned(),
            model: "openai/gpt-4o-mini".to_owned(),
        },
        ProviderConfig {
            id: "opencode".to_owned(),
            label: "OpenCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://opencode.ai/inference/openai/v1".to_owned(),
            model: "deepseek-v4.1-flash".to_owned(),
        },
        ProviderConfig {
            id: "commandcode".to_owned(),
            label: "CommandCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://api.commandcode.ai/provider/v1".to_owned(),
            model: "deepseek/deepseek-v4-flash".to_owned(),
        },
        ProviderConfig {
            id: "anthropic".to_owned(),
            label: "Anthropic".to_owned(),
            protocol: Protocol::Anthropic,
            base_url: "https://api.anthropic.com".to_owned(),
            model: "claude-sonnet-4-5".to_owned(),
        },
        ProviderConfig {
            id: "custom".to_owned(),
            label: "Custom".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "local-model".to_owned(),
        },
    ]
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
            "custom",
        ] {
            assert!(cfg.provider(id).is_some(), "missing {id}");
        }
        assert!(cfg.active_provider().is_some());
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
        assert_eq!(partial.providers.len(), 6);
        assert!(!partial.mcp.enabled);
    }

    #[test]
    fn api_fields_are_editable() {
        let mut cfg = AppConfig::default();
        cfg.provider_mut("custom").unwrap().base_url = "http://127.0.0.1:9999/v1".to_owned();
        assert_eq!(
            cfg.provider("custom").unwrap().base_url,
            "http://127.0.0.1:9999/v1"
        );
    }
}
