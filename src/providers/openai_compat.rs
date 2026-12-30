//! OpenAI-compatible chat provider: DeepSeek and any endpoint that
//! speaks the same `/chat/completions` JSON.
//!
//! Changing base URL and model switches provider without code
//! changes. The API key comes from the environment only, read at
//! call time, never stored in config files or logs. Responses are
//! parsed with the strict JSON parser and validated field by field:
//! a malformed reply is an error, never a guess.

use crate::config;
use crate::error::{Error, Result};
use crate::http_client::{self, Request};
use crate::json::{self, Value};
use crate::provider::{
    normalize_error, ChatRequest, ChatResponse, Finish, Health, Provider, Usage,
};
use crate::types::{Message, Role, ToolCall};

// ============================ SETTINGS ============================
// DeepSeek preset; override base URL/model for any compatible API.
pub const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com";
pub const DEEPSEEK_MODEL: &str = "deepseek-chat";
pub const DEEPSEEK_KEY_ENV: &str = "DEEPSEEK_API_KEY";
// ==================================================================

#[derive(Debug, Clone)]
pub struct OpenAiCompat {
    name: String,
    base_url: String,
    model: String,
    key_env: String,
}

impl OpenAiCompat {
    pub fn new(name: &str, base_url: &str, model: &str, key_env: &str) -> OpenAiCompat {
        OpenAiCompat {
            name: name.to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            key_env: key_env.to_string(),
        }
    }

    pub fn deepseek() -> OpenAiCompat {
        OpenAiCompat::new(
            "deepseek",
            DEEPSEEK_BASE_URL,
            DEEPSEEK_MODEL,
            DEEPSEEK_KEY_ENV,
        )
    }

    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }

    fn key(&self) -> Result<String> {
        config::secret(&self.key_env)
            .map(|secret| secret.expose().to_string())
            .map_err(Error::from)
    }

    /// Request JSON: model, messages, tools, max_tokens.
    pub fn build_body(&self, request: &ChatRequest) -> Result<String> {
        let messages = request
            .messages
            .iter()
            .map(|message| {
                Value::Object(vec![
                    ("role".into(), Value::String(message.role().as_str().into())),
                    ("content".into(), Value::String(message.content().into())),
                ])
            })
            .collect();
        let mut fields = vec![
            ("model".into(), Value::String(self.model.clone())),
            ("messages".into(), Value::Array(messages)),
            (
                "max_tokens".into(),
                Value::Number(f64::from(request.max_tokens)),
            ),
        ];
        if !request.tools.is_empty() {
            fields.push(("tools".into(), Value::Array(request.tools.clone())));
        }
        json::stringify(&Value::Object(fields))
    }

    /// Strictly validate a response body into the shared type.
    pub fn parse_response(&self, body: &str) -> Result<ChatResponse> {
        let value = json::parse(body)?;
        let choice = match value.get("choices") {
            Some(Value::Array(choices)) if !choices.is_empty() => &choices[0],
            _ => return Err(invalid(&self.name, "missing choices[0]")),
        };
        let message = choice
            .get("message")
            .ok_or_else(|| invalid(&self.name, "missing message"))?;
        let content = message.get("content").and_then(Value::as_str).unwrap_or("");
        let content = if content.is_empty() {
            "(tool call)"
        } else {
            content
        };
        let mut tool_calls = Vec::new();
        if let Some(Value::Array(calls)) = message.get("tool_calls") {
            for call in calls {
                tool_calls.push(parse_tool_call(&self.name, call)?);
            }
        }
        let usage = value.get("usage");
        let finish = match choice.get("finish_reason").and_then(Value::as_str) {
            Some("tool_calls") => Finish::ToolCalls,
            Some("length") => Finish::Length,
            _ if !tool_calls.is_empty() => Finish::ToolCalls,
            _ => Finish::Stop,
        };
        Ok(ChatResponse {
            message: Message::new(Role::Assistant, content)?,
            tool_calls,
            usage: Usage {
                input_tokens: number(usage, "prompt_tokens"),
                output_tokens: number(usage, "completion_tokens"),
            },
            finish,
        })
    }
}

impl Provider for OpenAiCompat {
    fn name(&self) -> &str {
        &self.name
    }

    fn chat(&mut self, request: &ChatRequest) -> Result<ChatResponse> {
        let key = self.key()?;
        let response = http_client::send(&Request {
            method: "POST".into(),
            url: self.endpoint(),
            headers: vec![
                ("Authorization".into(), format!("Bearer {key}")),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: Some(self.build_body(request)?),
        })?;
        if !(200..=299).contains(&response.status) {
            return Err(normalize_error(&self.name, response.status, &response.body));
        }
        self.parse_response(&response.body)
    }

    fn health(&mut self) -> Health {
        if self.key().is_err() {
            return Health::Down;
        }
        match http_client::send(&Request {
            method: "GET".into(),
            url: format!("{}/models", self.base_url),
            headers: Vec::new(),
            body: None,
        }) {
            Ok(response) if (200..=299).contains(&response.status) => Health::Ok,
            Ok(_) => Health::Degraded,
            Err(_) => Health::Down,
        }
    }
}

fn invalid(provider: &str, what: &str) -> Error {
    Error::provider(provider, format!("invalid response: {what}"))
}

fn number(usage: Option<&Value>, key: &str) -> u64 {
    match usage.and_then(|value| value.get(key)) {
        Some(Value::Number(n)) if *n >= 0.0 => *n as u64,
        _ => 0,
    }
}

fn parse_tool_call(provider: &str, call: &Value) -> Result<ToolCall> {
    let id = call
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(provider, "tool call missing id"))?;
    let function = call
        .get("function")
        .ok_or_else(|| invalid(provider, "tool call missing function"))?;
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(provider, "tool call missing name"))?;
    let arguments = function
        .get("arguments")
        .and_then(Value::as_str)
        .unwrap_or("{}");
    // Arguments are a JSON string; strict-parse before trusting them.
    let args = json::parse(arguments)?;
    ToolCall::new(id, name, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Result<ChatRequest> {
        Ok(ChatRequest::new(vec![Message::new(Role::User, "hi")?]))
    }

    #[test]
    fn switching_base_url_and_model_needs_no_code_change() {
        let deepseek = OpenAiCompat::deepseek();
        let local = OpenAiCompat::new("local", "http://localhost:11434/v1/", "llama", "LOCAL_KEY");
        assert_eq!(
            deepseek.endpoint(),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(
            local.endpoint(),
            "http://localhost:11434/v1/chat/completions"
        );
        let request = request();
        assert!(request.is_ok());
        if let Ok(request) = request {
            let body = local.build_body(&request);
            assert!(body.is_ok());
            if let Ok(body) = body {
                assert!(body.contains("\"model\":\"llama\""));
                assert!(json::parse(&body).is_ok());
            }
        }
    }

    #[test]
    fn strict_response_validation() {
        let provider = OpenAiCompat::deepseek();
        let good = r#"{"choices":[{"message":{"content":"hello"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":10,"completion_tokens":5}}"#;
        let parsed = provider.parse_response(good);
        assert!(parsed.is_ok());
        if let Ok(parsed) = parsed {
            assert_eq!(parsed.message.content(), "hello");
            assert_eq!(parsed.usage.input_tokens, 10);
        }
        // Duplicate keys and trailing commas are rejected, not repaired.
        assert!(provider
            .parse_response(r#"{"choices":[],"choices":[]}"#)
            .is_err());
        assert!(provider.parse_response(r#"{"choices":[],}"#).is_err());
        assert!(provider.parse_response(r#"{"nope":1}"#).is_err());
    }

    #[test]
    fn tool_calls_parsed_and_validated() {
        let provider = OpenAiCompat::deepseek();
        let body = r#"{"choices":[{"message":{"content":"","tool_calls":[
            {"id":"c1","function":{"name":"read","arguments":"{\"path\":\"src/a.rs\"}"}}]},
            "finish_reason":"tool_calls"}]}"#;
        let parsed = provider.parse_response(body);
        assert!(parsed.is_ok());
        if let Ok(parsed) = parsed {
            assert_eq!(parsed.tool_calls.len(), 1);
            assert_eq!(parsed.tool_calls[0].name(), "read");
            assert_eq!(parsed.finish, Finish::ToolCalls);
        }
    }
}
