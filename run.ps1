# agentic-loop first run (Windows). No downloads, no admin.
# One command reaches the dashboard setup check.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# SETTINGS: local dashboard port (127.0.0.1 only).
$Port = if ($env:AGENTIC_PORT) { $env:AGENTIC_PORT } else { "8787" }

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  Write-Error "Rust (cargo) not found. Install from https://rustup.rs then rerun."
}
if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) {
  Write-Error "curl not found. It is required for provider HTTPS calls."
}
Write-Host "cargo: $(cargo --version)"
Write-Host "curl: $((curl.exe --version | Select-Object -First 1))"

# Keys stay in the environment; never printed here.
foreach ($name in "DEEPSEEK_API_KEY", "ANTHROPIC_API_KEY") {
  $value = [Environment]::GetEnvironmentVariable($name)
  if ($value) { Write-Host "${name}: set" } else { Write-Host "${name}: not set (optional)" }
}

cargo build --release --offline
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Dashboard: http://127.0.0.1:$Port/"
& .\target\release\agentic-loop.exe serve $Port
