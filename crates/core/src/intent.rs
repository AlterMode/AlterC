// SPDX-License-Identifier: AGPL-3.0-or-later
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

/// Explicit T2 planner response: the model names a registered workflow and
/// fills its slot values. The runner validates and executes the workflow;
/// nothing here is free-form shell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowIrResponse {
    /// Registered workflow id or one of its trigger phrases.
    pub workflow: String,
    #[serde(default)]
    pub slots: BTreeMap<String, SlotValue>,
    #[serde(default = "default_confidence")]
    pub confidence: f32,
}

fn default_confidence() -> f32 {
    1.0
}

impl WorkflowIrResponse {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let workflow = value
            .get("workflow")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("workflow_ir requires a non-empty `workflow` id or trigger")?
            .to_owned();
        let mut slots = BTreeMap::new();
        if let Some(obj) = value.get("slots") {
            let Some(map) = obj.as_object() else {
                return Err("workflow_ir `slots` must be an object".to_owned());
            };
            for (key, raw) in map {
                let slot = match raw {
                    Value::String(s) => SlotValue::Text(s.clone()),
                    Value::Number(n) => SlotValue::Number(
                        n.as_f64()
                            .ok_or_else(|| format!("slot `{key}` is not a finite number"))?,
                    ),
                    Value::Bool(b) => SlotValue::Bool(*b),
                    other => {
                        return Err(format!(
                            "slot `{key}` must be a string, number or boolean (got {other})"
                        ));
                    }
                };
                slots.insert(key.clone(), slot);
            }
        }
        let confidence = value
            .get("confidence")
            .and_then(Value::as_f64)
            .map(|c| c as f32)
            .unwrap_or(1.0);
        if !(0.0..=1.0).contains(&confidence) {
            return Err("workflow_ir `confidence` must be within 0..=1".to_owned());
        }
        if confidence < 0.5 {
            return Err(format!(
                "workflow_ir confidence {confidence} is below 0.5; use a UI tool instead of guessing"
            ));
        }
        Ok(Self {
            workflow,
            slots,
            confidence,
        })
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(raw)
            .map_err(|err| format!("invalid JSON for workflow_ir: {err}"))?;
        Self::from_value(&value)
    }

    pub fn slot_strings(&self) -> BTreeMap<String, String> {
        self.slots
            .iter()
            .map(|(key, value)| (key.clone(), value.as_text()))
            .collect()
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

    #[test]
    fn workflow_ir_requires_valid_workflow_slots_and_confidence() {
        let ir = WorkflowIrResponse::from_json(
            r#"{"workflow":"set-appearance-dark","slots":{"mode":"dark","retries":2,"confirmed":true},"confidence":0.9}"#,
        )
        .unwrap();
        assert_eq!(ir.workflow, "set-appearance-dark");
        assert_eq!(ir.slot_strings()["mode"], "dark");
        assert_eq!(ir.slot_strings()["retries"], "2");
        assert_eq!(ir.slot_strings()["confirmed"], "true");
        assert!(WorkflowIrResponse::from_json(r#"{"slots":{}}"#).is_err());
        assert!(WorkflowIrResponse::from_json(r#"{"workflow":"x","slots":[]}"#).is_err());
        assert!(WorkflowIrResponse::from_json(r#"{"workflow":"x","slots":{"a":{}}}"#).is_err());
        assert!(WorkflowIrResponse::from_json(r#"{"workflow":"x","confidence":1.5}"#).is_err());
        assert!(WorkflowIrResponse::from_json(r#"{"workflow":"x","confidence":0.2}"#).is_err());
    }
}
