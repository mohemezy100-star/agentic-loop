//! Benchmarks: startup, indexing, compression, API latency,
//! and token savings. 20 repetitions, median reporting.
//! Output shows milliseconds and percentage tokens saved.

use std::path::Path;
use std::time::Instant;

use agentic_loop::api::Api;
use agentic_loop::compress::compress;
use agentic_loop::index::Index;
use agentic_loop::server::Request;
use agentic_loop::tools::builtin_registry;

// SETTINGS: repetitions per measurement; median is reported.
const REPETITIONS: usize = 20;

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    samples[samples.len() / 2]
}

fn bench<F: FnMut()>(mut run: F) -> f64 {
    let mut samples = Vec::new();
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        run();
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    median_ms(samples)
}

fn main() {
    let startup = bench(|| {
        let registry = builtin_registry();
        std::hint::black_box(registry.names().len());
    });
    println!("startup_ms={startup:.3}");

    let files: Vec<(String, String)> = (0..500)
        .map(|i| {
            (
                format!("src/file_{i}.rs"),
                format!("pub fn f_{i}() -> u32 {{ {i} }}\n"),
            )
        })
        .collect();
    let indexing = bench(|| {
        let mut index = Index::new();
        std::hint::black_box(index.update_all(&files));
    });
    println!("indexing_500_files_ms={indexing:.3}");

    let mut text = String::new();
    for i in 0..1000 {
        text.push_str(&format!("filler line {i} with ordinary words here\n"));
    }
    text.push_str("error at src/main.rs:10\n");
    let mut saved_percent = 0u64;
    let compression = bench(|| {
        let compressed = compress(&text, 4000);
        saved_percent = 100 - compressed.kept_percent;
        std::hint::black_box(compressed.after_tokens);
    });
    println!("compression_ms={compression:.3}");
    println!("tokens_saved_percent={saved_percent}");

    let api = Api::new(Path::new(".agentic/tasks.json"), Path::new("."));
    let request = Request {
        method: "GET".into(),
        path: "/api/health".into(),
        headers: Vec::new(),
        body: String::new(),
    };
    let latency = bench(|| {
        std::hint::black_box(api.route(&request).status);
    });
    println!("api_latency_ms={latency:.3}");
    println!("repetitions={REPETITIONS} (median reported)");
}
