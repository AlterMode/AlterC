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

/// Optional planner transport tuning. Every field defaults to the historical
/// request shape so existing providers keep working unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderTuning {
    /// Generic max output tokens; OpenAI-compatible providers receive
    /// `max_tokens`, Anthropic uses it for `max_tokens` (fallback 2048).
    pub max_tokens: Option<u32>,
    /// OpenAI-compatible `max_completion_tokens` (takes precedence when set).
    pub max_completion_tokens: Option<u32>,
    /// OpenAI `reasoning_effort` / compatible providers.
    pub reasoning_effort: Option<String>,
    /// Ask the provider to disable thinking when supported (Anthropic
    /// `thinking.type=disabled`, Ollama `think=false`).
    pub disable_thinking: bool,
    pub temperature: Option<f32>,
    /// Vendor-specific top-level JSON fields merged into the request body
    /// (structural fields such as model/messages/tools are protected).
    pub extra_body: Option<serde_json::Value>,
}

impl ProviderTuning {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_tokens == Some(0) || self.max_completion_tokens == Some(0) {
            return Err("max_tokens/max_completion_tokens must be greater than zero".to_owned());
        }
        if let Some(temp) = self.temperature
            && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
        {
            return Err("temperature must be between 0 and 2".to_owned());
        }
        if let Some(effort) = &self.reasoning_effort {
            let lower = effort.trim().to_ascii_lowercase();
            if !lower.is_empty()
                && !matches!(
                    lower.as_str(),
                    "minimal" | "low" | "medium" | "high" | "none"
                )
            {
                return Err(
                    "reasoning_effort must be minimal, low, medium, high, none or empty".to_owned(),
                );
            }
        }
        if let Some(extra) = &self.extra_body
            && !extra.is_null()
            && !extra.is_object()
        {
            return Err("extra_body must be a JSON object".to_owned());
        }
        Ok(())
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
    /// Provider accepts image parts in tool results (vision model). Off by
    /// default; screenshots also require `privacy.share_screenshots`.
    #[serde(default)]
    pub vision: bool,
    /// Transport tuning (max tokens, reasoning effort, thinking, temperature,
    /// vendor fields). Defaults preserve the historical payload.
    #[serde(default)]
    pub tuning: ProviderTuning,
}

/// Voice settings after 1.0.0. Speech recognition is TinyASR-only; the old
/// engine/input_model/cloud fields are migrated away in [`migrate_legacy_config`]
/// and never written back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// Languages the user chose to recognize (TinyASR codes such as `fa`, `en`,
    /// `ar`, `zh`). Auto language detection runs across the installed packs;
    /// this list drives the onboarding/resolver suggestions.
    pub tinyasr_languages: Vec<String>,
    /// Selected text-to-speech voice id (`tiny-ava`), or empty when cleared.
    pub tts_model: String,
    /// Optional "Read final report aloud" switch (off by default).
    pub speak_replies: bool,
    /// Opt-in hands-free loop: open the microphone only in Listening states,
    /// keep it fully closed while Waiting, and announce the next turn.
    #[serde(default)]
    pub hands_free: bool,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            tinyasr_languages: vec!["en".to_owned()],
            tts_model: "tiny-ava".to_owned(),
            speak_replies: false,
            hands_free: false,
        }
    }
}

/// Migrate a raw `config.json` from the 0.2.x voice schema without resetting
/// any other field. Removes the legacy ASR engine keys and maps an explicit
/// spoken-language choice (`fa-IR`, `en-US`, `ar-SA`, `zh-CN`) into
/// `voice.tinyasr_languages`. Returns the rewritten JSON and whether anything
/// changed.
pub fn migrate_legacy_config(raw: &str) -> (String, bool) {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return (raw.to_owned(), false);
    };
    let legacy_language = value
        .pointer("/voice/language")
        .and_then(|lang| lang.as_str())
        .map(str::to_owned);
    let mut changed = false;
    if let Some(voice) = value.get_mut("voice").and_then(|v| v.as_object_mut()) {
        for legacy in [
            "input_model",
            "language",
            "engine",
            "cloud_model",
            "cloud_provider",
            "local_asr_url",
            "local_tts_url",
        ] {
            if voice.remove(legacy).is_some() {
                changed = true;
            }
        }
        if !voice.contains_key("tinyasr_languages") {
            let mapped: Vec<String> = match legacy_language.as_deref() {
                Some("fa-IR") | Some("fa") => vec!["fa".to_owned()],
                Some("en-US") | Some("en") => vec!["en".to_owned()],
                Some("ar-SA") | Some("ar") => vec!["ar".to_owned()],
                Some("zh-CN") | Some("zh") => vec!["zh".to_owned()],
                _ => Vec::new(),
            };
            if !mapped.is_empty() {
                voice.insert(
                    "tinyasr_languages".to_owned(),
                    serde_json::Value::Array(
                        mapped.into_iter().map(serde_json::Value::String).collect(),
                    ),
                );
                changed = true;
            }
        }
        if !voice.contains_key("tts_model") {
            voice.insert(
                "tts_model".to_owned(),
                serde_json::Value::String("tiny-ava".to_owned()),
            );
            changed = true;
        }
        if !voice.contains_key("speak_replies") {
            voice.insert("speak_replies".to_owned(), serde_json::Value::Bool(false));
            changed = true;
        }
        // `hands_free` is intentionally not injected here: serde(default)
        // handles missing fields, and old configs must not be rewritten for it.
    }
    if changed {
        (
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| raw.to_owned()),
            true,
        )
    } else {
        (raw.to_owned(), false)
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
    /// When true (and the active provider has `vision = true`), observe/act
    /// may attach GUI screenshots to tool results. Off by default so existing
    /// and cloud providers never receive screen pixels without both opt-ins.
    pub share_screenshots: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            save_history: true,
            show_logs: false,
            share_screenshots: false,
        }
    }
}

/// Four-step first-run onboarding state. `version` is empty until Done is
/// pressed and records the last release that completed onboarding; any
/// non-empty value means onboarding is complete for later upgrades too, so
/// updates keep the user's chosen languages, shortcut, models and settings
/// without replaying the wizard. `step` and choices are saved atomically on
/// every change so closing mid-way resumes at the same step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingConfig {
    /// Completed release version (empty when not completed yet).
    pub version: String,
    /// Current step 0..=3: Welcome, Voice, Shortcut, Done.
    pub step: u32,
    /// `pending`, `installed`, or `skipped`.
    pub voice_state: String,
    pub shortcut_skipped: bool,
    /// Languages selected in onboarding (mirrors voice.tinyasr_languages).
    pub languages: Vec<String>,
}

impl Default for OnboardingConfig {
    fn default() -> Self {
        Self {
            version: String::new(),
            step: 0,
            voice_state: "pending".to_owned(),
            shortcut_skipped: false,
            languages: Vec::new(),
        }
    }
}

impl OnboardingConfig {
    /// Once onboarding has been completed at any release, later versions skip
    /// it. A fresh install still has an empty `version`, so it starts at
    /// Welcome. `current_version` is kept in the signature for callers that
    /// only want to know "completed"; the stored value is the last completed
    /// release.
    pub fn completed(&self, _current_version: &str) -> bool {
        !self.version.trim().is_empty()
    }

    pub fn voice_installed(&self) -> bool {
        self.voice_state == "installed"
    }

    pub fn voice_skipped(&self) -> bool {
        self.voice_state == "skipped"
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
    pub hotkey: crate::HotkeyConfig,
    pub onboarding: OnboardingConfig,
    /// Adaptive planner step/time/token budget and repair limits.
    #[serde(default)]
    pub planner_budget: crate::budget::BudgetConfig,
    /// Optional local decision judge (off by default; no model is bundled in
    /// 2.1.0; only the abstaining NoJudge scaffold exists until benchmark).
    #[serde(default)]
    pub judge: crate::judge::JudgeConfig,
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
            hotkey: crate::HotkeyConfig::default(),
            onboarding: OnboardingConfig::default(),
            planner_budget: crate::budget::BudgetConfig::default(),
            judge: crate::judge::JudgeConfig::default(),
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
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "openrouter".to_owned(),
            label: "OpenRouter".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://openrouter.ai/api/v1".to_owned(),
            model: "openai/gpt-4o-mini".to_owned(),
            keys: vec![],
            local: false,
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "opencode".to_owned(),
            label: "OpenCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://opencode.ai/inference/openai/v1".to_owned(),
            model: "deepseek-v4.1-flash".to_owned(),
            keys: vec![],
            local: false,
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "commandcode".to_owned(),
            label: "CommandCode".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "https://api.commandcode.ai/provider/v1".to_owned(),
            model: "deepseek/deepseek-v4-flash".to_owned(),
            keys: vec![],
            local: false,
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "anthropic".to_owned(),
            label: "Anthropic".to_owned(),
            protocol: Protocol::Anthropic,
            base_url: "https://api.anthropic.com".to_owned(),
            model: "claude-sonnet-4-5".to_owned(),
            keys: vec![],
            local: false,
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "ollama".to_owned(),
            label: "Ollama (local)".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "llama3.2".to_owned(),
            keys: vec![],
            local: true,
            vision: false,
            tuning: ProviderTuning::default(),
        },
        ProviderConfig {
            id: "custom".to_owned(),
            label: "Custom".to_owned(),
            protocol: Protocol::OpenAi,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "local-model".to_owned(),
            keys: vec![],
            local: false,
            vision: false,
            tuning: ProviderTuning::default(),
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

/// Screenshots may be attached only when the user explicitly enabled
/// screenshot sharing in privacy settings AND the selected provider declares
/// vision support. `include_screenshot` from the model is necessary but not
/// sufficient on its own.
pub fn should_attach_screenshot(config: &AppConfig, provider: &ProviderConfig) -> bool {
    config.privacy.share_screenshots && provider.vision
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
        assert_eq!(cfg.voice.tinyasr_languages, vec!["en".to_owned()]);
        assert_eq!(cfg.voice.tts_model, "tiny-ava");
        assert!(!cfg.voice.speak_replies);
        assert!(!cfg.voice.hands_free);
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
        assert_eq!(partial.voice.tinyasr_languages, vec!["en".to_owned()]);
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
        let (migrated, changed) = migrate_legacy_config(json);
        assert!(changed);
        assert!(!migrated.contains("input_model"));
        assert!(!migrated.contains("\"engine\""));
        assert!(!migrated.contains("cloud_provider"));
        let cfg: AppConfig = serde_json::from_str(&migrated).unwrap();
        assert_eq!(cfg.language, UiLanguage::Persian);
        assert_eq!(cfg.voice.tinyasr_languages, vec!["fa".to_owned()]);
        assert_eq!(cfg.active_provider, "commandcode");
        assert_eq!(cfg.active_key, "legacy");
        assert!(cfg.privacy.save_history);
        assert!(!cfg.privacy.show_logs);
        assert!(!cfg.ollama_enabled);
        assert!(
            !cfg.planner_target().is_none(),
            "active key from old config stays usable"
        );
        let saved = serde_json::to_string(&cfg).unwrap();
        assert!(!saved.contains("input_model"));
        assert!(!saved.contains("engine"));
        assert!(!saved.contains("cloud_provider"));
        assert!(!saved.contains("local_asr_url"));
    }

    #[test]
    fn legacy_cloud_and_apple_voice_configs_migrate_without_reset() {
        for (legacy, expected) in [
            (
                r#"{"input_model":"whisper-small","engine":"cloud","language":"en-US","cloud_provider":"openai","cloud_model":"whisper-1"}"#,
                "en",
            ),
            (
                r#"{"input_model":"apple","engine":"apple","language":"fa-IR"}"#,
                "fa",
            ),
            (
                r#"{"input_model":"nemotron-farsi","engine":"local","language":"ar-SA"}"#,
                "ar",
            ),
            (
                r#"{"input_model":"shenava-koochik","engine":"auto","language":"zh-CN"}"#,
                "zh",
            ),
        ] {
            let raw = format!(
                r#"{{"theme":"dark","language":"persian","active_provider":"commandcode","ollama_enabled":true,"voice":{legacy}}}"#
            );
            let (migrated, changed) = migrate_legacy_config(&raw);
            assert!(changed);
            let cfg: AppConfig = serde_json::from_str(&migrated).unwrap();
            assert_eq!(cfg.theme, ThemeMode::Dark);
            assert_eq!(cfg.language, UiLanguage::Persian);
            assert_eq!(cfg.active_provider, "commandcode");
            assert!(cfg.ollama_enabled);
            assert_eq!(cfg.voice.tinyasr_languages, vec![expected.to_owned()]);
            assert!(!migrated.contains("whisper"));
            assert!(!migrated.contains("apple"));
            assert!(!migrated.contains("nemotron"));
            assert!(!migrated.contains("shenava"));
        }
    }

    #[test]
    fn new_voice_config_roundtrips_without_legacy_keys() {
        let mut cfg = AppConfig::default();
        cfg.voice.tinyasr_languages = vec!["fa".to_owned(), "en".to_owned()];
        cfg.voice.speak_replies = true;
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);
        assert!(!json.contains("input_model"));
        assert!(!json.contains("cloud"));
        let (unchanged, changed) = migrate_legacy_config(&json);
        assert!(!changed);
        assert_eq!(unchanged, json);
    }

    #[test]
    fn onboarding_and_hotkey_defaults_and_resume_roundtrip() {
        let cfg = AppConfig::default();
        assert!(cfg.onboarding.version.is_empty());
        assert_eq!(cfg.onboarding.step, 0);
        assert_eq!(cfg.onboarding.voice_state, "pending");
        assert!(!cfg.hotkey.enabled);
        assert!(!cfg.onboarding.completed("1.0.0"));

        let mut cfg = cfg;
        cfg.onboarding.step = 2;
        cfg.onboarding.voice_state = "installed".to_owned();
        cfg.onboarding.languages = vec!["fa".to_owned(), "en".to_owned()];
        cfg.onboarding.shortcut_skipped = true;
        cfg.hotkey = crate::HotkeyConfig::control_option_c();
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);
        assert_eq!(back.onboarding.step, 2, "resumes at saved step");
        assert!(back.onboarding.voice_installed());
        assert_eq!(back.hotkey.display(), "⌃⌥C");

        let mut done = back.clone();
        done.onboarding.version = "1.0.0".to_owned();
        done.onboarding.step = 3;
        assert!(done.onboarding.completed("1.0.0"));
        // Upgrades must not replay onboarding or reset downloaded models.
        assert!(done.onboarding.completed("1.0.3"));

        // Old config without both new objects still deserializes and keeps fields.
        let old = r#"{"theme":"dark","language":"persian","voice":{"tinyasr_languages":["fa"],"tts_model":"tiny-ava","speak_replies":false}}"#;
        let parsed: AppConfig = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.theme, ThemeMode::Dark);
        assert_eq!(parsed.voice.tinyasr_languages, vec!["fa".to_owned()]);
        assert_eq!(parsed.onboarding.step, 0);
        assert!(!parsed.hotkey.enabled);
    }

    #[test]
    fn v100_config_upgrade_keeps_settings_voice_and_models_state() {
        let raw = r#"{
            "theme": "dark",
            "language": "persian",
            "active_provider": "commandcode",
            "active_key": "legacy",
            "providers": [{
                "id": "commandcode", "label": "CommandCode", "protocol": "openai",
                "base_url": "https://api.commandcode.ai/provider/v1",
                "model": "deepseek/deepseek-v4-flash",
                "keys": [{"id": "legacy", "title": "Primary key",
                    "base_url": "https://api.commandcode.ai/provider/v1",
                    "model": "deepseek/deepseek-v4-flash", "hint": "9X9X"}],
                "local": false
            }],
            "voice": {
                "tinyasr_languages": ["fa", "en"],
                "tts_model": "tiny-ava",
                "speak_replies": true
            },
            "mini": {"corner": "bottom_left", "position": {"x": 1561, "y": 156}},
            "mcp": {"enabled": true},
            "privacy": {"save_history": true, "show_logs": true},
            "launch_at_login": true,
            "ollama_enabled": false,
            "hotkey": {"enabled": true, "keycode": 8, "modifiers": 6},
            "onboarding": {
                "version": "1.0.0", "step": 3, "voice_state": "installed",
                "shortcut_skipped": false, "languages": ["fa", "en"]
            }
        }"#;
        let (migrated, changed) = migrate_legacy_config(raw);
        assert!(
            !changed,
            "v1.0.0 config must not be rewritten just for migration"
        );
        let cfg: AppConfig = serde_json::from_str(&migrated).unwrap();
        assert_eq!(cfg.theme, ThemeMode::Dark);
        assert_eq!(cfg.language, UiLanguage::Persian);
        assert_eq!(cfg.active_provider, "commandcode");
        assert_eq!(cfg.active_key, "legacy");
        assert_eq!(cfg.provider("commandcode").unwrap().keys[0].hint, "9X9X");
        assert_eq!(
            cfg.voice.tinyasr_languages,
            vec!["fa".to_owned(), "en".to_owned()]
        );
        assert_eq!(cfg.voice.tts_model, "tiny-ava");
        assert!(cfg.voice.speak_replies);
        assert!(!cfg.voice.hands_free);
        assert_eq!(cfg.mini.corner, MiniCorner::BottomLeft);
        assert_eq!(cfg.mini.position, Some(MiniPosition { x: 1561, y: 156 }));
        assert!(cfg.mcp.enabled);
        assert!(cfg.privacy.show_logs);
        assert!(!cfg.privacy.share_screenshots);
        assert!(cfg.launch_at_login);
        assert_eq!(cfg.hotkey.display(), "⌃⌥C");
        assert_eq!(cfg.onboarding.version, "1.0.0");
        assert_eq!(
            cfg.onboarding.languages,
            vec!["fa".to_owned(), "en".to_owned()]
        );
        assert_eq!(cfg.onboarding.voice_state, "installed");
        assert!(cfg.onboarding.completed("1.0.3"));
        assert!(cfg.providers.iter().all(|provider| !provider.vision));
    }

    #[test]
    fn gui_privacy_and_vision_default_off_and_gate_screenshots() {
        let cfg = AppConfig::default();
        assert!(!cfg.privacy.share_screenshots);
        assert!(cfg.providers.iter().all(|provider| !provider.vision));
        let provider = cfg.provider("openai").unwrap().clone();

        assert!(!should_attach_screenshot(&cfg, &provider));

        let mut share_only = cfg.clone();
        share_only.privacy.share_screenshots = true;
        let mut non_vision = provider.clone();
        non_vision.vision = false;
        // sharing on + provider vision off -> still no screenshots
        assert!(!should_attach_screenshot(&share_only, &non_vision));

        let mut vision_only = cfg.clone();
        vision_only.privacy.share_screenshots = false;
        let mut vision = provider.clone();
        vision.vision = true;
        // vision on + sharing off -> still no screenshots
        assert!(!should_attach_screenshot(&vision_only, &vision));

        share_only.privacy.share_screenshots = true;
        assert!(should_attach_screenshot(&share_only, &vision));

        let json = serde_json::to_string(&share_only).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert!(back.privacy.share_screenshots);
        assert!(back.provider("openai").unwrap().vision == false);
        // Old config without either field defaults both false.
        let old = r#"{"privacy":{"save_history":true},"providers":[{"id":"openai","label":"OpenAI","protocol":"openai","base_url":"https://api.openai.com/v1","model":"gpt-4o-mini"}]}"#;
        let parsed: AppConfig = serde_json::from_str(old).unwrap();
        assert!(!parsed.privacy.share_screenshots);
        assert!(!parsed.provider("openai").unwrap().vision);
    }
}
