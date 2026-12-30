//! Chunking and BM25 ranking over project files.
//!
//! Files are split into overlapping line chunks; a query ranks
//! chunks by BM25 (term frequency, inverse document frequency,
//! length normalization), so "session expiry" ranks auth.rs
//! above UI code. At most [`MAX_CHUNKS`] chunks within
//! [`MAX_TOKENS`] estimated tokens are returned.

use std::collections::HashMap;

use crate::budget::estimate_tokens;

// ============================ SETTINGS ============================
pub const CHUNK_LINES: usize = 40;
pub const CHUNK_OVERLAP_LINES: usize = 8;
pub const MAX_CHUNKS: usize = 8;
pub const MAX_TOKENS: u64 = 2000;
pub const BM25_K1: f64 = 1.2;
pub const BM25_B: f64 = 0.75;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Chunk {
    pub path: String,
    pub start_line: usize,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub chunk: Chunk,
    pub score: f64,
}

pub fn chunk_file(path: &str, source: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let step = CHUNK_LINES.saturating_sub(CHUNK_OVERLAP_LINES).max(1);
    let mut chunks = Vec::new();
    let mut start = 0;
    loop {
        let end = (start + CHUNK_LINES).min(lines.len());
        chunks.push(Chunk {
            path: path.to_string(),
            start_line: start + 1,
            text: lines[start..end].join("\n"),
        });
        if end >= lines.len() {
            break;
        }
        start += step;
    }
    chunks
}

fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|term| term.len() > 1)
        .map(|term| term.to_string())
        .collect()
}

#[derive(Default)]
pub struct Rag {
    chunks: Vec<Chunk>,
}

impl Rag {
    pub fn new() -> Rag {
        Rag::default()
    }

    pub fn add_file(&mut self, path: &str, source: &str) {
        self.chunks.retain(|chunk| chunk.path != path);
        self.chunks.extend(chunk_file(path, source));
    }

    pub fn search(&self, query: &str) -> Vec<Hit> {
        self.search_with_limits(query, MAX_CHUNKS, MAX_TOKENS)
    }

    pub fn search_with_limits(&self, query: &str, max_chunks: usize, max_tokens: u64) -> Vec<Hit> {
        let query_terms = terms(query);
        if query_terms.is_empty() || self.chunks.is_empty() {
            return Vec::new();
        }
        let docs: Vec<Vec<String>> = self
            .chunks
            .iter()
            .map(|chunk| terms(&format!("{} {}", chunk.path, chunk.text)))
            .collect();
        let total_docs = docs.len() as f64;
        let avg_len = docs.iter().map(|doc| doc.len()).sum::<usize>() as f64 / total_docs;
        let mut doc_freq: HashMap<&str, usize> = HashMap::new();
        for doc in &docs {
            let mut seen: Vec<&str> = Vec::new();
            for term in doc {
                if !seen.contains(&term.as_str()) {
                    seen.push(term);
                    *doc_freq.entry(term.as_str()).or_insert(0) += 1;
                }
            }
        }
        let mut hits: Vec<Hit> = Vec::new();
        for (chunk, doc) in self.chunks.iter().zip(&docs) {
            let mut score = 0.0;
            for term in &query_terms {
                let freq = doc.iter().filter(|t| *t == term).count() as f64;
                if freq == 0.0 {
                    continue;
                }
                let df = *doc_freq.get(term.as_str()).unwrap_or(&0) as f64;
                let idf = ((total_docs - df + 0.5) / (df + 0.5) + 1.0).ln();
                let norm = 1.0 - BM25_B + BM25_B * (doc.len() as f64 / avg_len.max(1.0));
                score += idf * (freq * (BM25_K1 + 1.0)) / (freq + BM25_K1 * norm);
            }
            if score > 0.0 {
                hits.push(Hit {
                    chunk: chunk.clone(),
                    score,
                });
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.chunk.path.cmp(&b.chunk.path))
                .then(a.chunk.start_line.cmp(&b.chunk.start_line))
        });
        let mut selected = Vec::new();
        let mut used_tokens = 0;
        for hit in hits {
            if selected.len() >= max_chunks.min(MAX_CHUNKS) {
                break;
            }
            let cost = estimate_tokens(&hit.chunk.text);
            if used_tokens + cost > max_tokens.min(MAX_TOKENS) && !selected.is_empty() {
                continue;
            }
            used_tokens += cost;
            selected.push(hit);
        }
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rag_session_expiry_ranks_auth_above_ui() {
        let mut rag = Rag::new();
        rag.add_file(
            "src/frontend.rs",
            "dashboard button session label\nclick handler renders expiry text\n",
        );
        rag.add_file(
            "src/auth.rs",
            "session token expiry check\nsession expiry removes expired session\n\
valid_session rejects expiry\n",
        );
        rag.add_file("src/budget.rs", "token budget cost limits\n");
        let hits = rag.search("session expiry");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].chunk.path, "src/auth.rs");
    }

    #[test]
    fn rag_chunk_and_token_limits() {
        let mut rag = Rag::new();
        for i in 0..30 {
            rag.add_file(
                &format!("src/mod_{i}.rs"),
                &"session expiry detail line with words\n".repeat(80),
            );
        }
        let hits = rag.search("session expiry");
        assert!(hits.len() <= MAX_CHUNKS);
        let tokens: u64 = hits
            .iter()
            .map(|hit| estimate_tokens(&hit.chunk.text))
            .sum();
        assert!(tokens <= MAX_TOKENS || hits.len() == 1);
        assert_eq!(chunk_file("a.rs", &"line\n".repeat(100)).len(), 3);
    }
}
