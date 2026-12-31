//! Reproducible repair benchmark. Fixed repo corpus, std-only.
//! Usage: cargo run --release --example repair_bench -- ./target/release/agentic-loop
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress;
use agentic_loop::error::action_hash;
use agentic_loop::host_cli::run;
use agentic_loop::rag::Rag;
use agentic_loop::redact::redact;

const CORPUS: [&str; 7] = [
    "README.md",
    "STATE.md",
    "AGENTS.md",
    "docs/COMPATIBILITY.md",
    "src/host_cli.rs",
    "src/redact.rs",
    "src/mcp.rs",
];

fn fake(label: &str) -> String {
    ["FAKE", label, "VALUE", "0123456789abcdef"].join("-")
}

fn startup_median_ms(binary: &Path, workspace: &Path) -> f64 {
    let mut samples = Vec::new();
    for _ in 0..20 {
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
        let mut lines = 0;
        let mut line = String::new();
        while lines < 2 {
            line.clear();
            let read = stdout.read_line(&mut line).expect("read response");
            assert!(read > 0, "binary closed stdout early");
            lines += 1;
        }
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
        drop(stdin);
        let _ = child.wait();
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (samples[9] + samples[10]) / 2.0
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let binary = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/release/agentic-loop"))
        .canonicalize()
        .expect("binary path");
    let mut corpus = String::new();
    let mut rag = Rag::new();
    for path in CORPUS {
        let text = std::fs::read_to_string(root.join(path)).expect("corpus file");
        println!(
            "corpus_file={path} bytes={} fnv1a64={:016x}",
            text.len(),
            action_hash(&text)
        );
        rag.add_file(path, &text);
        corpus.push_str(&text);
        corpus.push('\n');
    }
    let before = estimate_tokens(&corpus);
    let compressed = compress(&corpus, 2000);
    let after = estimate_tokens(&compressed.text);
    println!("compression_before_tokens={before}");
    println!("compression_after_tokens={after}");
    println!(
        "compression_ratio={:.4}",
        after as f64 / before.max(1) as f64
    );
    let queries = [
        ("shared redactor mask", "src/redact.rs"),
        ("tools list fourteen schema", "src/mcp.rs"),
        ("gate evidence reference", "src/host_cli.rs"),
        (
            "compatibility simulated unverified",
            "docs/COMPATIBILITY.md",
        ),
    ];
    let mut hits = 0;
    for (query, expected) in queries {
        let found = rag
            .search(query)
            .iter()
            .take(3)
            .any(|hit| hit.chunk.path == expected);
        hits += usize::from(found);
        println!("retrieval_query={query:?} expected={expected} hit={found}");
    }
    println!("retrieval_hits={hits}/{}", queries.len());
    let secrets = [
        format!("Bearer {}", fake("BEARER")),
        format!("Authorization: Basic {}", fake("BASIC")),
        format!("Cookie: session={}", fake("COOKIE")),
        format!("x-api-key: {}", fake("HEADERKEY")),
        format!("api_key={}", fake("ASSIGNKEY")),
        format!("client_secret={}", fake("CLIENT")),
        format!("password={}", fake("PASSWORD")),
        format!("https://user:{}@example.invalid/", fake("URL")),
        format!("sk-{}", fake("PREFIXED")),
        format!("ghp_{}", fake("GITHUB")),
    ]
    .join("\n");
    let masked = redact(&secrets);
    println!(
        "redaction_masks={}/10 fake_remaining={}",
        masked.matches("[REDACTED]").count(),
        masked.contains("FAKE")
    );
    // Gate accept/reject + simulated cross-host continuity.
    let dir = std::env::temp_dir().join(format!("agentic-bench07-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp workspace");
    std::fs::write(dir.join("STATE.md"), "# STATE\nNext: 08\n").expect("state");
    let steps = r#"[{"action":"a","gate":"cargo test"}]"#;
    let pass = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"cargo test 90 passed","reference":"STATE.md"}}]}}"#
    );
    let generic = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"pass","evidence":[{{"kind":"test","summary":"done","reference":"STATE.md"}}]}}"#
    );
    let fail_incomplete = format!(
        r#"{{"goal":"g","steps":{steps},"schema_version":2,"verdict":"fail","evidence":[{{"kind":"log","summary":"cargo test failed as recorded","reference":"STATE.md"}}]}}"#
    );
    let handoff = format!(r#"{{"goal":"g","steps":{steps},"verdict":"pass","next":"08"}}"#);
    let mut continuity = 0;
    continuity +=
        usize::from(run("plan", &dir, &format!(r#"{{"goal":"g","steps":{steps}}}"#)).0 == 0);
    continuity += usize::from(run("state-write", &dir, r#"{"text":"work\nNext: 08"}"#).0 == 0);
    continuity += usize::from(
        run(
            "memory-store",
            &dir,
            r#"{"text":"bench continuity note","tags":["bench"]}"#,
        )
        .0 == 0,
    );
    let gate_accept = run("gate", &dir, &pass).0 == 0;
    continuity += usize::from(gate_accept);
    continuity += usize::from(run("state", &dir, "{}").0 == 0);
    continuity += usize::from(run("memory-recall", &dir, r#"{"query":"continuity"}"#).0 == 0);
    continuity += usize::from(run("handoff", &dir, &handoff).0 == 0);
    println!("gate_accept={}", usize::from(gate_accept));
    println!(
        "gate_reject_generic={} gate_reject_fail_incomplete={}",
        usize::from(run("gate", &dir, &generic).0 == 2),
        usize::from(run("gate", &dir, &fail_incomplete).0 == 2)
    );
    println!("continuity_simulated={continuity}/7");
    println!(
        "startup_tools_list_median_ms={:.3}",
        startup_median_ms(&binary, &dir)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
