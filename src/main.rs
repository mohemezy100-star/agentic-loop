//! Binary entry point. Host mode is the default: a host agent
//! (Codex, Claude Code, Gemini, ...) provides model and execution,
//! this layer provides STATE, gates, and compression. Providers,
//! server, dashboard, and auth are optional serve mode only.
//!
//! Usage (host mode first, no keys or network needed):
//!   agentic-loop            print this help (host mode)
//!   agentic-loop host <cmd> JSON stdin/stdout for a host agent
//!   agentic-loop mcp        MCP tools over stdio
//!   agentic-loop install <target> [--agents a,b] [--dry-run]
//!   agentic-loop doctor [target]   JSON host-integration checks
//!   agentic-loop run <goal> plan with the loop's planner
//!   agentic-loop serve [port]      OPTIONAL dashboard+API+providers
//!   agentic-loop version
//!
//! Serve mode only: optional auth via AGENTIC_USER/AGENTIC_PASSWORD,
//! providers via their env keys. Chat has no echo fallback; mock is
//! demo only and runs only when explicitly selected and labeled.

#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

use agentic_loop::agent_loop;
use agentic_loop::api::Api;
use agentic_loop::budget::{Budget, Limits};
use agentic_loop::cli_agents;
use agentic_loop::config::SETTINGS;
use agentic_loop::host_cli;
use agentic_loop::host_doctor;
use agentic_loop::host_install;
use agentic_loop::mcp;
use agentic_loop::planner;
use agentic_loop::provider::Provider;
use agentic_loop::providers::mock::{Mock, Script};
use agentic_loop::server::Server;
use agentic_loop::tools;

const HELP: &str = "agentic-loop — host layer first (no keys, no network)\n\
  host <cmd>            JSON stdin/stdout: compress context skeleton index rag prompt memory-store memory-recall state\n\
  mcp                   MCP tools over stdio for host agents\n\
  install <target> [--agents a,b] [--dry-run]\n\
  doctor [target]       JSON host-integration checks with exact fixes\n\
  run <goal>            plan with the loop planner\n\
  bench [--quick|--full] [--json] [--check <baseline>]\n  serve [port]          OPTIONAL dashboard + API + providers + auth\n\
  version\n\
Host agent provides model and execution; see AGENTS.md + STATE.md.\n";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|arg| arg.as_str()) {
        Some("version") | Some("--version") => {
            println!("agentic-loop {}", env!("CARGO_PKG_VERSION"));
        }
        Some("run") => run_goal(&args[1..].join(" ")),
        Some("host") => {
            let command = args.get(1).map(String::as_str).unwrap_or("");
            std::process::exit(host_cli::run_stdio(command, Path::new(SETTINGS.workspace)));
        }
        Some("mcp") => {
            std::process::exit(mcp::run_stdio(Path::new(SETTINGS.workspace)));
        }
        Some("install") => std::process::exit(host_install::run_cli(&args[1..])),
        Some("doctor") => std::process::exit(host_doctor::run_cli(&args[1..])),
        Some("bench") => std::process::exit(agentic_loop::bench::run_cli(&args[1..])),
        Some("serve") => serve(
            args.get(1)
                .and_then(|port| port.parse().ok())
                .unwrap_or(SETTINGS.ui_port),
        ),
        None | Some("help") | Some("--help") => print!("{HELP}"),
        Some(other) => {
            eprintln!("unknown command: {other}");
            eprintln!(
                "usage: agentic-loop [serve [port] | run <goal> | host <cmd> | mcp | install <target> | doctor [target] | version]"
            );
            std::process::exit(2);
        }
    }
}

fn serve(port: u16) {
    let workspace = Path::new(SETTINGS.workspace);
    let tasks_file = workspace.join(".agentic/tasks.json");
    if let Some(parent) = tasks_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut api = Api::new(&tasks_file, workspace);
    if let Ok(user) = std::env::var("AGENTIC_USER") {
        let configured = if let Ok(hash) = std::env::var("AGENTIC_PASSWORD_HASH") {
            api.with_auth_hash(&user, &hash)
        } else if let Ok(password) = std::env::var("AGENTIC_PASSWORD") {
            api.try_with_auth(&user, &password)
        } else {
            Ok(api)
        };
        match configured {
            Ok(with_auth) => {
                api = with_auth;
                if api.auth_configured() {
                    println!("auth enabled for user {user}");
                }
            }
            Err(error) => {
                eprintln!("auth config error: {error}");
                std::process::exit(1);
            }
        }
    }
    api.record_event("run-1", "server_started", "agentic-loop serving locally");
    match Server::start(port, api.handler()) {
        Ok(server) => {
            println!("agentic-loop http://{}/", server.addr());
            println!("health: http://{}/health", server.addr());
            loop {
                std::thread::park();
            }
        }
        Err(error) => {
            eprintln!("failed to start server: {error}");
            std::process::exit(1);
        }
    }
}

fn run_goal(goal: &str) {
    if goal.trim().is_empty() {
        eprint!("{HELP}");
        std::process::exit(2);
    }
    // Providers: offline mock proves the wiring without keys;
    // live providers are selected in the UI settings.
    let mut provider = Mock::new(vec![Script::Final(format!("plan for: {goal}"))]);
    let provider_name = provider.name().to_string();
    let provider_health = provider.health();
    println!("provider {provider_name} health {provider_health:?}");
    let agents = cli_agents::discover();
    for agent in &agents {
        println!("cli agent {}", agent.line());
    }
    let registry = tools::builtin_registry();
    println!("tools: {}", registry.names().join(", "));
    let plan = match planner::template_plan(goal) {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("planning failed: {error}");
            std::process::exit(1);
        }
    };
    for (index, step) in plan.steps.iter().enumerate() {
        println!(
            "step {}: {} [{}]",
            index + 1,
            step.action,
            step.verification
        );
    }
    // Loop wiring: budget + cancellation + registry dispatcher.
    let mut dispatcher = tools::builtin_registry();
    let mut budget = Budget::new(Limits::default());
    let cancel = AtomicBool::new(false);
    let report = agent_loop::run(&plan, &mut dispatcher, &mut budget, &cancel, false);
    println!(
        "loop stop={:?} iterations={} verified={}/{}",
        report.stop,
        report.iterations,
        report.steps_verified,
        plan.steps.len()
    );
    println!("{}", report.summary);
}
