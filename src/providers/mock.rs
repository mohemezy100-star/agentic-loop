//! Offline, deterministic mock provider for tests.
//!
//! Script the exact sequence a test needs: a plan, tool calls, an
//! error, a final answer. Each `chat` call pops the next scripted
//! step. No network, no clock, no randomness: same script, same
//! replies, every run. Example: a scripted failing test forces one
//! repair iteration, then success.

use std::collections::VecDeque;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::provider::{ChatRequest, ChatResponse, Finish, Health, Provider, Usage};
use crate::types::{Message, Role, ToolCall};

// ============================ SETTINGS ============================
// Fixed usage reported for every scripted reply.
pub const MOCK_INPUT_TOKENS: u64 = 10;
pub const MOCK_OUTPUT_TOKENS: u64 = 5;
// ==================================================================

#[derive(Debug, Clone)]
pub enum Script {
    /// Reply with plan JSON text (parsed by the planner).
    Plan(String),
    /// Reply asking to run one tool.
    ToolCall { name: String, args: Value },
    /// Reply with a final answer.
    Final(String),
    /// Fail with this HTTP status (401, 429, 500, ...).
    HttpError(u16),
}

#[derive(Debug, Default)]
pub struct Mock {
    script: VecDeque<Script>,
    pub calls: usize,
}

impl Mock {
    pub fn new(script: Vec<Script>) -> Self {
        Self {
            script: script.into(),
            calls: 0,
        }
    }

    /// Steps not yet consumed; tests assert the script ran dry.
    pub fn remaining(&self) -> usize {
        self.script.len()
    }
}

impl Provider for Mock {
    fn name(&self) -> &str {
        "mock"
    }

    fn chat(&mut self, _request: &ChatRequest) -> Result<ChatResponse> {
        self.calls += 1;
        let usage = Usage {
            input_tokens: MOCK_INPUT_TOKENS,
            output_tokens: MOCK_OUTPUT_TOKENS,
        };
        match self.script.pop_front() {
            Some(Script::Plan(plan)) => ChatResponse::text(&plan, usage),
            Some(Script::Final(answer)) => ChatResponse::text(&answer, usage),
            Some(Script::ToolCall { name, args }) => {
                let call = ToolCall::new(&format!("call-{}", self.calls), &name, args)?;
                Ok(ChatResponse {
                    message: Message::new(Role::Assistant, "(tool call)")?,
                    tool_calls: vec![call],
                    usage,
                    finish: Finish::ToolCalls,
                })
            }
            Some(Script::HttpError(status)) => {
                Err(crate::provider::normalize_error("mock", status, "scripted"))
            }
            None => Err(Error::Blocked("mock script exhausted".into())),
        }
    }

    fn health(&mut self) -> Health {
        Health::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn request() -> Result<ChatRequest> {
        Ok(ChatRequest::new(vec![Message::new(Role::User, "go")?]))
    }

    #[test]
    fn scripted_plan_tool_error_final_in_order() {
        let args = json::parse("{\"command\":\"cargo test\"}");
        assert!(args.is_ok());
        let mut mock = Mock::new(vec![
            Script::Plan("{\"goal\":\"fix\",\"steps\":[]}".into()),
            Script::ToolCall {
                name: "run".into(),
                args: args.unwrap_or(Value::Null),
            },
            Script::HttpError(429),
            Script::Final("done".into()),
        ]);
        let request = request();
        assert!(request.is_ok());
        if let Ok(request) = request {
            let plan = mock.chat(&request);
            assert!(matches!(plan, Ok(ref r) if r.message.content().contains("fix")));
            let tool = mock.chat(&request);
            assert!(matches!(tool, Ok(ref r) if r.finish == Finish::ToolCalls));
            assert!(mock.chat(&request).is_err());
            let done = mock.chat(&request);
            assert!(matches!(done, Ok(ref r) if r.message.content() == "done"));
            assert_eq!(mock.remaining(), 0);
            assert_eq!(mock.calls, 4);
            assert!(mock.chat(&request).is_err()); // exhausted
        }
    }

    #[test]
    fn failing_test_forces_one_repair_then_success() {
        // Script: run tests (tool), repair, final answer.
        let mut mock = Mock::new(vec![
            Script::ToolCall {
                name: "run_tests".into(),
                args: Value::Object(vec![]),
            },
            Script::Final("repaired: test now passes".into()),
        ]);
        let request = request();
        assert!(request.is_ok());
        if let Ok(request) = request {
            let first = mock.chat(&request);
            assert!(matches!(first, Ok(ref r) if r.tool_calls.len() == 1));
            let second = mock.chat(&request);
            assert!(matches!(second, Ok(ref r) if r.message.content().contains("repaired")));
        }
        assert_eq!(mock.health(), Health::Ok);
        assert_eq!(mock.name(), "mock");
    }
}
