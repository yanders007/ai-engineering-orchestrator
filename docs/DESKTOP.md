# Desktop app + CLI — architecture

AI Engineering Orchestrator is **not a website**. It is an installable
desktop application (Tauri 2) plus a command-line tool, in the style of
OpenCode: install with one command, run with one command. The React UI
is only the internal shell rendered inside the desktop window; there is
no hosted web product.

## Pieces

| Piece | Path | Role |
|---|---|---|
| Desktop shell | `frontend/src-tauri/` | Tauri 2 window, product name *AI Engineering Orchestrator*, identifier `com.yanders007.orchestrator` |
| Graph UI | `frontend/src/` | React + React Flow, bundled into the desktop app |
| Backend | `backend/app/` | FastAPI + SQLite orchestration engine |
| CLI | `cli/orchestrator_cli/` | `orchestrator` console script (pip-installable, root `pyproject.toml`) |
| Installers | `install.sh`, `install.ps1` | curl/irm one-liners: check toolchain, clone/update, `pip install --user` |

## Backend sidecar plan

1. **Now (v0):** on launch the Tauri shell spawns the installed CLI as a
   sidecar process — `orchestrator serve --host 127.0.0.1 --port 8000`
   (`frontend/src-tauri/src/lib.rs`) — and kills it on exit. The UI talks
   to `http://127.0.0.1:8000` directly (CORS allows the Tauri origins).
   `ORCHESTRATOR_BACKEND_CMD` overrides the command for development.
   If the CLI is missing, the shell logs it and the UI shows the backend
   as offline instead of failing silently.
2. **Next:** bundle the backend as a real Tauri sidecar binary
   (`bundle.externalBin`, PyInstaller build of `orchestrator serve`) so
   end users need neither Python nor pip; the installer then only
   fetches the desktop bundle.
3. **Later:** code signing + auto-update (Tauri updater), per-OS
   installers (.msi/.dmg/.AppImage) from CI.

CLI commands (`decompose`, `tasks`, `run`, `validate`) use the same
engine and SQLite database directly, so desktop and terminal always
agree on task state. Human validation stays mandatory before green.
