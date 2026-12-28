# Roadmap — AI Engineering Orchestrator

Validated scope: web MVP first (React + FastAPI + SQLite), Tauri later.
Core value = managing collective agent work (graph, dependencies, human
validation), not aggregating models.

## v0 — skeleton (this repo state)
- [x] FastAPI + SQLite: projects, tasks, dependencies
- [x] Decomposition stub (fixed template, honest placeholder)
- [x] Dependency readiness: a task is ready only when prerequisites are completed
- [x] Agent adapter contract (`backend/app/agents/base.py`)
- [x] Mock agent (deterministic, proves orchestration) + API agent stub
      (OpenAI-compatible, env-configured, blocks honestly when unconfigured)
- [x] Human validation gate: agent success → `awaiting_validation`,
      only a human moves a task to `completed` (green)
- [x] React Flow graph, validated colors: green completed, orange in
      progress, red blocked, grey pending

## v1 — prove the loop with a real agent
1. Configure the API agent against a real provider; run one real project
   end to end (decompose → parallel ready tasks → validate → integrate).
2. LLM planner replacing the decomposition template (same graph contract).
3. Parallel execution of ready tasks (async runner + WebSocket status).
4. Git isolation per task: branch/worktree, diff view before validation.

## v2 — depth
5. Second real adapter (CLI agent) to prove provider independence.
6. PostgreSQL + migrations when multi-user matters; auth + permissions.
7. Project intelligence: critical path, load per agent, blocked count.
8. Secrets management, execution limits/quotas, audit log.

## v3 — packaging
9. Tauri desktop shell around the proven web app.
10. Docker-isolated execution environments.

## Explicitly not now
Marketplace, many providers at once, complexity scores, non-software domains.
