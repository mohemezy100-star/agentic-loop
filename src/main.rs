//! Host-only entrypoint: MCP stdio server launched by a host agent.
use std::io::IsTerminal;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            if let Some(message) = agentic_loop::mcp::terminal_refusal(
                std::io::stdin().is_terminal(),
                std::io::stdout().is_terminal(),
            ) {
                eprintln!("{message}");
                std::process::exit(2);
            }
            let workspace =
                std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
            std::process::exit(agentic_loop::mcp::run_stdio(&workspace));
        }
        Some("--help") | Some("-h") if args.len() == 1 => {
            println!(
                "agentic-loop {} Host-Only Edition",
                env!("CARGO_PKG_VERSION")
            );
            println!("\nWorks only inside MCP host agents as an MCP stdio server.\nNo arguments: MCP stdio (host-launched). --help/--version: diagnostics only.");
        }
        Some("--version") | Some("-V") if args.len() == 1 => {
            println!("agentic-loop {}", env!("CARGO_PKG_VERSION"));
        }
        Some(other) => {
            eprintln!("unknown invocation: {other}. agentic-loop works only inside an MCP host agent; use --help or --version for diagnostics.");
            std::process::exit(2);
        }
    }
}
