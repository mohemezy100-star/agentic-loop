//! Corpus manifest, determinism, fact retention, and README sync.
use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress_to_percent;
use agentic_loop::redact::redact;
use agentic_loop::sha256::sha256_hex;

const CATEGORIES: [&str; 6] = ["code", "logs", "documentation", "chat", "english", "arabic"];

fn manifest_rows() -> Vec<Vec<&'static str>> {
    include_str!("../bench/corpus/MANIFEST.txt")
        .lines()
        .filter(|row| !row.starts_with('#'))
        .map(|row| row.split_whitespace().collect())
        .collect()
}

fn facts() -> Vec<(&'static str, &'static str)> {
    include_str!("../bench/corpus/FACTS.txt")
        .lines()
        .filter(|row| !row.starts_with('#') && !row.is_empty())
        .map(|row| row.split_once('\t').expect("fact row"))
        .collect()
}

#[test]
fn manifest_matches_fixtures_and_categories() {
    let manifest = include_str!("../bench/corpus/MANIFEST.txt");
    assert!(manifest.contains("corpus_version=2"), "version marker");
    let mut categories = Vec::new();
    let mut total_bytes = 0usize;
    for f in manifest_rows() {
        assert_eq!(f.len(), 5, "{f:?}");
        categories.push(f[1]);
        let bytes = std::fs::read(format!("bench/corpus/{}", f[0])).expect("fixture");
        assert_eq!(bytes.len().to_string(), f[2], "{}", f[0]);
        assert!(bytes.len() >= 10 * 1024, "{} below 10 KiB", f[0]);
        total_bytes += bytes.len();
        assert!(!bytes.contains(&b'\r'), "{} must keep LF endings", f[0]);
        let text = String::from_utf8(bytes.clone()).expect("utf8");
        assert_eq!(text.lines().count().to_string(), f[3], "{}", f[0]);
        assert_eq!(sha256_hex(&bytes), f[4], "{}", f[0]);
    }
    assert!(
        total_bytes >= 80 * 1024,
        "corpus below 80 KiB: {total_bytes}"
    );
    for required in CATEGORIES {
        assert!(categories.contains(&required), "{required}");
    }
}

#[test]
fn compression_deterministic_and_readme_numbers_match() {
    let readme = include_str!("../README.md");
    let benchmarks = include_str!("../BENCHMARKS.md");
    let all_facts = facts();
    let (mut total_in, mut total_out) = (0usize, 0usize);
    let (mut total_in_tok, mut total_out_tok) = (0u64, 0u64);
    let (mut total_retained, mut total_facts) = (0usize, 0usize);
    for f in manifest_rows() {
        let text = std::fs::read_to_string(format!("bench/corpus/{}", f[0])).expect("fixture");
        let redacted = redact(&text);
        assert_eq!(redacted, text, "{} triggers secret redaction", f[0]);
        let first = compress_to_percent(&redacted, 35);
        let second = compress_to_percent(&redacted, 35);
        assert_eq!(first.text, second.text, "{}", f[0]);
        let in_tok = estimate_tokens(&redacted);
        let out_tok = estimate_tokens(&first.text);
        let category_facts: Vec<&str> = all_facts
            .iter()
            .filter(|(category, _)| *category == f[1])
            .map(|(_, fact)| *fact)
            .collect();
        assert!(category_facts.len() >= 5, "{} facts", f[1]);
        for fact in &category_facts {
            assert!(text.contains(fact), "{} missing fact {fact}", f[1]);
        }
        let retained = category_facts
            .iter()
            .filter(|fact| first.text.contains(**fact))
            .count();
        total_in += redacted.len();
        total_out += first.text.len();
        total_in_tok += in_tok;
        total_out_tok += out_tok;
        total_retained += retained;
        total_facts += category_facts.len();
        let row = format!(
            "| {} | {} | {} | {} | {} | {:.4} | {}/{} |",
            f[1],
            redacted.len(),
            in_tok,
            first.text.len(),
            out_tok,
            out_tok as f64 / in_tok.max(1) as f64,
            retained,
            category_facts.len()
        );
        assert!(readme.contains(&row), "README row {row}");
        assert!(benchmarks.contains(&row), "BENCHMARKS row {row}");
    }
    let total_row = format!(
        "| total | {} | {} | {} | {} | {:.4} | {}/{} |",
        total_in,
        total_in_tok,
        total_out,
        total_out_tok,
        total_out_tok as f64 / total_in_tok.max(1) as f64,
        total_retained,
        total_facts
    );
    assert!(readme.contains(&total_row), "README total {total_row}");
    assert!(
        benchmarks.contains(&total_row),
        "BENCHMARKS total {total_row}"
    );
}
