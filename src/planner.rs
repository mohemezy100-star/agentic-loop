//! Goal -> validated JSON plan, at most 12 steps. Every step needs
//! action, files, risk, and verification, or the plan is rejected.

use crate::error::{Error, Result};
use crate::json::{self, Value};

// ============================ SETTINGS ============================
// Hard cap on plan steps; larger goals split into multiple runs.
pub const MAX_STEPS: usize = 12;
// ==================================================================
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Low,
    Medium,
    High,
}
impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
        }
    }
    fn from_str(text: &str) -> Result<Risk> {
        match text.to_ascii_lowercase().as_str() {
            "low" => Ok(Risk::Low),
            "medium" => Ok(Risk::Medium),
            "high" => Ok(Risk::High),
            _ => Err(invalid("risk must be low, medium, or high")),
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub action: String,
    pub files: Vec<String>,
    pub risk: Risk,
    pub verification: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub goal: String,
    pub steps: Vec<Step>,
}
fn invalid(what: &str) -> Error {
    Error::Invalid(format!("invalid plan: {what}"))
}
#[rustfmt::skip]
impl Plan {
    pub fn validate(&self) -> Result<()> {
        if self.goal.trim().is_empty() { return Err(invalid("goal is empty")); }
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            return Err(invalid("steps must be 1..=12"));
        }
        for (index, step) in self.steps.iter().enumerate() {
            let n = index + 1;
            if step.action.trim().is_empty() { return Err(invalid(&format!("step {n} missing action"))); }
            if step.files.is_empty() { return Err(invalid(&format!("step {n} missing files"))); }
            for file in &step.files {
                if file.trim().is_empty() || file.starts_with('/')
                    || file.split('/').any(|part| part == "..") {
                    return Err(invalid(&format!("step {n} has unsafe file path")));
                }
            }
            if step.verification.trim().is_empty() {
                return Err(invalid(&format!("step {n} missing verification")));
            }
        }
        Ok(())
    }
    pub fn to_json(&self) -> Value {
        let steps = self.steps.iter().map(|step| Value::Object(vec![
            ("action".into(), Value::String(step.action.clone())),
            ("files".into(), Value::Array(step.files.iter()
                .map(|f| Value::String(f.clone())).collect())),
            ("risk".into(), Value::String(step.risk.as_str().into())),
            ("verification".into(), Value::String(step.verification.clone())),
        ])).collect();
        Value::Object(vec![("goal".into(), Value::String(self.goal.clone())),
                           ("steps".into(), Value::Array(steps))])
    }
    pub fn to_json_string(&self) -> Result<String> { json::stringify(&self.to_json()) }
}
pub fn parse_plan(text: &str) -> Result<Plan> {
    let cleaned = text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let value = json::parse(cleaned)?;
    let goal = req_str(&value, "goal")?.to_string();
    let raw_steps = match value.get("steps") {
        Some(Value::Array(steps)) => steps,
        _ => return Err(invalid("steps must be an array")),
    };
    let mut steps = Vec::new();
    for raw in raw_steps {
        let files = match raw.get("files") {
            Some(Value::Array(files)) => files
                .iter()
                .map(|file| {
                    file.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| invalid("files must be strings"))
                })
                .collect::<Result<Vec<_>>>()?,
            _ => return Err(invalid("step files must be an array")),
        };
        steps.push(Step {
            action: req_str(raw, "action")?.to_string(),
            files,
            risk: Risk::from_str(req_str(raw, "risk")?)?,
            verification: req_str(raw, "verification")?.to_string(),
        });
    }
    let plan = Plan { goal, steps };
    plan.validate()?;
    Ok(plan)
}
fn req_str<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(&format!("missing {key}")))
}
#[rustfmt::skip]
pub fn template_plan(goal: &str) -> Result<Plan> {
    let lower = goal.to_ascii_lowercase();
    let feature = ["add", "login", "feature", "page", "api", "ui", "auth"]
        .iter()
        .any(|word| lower.contains(word));
    let step = |action: &str, files: &[&str], risk: Risk, verification: &str| Step {
        action: format!("{action}: {goal}"),
        files: files.iter().map(|file| file.to_string()).collect(),
        risk,
        verification: verification.to_string(),
    };
    let steps = if feature {
        vec![
            step("Design data schema", &["docs/SCHEMA.md"], Risk::Low, "schema reviewed against goal"),
            step("Implement API", &["src/api.rs"], Risk::Medium, "cargo test api passes"),
            step("Implement UI", &["src/ui.rs"], Risk::Medium, "UI smoke test passes"),
            step("Write tests", &["tests/feature.rs"], Risk::Low, "cargo test passes"),
            step("Security audit", &["docs/SECURITY.md"], Risk::High, "audit checklist signed off"),
        ]
    } else {
        vec![
            step("Understand current code", &["STATE.md"], Risk::Low, "notes recorded in STATE.md"),
            step("Implement change", &["src/lib.rs"], Risk::Medium, "cargo check passes"),
            step("Write tests", &["tests/change.rs"], Risk::Low, "cargo test passes"),
            step("Verify end to end", &["STATE.md"], Risk::Medium, "acceptance check recorded"),
        ]
    };
    let plan = Plan { goal: goal.to_string(), steps };
    plan.validate()?;
    Ok(plan)
}
pub fn plan_prompt(goal: &str, context: &str) -> String {
    format!(
        "Goal: {goal}\nContext:\n{context}\nReply with JSON only: \
         {{\"goal\":\"...\",\"steps\":[{{\"action\":\"...\",\"files\":[\"src/x.rs\"],\
         \"risk\":\"low|medium|high\",\"verification\":\"...\"}}]}} \
         Maximum {MAX_STEPS} steps. Every step needs action, files, risk, verification."
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn add_login_template_has_schema_api_ui_tests_audit() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let actions: Vec<&str> = plan.steps.iter().map(|s| s.action.as_str()).collect();
            assert_eq!(plan.steps.len(), 5);
            assert!(actions[0].contains("schema"));
            assert!(actions[1].contains("API"));
            assert!(actions[2].contains("UI"));
            assert!(actions[3].contains("tests"));
            assert!(actions[4].contains("Security audit"));
            for step in &plan.steps {
                assert!(!step.action.is_empty());
                assert!(!step.files.is_empty());
                assert!(!step.verification.is_empty());
            }
        }
    }
    #[test]
    fn provider_json_roundtrips_and_validates() {
        let plan = template_plan("add login");
        assert!(plan.is_ok());
        if let Ok(plan) = plan {
            let text = plan.to_json_string();
            assert!(text.is_ok());
            if let Ok(text) = text {
                assert_eq!(parse_plan(&text).ok(), Some(plan));
                let fenced = format!("```json\n{text}\n```");
                assert!(parse_plan(&fenced).is_ok());
            }
        }
    }
    #[test]
    #[rustfmt::skip]
    fn invalid_plans_are_rejected() {
        for bad in [
            r#"{"goal":"x","steps":[{"action":"a","files":["src/a.rs"],"risk":"low"}]}"#,
            r#"{"goal":"x","steps":[{"action":"a","files":[],"risk":"low","verification":"t"}]}"#,
            r#"{"goal":"x","steps":[{"action":"a","files":["../etc/passwd"],"risk":"low","verification":"t"}]}"#,
            r#"{"goal":"x","steps":[{"action":"a","files":["src/a.rs"],"risk":"extreme","verification":"t"}]}"#,
            r#"{"goal":"x","steps":[]}"#,
        ] { assert!(parse_plan(bad).is_err(), "accepted: {bad}"); }
        let many = (0..13).map(|i| format!(
            r#"{{"action":"a{i}","files":["src/a.rs"],"risk":"low","verification":"t"}}"#))
            .collect::<Vec<_>>().join(",");
        assert!(parse_plan(&format!(r#"{{"goal":"x","steps":[{many}]}}"#)).is_err());

    }
}
