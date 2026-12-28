import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import pytest
from fastapi.testclient import TestClient


@pytest.fixture()
def client(tmp_path, monkeypatch):
    monkeypatch.setenv("DATABASE_PATH", str(tmp_path / "test.db"))
    for var in ("AGENT_API_URL", "AGENT_API_KEY", "AGENT_MODEL"):
        monkeypatch.delenv(var, raising=False)
    from app.main import app
    with TestClient(app) as c:
        yield c


def make_project(client):
    r = client.post("/projects", json={"name": "Demo", "description": "d"})
    assert r.status_code == 201
    return r.json()["id"]


def test_health_and_agents(client):
    assert client.get("/health").json() == {"status": "ok"}
    ids = {a["id"] for a in client.get("/agents").json()}
    assert ids == {"mock", "api"}


def test_decompose_creates_graph_with_dependencies(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    assert len(tasks) == 6
    assert tasks[0]["ready"] is True
    assert all(t["ready"] is False for t in tasks[1:])
    assert tasks[4]["depends_on"] == [tasks[2]["id"], tasks[3]["id"]]


def test_dependent_task_cannot_run_before_prerequisites(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    r = client.post(f"/tasks/{tasks[1]['id']}/run")
    assert r.status_code == 409


def test_agent_success_awaits_human_validation_then_completes(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    ran = client.post(f"/tasks/{tasks[0]['id']}/run").json()
    assert ran["status"] == "awaiting_validation"  # never self-completed
    done = client.post(f"/tasks/{tasks[0]['id']}/validate", json={"approved": True}).json()
    assert done["status"] == "completed"
    refreshed = client.get(f"/projects/{pid}/tasks").json()
    assert refreshed[1]["ready"] is True  # dependency unlocked


def test_human_rejection_returns_task_to_pending(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    client.post(f"/tasks/{tasks[0]['id']}/run")
    rejected = client.post(f"/tasks/{tasks[0]['id']}/validate",
                           json={"approved": False, "note": "redo"}).json()
    assert rejected["status"] == "pending"
    assert "redo" in rejected["result"]


def test_unconfigured_api_agent_blocks_instead_of_faking(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    ran = client.post(f"/tasks/{tasks[0]['id']}/run", params={"agent_id": "api"}).json()
    assert ran["status"] == "blocked"
    assert "not configured" in ran["result"]


def test_validate_requires_awaiting_validation(client):
    pid = make_project(client)
    tasks = client.post(f"/projects/{pid}/decompose", json={"goal": "Build X"}).json()
    r = client.post(f"/tasks/{tasks[0]['id']}/validate", json={"approved": True})
    assert r.status_code == 409
