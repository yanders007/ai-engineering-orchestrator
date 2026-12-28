from contextlib import asynccontextmanager

from fastapi import FastAPI, HTTPException
from fastapi.middleware.cors import CORSMiddleware

from . import orchestrator
from .db import connect, init_db
from .models import DecomposeRequest, Project, ProjectCreate, Task, ValidateRequest


@asynccontextmanager
async def lifespan(_app: FastAPI):
    init_db()
    yield


app = FastAPI(title="AI Engineering Orchestrator — MVP v0", lifespan=lifespan)
app.add_middleware(CORSMiddleware, allow_origins=["http://localhost:5173"],
                   allow_methods=["*"], allow_headers=["*"])


@app.get("/health")
def health():
    return {"status": "ok"}


@app.get("/agents")
def agents():
    return [{"id": a.id, "name": a.name, "capabilities": a.capabilities}
            for a in orchestrator.AGENTS.values()]


@app.post("/projects", response_model=Project, status_code=201)
def create_project(body: ProjectCreate):
    init_db()
    with connect() as conn:
        cur = conn.execute("INSERT INTO projects (name, description) VALUES (?, ?)",
                           (body.name, body.description))
        row = conn.execute("SELECT * FROM projects WHERE id = ?", (cur.lastrowid,)).fetchone()
    return Project(**dict(row))


@app.get("/projects", response_model=list[Project])
def list_projects():
    init_db()
    with connect() as conn:
        return [Project(**dict(r)) for r in conn.execute("SELECT * FROM projects ORDER BY id")]


@app.post("/projects/{project_id}/decompose", response_model=list[Task])
def decompose(project_id: int, body: DecomposeRequest):
    init_db()
    with connect() as conn:
        if not conn.execute("SELECT 1 FROM projects WHERE id = ?", (project_id,)).fetchone():
            raise HTTPException(404, "Project not found")
    return orchestrator.decompose(project_id, body.goal)


@app.get("/projects/{project_id}/tasks", response_model=list[Task])
def tasks(project_id: int):
    init_db()
    return orchestrator.list_tasks(project_id)


@app.post("/tasks/{task_id}/run", response_model=Task)
def run(task_id: int, agent_id: str | None = None):
    try:
        return orchestrator.run_task(task_id, agent_id)
    except KeyError:
        raise HTTPException(404, "Task not found")
    except orchestrator.NotReadyError as exc:
        raise HTTPException(409, str(exc))


@app.post("/tasks/{task_id}/validate", response_model=Task)
def validate(task_id: int, body: ValidateRequest):
    try:
        return orchestrator.validate_task(task_id, body.approved, body.note)
    except KeyError:
        raise HTTPException(404, "Task not found")
    except orchestrator.NotReadyError as exc:
        raise HTTPException(409, str(exc))
