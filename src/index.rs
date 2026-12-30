//! Incremental code index: hashing, symbols, dependency edges.
//!
//! Files are content-hashed; unchanged files are not reparsed.
//! Modifying 1 of 500 files reindexes exactly 1 file. Each entry
//! caches its API skeleton (see `src/skeleton.rs`), its symbols,
//! and its `crate::` dependency edges.

use std::collections::HashMap;

use crate::critic::action_hash;
use crate::skeleton::{extract, Skeleton};

// ============================ SETTINGS ============================
pub const MAX_INDEXED_FILES: usize = 5000;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub hash: u64,
    pub symbols: Vec<String>,
    pub edges: Vec<String>,
    pub skeleton: Skeleton,
}

#[derive(Default)]
pub struct Index {
    entries: HashMap<String, Entry>,
    pub total_parses: usize,
}

impl Index {
    pub fn new() -> Index {
        Index::default()
    }

    /// Index one file. Returns true when it was (re)parsed;
    /// unchanged content returns false and is not reparsed.
    pub fn update(&mut self, path: &str, source: &str) -> bool {
        let hash = action_hash(source);
        if self
            .entries
            .get(path)
            .map(|entry| entry.hash == hash)
            .unwrap_or(false)
        {
            return false;
        }
        if self.entries.len() >= MAX_INDEXED_FILES && !self.entries.contains_key(path) {
            return false;
        }
        self.total_parses += 1;
        self.entries.insert(
            path.to_string(),
            Entry {
                path: path.to_string(),
                hash,
                symbols: symbols(source),
                edges: edges(source),
                skeleton: extract(source),
            },
        );
        true
    }

    /// Index many files; returns how many were actually reparsed.
    pub fn update_all(&mut self, files: &[(String, String)]) -> usize {
        files
            .iter()
            .filter(|(path, source)| self.update(path, source))
            .count()
    }

    pub fn get(&self, path: &str) -> Option<&Entry> {
        self.entries.get(path)
    }

    /// Cached skeleton for a file, wired from skeleton extraction.
    pub fn skeleton_for(&self, path: &str) -> Option<&Skeleton> {
        self.entries.get(path).map(|entry| &entry.skeleton)
    }

    pub fn find_symbol(&self, name: &str) -> Vec<&str> {
        let mut paths: Vec<&str> = self
            .entries
            .values()
            .filter(|entry| entry.symbols.iter().any(|symbol| symbol == name))
            .map(|entry| entry.path.as_str())
            .collect();
        paths.sort();
        paths
    }

    pub fn dependents(&self, module: &str) -> Vec<&str> {
        let mut paths: Vec<&str> = self
            .entries
            .values()
            .filter(|entry| entry.edges.iter().any(|edge| edge == module))
            .map(|entry| entry.path.as_str())
            .collect();
        paths.sort();
        paths
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Declared symbol names: struct/enum/trait/fn/const/type.
pub fn symbols(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        let head = trimmed
            .strip_prefix("pub(crate) ")
            .or_else(|| trimmed.strip_prefix("pub "))
            .unwrap_or(trimmed);
        for keyword in ["struct ", "enum ", "trait ", "fn ", "const ", "type "] {
            if let Some(rest) = head.strip_prefix(keyword) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

/// Dependency edges from `use crate::<module>` and `crate::<module>::`.
pub fn edges(source: &str) -> Vec<String> {
    let mut modules = Vec::new();
    for part in source.split("crate::").skip(1) {
        let module: String = part
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !module.is_empty() && !modules.contains(&module) {
            modules.push(module);
        }
    }
    modules.sort();
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_unchanged_files_not_reparsed() {
        let mut files: Vec<(String, String)> = (0..500)
            .map(|i| {
                (
                    format!("src/mod_{i}.rs"),
                    format!("pub fn work_{i}() {{}}\n"),
                )
            })
            .collect();
        let mut index = Index::new();
        assert_eq!(index.update_all(&files), 500);
        assert_eq!(index.update_all(&files), 0);
        files[7].1 = "pub fn changed() {}\n".into();
        // Modifying 1 of 500 files reindexes exactly 1 file.
        assert_eq!(index.update_all(&files), 1);
        assert_eq!(index.total_parses, 501);
    }

    #[test]
    fn index_symbols_edges_and_skeleton() {
        let mut index = Index::new();
        index.update(
            "src/api.rs",
            "use crate::budget::estimate_tokens;\npub struct Api {}\n\
pub fn route() {\n    let _ = crate::events::EventLog::new();\n}\n",
        );
        let entry = index.get("src/api.rs");
        assert!(entry.is_some());
        if let Some(entry) = entry {
            assert!(entry.symbols.contains(&"Api".to_string()));
            assert!(entry.symbols.contains(&"route".to_string()));
            assert!(entry.edges.contains(&"budget".to_string()));
            assert!(entry.edges.contains(&"events".to_string()));
        }
        assert_eq!(index.find_symbol("Api"), vec!["src/api.rs"]);
        assert_eq!(index.dependents("budget"), vec!["src/api.rs"]);
        let skeleton = index.skeleton_for("src/api.rs");
        assert!(skeleton
            .map(|s| s.text.contains("pub struct Api"))
            .unwrap_or(false));
    }
}
