# IDE & MCP connectors

The orchestrator is a desktop app + CLI; IDEs and external agents plug
in through the same adapter contract (`AgentAdapter` in
`crates/orchestrator-core`), never by forking the engine.

## MCP servers (stdio)

Set `AGENT_MCP_CMD` (env, desktop Settings page, or
`orchestrator settings AGENT_MCP_CMD=...`) to the command that starts
an MCP server on stdio, e.g.:

```bash
AGENT_MCP_CMD="npx -y @modelcontextprotocol/server-filesystem /path/to/repo"
orchestrator run <task-id> --agent mcp
```

The adapter spawns the server, sends JSON-RPC `initialize`,
`notifications/initialized`, then `tools/list`, and reports the
discovered tools. It is an honest stub: task execution is **not**
mapped to `tools/call` yet, because which tool to call with which
arguments is a per-server decision. The task therefore ends
`blocked` with the tool list — never a fake success. Timeout:
`AGENT_MCP_TIMEOUT_SECS` (default 10).

## IDE integration today

- **CLI from any IDE terminal**: `orchestrator decompose|tasks|run|`
  `run-ready|validate|stats|diff|export|import` against the same
  SQLite DB the desktop uses (`--db` / `DATABASE_PATH`).
- **Local HTTP API**: `orchestrator serve` on 127.0.0.1:8000 —
  `GET /projects`, `GET /projects/{id}/tasks?q=&status=`,
  `POST /tasks/{id}/run|retry|validate`, `GET /tasks/{id}/diff?repo=`,
  `GET /projects/{id}/activity|export`, `GET|PUT /settings`,
  WebSocket `/ws` for live task-state events. An IDE extension can
  poll/subscribe without any hosted service.
- **External coding-agent CLIs** (OpenCode-style tools): set
  `AGENT_CLI_CMD` to the tool's headless command; the task prompt is
  piped on stdin and stdout becomes the deliverable awaiting human
  validation. Add `AGENT_DOCKER_IMAGE` to run that command isolated
  in Docker (`docker run --rm -i <image> sh -c "$AGENT_CLI_CMD"`).
- **Git isolation**: `orchestrator git-branch <task> --repo .`
  creates `orchestrator/task-<id>` (optional `--worktree <path>`) so
  each agent works on its own branch; review with
  `orchestrator diff <task> --repo .` or the desktop diff panel
  before validating.

## Not yet

A native VS Code/JetBrains extension and MCP `tools/call` execution
mapping are future work; the API/CLI/MCP-probe surfaces above are the
stable contract they will build on.
