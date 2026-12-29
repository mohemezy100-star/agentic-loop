//! Binary entry point. All real work will live in the library modules
//! (see `docs/ARCH.md`); `main` only delegates, per the architecture.

#![forbid(unsafe_code)]

fn main() {
    println!("agentic-loop {}", env!("CARGO_PKG_VERSION"));
}
