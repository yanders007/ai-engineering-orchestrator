# Roadmap — AI Engineering Orchestrator

**Rust-first desktop + CLI** (user decisions, 2026-12-28): a real
installable desktop application like OpenCode — not a website, whole
software in Rust for performance, installed by one command
(`npx ai-engineering-orchestrator`, curl/irm installers downloading
release binaries). Compilation happens in GitHub Actions (release
matrix), not on the user's PC. Core value = managing collective agent
work (graph, dependencies, human validation), not aggregating models.

## v0 — Rust core + packaging (this repo state)
- [x] Rust workspace: `orchestrator-core` (models, SQLite/rusqlite,
      decomposition, readiness, validation gate, `AgentAdapter` trait,
      mock + API agent), `orchestrator-server` (axum, same endpoints
      as legacy FastAPI, Tauri CORS), `orchestrator-cli` (clap binary
      `orchestrator`: serve/decompose/tasks/run/validate)
- [x] Rust tests: decomposition, readiness, validation gate, rejection
- [x] Tauri 2 shell spawning the bundled Rust sidecar
      (`bundle.externalBin`, PATH fallback)
- [x] GitHub Actions: CI (fmt/clippy/test + frontend) and Release
      (tag `v*`: CLI linux/windows/macos + Tauri bundles)
- [x] npm installer (`npm/`, postinstall downloads release binary),
      `install.sh` / `install.ps1` download release binary, no pip
- [x] React Flow graph UI, validated colors
- Legacy Python `backend/` + `cli/` deprecated, reference only

## v1 — complete loop (implemented; CI green, CLI binaries released)
- [x] LLM planner: OpenAI-compatible decomposition when `AGENT_API_*`
      set, JSON parse/validate/cycle-check, template fallback
- [x] Parallel execution: `run-ready` CLI + `POST /projects/{id}/run-ready`,
      ready tasks concurrent, WebSocket `/ws` broadcast, live graph
- [x] Git isolation per task: branch `orchestrator/task-<id>`,
      optional worktree, diff stat (`git-branch` CLI)
- [x] Second adapter: CLI agent (`AGENT_CLI_CMD`, stdin prompt, timeout)
- [x] Project intelligence: `GET /projects/{id}/stats`, desktop stats bar
- [x] Diff view in desktop before validation
      (`GET /tasks/{id}/diff?repo=`, stat + capped patch, diff panel)
- [ ] Publish npm package so `npx` installer works
      (needs the owner's npm account)
- [ ] Configure the API agent against a real provider; run one real
      project end to end (needs the owner's API key)

## v2 — depth (implemented)
- [x] Project list / reopen existing, onboarding empty state
- [x] Delete project/task, edit task, manual add task + dependency
      (cycle-checked), retry blocked, agent selection per task
- [x] Search/filter tasks (UI + `?q=&status=`), keyboard shortcuts
- [x] Activity log table + desktop feed (audit trail, no secrets)
- [x] Settings page: `AGENT_API_*` / CLI / MCP / Docker stored in DB,
      secrets masked, env overrides
- [x] MCP adapter (stdio JSON-RPC initialize + tools/list probe,
      honest blocked until tools/call mapping), IDE connector docs
      (docs/IDE.md)
- [x] Docker execution environment for the CLI agent
      (`AGENT_DOCKER_IMAGE`)
- [x] Export/import project JSON (desktop + CLI)
- [ ] PostgreSQL + migrations when multi-user matters; auth + permissions
- [ ] Code signing + Tauri auto-update; MCP tools/call execution

## Explicitly not now
Hosted website, marketplace, many providers at once, complexity
scores, non-software domains, Python features.
