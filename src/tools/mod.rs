//! Typed tool registry: schemas, validation, risk, dispatch.
//!
//! Every tool declares its fields before it can run. Unknown tools
//! and extra fields are rejected, never ignored: a model inventing
//! an argument is a bug to surface, not to silently drop. Example:
//! `read_file` requires one `path` and rejects shell metacharacters.

use crate::error::{Error, Result};
use crate::executor::ToolDispatcher;
use crate::json::Value;
use crate::planner::Risk;
use crate::policy::{classify, Decision};
use crate::types::{ToolCall, ToolResult};

pub mod git;
pub mod read;
pub mod run;
pub mod search;
pub mod web;
pub mod write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Path,
    Number,
    Bool,
    TextArray,
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
}

pub type Handler = fn(&Value) -> Result<String>;

#[derive(Clone, Copy)]
pub struct ToolSpec {
    pub name: &'static str,
    pub risk: Risk,
    pub fields: &'static [Field],
    pub handler: Handler,
}

#[derive(Default)]
pub struct Registry {
    tools: Vec<ToolSpec>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, spec: ToolSpec) {
        self.tools.retain(|tool| tool.name != spec.name);
        self.tools.push(spec);
    }

    pub fn spec(&self, name: &str) -> Option<&ToolSpec> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.tools.iter().map(|tool| tool.name).collect()
    }

    /// JSON schemas to offer a provider.
    pub fn schemas(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|tool| {
                let properties: Vec<(String, Value)> = tool
                    .fields
                    .iter()
                    .map(|field| {
                        (
                            field.name.to_string(),
                            Value::Object(vec![(
                                "type".into(),
                                Value::String(kind_name(field.kind).into()),
                            )]),
                        )
                    })
                    .collect();
                Value::Object(vec![
                    ("name".into(), Value::String(tool.name.into())),
                    ("properties".into(), Value::Object(properties)),
                    (
                        "required".into(),
                        Value::Array(
                            tool.fields
                                .iter()
                                .filter(|field| field.required)
                                .map(|field| Value::String(field.name.into()))
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect()
    }
}

impl ToolDispatcher for Registry {
    fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult> {
        let spec = match self.spec(call.name()) {
            Some(spec) => *spec,
            None => {
                return Ok(ToolResult::new(
                    call,
                    false,
                    &format!("unknown tool: {}", call.name()),
                ))
            }
        };
        let detail = crate::json::stringify(call.args()).unwrap_or_default();
        match classify(call.name(), &detail) {
            Decision::Deny => return Ok(ToolResult::new(call, false, "policy: action denied")),
            Decision::Approve
                if !matches!(call.args().get("approved"), Some(Value::Bool(true))) =>
            {
                return Ok(ToolResult::new(
                    call,
                    false,
                    "policy: action requires approval",
                ))
            }
            _ => {}
        }
        if let Err(error) = validate(&spec, call.args()) {
            return Ok(ToolResult::new(call, false, &format!("{error}")));
        }
        match (spec.handler)(call.args()) {
            Ok(output) => Ok(ToolResult::new(call, true, &output)),
            Err(error) => Ok(ToolResult::new(call, false, &format!("{error}"))),
        }
    }
}

/// Strict validation: no extra fields, required present, types match.
pub fn validate(spec: &ToolSpec, args: &Value) -> Result<()> {
    let fields = match args {
        Value::Object(fields) => fields,
        _ => return Err(Error::Invalid("tool args must be an object".into())),
    };
    for (name, _) in fields {
        if !spec.fields.iter().any(|field| field.name == name) {
            return Err(Error::Invalid(format!(
                "extra field {name} for tool {}",
                spec.name
            )));
        }
    }
    for field in spec.fields {
        match args.get(field.name) {
            None if field.required => {
                return Err(Error::Invalid(format!(
                    "missing field {} for tool {}",
                    field.name, spec.name
                )))
            }
            None => {}
            Some(value) => check_kind(field, value)?,
        }
    }
    Ok(())
}

fn check_kind(field: &Field, value: &Value) -> Result<()> {
    let ok = match field.kind {
        Kind::Text | Kind::Path => value.as_str().is_some(),
        Kind::Number => matches!(value, Value::Number(_)),
        Kind::Bool => matches!(value, Value::Bool(_)),
        Kind::TextArray => {
            matches!(value, Value::Array(items) if items.iter().all(|i| i.as_str().is_some()))
        }
    };
    if !ok {
        return Err(Error::Invalid(format!(
            "field {} has wrong type",
            field.name
        )));
    }
    if field.kind == Kind::Path {
        if let Some(path) = value.as_str() {
            check_path(path)?;
        }
    }
    Ok(())
}

/// Relative paths only; shell metacharacters are never valid here.
pub fn check_path(path: &str) -> Result<()> {
    // Spaces and non-ASCII (e.g. Arabic) names are valid paths.
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.starts_with('\\')
        || path.chars().nth(1) == Some(':')
        || path.split(['/', '\\']).any(|part| part == "..")
        || path.chars().any(|c| ";|&$`<>\"'\n\r\t".contains(c));
    if bad {
        return Err(Error::Invalid(format!("unsafe path: {path}")));
    }
    Ok(())
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text | Kind::Path => "string",
        Kind::Number => "number",
        Kind::Bool => "boolean",
        Kind::TextArray => "array",
    }
}

/// Registry with the built-in tools.
pub fn builtin_registry() -> Registry {
    let mut registry = Registry::new();
    registry.register(read::spec());
    registry.register(write::write_spec());
    registry.register(write::patch_spec());
    registry.register(search::spec());
    registry.register(run::spec());
    registry.register(git::spec());
    registry.register(web::spec());
    registry
}

/// Built-in tools bound to one workspace: file tools are confined to
/// it and commands run inside it, under the same policy/validation.
pub struct WorkspaceRegistry {
    workspace: std::path::PathBuf,
    inner: Registry,
}

pub fn workspace_registry(workspace: &std::path::Path) -> WorkspaceRegistry {
    WorkspaceRegistry {
        workspace: workspace.to_path_buf(),
        inner: builtin_registry(),
    }
}

impl ToolDispatcher for WorkspaceRegistry {
    fn dispatch(&mut self, call: &ToolCall) -> Result<ToolResult> {
        let spec = match self.inner.spec(call.name()) {
            Some(spec) => *spec,
            None => return self.inner.dispatch(call),
        };
        let detail = crate::json::stringify(call.args()).unwrap_or_default();
        match classify(call.name(), &detail) {
            Decision::Deny => return Ok(ToolResult::new(call, false, "policy: action denied")),
            Decision::Approve
                if !matches!(call.args().get("approved"), Some(Value::Bool(true))) =>
            {
                return Ok(ToolResult::new(
                    call,
                    false,
                    "policy: action requires approval",
                ))
            }
            _ => {}
        }
        if let Err(error) = validate(&spec, call.args()) {
            return Ok(ToolResult::new(call, false, &format!("{error}")));
        }
        let args = call.args();
        let text = |name: &str| args.get(name).and_then(Value::as_str).unwrap_or("");
        let result = match call.name() {
            "read_file" => read::read_range(&self.workspace, text("path"), 1, 500),
            "write_file" => write::write_file(&self.workspace, text("path"), text("content")),
            "patch_file" => {
                write::patch_file(&self.workspace, text("path"), text("old"), text("new"))
            }
            "search" => search::search(&self.workspace, text("query")).map(|matches| {
                matches
                    .iter()
                    .map(|found| found.render())
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            "run_command" => {
                let argv: Vec<String> = match args.get("args") {
                    Some(Value::Array(items)) => items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect(),
                    _ => Vec::new(),
                };
                let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
                run::run_in(&self.workspace, text("program"), &refs).map(|output| {
                    format!("exit={}\n{}", output.exit_code.unwrap_or(-1), output.output)
                })
            }
            _ => return self.inner.dispatch(call),
        };
        match result {
            Ok(output) => Ok(ToolResult::new(call, true, &output)),
            Err(error) => Ok(ToolResult::new(call, false, &format!("{error}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn call(name: &str, args: &str) -> Result<ToolCall> {
        ToolCall::new("c1", name, json::parse(args)?)
    }

    #[test]
    fn unknown_tool_and_extra_fields_rejected() {
        let mut registry = builtin_registry();
        let unknown = call("delete_everything", "{}");
        assert!(unknown.is_ok());
        if let Ok(unknown) = unknown {
            let result = registry.dispatch(&unknown);
            assert!(matches!(result, Ok(ref r) if !r.ok()));
        }
        let extra = call("read_file", "{\"path\":\"a.txt\",\"force\":true}");
        assert!(extra.is_ok());
        if let Ok(extra) = extra {
            let result = registry.dispatch(&extra);
            assert!(matches!(result, Ok(ref r) if !r.ok() && r.output().contains("extra")));
        }
    }

    #[test]
    fn read_file_requires_one_safe_path() {
        assert!(check_path("src/main.rs").is_ok());
        assert!(check_path("a.txt; rm -rf /").is_err());
        assert!(check_path("../secret").is_err());
        assert!(check_path("/etc/passwd").is_err());
        assert!(check_path("my docs/ملف عربي.txt").is_ok());
        assert!(check_path("..\\secret.txt").is_err());
        let mut registry = builtin_registry();
        let missing = call("read_file", "{}");
        assert!(missing.is_ok());
        if let Ok(missing) = missing {
            let result = registry.dispatch(&missing);
            assert!(matches!(result, Ok(ref r) if !r.ok()));
        }
        assert_eq!(
            registry.names(),
            vec![
                "read_file",
                "write_file",
                "patch_file",
                "search",
                "run_command",
                "git",
                "web_fetch"
            ]
        );
        assert_eq!(registry.schemas().len(), 7);
    }
}
