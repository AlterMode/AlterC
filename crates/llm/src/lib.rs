//! LLM protocol adapters for AlterC.
//!
//! Two wire protocols cover the providers in v0.2:
//! - OpenAI-compatible Chat Completions (`/chat/completions`)
//! - Anthropic Messages (`/v1/messages`)
//!
//! Both are converted to the same small `Turn` list so the desktop agent can
//! run one tool loop regardless of the active provider.

use std::time::Duration;

use alterc_core::Protocol;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Turn {
    User(String),
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
    },
    ToolResult {
        tool_call_id: String,
        name: String,
        content: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelReply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
}

impl ModelReply {
    pub fn has_tools(&self) -> bool {
        !self.tool_calls.is_empty()
    }
}

pub struct Request<'a> {
    pub protocol: Protocol,
    pub provider_id: &'a str,
    pub base_url: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub system: &'a str,
    pub turns: &'a [Turn],
    pub tools: &'a [ToolSpec],
    pub session_id: &'a str,
}

pub fn endpoint(protocol: Protocol, base_url: &str) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Base URL is empty. Add one in Settings → Models & Providers.".to_owned());
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Base URL must start with http:// or https://.".to_owned());
    }
    match protocol {
        Protocol::OpenAi => {
            if base.ends_with("/chat/completions") {
                Ok(base.to_owned())
            } else if base.ends_with("/v1") {
                Ok(format!("{base}/chat/completions"))
            } else {
                Ok(format!("{base}/v1/chat/completions"))
            }
        }
        Protocol::Anthropic => {
            if base.ends_with("/v1/messages") {
                Ok(base.to_owned())
            } else if base.ends_with("/v1") {
                Ok(format!("{base}/messages"))
            } else {
                Ok(format!("{base}/v1/messages"))
            }
        }
    }
}

pub fn openai_payload(model: &str, system: &str, turns: &[Turn], tools: &[ToolSpec]) -> Value {
    let mut messages = vec![json!({"role": "system", "content": system})];
    for turn in turns {
        match turn {
            Turn::User(text) => messages.push(json!({"role": "user", "content": text})),
            Turn::Assistant { text, tool_calls } => {
                if tool_calls.is_empty() {
                    messages.push(json!({"role": "assistant", "content": text}));
                } else {
                    let calls: Vec<Value> = tool_calls
                        .iter()
                        .map(|call| {
                            json!({
                                "id": call.id,
                                "type": "function",
                                "function": {"name": call.name, "arguments": call.arguments}
                            })
                        })
                        .collect();
                    messages.push(json!({
                        "role": "assistant",
                        "content": if text.is_empty() { Value::Null } else { Value::String(text.clone()) },
                        "tool_calls": calls
                    }));
                }
            }
            Turn::ToolResult {
                tool_call_id,
                content,
                ..
            } => messages.push(json!({
                "role": "tool",
                "tool_call_id": tool_call_id,
                "content": content
            })),
        }
    }

    let mut body = json!({
        "model": model,
        "messages": messages
    });
    if !tools.is_empty() {
        let tool_values: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters
                    }
                })
            })
            .collect();
        body["tools"] = Value::Array(tool_values);
        body["tool_choice"] = Value::String("auto".to_owned());
    }
    body
}

fn push_anthropic_message(messages: &mut Vec<Value>, role: &str, blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages.last_mut() {
        let same_role = last.get("role").and_then(Value::as_str) == Some(role);
        if same_role {
            if let Some(existing) = last.get_mut("content").and_then(Value::as_array_mut) {
                existing.extend(blocks);
                return;
            }
        }
    }
    messages.push(json!({"role": role, "content": blocks}));
}

pub fn anthropic_payload(
    model: &str,
    system: &str,
    turns: &[Turn],
    tools: &[ToolSpec],
    max_tokens: u32,
) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    for turn in turns {
        match turn {
            Turn::User(text) => {
                push_anthropic_message(
                    &mut messages,
                    "user",
                    vec![json!({"type": "text", "text": text})],
                );
            }
            Turn::Assistant { text, tool_calls } => {
                let mut blocks: Vec<Value> = Vec::new();
                if !text.is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                for call in tool_calls {
                    let input: Value =
                        serde_json::from_str(&call.arguments).unwrap_or_else(|_| json!({}));
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": input
                    }));
                }
                push_anthropic_message(&mut messages, "assistant", blocks);
            }
            Turn::ToolResult {
                tool_call_id,
                content,
                ..
            } => {
                push_anthropic_message(
                    &mut messages,
                    "user",
                    vec![json!({
                        "type": "tool_result",
                        "tool_use_id": tool_call_id,
                        "content": content
                    })],
                );
            }
        }
    }

    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": system,
        "messages": messages
    });
    if !tools.is_empty() {
        let tool_values: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.parameters
                })
            })
            .collect();
        body["tools"] = Value::Array(tool_values);
    }
    body
}

pub fn parse_openai_reply(value: &Value) -> Result<ModelReply, String> {
    let message = value.pointer("/choices/0/message").ok_or_else(|| {
        format!(
            "Unexpected OpenAI response: {}",
            truncate(&value.to_string(), 300)
        )
    })?;

    let text = match message.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| {
                part.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| part.get("content").and_then(Value::as_str))
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };

    let mut tool_calls = Vec::new();
    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for (i, call) in calls.iter().enumerate() {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("call_{i}"));
            let function = call.get("function").unwrap_or(call);
            let Some(name) = function.get("name").and_then(Value::as_str) else {
                continue;
            };
            let arguments = match function.get("arguments") {
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
                None => "{}".to_owned(),
            };
            tool_calls.push(ToolCall {
                id,
                name: name.to_owned(),
                arguments,
            });
        }
    }

    Ok(ModelReply { text, tool_calls })
}

pub fn parse_anthropic_reply(value: &Value) -> Result<ModelReply, String> {
    let blocks = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!(
                "Unexpected Anthropic response: {}",
                truncate(&value.to_string(), 300)
            )
        })?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    if !text.is_empty() && !t.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(t);
                }
            }
            Some("tool_use") => {
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("toolu_{i}"));
                let Some(name) = block.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let arguments = match block.get("input") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => "{}".to_owned(),
                };
                tool_calls.push(ToolCall {
                    id,
                    name: name.to_owned(),
                    arguments,
                });
            }
            _ => {}
        }
    }
    Ok(ModelReply { text, tool_calls })
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// Run one completion turn.
pub async fn complete(req: &Request<'_>) -> Result<ModelReply, String> {
    if req.model.trim().is_empty() {
        return Err("Model name is empty. Add one in Settings → Models & Providers.".to_owned());
    }
    let url = endpoint(req.protocol, req.base_url)?;
    let (body, headers) = match req.protocol {
        Protocol::OpenAi => {
            let mut headers = HeaderMap::new();
            headers.insert(
                reqwest::header::AUTHORIZATION,
                HeaderValue::from_str(&format!("Bearer {}", req.api_key.trim()))
                    .map_err(|_| "API key contains invalid header characters.".to_owned())?,
            );
            if req.provider_id == "commandcode" {
                headers.insert(
                    HeaderName::from_static("commandcode-session-id"),
                    HeaderValue::from_str(req.session_id)
                        .map_err(|_| "Invalid session id header.".to_owned())?,
                );
            }
            (
                openai_payload(req.model, req.system, req.turns, req.tools),
                headers,
            )
        }
        Protocol::Anthropic => {
            let mut headers = HeaderMap::new();
            headers.insert(
                HeaderName::from_static("x-api-key"),
                HeaderValue::from_str(req.api_key.trim())
                    .map_err(|_| "API key contains invalid header characters.".to_owned())?,
            );
            headers.insert(
                HeaderName::from_static("anthropic-version"),
                HeaderValue::from_static("2023-06-01"),
            );
            (
                anthropic_payload(req.model, req.system, req.turns, req.tools, 2048),
                headers,
            )
        }
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client
        .post(&url)
        .headers(headers)
        .json(&body)
        .send()
        .await
        .map_err(|err| format!("Network error calling {url}: {err}"))?;
    let status = response.status();
    let raw = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "Provider returned HTTP {}: {}",
            status.as_u16(),
            truncate(&raw, 500)
        ));
    }
    let value: Value = serde_json::from_str(&raw).map_err(|err| {
        format!(
            "Provider returned invalid JSON ({err}): {}",
            truncate(&raw, 300)
        )
    })?;
    match req.protocol {
        Protocol::OpenAi => parse_openai_reply(&value),
        Protocol::Anthropic => parse_anthropic_reply(&value),
    }
}

pub fn audio_endpoint(base_url: &str) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Base URL is empty. Add one in Settings → Models & Providers.".to_owned());
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Base URL must start with http:// or https://.".to_owned());
    }
    if base.ends_with("/audio/transcriptions") {
        Ok(base.to_owned())
    } else if base.ends_with("/v1") {
        Ok(format!("{base}/audio/transcriptions"))
    } else {
        Ok(format!("{base}/v1/audio/transcriptions"))
    }
}

pub async fn transcribe_audio(
    provider_id: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
    session_id: &str,
    wav_path: &str,
) -> Result<String, String> {
    if model.trim().is_empty() {
        return Err("Transcription model is empty. Add one in Settings → Voice.".to_owned());
    }
    let url = audio_endpoint(base_url)?;
    let bytes = tokio::fs::read(wav_path)
        .await
        .map_err(|err| format!("Could not read recording {wav_path}: {err}"))?;
    let mut headers = HeaderMap::new();
    headers.insert(
        reqwest::header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
            .map_err(|_| "API key contains invalid header characters.".to_owned())?,
    );
    if provider_id == "commandcode" {
        headers.insert(
            HeaderName::from_static("commandcode-session-id"),
            HeaderValue::from_str(session_id)
                .map_err(|_| "Invalid session id header.".to_owned())?,
        );
    }
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name("alterc-voice.wav")
        .mime_str("audio/wav")
        .map_err(|err| format!("Multipart error: {err}"))?;
    let form = reqwest::multipart::Form::new()
        .text("model", model.trim().to_owned())
        .part("file", part);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client
        .post(&url)
        .headers(headers)
        .multipart(form)
        .send()
        .await
        .map_err(|err| format!("Network error calling {url}: {err}"))?;
    let status = response.status();
    let raw = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "Transcription endpoint returned HTTP {}: {}",
            status.as_u16(),
            truncate(&raw, 500)
        ));
    }
    let value: Value = serde_json::from_str(&raw).map_err(|err| {
        format!(
            "Transcription endpoint returned invalid JSON ({err}): {}",
            truncate(&raw, 300)
        )
    })?;
    let text = value.get("text").and_then(Value::as_str).ok_or_else(|| {
        format!(
            "Transcription response has no text: {}",
            truncate(&raw, 300)
        )
    })?;
    Ok(text.trim().to_owned())
}

fn validate_local_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Local model URL is empty. Set it in Settings → Voice.".to_owned());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Local model URL must start with http:// or https://.".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn local_text_from_response(status: reqwest::StatusCode, raw: &str) -> Result<String, String> {
    if !status.is_success() {
        return Err(format!(
            "Local transcription server returned HTTP {}: {}",
            status.as_u16(),
            truncate(raw, 500)
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(text) = value.get("text").and_then(Value::as_str) {
            return Ok(text.trim().to_owned());
        }
        if let Some(err) = value.get("error").and_then(|e| {
            e.as_str()
                .or_else(|| e.get("message").and_then(Value::as_str))
        }) {
            return Err(format!("Local transcription error: {err}"));
        }
    }
    Ok(trimmed.to_owned())
}

/// Send a recorded WAV to a local Persian ASR server. The reference server in
/// `scripts/mehdi/asr_server.py` wraps `mehdi-hf/nemotron-asr-streaming-farsi`
/// from Mehdi Allahyari; nothing leaves the machine.
pub async fn transcribe_local_audio(
    url: &str,
    _session_id: &str,
    wav_path: &str,
) -> Result<String, String> {
    let url = validate_local_url(url)?;
    let bytes = tokio::fs::read(wav_path)
        .await
        .map_err(|err| format!("Could not read recording {wav_path}: {err}"))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "audio/wav")
        .body(bytes)
        .send()
        .await
        .map_err(|err| {
        format!(
            "Could not reach local ASR server at {url}: {err}. Start scripts/mehdi/asr_server.py or pick another engine in Settings → Voice."
        )
    })?;
    let status = response.status();
    let raw = response.text().await.unwrap_or_default();
    local_text_from_response(status, &raw)
}

/// Ask the local tiny-ava (Mehdi Allahyari) TTS server for speech and play it
/// with macOS `afplay`. The server is expected to return WAV bytes.
pub async fn speak_local_tts(url: &str, text: &str, language: &str) -> Result<(), String> {
    let url = validate_local_url(url)?;
    if text.trim().is_empty() {
        return Ok(());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client
        .post(&url)
        .json(&json!({"text": text, "language": language}))
        .send()
        .await
        .map_err(|err| format!("Could not reach local TTS server at {url}: {err}"))?;
    let status = response.status();
    if !status.is_success() {
        let raw = response.text().await.unwrap_or_default();
        return Err(format!(
            "Local TTS server returned HTTP {}: {}",
            status.as_u16(),
            truncate(&raw, 300)
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("Could not read TTS audio: {err}"))?;
    if bytes.is_empty() {
        return Ok(());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("alterc-tts-{nanos}.wav"));
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|err| format!("Could not write TTS audio: {err}"))?;
    let quoted = path.to_string_lossy().replace('\'', "'\\''");
    let _ = tokio::process::Command::new("/bin/sh")
        .args(["-c", &format!("afplay '{quoted}'; rm -f '{quoted}'")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(())
}

/// Make a minimal real call to verify credentials, endpoint, and model.
pub async fn test_connection(
    protocol: Protocol,
    provider_id: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<String, String> {
    let turns = [Turn::User("Reply with exactly: OK".to_owned())];
    let reply = complete(&Request {
        protocol,
        provider_id,
        base_url,
        api_key,
        model,
        system: "You are a connectivity test. Answer briefly.",
        turns: &turns,
        tools: &[],
        session_id: "alterc-settings-test",
    })
    .await?;
    if reply.text.trim().is_empty() {
        Ok("Connected (empty text reply).".to_owned())
    } else {
        Ok(format!("Connected: {}", truncate(reply.text.trim(), 80)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "scan_window".to_owned(),
            description: "Scan a window".to_owned(),
            parameters: json!({"type":"object","properties":{"app":{"type":"string"}},"required":["app"]}),
        }]
    }

    #[test]
    fn builds_endpoints_without_duplicating_versions() {
        assert_eq!(
            endpoint(Protocol::OpenAi, "https://api.openai.com/v1").unwrap(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            endpoint(Protocol::OpenAi, "https://opencode.ai/inference/openai/v1").unwrap(),
            "https://opencode.ai/inference/openai/v1/chat/completions"
        );
        assert_eq!(
            endpoint(Protocol::OpenAi, "https://api.commandcode.ai/provider/v1").unwrap(),
            "https://api.commandcode.ai/provider/v1/chat/completions"
        );
        assert_eq!(
            endpoint(Protocol::OpenAi, "https://example.com").unwrap(),
            "https://example.com/v1/chat/completions"
        );
        assert_eq!(
            endpoint(Protocol::Anthropic, "https://api.anthropic.com").unwrap(),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            endpoint(Protocol::Anthropic, "https://api.commandcode.ai/provider").unwrap(),
            "https://api.commandcode.ai/provider/v1/messages"
        );
        assert!(endpoint(Protocol::OpenAi, "ftp://bad").is_err());
        assert_eq!(
            audio_endpoint("https://api.openai.com/v1").unwrap(),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            audio_endpoint("https://opencode.ai/inference/openai/v1").unwrap(),
            "https://opencode.ai/inference/openai/v1/audio/transcriptions"
        );
    }

    #[test]
    fn openai_payload_has_tools_and_tool_history() {
        let turns = vec![
            Turn::User("scan Finder".to_owned()),
            Turn::Assistant {
                text: String::new(),
                tool_calls: vec![ToolCall {
                    id: "call_1".to_owned(),
                    name: "scan_window".to_owned(),
                    arguments: r#"{"app":"Finder"}"#.to_owned(),
                }],
            },
            Turn::ToolResult {
                tool_call_id: "call_1".to_owned(),
                name: "scan_window".to_owned(),
                content: "3 elements".to_owned(),
            },
        ];
        let body = openai_payload("gpt-test", "You are AlterC", &turns, &tools());
        assert_eq!(body["model"], "gpt-test");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "user");
        assert_eq!(
            body["messages"][2]["tool_calls"][0]["function"]["name"],
            "scan_window"
        );
        assert_eq!(body["messages"][3]["role"], "tool");
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tool_choice"], "auto");
    }

    #[test]
    fn anthropic_payload_merges_tool_results_into_user_turns() {
        let turns = vec![
            Turn::User("do it".to_owned()),
            Turn::Assistant {
                text: "Working".to_owned(),
                tool_calls: vec![
                    ToolCall {
                        id: "toolu_1".to_owned(),
                        name: "scan_window".to_owned(),
                        arguments: r#"{"app":"Finder"}"#.to_owned(),
                    },
                    ToolCall {
                        id: "toolu_2".to_owned(),
                        name: "scan_window".to_owned(),
                        arguments: r#"{"app":"AlterC"}"#.to_owned(),
                    },
                ],
            },
            Turn::ToolResult {
                tool_call_id: "toolu_1".to_owned(),
                name: "scan_window".to_owned(),
                content: "a".to_owned(),
            },
            Turn::ToolResult {
                tool_call_id: "toolu_2".to_owned(),
                name: "scan_window".to_owned(),
                content: "b".to_owned(),
            },
        ];
        let body = anthropic_payload("claude-test", "You are AlterC", &turns, &tools(), 1024);
        assert_eq!(body["system"], "You are AlterC");
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(body["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(body["messages"][1]["content"][1]["input"]["app"], "Finder");
        assert_eq!(body["messages"][2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn parses_openai_text_and_tool_calls() {
        let value = json!({
            "choices": [{
                "message": {
                    "content": null,
                    "tool_calls": [{
                        "id": "call_abc",
                        "type": "function",
                        "function": {"name": "scan_window", "arguments": "{\"app\":\"Finder\"}"}
                    }]
                }
            }]
        });
        let reply = parse_openai_reply(&value).unwrap();
        assert!(reply.text.is_empty());
        assert_eq!(reply.tool_calls[0].id, "call_abc");
        assert_eq!(reply.tool_calls[0].name, "scan_window");
        assert!(parse_openai_reply(&json!({"error": "bad"})).is_err());
    }

    #[test]
    fn parses_anthropic_text_and_tool_use() {
        let value = json!({
            "content": [
                {"type": "text", "text": "I will scan it."},
                {"type": "tool_use", "id": "toolu_1", "name": "scan_window", "input": {"app": "Finder"}}
            ]
        });
        let reply = parse_anthropic_reply(&value).unwrap();
        assert_eq!(reply.text, "I will scan it.");
        assert_eq!(reply.tool_calls[0].name, "scan_window");
        assert_eq!(reply.tool_calls[0].arguments, "{\"app\":\"Finder\"}");
    }
}
