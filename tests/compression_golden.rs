//! Golden tests measuring context, tool-output, prompt, and
//! skeleton compression. Required facts are preserved in 100
//! percent of cases; ratios are measured and printed as a
//! results table (run with --nocapture to see it).

use agentic_loop::budget::estimate_tokens;
use agentic_loop::compress::compress;
use agentic_loop::context::{pack, Item, Kind};
use agentic_loop::prompt::PromptSpec;
use agentic_loop::skeleton::extract;
use agentic_loop::tool_output::compress_log;

fn ratio(before: u64, after: u64) -> u64 {
    if before == 0 {
        0
    } else {
        after * 100 / before
    }
}

#[test]
fn compression_golden_context() {
    let mut items = vec![
        Item::new(Kind::Rules, "rules", "never write outside workspace"),
        Item::new(Kind::State, "state", "step 72 done, next 73"),
    ];
    for i in 0..200 {
        items.push(Item::new(
            Kind::OldChat,
            "chat",
            &format!("old message {i} with filler words to spend tokens"),
        ));
    }
    let packed = pack(&items, 500);
    let before: u64 = items.iter().map(|i| estimate_tokens(&i.body)).sum();
    println!(
        "| context | {} -> {} tokens ({}%) |",
        before,
        packed.tokens_used,
        ratio(before, packed.tokens_used)
    );
    assert!(packed.tokens_used <= 500);
    assert!(packed.text.contains("never write outside workspace"));
    assert!(packed.text.contains("step 72 done"));
}

#[test]
fn compression_golden_tool_output() {
    let mut log = String::new();
    for i in 0..5000 {
        log.push_str(&format!("info line {i} compiling module\n"));
    }
    log.push_str("error[E0502] at src/api.rs:42:9 borrow conflict\n");
    let out = compress_log(&log);
    let before = estimate_tokens(&log);
    let after = estimate_tokens(&out.text);
    println!(
        "| tool-output | {before} -> {after} tokens ({}%) |",
        ratio(before, after)
    );
    assert!(out.text.lines().count() <= 120);
    assert!(out.text.contains("error[E0502]"));
    assert!(out.text.contains("src/api.rs:42:9"));
}

#[test]
fn compression_golden_prompt_and_text() {
    // 10000 tokens compress to <=4000 preserving paths/errors.
    let mut text = String::new();
    for i in 0..1000 {
        text.push_str(&format!("filler line {i} with many ordinary words here\n"));
    }
    text.push_str("error at src/main.rs:10 decision: keep std only\n");
    let compressed = compress(&text, 4000);
    println!(
        "| text | {} -> {} tokens ({}%) |",
        compressed.before_tokens,
        compressed.after_tokens,
        ratio(compressed.before_tokens, compressed.after_tokens)
    );
    assert!(compressed.after_tokens <= 4000);
    assert!(compressed.text.contains("src/main.rs:10"));

    let mut spec = PromptSpec::coding("fix auth", "src/auth.rs", "patch", "cargo test");
    spec.context = text.clone();
    let prompt = spec.build_with_budget(500).expect("prompt");
    println!(
        "| prompt | {} -> {} tokens ({}%) |",
        estimate_tokens(&text),
        estimate_tokens(&prompt),
        ratio(estimate_tokens(&text), estimate_tokens(&prompt))
    );
    assert!(prompt.contains("You are"));
    assert!(prompt.contains("GATE: cargo test"));
}

#[test]
fn compression_golden_skeleton() {
    let mut source =
        String::from("/// Session store.\npub struct Auth {\n    pub user: String,\n}\n");
    for i in 0..100 {
        source.push_str(&format!(
            "pub fn helper_{i}(x: u32) -> u32 {{\n    let y = x + {i};\n    y * 2\n}}\n"
        ));
    }
    let skeleton = extract(&source);
    println!(
        "| skeleton | {} -> {} tokens ({}%, reduction {}%) |",
        skeleton.before_tokens,
        skeleton.after_tokens,
        ratio(skeleton.before_tokens, skeleton.after_tokens),
        skeleton.reduction_percent
    );
    assert!(skeleton.after_tokens < skeleton.before_tokens);
    assert!(skeleton.text.contains("pub struct Auth"));
    assert!(skeleton.text.contains("helper_0"));
}
