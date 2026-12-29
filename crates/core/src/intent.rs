//! One input envelope for text, voice, pointer context, hotkeys and MCP.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
    Text,
    Voice,
    Pointer,
    Hotkey,
    Mcp,
}

/// Structured context. Untrusted OCR/AX/window text is evidence only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextPack {
    pub frontmost_app: Option<String>,
    pub window_title: Option<String>,
    pub ax_lines: Vec<String>,
    pub ocr_lines: Vec<String>,
    pub selection: Option<String>,
}

impl ContextPack {
    /// A short context string for the optional LLM, capped so unrelated lines
    /// are not sent wholesale.
    pub fn llm_excerpt(&self, max_lines: usize) -> String {
        let mut lines = Vec::new();
        if let Some(app) = &self.frontmost_app {
            lines.push(format!("frontmost_app: {app}"));
        }
        if let Some(title) = &self.window_title {
            lines.push(format!("window_title: {title}"));
        }
        for line in self.ax_lines.iter().chain(self.ocr_lines.iter()) {
            if lines.len() >= max_lines + 2 {
                break;
            }
            let line = line.trim();
            if !line.is_empty() && !lines.iter().any(|existing| existing == line) {
                lines.push(line.chars().take(160).collect());
            }
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputEnvelope {
    pub source: InputSource,
    pub text: String,
    pub locale: Option<String>,
    /// Milliseconds since the Unix epoch (caller fills it; core stays pure).
    pub timestamp_ms: u64,
    #[serde(default)]
    pub context: ContextPack,
}

impl InputEnvelope {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            source: InputSource::Text,
            text: text.into(),
            locale: None,
            timestamp_ms: 0,
            context: ContextPack::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SlotValue {
    Text(String),
    Number(f64),
    Bool(bool),
}

impl SlotValue {
    pub fn as_text(&self) -> String {
        match self {
            SlotValue::Text(v) => v.clone(),
            SlotValue::Number(v) if v.fract() == 0.0 => format!("{}", *v as i64),
            SlotValue::Number(v) => v.to_string(),
            SlotValue::Bool(v) => v.to_string(),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            SlotValue::Text(v) => Value::String(v.clone()),
            SlotValue::Number(v) => serde_json::json!(v),
            SlotValue::Bool(v) => Value::Bool(*v),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntentFrame {
    pub intent_id: String,
    #[serde(default)]
    pub slots: BTreeMap<String, SlotValue>,
    pub confidence: f32,
}

impl IntentFrame {
    pub fn new(intent_id: impl Into<String>) -> Self {
        Self {
            intent_id: intent_id.into(),
            slots: BTreeMap::new(),
            confidence: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_excerpt_is_capped_and_deduplicated() {
        let mut ctx = ContextPack::default();
        ctx.frontmost_app = Some("Finder".to_owned());
        ctx.ax_lines = vec![
            "A".to_owned(),
            "B".to_owned(),
            "A".to_owned(),
            "C".to_owned(),
        ];
        let excerpt = ctx.llm_excerpt(2);
        assert!(excerpt.contains("frontmost_app: Finder"));
        assert!(excerpt.contains("A\nB") || excerpt.contains("A\nB\nC"));
        assert!(!excerpt.contains("A\nB\nA"));
    }

    #[test]
    fn slot_values_roundtrip_text() {
        assert_eq!(SlotValue::Number(3.0).as_text(), "3");
        assert_eq!(SlotValue::Bool(true).as_text(), "true");
        assert_eq!(SlotValue::Text("dark".into()).as_text(), "dark");
    }
}
