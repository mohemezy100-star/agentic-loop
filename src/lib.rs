//! agentic-loop: a full-stack agentic AI system in Rust above Codex,
//! DeepSeek, Claude Code, Qoder, and other CLI agents.
//!
//! Architecture and module layers live in `docs/ARCH.md`; the product
//! specification and its 12 acceptance tests live in `docs/SPEC.md`.
//!
//! Modules are registered here in the same step that creates them, in
//! layer order (lowest first). Planned order: error, config, log, json, http_client, types, budget, context, hash,
//! compress, tool_output, planner, executor, verifier, critic, agent_loop, provider, state, policy, tools, provider, providers, verify,
//! report, http, cli.

#![forbid(unsafe_code)]

pub mod agent_loop;
pub mod api;
pub mod auth;
pub mod bench;
pub mod budget;
pub mod cli_agents;
pub mod cli_runner;
pub mod compress;
pub mod config;
pub mod context;
pub mod critic;
pub mod error;
pub mod events;
pub mod examples;
pub mod executor;
pub mod frontend;
pub mod host_cli;
pub mod host_doctor;
pub mod host_install;
pub mod http_client;
pub mod http_headers;
pub mod index;
pub mod injection;
pub mod json;
pub mod limits;
pub mod log;
pub mod mcp;
pub mod memory;
pub mod persist;
pub mod planner;
pub mod policy;
pub mod project_gen;
pub mod prompt;
pub mod provider;
pub mod providers;
pub mod rag;
pub mod redact;
pub mod refactor;
pub mod repair;
pub mod retry;
pub mod review;
pub mod router;
pub mod server;
pub mod skeleton;
pub mod sse;
pub mod ssrf;
pub mod tasks;
pub mod testgen;
pub mod tool_output;
pub mod tools;
pub mod types;
pub mod verifier;
