"""`orchestrator` command — desktop backend + headless control.

Like OpenCode-style tools: one command installs, one command runs.
Commands talk directly to the local SQLite database (same engine as the
desktop app), so no server needs to be running for decompose/tasks/run/
validate. `serve` starts the FastAPI backend the Tauri shell connects to.
"""
from __future__ import annotations

import argparse
import os
import sys


def _engine(db: str | None):
    if db:
        os.environ["DATABASE_PATH"] = db
    from app import orchestrator
    from app.db import connect, init_db

    init_db()
    return orchestrator, connect


def _print_tasks(tasks) -> None:
    marks = {"completed": "●", "in_progress": "◐", "blocked": "✖",
             "awaiting_validation": "?", "pending": "○"}
    for t in tasks:
        deps = f" deps={t.depends_on}" if t.depends_on else ""
        ready = " ready" if t.ready else ""
        print(f"{marks.get(t.status.value, '○')} [{t.id}] {t.title} — {t.status.value}{ready}{deps}")
        if t.result:
            print(f"    {t.result}")


def cmd_serve(args) -> int:
    if args.db:
        os.environ["DATABASE_PATH"] = args.db
    import uvicorn

    print(f"AI Engineering Orchestrator backend on http://{args.host}:{args.port}")
    uvicorn.run("app.main:app", host=args.host, port=args.port)
    return 0


def cmd_decompose(args) -> int:
    orchestrator, connect = _engine(args.db)
    with connect() as conn:
        cur = conn.execute(
            "INSERT INTO projects (name, description) VALUES (?, ?)",
            (args.name or args.goal[:60], args.goal))
        project_id = cur.lastrowid
    print(f"Project {project_id}: {args.goal}")
    _print_tasks(orchestrator.decompose(project_id, args.goal))
    return 0


def cmd_tasks(args) -> int:
    orchestrator, _ = _engine(args.db)
    tasks = orchestrator.list_tasks(args.project_id)
    if not tasks:
        print(f"No tasks for project {args.project_id}")
        return 1
    _print_tasks(tasks)
    return 0


def cmd_run(args) -> int:
    orchestrator, _ = _engine(args.db)
    try:
        task = orchestrator.run_task(args.task_id, args.agent)
    except KeyError:
        print(f"Task {args.task_id} not found", file=sys.stderr)
        return 1
    except orchestrator.NotReadyError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    _print_tasks([task])
    if task.status.value == "awaiting_validation":
        print(f"Validate with: orchestrator validate {task.id}")
    return 0


def cmd_validate(args) -> int:
    orchestrator, _ = _engine(args.db)
    try:
        task = orchestrator.validate_task(args.task_id, not args.reject, args.note)
    except KeyError:
        print(f"Task {args.task_id} not found", file=sys.stderr)
        return 1
    except orchestrator.NotReadyError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    _print_tasks([task])
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog="orchestrator",
        description="AI Engineering Orchestrator — desktop app backend + CLI")
    p.add_argument("--db", help="SQLite path (default: $DATABASE_PATH or orchestrator.db)")
    sub = p.add_subparsers(dest="command", required=True)

    s = sub.add_parser("serve", help="start the backend the desktop app connects to")
    s.add_argument("--host", default="127.0.0.1")
    s.add_argument("--port", type=int, default=8000)
    s.set_defaults(func=cmd_serve)

    d = sub.add_parser("decompose", help="create a project, decompose a goal into a task graph")
    d.add_argument("goal")
    d.add_argument("--name")
    d.set_defaults(func=cmd_decompose)

    t = sub.add_parser("tasks", help="list tasks of a project")
    t.add_argument("project_id", type=int)
    t.set_defaults(func=cmd_tasks)

    r = sub.add_parser("run", help="run a ready task with its agent")
    r.add_argument("task_id", type=int)
    r.add_argument("--agent")
    r.set_defaults(func=cmd_run)

    v = sub.add_parser("validate", help="human-validate a task awaiting validation")
    v.add_argument("task_id", type=int)
    v.add_argument("--reject", action="store_true")
    v.add_argument("--note", default="")
    v.set_defaults(func=cmd_validate)
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
