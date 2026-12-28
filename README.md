# AI Engineering Orchestrator — MVP v0

Multi-agent orchestration platform for software engineering: describe a
project, the platform decomposes it into a task graph, assigns agents,
tracks dependencies, and a human validates results before anything turns
green. Full specification: see the project spec document; priorities in
[docs/ROADMAP.md](docs/ROADMAP.md).

Stack (v0): React + TypeScript + Vite + React Flow · FastAPI · SQLite.
Tauri/PostgreSQL/Docker come later, once the core loop is proven.

## Run

Backend:
```bash
cd backend
python -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt
uvicorn app.main:app --reload --port 8000
```

Frontend:
```bash
cd frontend
npm install
npm run dev   # http://localhost:5173 (proxies /api to :8000)
```

Tests:
```bash
cd backend
pip install -r requirements-dev.txt
pytest
```

## How it works
1. Create a project with a goal → decomposition stub creates 6 tasks with
   dependencies (LLM planner is roadmap v1).
2. A task is *ready* only when its prerequisites are `completed`.
3. Run a ready task: the assigned agent (mock by default; API agent via
   `?agent_id=api` once `AGENT_API_*` env vars are set) executes it.
4. Agent success → `awaiting_validation`. Only human validation moves it
   to `completed` (green). Rejection returns it to pending.
5. Colors: green completed · orange in progress · red blocked · grey pending.

Agent adapters implement one contract (`backend/app/agents/base.py`) so
providers (API/CLI/MCP) plug in without touching the engine.
