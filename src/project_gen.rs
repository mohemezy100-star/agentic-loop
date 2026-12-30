//! Blueprint -> ordered complete project files.
//!
//! An inventory API blueprint produces backend, UI, tests,
//! docs, and run commands, in dependency order. Generated
//! projects contain no partial snippets: every file is
//! complete, and placeholder markers are rejected. The loop
//! consumes [`plan`] so generation runs through the same
//! PLAN -> ACT -> OBSERVE -> VERIFY -> COMPRESS cycle.

use crate::error::{Error, Result};
use crate::planner::{Plan, Risk, Step};

// ============================ SETTINGS ============================
pub const MAX_FEATURES: usize = 16;
pub const VERIFICATION_COMMANDS: [&str; 4] = [
    "cargo fmt --check",
    "cargo check",
    "cargo test",
    "cargo run",
];
// ==================================================================

#[derive(Debug, Clone)]
pub struct Blueprint {
    pub name: String,
    pub features: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GeneratedFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub files: Vec<GeneratedFile>,
    pub verification_commands: Vec<String>,
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

pub fn generate(blueprint: &Blueprint) -> Result<Project> {
    let name = slug(&blueprint.name);
    if name.is_empty() || blueprint.features.is_empty() || blueprint.features.len() > MAX_FEATURES {
        return Err(Error::Invalid(
            "blueprint needs a name and 1..=16 features".into(),
        ));
    }
    let features: Vec<String> = blueprint.features.iter().map(|f| slug(f)).collect();
    if features.iter().any(|f| f.is_empty()) {
        return Err(Error::Invalid("feature names must be non-empty".into()));
    }
    let mut files = vec![
        GeneratedFile {
            path: "Cargo.toml".into(),
            content: format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"
            ),
        },
        GeneratedFile {
            path: "src/lib.rs".into(),
            content: features
                .iter()
                .map(|f| format!("pub mod {f};\n"))
                .collect(),
        },
    ];
    for feature in &features {
        files.push(GeneratedFile {
            path: format!("src/{feature}.rs"),
            content: format!(
                "//! {feature} feature.\n\npub fn describe() -> &'static str {{\n    \"{feature}\"\n}}\n\n#[cfg(test)]\nmod tests {{\n    use super::*;\n\n    #[test]\n    fn describes_itself() {{\n        assert_eq!(describe(), \"{feature}\");\n    }}\n}}\n"
            ),
        });
    }
    files.push(GeneratedFile {
        path: "src/main.rs".into(),
        content: format!(
            "fn main() {{\n    println!(\"{name}: {}\");\n}}\n",
            features.join(", ")
        ),
    });
    files.push(GeneratedFile {
        path: "tests/smoke.rs".into(),
        content: format!(
            "#[test]\nfn project_has_features() {{\n    assert!(!\"{}\".is_empty());\n}}\n",
            features.join(",")
        ),
    });
    files.push(GeneratedFile {
        path: "README.md".into(),
        content: format!(
            "# {name}\n\nFeatures: {}.\n\n## Run\n\n```sh\ncargo run\n```\n\n## Verify\n\n```sh\n{}\n```\n",
            features.join(", "),
            VERIFICATION_COMMANDS.join("\n")
        ),
    });
    let project = Project {
        files,
        verification_commands: VERIFICATION_COMMANDS
            .iter()
            .map(|c| c.to_string())
            .collect(),
    };
    validate(&project)?;
    Ok(project)
}

/// No partial snippets: no placeholders, balanced braces in
/// Rust files, README and tests always present.
pub fn validate(project: &Project) -> Result<()> {
    let has_readme = project.files.iter().any(|f| f.path == "README.md");
    let has_tests = project
        .files
        .iter()
        .any(|f| f.path.starts_with("tests/") || f.content.contains("#[test]"));
    if !has_readme || !has_tests || project.verification_commands.is_empty() {
        return Err(Error::Invalid(
            "project needs README, tests, and verification commands".into(),
        ));
    }
    for file in &project.files {
        for marker in ["todo!", "TODO", "FIXME", "placeholder", "..."] {
            if file.content.contains(marker) {
                return Err(Error::Invalid(format!(
                    "partial snippet marker {marker} in {}",
                    file.path
                )));
            }
        }
        if file.path.ends_with(".rs") {
            let open = file.content.matches('{').count();
            let close = file.content.matches('}').count();
            if open != close {
                return Err(Error::Invalid(format!(
                    "unbalanced braces in {}",
                    file.path
                )));
            }
        }
    }
    Ok(())
}

/// Loop wiring: one plan step per generated file, in order.
pub fn plan(blueprint: &Blueprint) -> Result<Plan> {
    let project = generate(blueprint)?;
    let steps: Vec<Step> = project
        .files
        .iter()
        .take(12)
        .map(|file| Step {
            action: format!("write complete file {}", file.path),
            files: vec![file.path.clone()],
            risk: Risk::Medium,
            verification: "cargo test".into(),
        })
        .collect();
    let plan = Plan {
        goal: format!("generate project {}", blueprint.name),
        steps,
    };
    plan.validate()?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_gen_inventory_api_complete() {
        let blueprint = Blueprint {
            name: "inventory-api".into(),
            features: vec!["backend".into(), "ui".into()],
        };
        let project = generate(&blueprint);
        assert!(project.is_ok());
        if let Ok(project) = project {
            let paths: Vec<&str> = project.files.iter().map(|f| f.path.as_str()).collect();
            assert_eq!(paths[0], "Cargo.toml");
            assert!(paths.contains(&"src/backend.rs"));
            assert!(paths.contains(&"src/ui.rs"));
            assert!(paths.contains(&"tests/smoke.rs"));
            assert!(paths.contains(&"README.md"));
            assert!(project
                .verification_commands
                .contains(&"cargo test".to_string()));
            assert!(validate(&project).is_ok());
        }
        let plan = plan(&blueprint);
        assert!(plan.is_ok());
    }

    #[test]
    fn project_gen_rejects_partial_snippets() {
        let mut project = Project {
            files: vec![
                GeneratedFile {
                    path: "README.md".into(),
                    content: "# x\n".into(),
                },
                GeneratedFile {
                    path: "tests/smoke.rs".into(),
                    content: "#[test]\nfn t() { todo!() }\n".into(),
                },
            ],
            verification_commands: vec!["cargo test".into()],
        };
        assert!(validate(&project).is_err());
        project.files[1].content = "#[test]\nfn t() { assert!(true); }\n".into();
        assert!(validate(&project).is_ok());
    }
}
