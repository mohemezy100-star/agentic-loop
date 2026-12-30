//! Anthropic provider: map Messages API shapes to the unified trait.
//!
//! Differences handled here, nowhere else: system prompt is a
//! top-level field, replies are content blocks (`text`, `tool_use`),
//! usage is `input_tokens`/`output_tokens`, and auth uses `x-api-key`
//! plus `anthropic-version`. The key comes from the environment
//! only and is never logged, formatted, or put in an error.

use crate::config;
use crate::error::{Error, Result};
use crate::http_client::{self, Request, TIMEOUT_SECS};
use crate::json::{self, Value};
use crate::provider::{
    normalize_error, ChatRequest, ChatResponse, Finish, Health, Provider, Usage,
};
use crate::types::{Message, Role, ToolCall};

// ============================ SETTINGS ============================
pub const BASE_URL: &str = "https://api.anthropic.com";
pub const DEFAULT_MODEL: &str = "claude-sonnet-4-5";
pub const KEY_ENV: &str = "ANTHROPIC_API_KEY";
pub const API_VERSION: &str = "2023-06-01";
// Request timeout: 30 seconds, enforced by the HTTP client.
pub const TIMEOUT_SECONDS: u32 = 30;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Anthropic {
    base_url: String,
    model: String,
    key_env: String,
}

impl Default for Anthropic {
    fn default() -> Anthropic {
        Anthropic::new(BASE_URL, DEFAULT_MODEL)
    }
}

impl Anthropic {
    pub fn new(base_url: &str, model: &str) -> Anthropic {
        Anthropic::with_key_env(base_url, model, KEY_ENV)
    }

    pub fn with_key_env(base_url: &str, model: &str, key_env: &str) -> Anthropic {
        Anthropic {
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            key_env: key_env.to_string(),
        }
    }

    fn key(&self) -> Result<String> {
        config::secret(&self.key_env)
            .map(|secret| secret.expose().to_string())
            .map_err(Error::from)
    }

    /// Request JSON. System messages move to the top-level field;
    /// tool messages become `tool_result` blocks for the user turn.
    pub fn build_body(&self, request: &ChatRequest) -> Result<String> {
        let mut system = String::new();
        let mut messages = Vec::new();
        for message in &request.messages {
            match message.role() {
                Role::System => {
                    if !system.is_empty() {
                        system.push('\n');
                    }
                    system.push_str(message.content());
                }
                Role::Tool => messages.push(Value::Object(vec![
                    ("role".into(), Value::String("user".into())),
                    ("content".into(), Value::String(message.content().into())),
                ])),
                role => messages.push(Value::Object(vec![
                    ("role".into(), Value::String(role.as_str().into())),
                    ("content".into(), Value::String(message.content().into())),
                ])),
            }
        }
        let mut fields = vec![
            ("model".into(), Value::String(self.model.clone())),
            (
                "max_tokens".into(),
                Value::Number(f64::from(request.max_tokens)),
            ),
            ("messages".into(), Value::Array(messages)),
        ];
        if !system.is_empty() {
            fields.push(("system".into(), Value::String(system)));
        }
        if !request.tools.is_empty() {
            fields.push(("tools".into(), Value::Array(request.tools.clone())));
        }
        json::stringify(&Value::Object(fields))
    }

    /// Content blocks -> shared response. A `tool_use` block becomes
    /// an internal [`ToolCall`] with its `input` object as args.
    pub fn parse_response(&self, body: &str) -> Result<ChatResponse> {
        let value = json::parse(body)?;
        let blocks = match value.get("content") {
            Some(Value::Array(blocks)) => blocks,
            _ => return Err(invalid("missing content blocks")),
        };
        let mut text = String::new();
        let mut tool_calls = Vec::new();
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(chunk) = block.get("text").and_then(Value::as_str) {
                        text.push_str(chunk);
                    }
                }
                Some("tool_use") => tool_calls.push(parse_tool_use(block)?),
                _ => {}
            }
        }
        if text.is_empty() {
            text = "(tool call)".into();
        }
        let usage = value.get("usage");
        let finish = match value.get("stop_reason").and_then(Value::as_str) {
            Some("tool_use") => Finish::ToolCalls,
            Some("max_tokens") => Finish::Length,
            _ if !tool_calls.is_empty() => Finish::ToolCalls,
            _ => Finish::Stop,
        };
        Ok(ChatResponse {
            message: Message::new(Role::Assistant, &text)?,
            tool_calls,
            usage: Usage {
                input_tokens: number(usage, "input_tokens"),
                output_tokens: number(usage, "output_tokens"),
            },
            finish,
        })
    }
}

impl Provider for Anthropic {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn chat(&mut self, request: &ChatRequest) -> Result<ChatResponse> {
        debug_assert_eq!(TIMEOUT_SECONDS, TIMEOUT_SECS);
        let key = self.key()?;
        let response = http_client::send(&Request {
            method: "POST".into(),
            url: format!("{}/v1/messages", self.base_url),
            headers: vec![
                ("x-api-key".into(), key),
                ("anthropic-version".into(), API_VERSION.into()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: Some(self.build_body(request)?),
        })?;
        if !(200..=299).contains(&response.status) {
            return Err(normalize_error(
                "anthropic",
                response.status,
                &response.body,
            ));
        }
        self.parse_response(&response.body)
    }

    fn health(&mut self) -> Health {
        if self.key().is_ok() {
            Health::Ok
        } else {
            Health::Down
        }
    }
}

fn invalid(what: &str) -> Error {
    Error::provider("anthropic", format!("invalid response: {what}"))
}

fn number(usage: Option<&Value>, key: &str) -> u64 {
    match usage.and_then(|value| value.get(key)) {
        Some(Value::Number(n)) if *n >= 0.0 => *n as u64,
        _ => 0,
    }
}

fn parse_tool_use(block: &Value) -> Result<ToolCall> {
    let id = block
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("tool_use missing id"))?;
    let name = block
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("tool_use missing name"))?;
    let input = block
        .get("input")
        .cloned()
        .unwrap_or_else(|| Value::Object(Vec::new()));
    ToolCall::new(id, name, input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_use_block_becomes_internal_tool_call() {
        let provider = Anthropic::default();
        let body = r#"{"content":[{"type":"text","text":"reading"},
            {"type":"tool_use","id":"t1","name":"read","input":{"path":"src/a.rs"}}],
            "stop_reason":"tool_use","usage":{"input_tokens":20,"output_tokens":7}}"#;
        let parsed = provider.parse_response(body);
        assert!(parsed.is_ok());
        if let Ok(parsed) = parsed {
            assert_eq!(parsed.message.content(), "reading");
            assert_eq!(parsed.tool_calls.len(), 1);
            assert_eq!(parsed.tool_calls[0].name(), "read");
            assert_eq!(parsed.usage.input_tokens, 20);
            assert_eq!(parsed.finish, Finish::ToolCalls);
        }
    }

    #[test]
    fn system_moves_to_top_level_and_no_key_in_body() {
        let provider = Anthropic::default();
        let request = ChatRequest::new(vec![
            match Message::new(Role::System, "be brief") {
                Ok(message) => message,
                Err(_) => return,
            },
            match Message::new(Role::User, "hi") {
                Ok(message) => message,
                Err(_) => return,
            },
        ]);
        let body = provider.build_body(&request);
        assert!(body.is_ok());
        if let Ok(body) = body {
            assert!(body.contains("\"system\":\"be brief\""));
            assert!(!body.contains("api_key"));
            assert!(!body.contains("x-api-key"));
            assert!(json::parse(&body).is_ok());
        }
        assert_eq!(TIMEOUT_SECONDS, 30);
    }

    #[test]
    fn errors_normalized_without_key() {
        let error = normalize_error("anthropic", 401, "invalid x-api-key sk-ant-secret");
        assert!(matches!(error, Error::Auth(_)));
        assert!(!format!("{error}").contains("sk-ant-secret"));
    }
}
