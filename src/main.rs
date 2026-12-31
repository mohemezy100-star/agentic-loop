//! Host-only entrypoint: MCP stdio server launched by a host agent.
//!
//! Workspace is pinned at startup by `--workspace PATH` or
//! `AGENTIC_LOOP_WORKSPACE`; both set and different is rejected.
//! No pin falls back to the canonical launch cwd.
use std::io::IsTerminal;
use std::path::PathBuf;

fn pinned_workspace(arg: Option<PathBuf>) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let env = std::env::var(agentic_loop::workspace::WORKSPACE_ENV).ok();
    match agentic_loop::workspace::resolve_pin(arg.as_deref(), env.as_deref(), &cwd) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("--workspace") => {
            if let Some(message) = agentic_loop::mcp::terminal_refusal(
                std::io::stdin().is_terminal(),
                std::io::stdout().is_terminal(),
            ) {
                eprintln!("{message}");
                std::process::exit(2);
            }
            let (workspace_arg, rest) = match agentic_loop::workspace::extract_workspace_arg(&args)
            {
                Ok(parts) => parts,
                Err(message) => {
                    eprintln!("{message}");
                    std::process::exit(2);
                }
            };
            if !rest.is_empty() {
                eprintln!("unknown invocation: {}. agentic-loop works only inside an MCP host agent; use --help or --version for diagnostics.", agentic_loop::redact::redact(&rest.join(" ")));
                std::process::exit(2);
            }
            let workspace = pinned_workspace(workspace_arg);
            std::process::exit(agentic_loop::mcp::run_stdio(&workspace));
        }
        Some("--help") | Some("-h") if args.len() == 1 => {
            println!(
                "agentic-loop {} Host-Only Edition",
                env!("CARGO_PKG_VERSION")
            );
            println!("\nWorks only inside MCP host agents as an MCP stdio server.\nNo arguments or --workspace PATH: MCP stdio (host-launched), workspace pinned by arg or AGENTIC_LOOP_WORKSPACE.\n--help/--version/doctor: diagnostics only.\ndoctor [--host codex|claude|deepseek|qoder|generic] [--config PATH] [--workspace PATH]: read-only checks, FAIL exits 1.\ndoctor --scan-state [--workspace PATH]: scan state files for stored secret patterns (counts only), exits 0 clean, 3 findings, 1 error.\ninstall --list | install <host> --print: print documented MCP config, writes nothing.");
        }
        Some("install") => {
            let executable = std::env::current_exe().ok();
            let (code, stdout, stderr) =
                agentic_loop::install::render(&args[1..], executable.as_deref());
            print!("{stdout}");
            eprint!("{stderr}");
            std::process::exit(code);
        }
        Some("doctor") => match agentic_loop::doctor::parse_args(&args[1..]) {
            Ok(options) => {
                let workspace = pinned_workspace(options.workspace.clone());
                let (code, report) = agentic_loop::doctor::run(&workspace, &options);
                println!("{report}");
                std::process::exit(code);
            }
            Err(message) => {
                println!(
                    "FAIL doctor/args: {message}; fix: doctor [--host NAME] [--config PATH] [--workspace PATH] | doctor --scan-state [--workspace PATH]"
                );
                std::process::exit(1);
            }
        },
        Some("--version") | Some("-V") if args.len() == 1 => {
            println!("agentic-loop {}", env!("CARGO_PKG_VERSION"));
        }
        Some(other) => {
            eprintln!("unknown invocation: {}. agentic-loop works only inside an MCP host agent; use --help or --version for diagnostics.", agentic_loop::redact::redact(other));
            std::process::exit(2);
        }
    }
}
