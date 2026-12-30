//! One provider trait for every model: chat, streaming, tool calls,
//! usage, and health.
//!
//! DeepSeek, a local model, Codex, Claude Code, Qoder: each adapter
//! implements [`Provider`] and returns the same [`ChatResponse`].
//! Vendor quirks stop at the adapter. Errors are normalized into the
//! shared [`Error`] type, redacted, so callers never parse vendor
//! error bodies or leak keys from them.

use crate::error::{redact, Error, Result};
use crate::json::Value;
use crate::types::{Message, Role, ToolCall};

// ============================ SETTINGS ============================
// Default reply cap when a request does not set one.
pub const DEFAULT_MAX_TOKENS: u32 = 4096;
// ==================================================================

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Stop,
    ToolCalls,
    Length,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    Degraded,
    Down,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
    /// Tool schemas offered to the model, as JSON objects.
    pub tools: Vec<Value>,
    pub max_tokens: u32,
}

impl ChatRequest {
    pub fn new(messages: Vec<Message>) -> ChatRequest {
        ChatRequest {
            messages,
            tools: Vec::new(),
            max_tokens: DEFAULT_MAX_TOKENS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub message: Message,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Usage,
    pub finish: Finish,
}

impl ChatResponse {
    /// Plain-text reply with no tool calls.
    pub fn text(text: &str, usage: Usage) -> Result<ChatResponse> {
        Ok(ChatResponse {
            message: Message::new(Role::Assistant, text)?,
            tool_calls: Vec::new(),
            usage,
            finish: Finish::Stop,
        })
    }
}

/// Every model adapter implements this. Streaming defaults to one
/// chunk from `chat`; adapters with real streaming override it.
pub trait Provider {
    fn name(&self) -> &str;
    fn chat(&mut self, request: &ChatRequest) -> Result<ChatResponse>;
    fn health(&mut self) -> Health;
    fn stream(
        &mut self,
        request: &ChatRequest,
        on_chunk: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<ChatResponse> {
        let response = self.chat(request)?;
        on_chunk(response.message.content())?;
        Ok(response)
    }
}

/// Normalize any vendor failure into the shared error type.
/// 401/403 become safe Auth errors; bodies are redacted and capped.
pub fn normalize_error(provider: &str, status: u16, body: &str) -> Error {
    if status == 401 || status == 403 {
        return Error::from_http_status(provider, status);
    }
    if status == 408 || status == 504 {
        return Error::Timeout(format!("{provider} timed out (HTTP {status})"));
    }
    let detail: String = redact(body).chars().take(200).collect();
    Error::provider(provider, format!("HTTP {status}: {detail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str);
    impl Provider for Fake {
        fn name(&self) -> &str {
            self.0
        }
        fn chat(&mut self, _request: &ChatRequest) -> Result<ChatResponse> {
            ChatResponse::text(
                "hello",
                Usage {
                    input_tokens: 10,
                    output_tokens: 5,
                },
            )
        }
        fn health(&mut self) -> Health {
            Health::Ok
        }
    }

    fn request() -> Result<ChatRequest> {
        Ok(ChatRequest::new(vec![Message::new(Role::User, "hi")?]))
    }

    #[test]
    fn deepseek_and_local_return_same_type() {
        let request = request();
        assert!(request.is_ok());
        if let Ok(request) = request {
            for mut provider in [Fake("deepseek"), Fake("local")] {
                let response = provider.chat(&request);
                assert!(response.is_ok());
                if let Ok(response) = response {
                    assert_eq!(response.message.content(), "hello");
                    assert_eq!(response.usage.output_tokens, 5);
                    assert_eq!(response.finish, Finish::Stop);
                }
                assert_eq!(provider.health(), Health::Ok);
            }
        }
    }

    #[test]
    fn default_streaming_emits_one_chunk() {
        let request = request();
        assert!(request.is_ok());
        if let Ok(request) = request {
            let mut chunks: Vec<String> = Vec::new();
            let mut provider = Fake("local");
            let result = provider.stream(&request, &mut |chunk| {
                chunks.push(chunk.to_string());
                Ok(())
            });
            assert!(result.is_ok());
            assert_eq!(chunks, vec!["hello".to_string()]);
        }
    }

    #[test]
    fn errors_are_normalized_and_redacted() {
        let auth = normalize_error("deepseek", 401, "bad key sk-secret123");
        assert!(matches!(auth, Error::Auth(_)));
        assert!(!format!("{auth}").contains("sk-secret123"));
        let timeout = normalize_error("local", 504, "");
        assert!(matches!(timeout, Error::Timeout(_)));
        let server = normalize_error("deepseek", 500, "boom api_key=abc123");
        assert!(matches!(server, Error::Provider { .. }));
        assert!(!format!("{server}").contains("abc123"));
    }
}
