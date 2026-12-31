//! Reproducible benchmark: synthetic corpus in bench/corpus,
//! production compression path, real-binary startup timing.
//! Usage: cargo build --release &&
//!   cargo run --release --example repair_bench -- ./target/release/agentic-loop
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress_to_percent;
use agentic_loop::redact::redact;
use agentic_loop::sha256::sha256_hex;

fn startup_once(binary: &Path, workspace: &Path) -> f64 {
    let start = Instant::now();
    let mut child = Command::new(binary)
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn binary");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2024-11-05","capabilities":{{}},"clientInfo":{{"name":"bench","version":"0"}}}}}}"#
    )
    .expect("initialize");
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .expect("initialized");
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{{}}}}"#
    )
    .expect("tools/list");
    stdin.flush().expect("flush");
    let mut tools = 0usize;
    for _ in 0..2 {
        let mut line = String::new();
        let read = stdout.read_line(&mut line).expect("read response");
        assert!(read > 0, "binary closed stdout early");
        tools = line.matches("\"inputSchema\"").count().max(tools);
    }
    assert_eq!(tools, 14, "tools/list must return 14 tools");
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    drop(stdin);
    let _ = child.wait();
    elapsed
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let binary = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/release/agentic-loop"))
        .canonicalize()
        .expect("binary path; build first: cargo build --release");
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    if profile == "debug" {
        eprintln!("WARNING: debug build; timing is not representative. Use --release.");
    }
    println!(
        "environment os={} arch={} profile={profile}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!("token_estimator=ceil(chars/4) estimated internal, not external tokenizers");
    let manifest =
        std::fs::read_to_string(root.join("bench/corpus/MANIFEST.txt")).expect("manifest");
    let facts_text = std::fs::read_to_string(root.join("bench/corpus/FACTS.txt")).expect("facts");
    let mut facts: Vec<(&str, &str)> = Vec::new();
    for row in facts_text.lines() {
        if row.starts_with('#') || row.is_empty() {
            continue;
        }
        let (category, fact) = row.split_once('\t').expect("fact row");
        facts.push((category, fact));
    }
    println!("corpus=synthetic estimated_internal_tokens=true fact_retention=verbatim_substring");
    let (mut total_in, mut total_out, mut total_in_tok, mut total_out_tok) = (0, 0, 0u64, 0u64);
    let (mut total_retained, mut total_facts) = (0usize, 0usize);
    for row in manifest.lines().filter(|row| !row.starts_with('#')) {
        let fields: Vec<&str> = row.split_whitespace().collect();
        let (name, category) = (fields[0], fields[1]);
        let bytes = std::fs::read(root.join("bench/corpus").join(name)).expect("corpus file");
        assert_eq!(sha256_hex(&bytes), fields[4], "manifest sha256 {name}");
        let text = String::from_utf8(bytes).expect("utf8 corpus");
        // Production order: output values are redacted, then
        // compression runs on the redacted text.
        let redacted = redact(&text);
        let compressed = compress_to_percent(&redacted, 35);
        let in_tok = estimate_tokens(&redacted);
        let out_tok = estimate_tokens(&compressed.text);
        let category_facts: Vec<&str> = facts
            .iter()
            .filter(|(fact_category, _)| *fact_category == category)
            .map(|(_, fact)| *fact)
            .collect();
        let retained = category_facts
            .iter()
            .filter(|fact| compressed.text.contains(**fact))
            .count();
        total_retained += retained;
        total_facts += category_facts.len();
        println!(
            "category={category} file={name} input_bytes={} input_tokens_est={in_tok} output_bytes={} output_tokens_est={out_tok} ratio={:.4} facts_retained={retained} facts_total={}",
            redacted.len(),
            compressed.text.len(),
            out_tok as f64 / in_tok.max(1) as f64,
            category_facts.len()
        );
        total_in += redacted.len();
        total_out += compressed.text.len();
        total_in_tok += in_tok;
        total_out_tok += out_tok;
    }
    println!(
        "total input_bytes={total_in} input_tokens_est={total_in_tok} output_bytes={total_out} output_tokens_est={total_out_tok} ratio={:.4} facts_retained={total_retained} facts_total={total_facts}",
        total_out_tok as f64 / total_in_tok.max(1) as f64
    );
    let dir = std::env::temp_dir().join(format!("agentic-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp workspace");
    std::fs::write(dir.join("STATE.md"), "# STATE\n").expect("state");
    for _ in 0..3 {
        startup_once(&binary, &dir);
    }
    let mut samples: Vec<f64> = (0..21).map(|_| startup_once(&binary, &dir)).collect();
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    println!(
        "startup_plus_tools_list runs=21 warmup=3 median_ms={:.3} min_ms={:.3} max_ms={:.3} machine_specific=true",
        samples[10], samples[0], samples[20]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
