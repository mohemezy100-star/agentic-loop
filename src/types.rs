//! Core domain types with JSON conversion. Invalid states cannot be
//! constructed: fields are private and constructors validate. A
//! [`ToolResult`] is built only from an existing [`ToolCall`] (or JSON
//! checked against known calls), so it always references a real ID.

use crate::error::{Error, Result};
use crate::json::Value;

fn invalid(what: &str) -> Error {
    Error::Invalid(what.to_string())
}
fn nonempty(text: &str, what: &str) -> Result<String> {
    if text.trim().is_empty() {
        Err(invalid(what))
    } else {
        Ok(text.to_string())
    }
}
fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}
fn req_str<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("missing/non-string field"))
}
fn req_bool(value: &Value, key: &str) -> Result<bool> {
    match value.get(key) {
        Some(Value::Bool(f)) => Ok(*f),
        _ => Err(invalid("missing/non-bool field")),
    }
}
fn find_call<'a>(known: &'a [ToolCall], id: &str) -> Result<&'a ToolCall> {
    known
        .iter()
        .find(|c| c.id() == id)
        .ok_or_else(|| invalid("unknown tool-call id"))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}
#[rustfmt::skip]
impl Role {
    pub fn as_str(self) -> &'static str {
        match self { Role::System => "system", Role::User => "user",
                     Role::Assistant => "assistant", Role::Tool => "tool" }
    }
    pub fn from_str(text: &str) -> Result<Role> {
        match text { "system" => Ok(Role::System), "user" => Ok(Role::User),
            "assistant" => Ok(Role::Assistant), "tool" => Ok(Role::Tool),
            _ => Err(invalid("unknown role")) }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    role: Role,
    content: String,
    tool_call_id: Option<String>,
}
#[rustfmt::skip]
impl Message {
    pub fn new(role: Role, content: &str) -> Result<Message> {
        if role == Role::Tool { return Err(invalid("tool message needs a call; use tool()")); }
        Ok(Message { role, content: nonempty(content, "empty content")?, tool_call_id: None })
    }
    pub fn tool(call: &ToolCall, content: &str) -> Result<Message> {
        Ok(Message { role: Role::Tool, content: nonempty(content, "empty content")?,
                     tool_call_id: Some(call.id().to_string()) })
    }
    pub fn role(&self) -> Role { self.role }
    pub fn content(&self) -> &str { &self.content }
    pub fn to_json(&self) -> Value {
        let mut fields = vec![("role", Value::String(self.role.as_str().into())),
                              ("content", Value::String(self.content.clone()))];
        if let Some(id) = &self.tool_call_id { fields.push(("tool_call_id", Value::String(id.clone()))); }
        obj(fields)
    }
    pub fn from_json(value: &Value, known: &[ToolCall]) -> Result<Message> {
        let role = Role::from_str(req_str(value, "role")?)?;
        let content = req_str(value, "content")?;
        if role != Role::Tool { return Message::new(role, content); }
        Message::tool(find_call(known, req_str(value, "tool_call_id")?)?, content)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    id: String,
    name: String,
    args: Value,
}
#[rustfmt::skip]
impl ToolCall {
    pub fn new(id: &str, name: &str, args: Value) -> Result<ToolCall> {
        if !matches!(args, Value::Object(_)) { return Err(invalid("tool args must be an object")); }
        Ok(ToolCall { id: nonempty(id, "empty tool-call id")?,
                      name: nonempty(name, "empty tool name")?, args })
    }
    pub fn id(&self) -> &str { &self.id }
    pub fn name(&self) -> &str { &self.name }
    pub fn args(&self) -> &Value { &self.args }
    pub fn to_json(&self) -> Value {
        obj(vec![("id", Value::String(self.id.clone())),
                 ("name", Value::String(self.name.clone())), ("args", self.args.clone())])
    }
    pub fn from_json(value: &Value) -> Result<ToolCall> {
        let args = value.get("args").cloned().ok_or_else(|| invalid("missing args"))?;
        ToolCall::new(req_str(value, "id")?, req_str(value, "name")?, args)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    tool_call_id: String,
    ok: bool,
    output: String,
}
#[rustfmt::skip]
impl ToolResult {
    /// Only constructor: takes the call, so the ID always exists.
    pub fn new(call: &ToolCall, ok: bool, output: &str) -> ToolResult {
        ToolResult { tool_call_id: call.id().to_string(), ok, output: output.to_string() }
    }
    pub fn tool_call_id(&self) -> &str { &self.tool_call_id }
    pub fn ok(&self) -> bool { self.ok }
    pub fn output(&self) -> &str { &self.output }
    pub fn to_json(&self) -> Value {
        obj(vec![("tool_call_id", Value::String(self.tool_call_id.clone())),
                 ("ok", Value::Bool(self.ok)), ("output", Value::String(self.output.clone()))])
    }
    pub fn from_json(value: &Value, known: &[ToolCall]) -> Result<ToolResult> {
        let call = find_call(known, req_str(value, "tool_call_id")?)?;
        Ok(ToolResult::new(call, req_bool(value, "ok")?, req_str(value, "output")?))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct PlanStep {
    index: u32,
    title: String,
    done: bool,
}
#[rustfmt::skip]
impl PlanStep {
    pub fn new(index: u32, title: &str) -> Result<PlanStep> {
        Ok(PlanStep { index, title: nonempty(title, "empty plan title")?, done: false })
    }
    pub fn index(&self) -> u32 { self.index }
    pub fn title(&self) -> &str { &self.title }
    pub fn mark_done(&mut self) { self.done = true; }
    pub fn is_done(&self) -> bool { self.done }
    pub fn to_json(&self) -> Value {
        obj(vec![("index", Value::Number(f64::from(self.index))),
                 ("title", Value::String(self.title.clone())), ("done", Value::Bool(self.done))])
    }
    pub fn from_json(value: &Value) -> Result<PlanStep> {
        let index = match value.get("index") {
            Some(Value::Number(n)) if *n >= 0.0 && n.fract() == 0.0 && *n <= f64::from(u32::MAX) => *n as u32,
            _ => return Err(invalid("invalid plan index")),
        };
        let mut step = PlanStep::new(index, req_str(value, "title")?)?;
        step.done = req_bool(value, "done")?;
        Ok(step)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Pending,
    Running,
    Done,
    Failed,
    Blocked,
}
#[rustfmt::skip]
impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self { RunStatus::Pending => "pending", RunStatus::Running => "running",
            RunStatus::Done => "done", RunStatus::Failed => "failed", RunStatus::Blocked => "blocked" }
    }
    pub fn from_str(text: &str) -> Result<RunStatus> {
        match text { "pending" => Ok(RunStatus::Pending), "running" => Ok(RunStatus::Running),
            "done" => Ok(RunStatus::Done), "failed" => Ok(RunStatus::Failed),
            "blocked" => Ok(RunStatus::Blocked), _ => Err(invalid("unknown run status")) }
    }
    pub fn to_json(self) -> Value { Value::String(self.as_str().into()) }
    pub fn from_json(value: &Value) -> Result<RunStatus> {
        RunStatus::from_str(value.as_str().ok_or_else(|| invalid("status not a string"))?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn call() -> ToolCall {
        let args = obj(vec![("path", Value::String("src/lib.rs".into()))]);
        ToolCall::new("call-1", "read", args).unwrap_or(ToolCall {
            id: "x".into(),
            name: "x".into(),
            args: Value::Object(vec![]),
        })
    }

    #[test]
    fn invalid_tool_results_cannot_be_constructed() {
        let orphan = json::parse(r#"{"tool_call_id":"nope","ok":true,"output":"x"}"#);
        assert!(matches!(orphan, Ok(ref v) if ToolResult::from_json(v, &[call()]).is_err()));
        assert!(ToolCall::new("", "read", Value::Object(vec![])).is_err());
        assert!(ToolCall::new("c", " ", Value::Object(vec![])).is_err());
        assert!(ToolCall::new("c", "read", Value::Array(vec![])).is_err());
        assert!(Message::new(Role::Tool, "hi").is_err());
    }

    #[test]
    #[rustfmt::skip]
    fn json_roundtrips() {
        let call = call();
        let result = ToolResult::new(&call, true, "contents");
        assert_eq!(ToolResult::from_json(&result.to_json(), std::slice::from_ref(&call)).ok(), Some(result));
        assert_eq!(ToolCall::from_json(&call.to_json()).ok(), Some(call.clone()));
        let message = Message::tool(&call, "contents");
        assert!(matches!(message, Ok(ref m)
            if Message::from_json(&m.to_json(), std::slice::from_ref(&call)).ok().as_ref() == Some(m)));
        let mut step = PlanStep::new(3, "verify");
        if let Ok(step) = step.as_mut() {
            step.mark_done();
            assert_eq!(PlanStep::from_json(&step.to_json()).ok(), Some(step.clone()));
        }
        assert_eq!(RunStatus::from_json(&RunStatus::Blocked.to_json()).ok(), Some(RunStatus::Blocked));
        assert!(Role::from_str("admin").is_err());
    }
}
