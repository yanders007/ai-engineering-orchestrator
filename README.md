# AI Engineering Orchestrator

**Installable desktop app + CLI, written in Rust** (Tauri 2 shell,
axum local server, SQLite) — in the style of OpenCode, not a website.
Describe a project; the platform decomposes it into a task graph,
assigns agents, tracks dependencies, and a human validates results
before anything turns green. The React graph UI is only the internal
shell inside the desktop window.

Architecture: [docs/DESKTOP.md](docs/DESKTOP.md) ·
priorities: [docs/ROADMAP.md](docs/ROADMAP.md) ·
IDE/MCP connectors: [docs/IDE.md](docs/IDE.md).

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
orchestrator run-ready 1           # all ready tasks, concurrently
orchestrator stats 1               # counts, depth, critical path, blocked
orchestrator git-branch 1 --repo . # branch orchestrator/task-1 (+ --worktree <path>)
orchestrator validate 1            # human gate: only this turns a task green
orchestrator projects              # list / reopen existing projects
orchestrator add-task 1 "Ship it" --depends-on 3 --agent cli
orchestrator retry 2               # retry a blocked task
orchestrator diff 2 --repo .       # review changes before validating
orchestrator activity 1            # audit log
orchestrator export 1 --out p.json # portable project JSON (+ import)
orchestrator settings              # masked settings (KEY=value to set)
orchestrator serve                 # local API sidecar on 127.0.0.1:8000
```

## Develop

```bash
cargo test --workspace             # 16 core tests: graph, gate, CRUD, settings, export

# Performance: fat-LTO/strip/panic=abort release profile, WAL SQLite
# with indexes + cached statements, 2-query task listing (no N+1),
# lazy React Flow chunk (shell ~148 kB, graph ~203 kB incl. CSS).
cargo clippy --workspace --all-targets
cd frontend && npm install && npm run desktop:dev   # Tauri window + Rust sidecar
```

CI (`.github/workflows/ci.yml`) runs fmt/clippy/tests + frontend build
on every push/PR. Release (`.github/workflows/release.yml`) builds the
CLI for Linux/Windows/macOS and the Tauri bundles on `v*` tags.

## How it works

1. Create a project with a goal → LLM planner decomposes it when
   `AGENT_API_*` is set (JSON tasks + dependencies, validated, cycle
   check), honest 6-task template fallback otherwise.
2. A task is *ready* only when its prerequisites are `completed`.
   `run-ready` / `POST /projects/{id}/run-ready` executes all ready
   tasks concurrently; state changes broadcast on WebSocket `/ws`
   and the desktop graph refreshes live.
3. Run a ready task: the assigned agent (mock by default; API agent via
   `--agent api` once `AGENT_API_*` env vars are set; external CLI
   agent via `--agent cli` once `AGENT_CLI_CMD` is set, prompt on
   stdin, timeout `AGENT_CLI_TIMEOUT_SECS`) executes it.
4. Agent success → `awaiting_validation`. Only human validation moves
   it to `completed` (green). Rejection returns it to pending.
5. Colors: green completed · orange in progress · red blocked ·
   grey pending.

Project intelligence: `GET /projects/{id}/stats` (counts by status,
ready, depth, critical path, blocked tasks), shown in the desktop
stats bar. Git isolation: `orchestrator git-branch <task>` creates
branch `orchestrator/task-<id>`, optionally as a linked worktree;
the desktop diff panel (`GET /tasks/{id}/diff?repo=`, stat + capped
patch) reviews changes before validation.

Desktop completeness: project list/reopen, onboarding, search/filter,
per-task agent selection (mock/API/CLI/MCP), edit/add/delete tasks and
dependencies, retry blocked, activity feed, settings page (agent
config in local SQLite, secrets masked, env overrides), export/import
project JSON, keyboard shortcuts (`n` goal, `/` search, `r` run ready,
`v` validate, `?` help). MCP adapter probes stdio servers
(`initialize` + `tools/list`) and stays honestly blocked until
`tools/call` mapping exists; CLI agent can run inside Docker via
`AGENT_DOCKER_IMAGE`. See [docs/IDE.md](docs/IDE.md).

Agent adapters implement one Rust trait
(`crates/orchestrator-core/src/lib.rs`, `AgentAdapter`) so providers
(API/CLI/MCP) plug in without touching the engine. Desktop and CLI
share the same engine and SQLite database.

## Legacy Python version

`backend/` (FastAPI) and `cli/` (Python CLI) are the deprecated v0
prototype, kept as reference only. The Rust workspace
(`crates/orchestrator-core`, `crates/orchestrator-server`,
`crates/orchestrator-cli`) replaces them; do not add features there.
