// SPDX-License-Identifier: AGPL-3.0-or-later
//! LLM protocol adapters for AlterC.
//!
//! Two wire protocols cover the providers in v0.2:
//! - OpenAI-compatible Chat Completions (`/chat/completions`)
//! - Anthropic Messages (`/v1/messages`)
//!
//! Both are converted to the same small `Turn` list so the desktop agent can
//! run one tool loop regardless of the active provider.

use std::time::{Duration, Instant};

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

/// Provider-reported token usage. Fields stay optional because some
/// OpenAI-compatible endpoints omit usage entirely; never invent numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
}

impl TokenUsage {
    pub fn total(&self) -> Option<u64> {
        self.total_tokens
            .or_else(|| match (self.prompt_tokens, self.completion_tokens) {
                (Some(p), Some(c)) => Some(p + c),
                _ => None,
            })
    }

    fn merge(&mut self, other: TokenUsage) {
        if other.prompt_tokens.is_some() {
            self.prompt_tokens = other.prompt_tokens;
        }
        if other.completion_tokens.is_some() {
            self.completion_tokens = other.completion_tokens;
        }
        if other.total_tokens.is_some() {
            self.total_tokens = other.total_tokens;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelReply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    /// Provider-reported token usage when the endpoint includes it.
    pub usage: Option<TokenUsage>,
    /// Time to first streamed model delta (text or tool call). `None` for
    /// non-streaming replies; non-streaming benchmark callers use `elapsed_ms`.
    pub ttft_ms: Option<u64>,
    /// Total wall time for the provider call.
    pub elapsed_ms: Option<u64>,
}

fn usage_from_object(obj: &Value) -> TokenUsage {
    let num = |key: &str| obj.get(key).and_then(Value::as_u64);
    TokenUsage {
        prompt_tokens: num("input_tokens").or_else(|| num("prompt_tokens")),
        completion_tokens: num("output_tokens").or_else(|| num("completion_tokens")),
        total_tokens: num("total_tokens"),
    }
}

/// Parse OpenAI's `usage` object (stream final chunk or non-streaming root).
pub fn parse_openai_usage(value: &Value) -> Option<TokenUsage> {
    let obj = value.get("usage")?;
    if !obj.is_object() {
        return None;
    }
    let usage = usage_from_object(obj);
    (usage.prompt_tokens.is_some()
        || usage.completion_tokens.is_some()
        || usage.total_tokens.is_some())
    .then_some(usage)
}

/// Parse Anthropic's root `usage` object (non-streaming response).
pub fn parse_anthropic_usage(value: &Value) -> Option<TokenUsage> {
    let obj = value.get("usage")?;
    if !obj.is_object() {
        return None;
    }
    let usage = usage_from_object(obj);
    (usage.prompt_tokens.is_some()
        || usage.completion_tokens.is_some()
        || usage.total_tokens.is_some())
    .then_some(usage)
}

fn anthropic_stream_usage(value: &Value) -> Option<TokenUsage> {
    match value.get("type").and_then(Value::as_str)? {
        "message_start" => value.pointer("/message/usage").map(usage_from_object),
        "message_delta" => value.get("usage").map(usage_from_object),
        _ => None,
    }
}

fn merge_usage(slot: &mut Option<TokenUsage>, incoming: Option<TokenUsage>) {
    let Some(incoming) = incoming else { return };
    if incoming.prompt_tokens.is_none()
        && incoming.completion_tokens.is_none()
        && incoming.total_tokens.is_none()
    {
        return;
    }
    match slot {
        Some(existing) => existing.merge(incoming),
        None => *slot = Some(incoming),
    }
}

/// True when an SSE event carries a non-empty model delta (text or tool call).
fn has_model_delta(protocol: Protocol, value: &Value) -> bool {
    match protocol {
        Protocol::OpenAi => value
            .pointer("/choices/0/delta")
            .map(|delta| {
                delta
                    .get("content")
                    .and_then(Value::as_str)
                    .map(|text| !text.is_empty())
                    .unwrap_or(false)
                    || delta
                        .get("tool_calls")
                        .and_then(Value::as_array)
                        .map(|calls| !calls.is_empty())
                        .unwrap_or(false)
            })
            .unwrap_or(false),
        Protocol::Anthropic => match value.get("type").and_then(Value::as_str) {
            Some("content_block_delta") => {
                value
                    .pointer("/delta/text")
                    .and_then(Value::as_str)
                    .map(|text| !text.is_empty())
                    .unwrap_or(false)
                    || value
                        .pointer("/delta/partial_json")
                        .and_then(Value::as_str)
                        .map(|text| !text.is_empty())
                        .unwrap_or(false)
            }
            Some("content_block_start") => {
                let block = value.get("content_block");
                block
                    .and_then(|b| b.get("text"))
                    .and_then(Value::as_str)
                    .map(|text| !text.is_empty())
                    .unwrap_or(false)
                    || block.and_then(|b| b.get("type")).and_then(Value::as_str) == Some("tool_use")
            }
            _ => false,
        },
    }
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

    Ok(ModelReply {
        text,
        tool_calls,
        usage: parse_openai_usage(value),
        ttft_ms: None,
        elapsed_ms: None,
    })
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
    Ok(ModelReply {
        text,
        tool_calls,
        usage: parse_anthropic_usage(value),
        ttft_ms: None,
        elapsed_ms: None,
    })
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// Build the JSON body and headers for either wire protocol. `stream` asks the
/// provider for Server-Sent Events; the non-streaming path keeps the same body.
fn request_parts(
    req: &Request<'_>,
    stream: bool,
    include_usage: bool,
) -> Result<(Value, HeaderMap), String> {
    let (mut body, headers) = match req.protocol {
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
    if stream && let Some(obj) = body.as_object_mut() {
        obj.insert("stream".to_owned(), Value::Bool(true));
        if include_usage && req.protocol == Protocol::OpenAi {
            obj.insert("stream_options".to_owned(), json!({"include_usage": true}));
        }
    }
    Ok((body, headers))
}

fn validate_request(req: &Request<'_>) -> Result<String, String> {
    if req.model.trim().is_empty() {
        return Err("Model name is empty. Add one in Settings → Models & Providers.".to_owned());
    }
    endpoint(req.protocol, req.base_url)
}

/// Run one completion turn.
pub async fn complete(req: &Request<'_>) -> Result<ModelReply, String> {
    let started = Instant::now();
    let url = validate_request(req)?;
    let (body, headers) = request_parts(req, false, false)?;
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
    let mut reply = match req.protocol {
        Protocol::OpenAi => parse_openai_reply(&value)?,
        Protocol::Anthropic => parse_anthropic_reply(&value)?,
    };
    reply.elapsed_ms = Some(started.elapsed().as_millis() as u64);
    Ok(reply)
}

#[derive(Default)]
struct StreamToolCall {
    id: String,
    name: String,
    /// Partial JSON fragments from OpenAI `function.arguments` deltas.
    arguments: String,
    /// Anthropic `input_json_delta` fragments.
    partial_json: String,
    /// Anthropic sends the initial tool input object in content_block_start.
    initial_input: Option<Value>,
}

impl StreamToolCall {
    fn finish(self, index: usize) -> ToolCall {
        let arguments = if !self.partial_json.is_empty() {
            self.partial_json
        } else if self.arguments.is_empty() {
            self.initial_input
                .map(|value| value.to_string())
                .unwrap_or_else(|| "{}".to_owned())
        } else {
            self.arguments
        };
        ToolCall {
            id: if self.id.is_empty() {
                format!("call_{index}")
            } else {
                self.id
            },
            name: self.name,
            arguments,
        }
    }
}

fn push_openai_stream_value(
    value: &Value,
    calls: &mut Vec<StreamToolCall>,
    text: &mut String,
    on_delta: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if let Some(err) = value.get("error") {
        return Err(format!(
            "Provider stream error: {}",
            truncate(&err.to_string(), 400)
        ));
    }
    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for choice in choices {
        let Some(delta) = choice.get("delta").or_else(|| choice.get("message")) else {
            continue;
        };
        let content = match delta.get("content") {
            Some(Value::String(s)) => Some(s.as_str()),
            Some(Value::Array(parts)) => {
                // Some compatible servers stream content as an array of text parts.
                let mut piece = String::new();
                for part in parts {
                    if let Some(s) = part
                        .get("text")
                        .and_then(Value::as_str)
                        .or_else(|| part.get("content").and_then(Value::as_str))
                    {
                        piece.push_str(s);
                    }
                }
                if piece.is_empty() {
                    None
                } else {
                    text.push_str(&piece);
                    on_delta(&piece);
                    None
                }
            }
            _ => None,
        };
        if let Some(piece) = content
            && !piece.is_empty()
        {
            text.push_str(piece);
            on_delta(piece);
        }
        if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for (pos, call) in tool_calls.iter().enumerate() {
                let index = call
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|i| i as usize)
                    .unwrap_or(pos);
                while calls.len() <= index {
                    calls.push(StreamToolCall::default());
                }
                let slot = &mut calls[index];
                if let Some(id) = call.get("id").and_then(Value::as_str)
                    && !id.is_empty()
                    && slot.id.is_empty()
                {
                    slot.id = id.to_owned();
                }
                let function = call.get("function").unwrap_or(call);
                if let Some(name) = function.get("name").and_then(Value::as_str) {
                    if slot.name.is_empty() {
                        slot.name = name.to_owned();
                    } else if !name.is_empty() && slot.name != name && !slot.name.ends_with(name) {
                        // A few proxies repeat or split the function name across chunks.
                        slot.name.push_str(name);
                    }
                }
                match function.get("arguments") {
                    Some(Value::String(s)) => slot.arguments.push_str(s),
                    Some(Value::Null) | None => {}
                    Some(other) => slot.arguments.push_str(&other.to_string()),
                }
            }
        }
    }
    Ok(())
}

fn push_anthropic_stream_value(
    value: &Value,
    calls: &mut Vec<Option<StreamToolCall>>,
    text: &mut String,
    on_delta: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "content_block_start" => {
            let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            while calls.len() <= index {
                calls.push(None);
            }
            if let Some(block) = value.get("content_block") {
                match block.get("type").and_then(Value::as_str) {
                    Some("tool_use") => {
                        let mut call = StreamToolCall::default();
                        if let Some(id) = block.get("id").and_then(Value::as_str) {
                            call.id = id.to_owned();
                        }
                        if let Some(name) = block.get("name").and_then(Value::as_str) {
                            call.name = name.to_owned();
                        }
                        call.initial_input = block.get("input").cloned();
                        calls[index] = Some(call);
                    }
                    Some("text") => {
                        if let Some(initial) = block.get("text").and_then(Value::as_str)
                            && !initial.is_empty()
                        {
                            text.push_str(initial);
                            on_delta(initial);
                        }
                    }
                    _ => {}
                }
            }
        }
        "content_block_delta" => {
            let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            let Some(delta) = value.get("delta") else {
                return Ok(());
            };
            match delta.get("type").and_then(Value::as_str) {
                Some("text_delta") => {
                    if let Some(piece) = delta.get("text").and_then(Value::as_str)
                        && !piece.is_empty()
                    {
                        text.push_str(piece);
                        on_delta(piece);
                    }
                }
                Some("input_json_delta") => {
                    if let Some(piece) = delta.get("partial_json").and_then(Value::as_str) {
                        while calls.len() <= index {
                            calls.push(None);
                        }
                        let slot = calls[index].get_or_insert_with(StreamToolCall::default);
                        slot.partial_json.push_str(piece);
                    }
                }
                _ => {}
            }
        }
        "error" => {
            let message = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| value.to_string());
            return Err(format!(
                "Provider stream error: {}",
                truncate(&message, 400)
            ));
        }
        _ => {}
    }
    Ok(())
}

/// Stream one completion turn. Text deltas are forwarded to `on_delta` as they
/// arrive; tool-call fragments are accumulated and returned as a normal
/// `ModelReply` once the stream ends. `usage` is filled when the provider sends
/// it (OpenAI via `stream_options.include_usage`, Anthropic in
/// `message_start`/`message_delta`), and `ttft_ms` is measured to the first
/// non-empty model delta. Requests that reject `stream_options` retry once
/// without it; 4xx responses fall back to the classic JSON response path.
pub async fn complete_streaming(
    req: &Request<'_>,
    mut on_delta: impl FnMut(&str),
) -> Result<ModelReply, String> {
    let url = validate_request(req)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let started = Instant::now();
    let mut include_usage = req.protocol == Protocol::OpenAi;

    loop {
        let (body, headers) = request_parts(req, true, include_usage)?;
        let response = client
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|err| format!("Network error calling {url}: {err}"))?;
        let status = response.status();
        if !status.is_success() {
            let raw = response.text().await.unwrap_or_default();
            if include_usage && matches!(status.as_u16(), 400 | 404 | 415 | 422) {
                // Some OpenAI-compatible servers reject stream_options; retry
                // the same streaming call without the usage option first.
                include_usage = false;
                continue;
            }
            if matches!(status.as_u16(), 400 | 404 | 408 | 415 | 422 | 501) {
                // Some OpenAI-compatible proxies do not implement stream=true.
                // Fall back to the classic JSON response path.
                let reply = complete(req).await?;
                if !reply.text.is_empty() {
                    on_delta(&reply.text);
                }
                let elapsed = started.elapsed().as_millis() as u64;
                return Ok(ModelReply {
                    ttft_ms: Some(elapsed),
                    elapsed_ms: Some(elapsed),
                    ..reply
                });
            }
            return Err(format!(
                "Provider returned HTTP {}: {}",
                status.as_u16(),
                truncate(&raw, 500)
            ));
        }

        let is_sse = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.to_ascii_lowercase().contains("text/event-stream"))
            .unwrap_or(false);
        if !is_sse {
            let raw = response.text().await.unwrap_or_default();
            let value: Value = serde_json::from_str(&raw).map_err(|err| {
                format!(
                    "Provider returned invalid JSON ({err}): {}",
                    truncate(&raw, 300)
                )
            })?;
            let mut reply = match req.protocol {
                Protocol::OpenAi => parse_openai_reply(&value)?,
                Protocol::Anthropic => parse_anthropic_reply(&value)?,
            };
            if !reply.text.is_empty() {
                on_delta(&reply.text);
            }
            let elapsed = started.elapsed().as_millis() as u64;
            reply.ttft_ms = Some(elapsed);
            reply.elapsed_ms = Some(elapsed);
            return Ok(reply);
        }

        let mut response = response;
        let mut buffer: Vec<u8> = Vec::new();
        let mut saw_event = false;
        let mut saw_done = false;
        let mut openai_calls: Vec<StreamToolCall> = Vec::new();
        let mut anthropic_calls: Vec<Option<StreamToolCall>> = Vec::new();
        let mut text = String::new();
        let mut ttft_ms: Option<u64> = None;
        let mut usage: Option<TokenUsage> = None;

        let process_line = |line: &str,
                            text: &mut String,
                            openai_calls: &mut Vec<StreamToolCall>,
                            anthropic_calls: &mut Vec<Option<StreamToolCall>>,
                            saw_event: &mut bool,
                            saw_done: &mut bool,
                            ttft_ms: &mut Option<u64>,
                            usage: &mut Option<TokenUsage>,
                            on_delta: &mut dyn FnMut(&str)|
         -> Result<bool, String> {
            let trimmed = line.trim_end_matches('\r');
            if trimmed.is_empty() || trimmed.starts_with(':') || trimmed.starts_with("event:") {
                return Ok(false);
            }
            let Some(data) = trimmed.strip_prefix("data:") else {
                return Ok(false);
            };
            let data = data.trim();
            if data.is_empty() {
                return Ok(false);
            }
            if data == "[DONE]" {
                *saw_done = true;
                return Ok(true);
            }
            *saw_event = true;
            let value: Value = serde_json::from_str(data)
                .map_err(|err| format!("Invalid stream event ({err}): {}", truncate(data, 200)))?;
            if ttft_ms.is_none() && has_model_delta(req.protocol, &value) {
                *ttft_ms = Some(started.elapsed().as_millis() as u64);
            }
            match req.protocol {
                Protocol::OpenAi => {
                    push_openai_stream_value(&value, openai_calls, text, on_delta)?;
                    merge_usage(usage, parse_openai_usage(&value));
                }
                Protocol::Anthropic => {
                    merge_usage(usage, anthropic_stream_usage(&value));
                    push_anthropic_stream_value(&value, anthropic_calls, text, on_delta)?;
                }
            }
            Ok(false)
        };

        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| format!("Network error reading stream from {url}: {err}"))?
        {
            buffer.extend_from_slice(&chunk);
            while let Some(pos) = buffer.iter().position(|byte| *byte == b'\n') {
                let line_bytes: Vec<u8> = buffer.drain(..=pos).collect();
                let line =
                    String::from_utf8_lossy(&line_bytes[..line_bytes.len().saturating_sub(1)]);
                let done = process_line(
                    &line,
                    &mut text,
                    &mut openai_calls,
                    &mut anthropic_calls,
                    &mut saw_event,
                    &mut saw_done,
                    &mut ttft_ms,
                    &mut usage,
                    &mut on_delta,
                )?;
                if done {
                    break;
                }
            }
            if saw_done {
                break;
            }
        }
        if !saw_done && !buffer.is_empty() {
            let line = String::from_utf8_lossy(&buffer);
            process_line(
                &line,
                &mut text,
                &mut openai_calls,
                &mut anthropic_calls,
                &mut saw_event,
                &mut saw_done,
                &mut ttft_ms,
                &mut usage,
                &mut on_delta,
            )?;
        }
        if !saw_event && !saw_done {
            return Err(
                "Provider returned an empty event stream. Check the model name and provider."
                    .to_owned(),
            );
        }

        let tool_calls: Vec<ToolCall> = match req.protocol {
            Protocol::OpenAi => openai_calls
                .into_iter()
                .enumerate()
                .filter(|(_, call)| !call.name.is_empty())
                .map(|(index, call)| call.finish(index))
                .collect(),
            Protocol::Anthropic => anthropic_calls
                .into_iter()
                .enumerate()
                .filter_map(|(index, call)| {
                    call.filter(|c| !c.name.is_empty())
                        .map(|call| call.finish(index))
                })
                .collect(),
        };
        return Ok(ModelReply {
            text,
            tool_calls,
            usage,
            ttft_ms,
            elapsed_ms: Some(started.elapsed().as_millis() as u64),
        });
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

/// List locally installed Ollama models. `base_url` is the OpenAI-compatible
/// URL AlterC uses for chat (default `http://127.0.0.1:11434/v1`); Ollama's
/// tag endpoint lives one level up at `/api/tags`.
pub async fn ollama_models(base_url: &str) -> Result<Vec<String>, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Ollama URL is empty.".to_owned());
    }
    let root = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let url = format!("{root}/api/tags");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|err| format!("Could not create HTTP client: {err}"))?;
    let response = client.get(&url).send().await.map_err(|err| {
        format!("Ollama is not reachable at {root} ({err}). Start it with `ollama serve`.")
    })?;
    let status = response.status();
    let raw = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "Ollama returned HTTP {}: {}",
            status.as_u16(),
            truncate(&raw, 200)
        ));
    }
    let value: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("Ollama /api/tags returned invalid JSON: {err}"))?;
    let mut names: Vec<String> = value
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    model
                        .get("name")
                        .or_else(|| model.get("model"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    Ok(names)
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

    #[test]
    fn accumulates_openai_stream_text_and_tool_deltas() {
        let chunks = [
            json!({"choices":[{"delta":{"role":"assistant","content":"Checking "}}]}),
            json!({"choices":[{"delta":{"content":"Finder."}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"scan_window","arguments":"{\"app\":"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"Finder\"}"}}]}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]}),
        ];
        let mut calls: Vec<StreamToolCall> = Vec::new();
        let mut text = String::new();
        let mut deltas: Vec<String> = Vec::new();
        let mut on_delta = |delta: &str| deltas.push(delta.to_owned());
        for chunk in &chunks {
            push_openai_stream_value(chunk, &mut calls, &mut text, &mut on_delta).unwrap();
        }
        assert_eq!(text, "Checking Finder.");
        assert_eq!(deltas, vec!["Checking ", "Finder."]);
        let finished: Vec<ToolCall> = calls
            .into_iter()
            .enumerate()
            .map(|(index, call)| call.finish(index))
            .collect();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].id, "call_1");
        assert_eq!(finished[0].name, "scan_window");
        assert_eq!(finished[0].arguments, "{\"app\":\"Finder\"}");
    }

    #[test]
    fn accumulates_anthropic_stream_tool_input() {
        let events = [
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Opening."}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"click_text","input":{}}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"text\":\"Light\"}"}}),
            json!({"type":"content_block_stop","index":1}),
        ];
        let mut calls: Vec<Option<StreamToolCall>> = Vec::new();
        let mut text = String::new();
        let mut deltas: Vec<String> = Vec::new();
        let mut on_delta = |delta: &str| deltas.push(delta.to_owned());
        for event in &events {
            push_anthropic_stream_value(event, &mut calls, &mut text, &mut on_delta).unwrap();
        }
        assert_eq!(text, "Opening.");
        assert_eq!(deltas, vec!["Opening."]);
        let finished: Vec<ToolCall> = calls
            .into_iter()
            .enumerate()
            .filter_map(|(index, call)| {
                call.filter(|c| !c.name.is_empty()).map(|c| c.finish(index))
            })
            .collect();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].id, "toolu_1");
        assert_eq!(finished[0].name, "click_text");
        assert_eq!(finished[0].arguments, "{\"text\":\"Light\"}");
    }

    #[test]
    fn anthropic_stream_uses_initial_input_when_no_partials_arrive() {
        let events = [
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_2","name":"scan_window","input":{"app":"Finder"}}}),
            json!({"type":"content_block_stop","index":1}),
        ];
        let mut calls: Vec<Option<StreamToolCall>> = Vec::new();
        let mut text = String::new();
        let mut on_delta = |_: &str| {};
        for event in &events {
            push_anthropic_stream_value(event, &mut calls, &mut text, &mut on_delta).unwrap();
        }
        let finished: Vec<ToolCall> = calls
            .into_iter()
            .enumerate()
            .filter_map(|(index, call)| {
                call.filter(|c| !c.name.is_empty()).map(|c| c.finish(index))
            })
            .collect();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].arguments, "{\"app\":\"Finder\"}");
    }

    #[tokio::test]
    async fn streams_openai_sse_over_http() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = [0u8; 2048];
            let _ = stream.read(&mut head);
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
                "data: [DONE]\n\n"
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
            stream.flush().unwrap();
        });
        let turns = vec![Turn::User("hi".to_owned())];
        let req = Request {
            protocol: Protocol::OpenAi,
            provider_id: "mock",
            base_url: &format!("http://{addr}/v1"),
            api_key: "test",
            model: "mock-model",
            system: "test",
            turns: &turns,
            tools: &[],
            session_id: "test",
        };
        let mut deltas: Vec<String> = Vec::new();
        let reply = complete_streaming(&req, |delta| deltas.push(delta.to_owned()))
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(reply.text, "Hello");
        assert_eq!(deltas, vec!["Hel", "lo"]);
        assert!(reply.tool_calls.is_empty());
    }

    #[test]
    fn parses_usage_and_stream_timing_helpers() {
        let openai = json!({"choices":[],"usage":{"prompt_tokens":120,"completion_tokens":30,"total_tokens":150}});
        let usage = parse_openai_usage(&openai).unwrap();
        assert_eq!(usage.prompt_tokens, Some(120));
        assert_eq!(usage.completion_tokens, Some(30));
        assert_eq!(usage.total(), Some(150));
        let anthropic = json!({"content":[],"usage":{"input_tokens":90,"output_tokens":12}});
        let usage = parse_anthropic_usage(&anthropic).unwrap();
        assert_eq!(usage.prompt_tokens, Some(90));
        assert_eq!(usage.total(), Some(102));
        let mut merged: Option<TokenUsage> = None;
        merge_usage(
            &mut merged,
            anthropic_stream_usage(
                &json!({"type":"message_start","message":{"usage":{"input_tokens":90}}}),
            ),
        );
        merge_usage(
            &mut merged,
            anthropic_stream_usage(&json!({"type":"message_delta","usage":{"output_tokens":12}})),
        );
        let merged = merged.unwrap();
        assert_eq!(merged.prompt_tokens, Some(90));
        assert_eq!(merged.completion_tokens, Some(12));
        assert!(has_model_delta(
            Protocol::OpenAi,
            &json!({"choices":[{"delta":{"content":"Hi"}}]})
        ));
        assert!(!has_model_delta(
            Protocol::OpenAi,
            &json!({"choices":[{"delta":{"role":"assistant","content":""}}]})
        ));
        assert!(has_model_delta(
            Protocol::OpenAi,
            &json!({"choices":[{"delta":{"tool_calls":[{"index":0}]}}]})
        ));
        assert!(has_model_delta(
            Protocol::Anthropic,
            &json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"x"}})
        ));
        assert!(!has_model_delta(
            Protocol::Anthropic,
            &json!({"type":"message_start"})
        ));
    }

    #[tokio::test]
    async fn streaming_records_ttft_usage_and_request_include_usage() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let captured_for_server = captured.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            *captured_for_server.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":111,\"completion_tokens\":22,\"total_tokens\":133}}\n\n",
                "data: [DONE]\n\n"
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
            stream.flush().unwrap();
        });
        let turns = vec![Turn::User("hi".to_owned())];
        let req = Request {
            protocol: Protocol::OpenAi,
            provider_id: "mock",
            base_url: &format!("http://{addr}/v1"),
            api_key: "test",
            model: "mock-model",
            system: "test",
            turns: &turns,
            tools: &[],
            session_id: "test",
        };
        let reply = complete_streaming(&req, |_| {}).await.unwrap();
        server.join().unwrap();
        assert!(captured.lock().unwrap().contains("\"include_usage\":true"));
        assert_eq!(reply.text, "Hello");
        let usage = reply.usage.unwrap();
        assert_eq!(usage.prompt_tokens, Some(111));
        assert_eq!(usage.completion_tokens, Some(22));
        assert_eq!(usage.total(), Some(133));
        assert!(reply.ttft_ms.is_some());
        assert!(reply.elapsed_ms.is_some());
    }

    #[tokio::test]
    async fn streaming_retries_without_stream_options_when_rejected() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let bodies_for_server = bodies.clone();
        let server = std::thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                bodies_for_server.lock().unwrap().push(request);
                if attempt == 0 {
                    let body = "{\"error\":\"unknown field stream_options\"}";
                    let _ = write!(
                        stream,
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                } else {
                    let body = concat!(
                        "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
                        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":1,\"total_tokens\":6}}\n\n",
                        "data: [DONE]\n\n"
                    );
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                }
                let _ = stream.flush();
            }
        });
        let turns = vec![Turn::User("hi".to_owned())];
        let req = Request {
            protocol: Protocol::OpenAi,
            provider_id: "mock",
            base_url: &format!("http://{addr}/v1"),
            api_key: "test",
            model: "mock-model",
            system: "test",
            turns: &turns,
            tools: &[],
            session_id: "test",
        };
        let reply = complete_streaming(&req, |_| {}).await.unwrap();
        server.join().unwrap();
        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        assert!(bodies[0].contains("stream_options"));
        assert!(!bodies[1].contains("stream_options"));
        assert_eq!(reply.text, "ok");
        assert_eq!(reply.usage.unwrap().total(), Some(6));
    }
}
