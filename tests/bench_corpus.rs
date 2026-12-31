//! Corpus manifest, determinism, and README number sync.
use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress_to_percent;
use agentic_loop::redact::redact;
use agentic_loop::sha256::sha256_hex;

#[test]
fn manifest_matches_fixtures_and_categories() {
    let manifest = include_str!("../bench/corpus/MANIFEST.txt");
    let mut categories = Vec::new();
    for row in manifest.lines() {
        let f: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(f.len(), 5, "{row}");
        categories.push(f[1]);
        let bytes = std::fs::read(format!("bench/corpus/{}", f[0])).expect("fixture");
        assert_eq!(bytes.len().to_string(), f[2], "{}", f[0]);
        let text = String::from_utf8(bytes.clone()).expect("utf8");
        assert_eq!(text.lines().count().to_string(), f[3], "{}", f[0]);
        assert_eq!(sha256_hex(&bytes), f[4], "{}", f[0]);
    }
    for required in ["code", "logs", "documentation", "chat", "english", "arabic"] {
        assert!(categories.contains(&required), "{required}");
    }
}

#[test]
fn compression_deterministic_and_readme_numbers_match() {
    let readme = include_str!("../README.md");
    let manifest = include_str!("../bench/corpus/MANIFEST.txt");
    let (mut total_in_tok, mut total_out_tok) = (0u64, 0u64);
    for row in manifest.lines() {
        let f: Vec<&str> = row.split_whitespace().collect();
        let text = std::fs::read_to_string(format!("bench/corpus/{}", f[0])).expect("fixture");
        let redacted = redact(&text);
        let first = compress_to_percent(&redacted, 35);
        let second = compress_to_percent(&redacted, 35);
        assert_eq!(first.text, second.text, "{}", f[0]);
        let in_tok = estimate_tokens(&redacted);
        let out_tok = estimate_tokens(&first.text);
        total_in_tok += in_tok;
        total_out_tok += out_tok;
        assert!(
            readme.contains(&format!("| {} | {} | {} |", f[1], redacted.len(), in_tok)),
            "README row for {}",
            f[1]
        );
    }
    assert!(
        readme.contains(&format!("| total | 20235 | {total_in_tok} |")),
        "README total input"
    );
    assert!(
        readme.contains(&format!("| {total_out_tok} |")),
        "README total output"
    );
}
