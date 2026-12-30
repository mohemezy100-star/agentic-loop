//! Duplicated logic -> smallest behavior-preserving refactor.
//!
//! Repeated normalized blocks become one shared function:
//! 3 duplicated validators become 1 shared function. No
//! refactor without tests before and after, and an accepted
//! refactor must reduce net lines.

use std::collections::HashMap;

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
pub const MIN_BLOCK_LINES: usize = 3;
pub const MIN_OCCURRENCES: usize = 2;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Proposal {
    pub block: String,
    pub occurrences: Vec<(String, usize)>,
    pub shared_name: String,
    pub lines_before: usize,
    pub lines_after: usize,
}

impl Proposal {
    pub fn net_reduction(&self) -> i64 {
        self.lines_before as i64 - self.lines_after as i64
    }

    /// Accept only with tests green before AND after, and a
    /// positive net line reduction.
    pub fn accept(&self, tests_before: bool, tests_after: bool) -> Result<()> {
        if !tests_before || !tests_after {
            return Err(Error::Denied(
                "no refactor without tests before and after".into(),
            ));
        }
        if self.net_reduction() <= 0 {
            return Err(Error::Denied("refactor must reduce net lines".into()));
        }
        Ok(())
    }
}

fn normalized(source: &str) -> Vec<String> {
    source
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .collect()
}

pub fn find_duplicates(files: &[(String, String)]) -> Vec<Proposal> {
    let mut blocks: HashMap<String, Vec<(String, usize)>> = HashMap::new();
    for (path, source) in files {
        let lines = normalized(source);
        if lines.len() < MIN_BLOCK_LINES {
            continue;
        }
        for start in 0..=lines.len() - MIN_BLOCK_LINES {
            let block = lines[start..start + MIN_BLOCK_LINES].join("\n");
            if block.len() < 40 {
                continue;
            }
            blocks
                .entry(block)
                .or_default()
                .push((path.clone(), start + 1));
        }
    }
    let mut proposals: Vec<Proposal> = blocks
        .into_iter()
        .filter(|(_, places)| {
            let mut unique: Vec<&(String, usize)> = Vec::new();
            for place in places {
                if !unique
                    .iter()
                    .any(|seen| seen.0 == place.0 && seen.1.abs_diff(place.1) < MIN_BLOCK_LINES)
                {
                    unique.push(place);
                }
            }
            unique.len() >= MIN_OCCURRENCES
        })
        .map(|(block, occurrences)| {
            let count = occurrences.len();
            // Before: block repeated. After: one shared function
            // (block + signature + brace) plus one call per site.
            let lines_before = count * MIN_BLOCK_LINES;
            let lines_after = MIN_BLOCK_LINES + 2 + count;
            Proposal {
                block,
                occurrences,
                shared_name: "shared_helper".into(),
                lines_before,
                lines_after,
            }
        })
        .filter(|proposal| proposal.net_reduction() > 0)
        .collect();
    proposals.sort_by_key(|proposal| std::cmp::Reverse(proposal.net_reduction()));
    proposals.dedup_by(|a, b| a.block == b.block);
    proposals.truncate(20);
    proposals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validator(name: &str) -> String {
        format!(
            "pub fn {name}(value: &str) -> bool {{\n    \
let trimmed = value.trim();\n    \
!trimmed.is_empty() && trimmed.len() <= 64\n}}\n"
        )
    }

    #[test]
    fn refactor_three_validators_become_one_shared() {
        let files = vec![
            ("src/a.rs".into(), validator("valid_name")),
            ("src/b.rs".into(), validator("valid_title")),
            ("src/c.rs".into(), validator("valid_label")),
        ];
        let proposals = find_duplicates(&files);
        assert!(!proposals.is_empty());
        assert!(proposals[0].occurrences.len() >= 3);
        assert!(proposals[0].net_reduction() > 0);
        assert!(proposals[0].accept(true, true).is_ok());
    }

    #[test]
    fn refactor_requires_tests_before_and_after() {
        let files = vec![
            ("src/a.rs".into(), validator("valid_name")),
            ("src/b.rs".into(), validator("valid_title")),
            ("src/c.rs".into(), validator("valid_label")),
        ];
        let proposals = find_duplicates(&files);
        assert!(proposals[0].accept(false, true).is_err());
        assert!(proposals[0].accept(true, false).is_err());
        assert!(find_duplicates(&[("src/a.rs".into(), "fn a() {}\n".into())]).is_empty());
    }
}
