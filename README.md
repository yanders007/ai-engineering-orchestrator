# AI Engineering Orchestrator

**Installable desktop app + CLI, written in Rust** (Tauri 2 shell,
axum local server, SQLite) — in the style of OpenCode, not a website.
Describe a project; the platform decomposes it into a task graph,
assigns agents, tracks dependencies, and a human validates results
before anything turns green. The React graph UI is only the internal
shell inside the desktop window.

Architecture: [docs/DESKTOP.md](docs/DESKTOP.md) ·
priorities: [docs/ROADMAP.md](docs/ROADMAP.md) ·
spec: [docs/SPEC.md](docs/SPEC.md) if present.

## Install (one command)

```bash
npx ai-engineering-orchestrator --help   # npm, downloads the Rust binary
npm install -g ai-engineering-orchestrator
```

Linux / macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/yanders007/ai-engineering-orchestrator/main/install.sh | bash
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/yanders007/ai-engineering-orchestrator/main/install.ps1 | iex
```

From source (Rust toolchain, https://rustup.rs):

```bash
cargo install --git https://github.com/yanders007/ai-engineering-orchestrator orchestrator-cli
```

Desktop app: download the installer for your OS from
[GitHub Releases](https://github.com/yanders007/ai-engineering-orchestrator/releases)
(.msi / .dmg / .AppImage). Binaries are compiled by GitHub Actions on
every `v*` tag — no local Rust needed.

> Until the first release is published, the download installers print
> the `cargo install` fallback instead of pretending to work.

## Use

```bash
orchestrator --help
orchestrator decompose "Build a REST API with tests"
orchestrator tasks 1
orchestrator run 1
orchestrator validate 1            # human gate: only this turns a task green
orchestrator serve                 # local API sidecar on 127.0.0.1:8000
```

## Develop

```bash
cargo test --workspace             # core: graph, readiness, validation gate
cargo clippy --workspace --all-targets
cd frontend && npm install && npm run desktop:dev   # Tauri window + Rust sidecar
```

CI (`.github/workflows/ci.yml`) runs fmt/clippy/tests + frontend build
on every push/PR. Release (`.github/workflows/release.yml`) builds the
CLI for Linux/Windows/macOS and the Tauri bundles on `v*` tags.

## How it works

1. Create a project with a goal → decomposition stub creates 6 tasks
   with dependencies (LLM planner is roadmap v1).
2. A task is *ready* only when its prerequisites are `completed`.
3. Run a ready task: the assigned agent (mock by default; API agent via
   `--agent api` once `AGENT_API_*` env vars are set) executes it.
4. Agent success → `awaiting_validation`. Only human validation moves
   it to `completed` (green). Rejection returns it to pending.
5. Colors: green completed · orange in progress · red blocked ·
   grey pending.

Agent adapters implement one Rust trait
(`crates/orchestrator-core/src/lib.rs`, `AgentAdapter`) so providers
(API/CLI/MCP) plug in without touching the engine. Desktop and CLI
share the same engine and SQLite database.

## Legacy Python version

`backend/` (FastAPI) and `cli/` (Python CLI) are the deprecated v0
prototype, kept as reference only. The Rust workspace
(`crates/orchestrator-core`, `crates/orchestrator-server`,
`crates/orchestrator-cli`) replaces them; do not add features there.
