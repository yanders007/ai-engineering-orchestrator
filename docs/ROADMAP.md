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

## v1 — prove the loop with a real agent
1. Publish first release (`v0.1.0` tag) so npx/curl installers work;
   publish npm package.
2. Configure the API agent against a real provider; run one real
   project end to end (decompose → parallel ready tasks → validate).
3. LLM planner replacing the decomposition template.
4. Parallel execution of ready tasks (tokio runner + WebSocket).
5. Git isolation per task: branch/worktree, diff view before validation.

## v2 — depth
6. Second real adapter (CLI agent) to prove provider independence.
7. PostgreSQL + migrations when multi-user matters; auth + permissions.
8. Project intelligence: critical path, load per agent, blocked count.
9. Secrets management, execution limits/quotas, audit log.
10. Code signing + Tauri auto-update.

## Explicitly not now
Hosted website, marketplace, many providers at once, complexity
scores, non-software domains, Python features.
