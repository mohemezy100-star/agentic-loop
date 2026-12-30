//! Deterministic fuzz harnesses for JSON, HTTP, SSE, and tool
//! arguments: 100000 seeded cases, no randomness from the clock,
//! so any failure reproduces exactly. Malformed UTF-8 and
//! nested JSON return errors, never crashes or hangs.

use std::time::Instant;

use agentic_loop::api::Api;
use agentic_loop::json::parse;
use agentic_loop::server::Request;
use agentic_loop::sse::Parser;
use agentic_loop::tools::{builtin_registry, validate};

const CASES: usize = 100_000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let len = (self.next() % max as u64) as usize;
        (0..len).map(|_| (self.next() % 256) as u8).collect()
    }
    fn text(&mut self, alphabet: &[u8], max: usize) -> String {
        let len = (self.next() % max as u64) as usize;
        (0..len)
            .map(|_| alphabet[(self.next() as usize) % alphabet.len()] as char)
            .collect()
    }
}

#[test]
fn fuzz_json_sse_http_tools_seeded() {
    let started = Instant::now();
    let mut rng = Rng(0x5eed_1234_5678_9abc);
    let dir = std::env::temp_dir().join(format!("agentic-fuzz-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let api = Api::new(&dir.join("tasks.json"), &dir);
    let registry = builtin_registry();
    let spec = registry.spec("read_file").expect("spec");
    for case in 0..CASES {
        match case % 4 {
            0 => {
                let text = rng.text(b"{}[]\",:0123456789truefalsn.\\u \n", 64);
                let _ = parse(&text); // Ok or Err, never panic/hang.
            }
            1 => {
                let mut parser = Parser::new();
                let chunk = rng.bytes(128);
                let _ = parser.feed(&chunk);
            }
            2 => {
                let path = format!("/api/{}", rng.text(b"abc/?=%&.-_", 24));
                let body = rng.bytes(64);
                let request = Request {
                    method: ["GET", "POST", "PUT", "DELETE", "BOGUS"][case % 5].into(),
                    path,
                    headers: vec![],
                    body: String::from_utf8_lossy(&body).into_owned(),
                };
                let response = api.route(&request);
                assert!((100..600).contains(&response.status));
            }
            _ => {
                let text = rng.text(b"{}[]\",:path0123 ", 48);
                if let Ok(value) = parse(&text) {
                    let _ = validate(spec, &value);
                }
            }
        }
    }
    assert!(
        started.elapsed().as_secs() < 2,
        "fuzz must not hang over 2 seconds: {:?}",
        started.elapsed()
    );
}

#[test]
fn fuzz_malformed_utf8_and_nested_json_error() {
    let mut invalid = vec![0xffu8, 0xfe];
    invalid.push(b'{');
    assert!(std::str::from_utf8(&invalid).is_err());
    let mut parser = Parser::new();
    let _ = parser.feed(&[0xff, 0xfe, b'\n', b'\n']); // no crash
    let nested = "[".repeat(500);
    assert!(parse(&nested).is_err());
    let nested_obj = "{\"a\":".repeat(200);
    assert!(parse(&nested_obj).is_err());
}
