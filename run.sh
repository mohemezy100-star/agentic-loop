#!/bin/sh
# agentic-loop first run (macOS/Linux). No downloads, no admin.
# One command reaches the dashboard setup check.
set -eu
cd "$(dirname "$0")"

# SETTINGS: local dashboard port (127.0.0.1 only).
PORT="${AGENTIC_PORT:-8787}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust (cargo) not found. Install from https://rustup.rs then rerun." >&2
  exit 1
fi
if ! command -v curl >/dev/null 2>&1; then
  echo "curl not found. It is required for provider HTTPS calls." >&2
  exit 1
fi
echo "cargo: $(cargo --version)"
echo "curl: $(curl --version | head -n 1)"

# Keys stay in the environment; never printed here.
for name in DEEPSEEK_API_KEY ANTHROPIC_API_KEY; do
  eval "value=\${$name:-}"
  if [ -n "$value" ]; then echo "$name: set"; else echo "$name: not set (optional)"; fi
done

cargo build --release --offline
echo "Dashboard: http://127.0.0.1:$PORT/"
exec ./target/release/agentic-loop serve "$PORT"
