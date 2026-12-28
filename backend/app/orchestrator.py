"""Orchestration core: decomposition stub, readiness, assignment, validation."""
from .agents.api_agent import ApiAgent
from .agents.base import AgentAdapter, AgentTask
from .agents.mock_agent import MockAgent
from .db import connect
from .models import Task, TaskStatus

AGENTS: dict[str, AgentAdapter] = {a.id: a for a in (MockAgent(), ApiAgent())}

# Decomposition stub: a fixed, honest template. Replacing this with an
# LLM planner is roadmap step 2 — the graph/dependency contract stays.
TEMPLATE = [
    ("Analyse the goal", "Scope, constraints and acceptance criteria", []),
    ("Design the solution", "Architecture and interfaces", [0]),
    ("Implement core", "Main implementation", [1]),
    ("Write tests", "Unit and integration tests", [1]),
    ("Integrate and verify", "Merge results, run tests, check criteria", [2, 3]),
    ("Document", "README and usage notes", [4]),
]


def _row_to_task(conn, row) -> Task:
    deps = [r["depends_on_id"] for r in conn.execute(
        "SELECT depends_on_id FROM dependencies WHERE task_id = ?", (row["id"],))]
    ready = False
    if row["status"] == TaskStatus.pending.value:
        if not deps:
            ready = True
        else:
            done = {r["id"] for r in conn.execute(
                "SELECT id FROM tasks WHERE status = 'completed'")}
            ready = all(d in done for d in deps)
    return Task(id=row["id"], project_id=row["project_id"], title=row["title"],
                description=row["description"], status=row["status"],
                agent_id=row["agent_id"], result=row["result"],
                depends_on=deps, ready=ready)


def list_tasks(project_id: int) -> list[Task]:
    with connect() as conn:
        rows = conn.execute(
            "SELECT * FROM tasks WHERE project_id = ? ORDER BY id", (project_id,)).fetchall()
        return [_row_to_task(conn, r) for r in rows]


def get_task(task_id: int) -> Task | None:
    with connect() as conn:
        row = conn.execute("SELECT * FROM tasks WHERE id = ?", (task_id,)).fetchone()
        return _row_to_task(conn, row) if row else None


def decompose(project_id: int, goal: str) -> list[Task]:
    # Default assignment is the mock agent so the demo flows end to end;
    # the API agent can be selected per run once configured.
    agent_ids = ["mock"]
    with connect() as conn:
        ids: list[int] = []
        for i, (title, desc, dep_idx) in enumerate(TEMPLATE):
            cur = conn.execute(
                "INSERT INTO tasks (project_id, title, description, agent_id) VALUES (?, ?, ?, ?)",
                (project_id, f"{title}: {goal}" if i == 0 else title, desc,
                 agent_ids[i % len(agent_ids)]))
            ids.append(cur.lastrowid)
            for d in dep_idx:
                conn.execute(
                    "INSERT INTO dependencies (task_id, depends_on_id) VALUES (?, ?)",
                    (ids[i], ids[d]))
    return list_tasks(project_id)


class NotReadyError(Exception):
    pass


def run_task(task_id: int, agent_id: str | None = None) -> Task:
    task = get_task(task_id)
    if task is None:
        raise KeyError(task_id)
    if task.status == TaskStatus.completed:
        raise NotReadyError("Task already completed")
    if not task.ready and task.status == TaskStatus.pending:
        raise NotReadyError("Prerequisites are not completed yet")
    agent = AGENTS.get(agent_id or task.agent_id or "mock", AGENTS["mock"])
    with connect() as conn:
        conn.execute("UPDATE tasks SET status = 'in_progress' WHERE id = ?", (task_id,))
    result = agent.execute(AgentTask(task.id, task.title, task.description))
    # Agent success only reaches awaiting_validation — never completed.
    status = "awaiting_validation" if result.success else "blocked"
    output = result.output if result.success else result.blocked_reason
    with connect() as conn:
        conn.execute("UPDATE tasks SET status = ?, result = ? WHERE id = ?",
                     (status, output, task_id))
    return get_task(task_id)


def validate_task(task_id: int, approved: bool, note: str = "") -> Task:
    task = get_task(task_id)
    if task is None:
        raise KeyError(task_id)
    if task.status != TaskStatus.awaiting_validation:
        raise NotReadyError("Only a task awaiting validation can be validated")
    status = "completed" if approved else "pending"
    result = task.result if approved else f"Rejected by human: {note}".strip()
    with connect() as conn:
        conn.execute("UPDATE tasks SET status = ?, result = ? WHERE id = ?",
                     (status, result, task_id))
    return get_task(task_id)
