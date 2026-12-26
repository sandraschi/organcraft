set windows-shell := ["powershell.exe", "-NoProfile", "-Command"]

default:
    @just --list

# Everything CI checks, in order. Stops at the first failure.
ci: fmt-check check test smoke probe

check:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo test --workspace

fmt-check:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo fmt --all --check

# Start the app binary without a window or audio device and check its parts are wired.
smoke:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo run -q -p organcraft-app -- --smoke; if ($LASTEXITCODE -ne 0) { exit 1 }

# Real stdio probe of the MCP server (needs mcp-central-docs next to this repo).
probe:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo build -q -p organcraft-mcp; & ..\\mcp-central-docs\\scripts\\Test-RustMcpStdio.ps1 -Exe target\\debug\\organcraft-mcp.exe -McpArgs mcp,'--automation-read-root',docs,'--automation-write-root',target -ProbeTool craft_health -MinTools 100; if ($LASTEXITCODE -ne 0) { exit 1 }

run-app:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo run -p organcraft-app -- --control 14134

run-mcp:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo run -p organcraft-mcp -- mcp --automation-read-root "$env:USERPROFILE\\GrandOrgue" --automation-write-root "$env:USERPROFILE\\Music"

run-cli *ARGS:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo run -p organcraft-mcp -- {{ARGS}}

build-release:
    $env:Path = "$env:USERPROFILE\\.cargo\\bin;$env:Path"; cargo build --release --workspace

# Regenerate docs/THIRD_PARTY.md (shown under Help > Licenses & Notices) after a dependency change.
notices:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\\notices.ps1

# Build and stage dist/ (plain exes, installer, launcher zip, SHA256SUMS). Nothing is published.
release-dry:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1

# Same, then tag, push the tag and upload to GitHub (clean, pushed trunk required).
release:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 -Publish
