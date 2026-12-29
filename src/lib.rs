//! agentic-loop: a full-stack agentic AI system in Rust above Codex,
//! DeepSeek, Claude Code, Qoder, and other CLI agents.
//!
//! Architecture and module layers live in `docs/ARCH.md`; the product
//! specification and its 12 acceptance tests live in `docs/SPEC.md`.
//!
//! Modules are registered here in the same step that creates them, in
//! layer order (lowest first): settings, error, hash, types, compress,
//! state, policy, tools, provider, providers, verify, agent_loop,
//! report, http, cli. None exist yet; this scaffold compiles empty.

#![forbid(unsafe_code)]
