//! agentic-loop 0.4.0 Host-Only Edition: MCP stdio layer inside
//! host agents. Not a standalone agent, dashboard, or provider client.
#![forbid(unsafe_code)]
pub mod bench;
pub mod budget;
pub mod compress;
pub mod context;
pub mod doctor;
pub mod error;
pub mod examples;
pub mod host_cli;
pub mod index;
pub mod injection;
pub mod install;
pub mod json;
pub mod limits;
pub mod mcp;
pub mod memory;
pub mod persist;
pub mod prompt;
pub mod rag;
pub mod redact;
pub mod safe_write;
pub mod sha256;
pub mod skeleton;
pub mod tool_output;
pub mod workspace;
