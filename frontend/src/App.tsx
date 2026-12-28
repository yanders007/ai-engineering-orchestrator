import {
  lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState,
} from "react";
import {
  COLORS, type Activity, type AgentInfo, type DiffReport, type Project,
  type Status, type Task,
} from "./types";

// React Flow is the bulk of the bundle: split it (and its CSS) into a
// lazy chunk so the app shell paints before the graph code loads.
const Graph = lazy(() => import("./Graph"));

interface Stats {
  total: number; pending: number; in_progress: number; blocked: number;
  awaiting_validation: number; completed: number; ready: number;
  depth: number; critical_path: number; blocked_tasks: number[];
}

const SETTING_KEYS = [
  "AGENT_API_URL", "AGENT_API_KEY", "AGENT_MODEL", "AGENT_CLI_CMD",
  "AGENT_CLI_TIMEOUT_SECS", "AGENT_MCP_CMD", "AGENT_MCP_TIMEOUT_SECS",
  "AGENT_DOCKER_IMAGE",
] as const;

// Desktop (Tauri) talks straight to the local sidecar backend;
// browser dev uses the Vite /api proxy. This is not a hosted website.
const API_BASE =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window
    ? "http://127.0.0.1:8000"
    : "/api";

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(`${API_BASE}${path}`, {
    headers: { "Content-Type": "application/json" }, ...init,
  });
  if (!r.ok) {
    const text = await r.text().catch(() => "");
    throw new Error(text || r.statusText);
  }
  return r.status === 204 ? (undefined as T) : r.json();
}

const post = (body?: unknown): RequestInit => ({
  method: "POST", body: body ? JSON.stringify(body) : undefined,
});

export default function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectId, setProjectId] = useState<number | null>(null);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [selected, setSelected] = useState<Task | null>(null);
  const [goal, setGoal] = useState("Build a REST API with tests");
  const [error, setError] = useState("");
  const [stats, setStats] = useState<Stats | null>(null);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [activity, setActivity] = useState<Activity[]>([]);
  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<Status | "">("");
  const [panel, setPanel] = useState<"task" | "activity" | "settings" | "help">("task");
  const [settings, setSettings] = useState<Record<string, string>>({});
  const [diff, setDiff] = useState<DiffReport | null>(null);
  const [repo, setRepo] = useState(".");
  const [editTitle, setEditTitle] = useState("");
  const [editDesc, setEditDesc] = useState("");
  const [newTitle, setNewTitle] = useState("");
  const [newDep, setNewDep] = useState("");
  const goalRef = useRef<HTMLInputElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const refreshProjects = useCallback(async () => {
    setProjects(await api<Project[]>("/projects").catch(() => []));
  }, []);

  const refresh = useCallback(async (pid: number) => {
    const t = await api<Task[]>(`/projects/${pid}/tasks`);
    setTasks(t);
    setSelected((s) => t.find((x) => x.id === s?.id) ?? null);
    setStats(await api<Stats>(`/projects/${pid}/stats`).catch(() => null));
    setActivity(await api<Activity[]>(`/projects/${pid}/activity`).catch(() => []));
  }, []);

  useEffect(() => {
    refreshProjects();
    api<AgentInfo[]>("/agents").then(setAgents).catch(() => {});
  }, [refreshProjects]);

  useEffect(() => {
    if (selected) { setEditTitle(selected.title); setEditDesc(selected.description); }
    setDiff(null);
  }, [selected?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const openProject = useCallback(async (pid: number) => {
    setProjectId(pid); setSelected(null);
    await refresh(pid).catch((e) => setError(String(e)));
  }, [refresh]);

  const start = async () => {
    try {
      setError("");
      const p = await api<Project>("/projects", post({ name: goal, description: "" }));
      await api(`/projects/${p.id}/decompose`, post({ goal }));
      await refreshProjects();
      await openProject(p.id);
    } catch (e) { setError(String(e)); }
  };

  // Live updates: server broadcasts task-state changes on /ws.
  useEffect(() => {
    if (!projectId) return;
    const url = API_BASE.startsWith("http")
      ? `${API_BASE.replace(/^http/, "ws")}/ws`
      : `ws://${window.location.hostname}:8000/ws`;
    const ws = new WebSocket(url);
    ws.onmessage = () => { refresh(projectId).catch(() => {}); };
    return () => ws.close();
  }, [projectId, refresh]);

  const act = useCallback(async (path: string, init: RequestInit = post()) => {
    if (!projectId) return;
    try {
      setError("");
      await api(path, init);
      await refresh(projectId);
      await refreshProjects();
    } catch (e) { setError(String(e)); }
  }, [projectId, refresh, refreshProjects]);

  const onSelect = useCallback((t: Task | null) => {
    setSelected(t); if (t) setPanel("task");
  }, []);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return tasks.filter((t) =>
      (!q || t.title.toLowerCase().includes(q)
        || t.description.toLowerCase().includes(q))
      && (!statusFilter || t.status === statusFilter));
  }, [tasks, query, statusFilter]);

  const loadSettings = async () => {
    setSettings(await api<Record<string, string>>("/settings").catch(() => ({})));
    setPanel("settings");
  };

  const exportProject = async () => {
    if (!projectId) return;
    const data = await api<unknown>(`/projects/${projectId}/export`);
    const url = URL.createObjectURL(new Blob(
      [JSON.stringify(data, null, 2)], { type: "application/json" }));
    const a = document.createElement("a");
    a.href = url; a.download = `project-${projectId}.json`; a.click();
    URL.revokeObjectURL(url);
  };

  const importProject = async (file: File) => {
    try {
      const data = JSON.parse(await file.text());
      const p = await api<Project>("/projects/import", post(data));
      await refreshProjects();
      await openProject(p.id);
    } catch (e) { setError(String(e)); }
  };

  // Keyboard shortcuts (ignored while typing in a field).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement).tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
        if (e.key === "Escape") (e.target as HTMLElement).blur();
        return;
      }
      if (e.key === "/") { e.preventDefault(); searchRef.current?.focus(); }
      else if (e.key === "n") { e.preventDefault(); goalRef.current?.focus(); }
      else if (e.key === "?") setPanel("help");
      else if (e.key === "Escape") setSelected(null);
      else if (e.key === "r" && projectId) act(`/projects/${projectId}/run-ready`);
      else if (e.key === "v" && selected?.status === "awaiting_validation")
        act(`/tasks/${selected.id}/validate`, post({ approved: true }));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [projectId, selected, act]);

  return (
    <div className="layout">
      <header>
        <h1>AI Engineering Orchestrator</h1>
        <select value={projectId ?? ""} aria-label="Project"
          onChange={(e) => e.target.value && openProject(Number(e.target.value))}>
          <option value="">Open project…</option>
          {projects.map((p) => <option key={p.id} value={p.id}>#{p.id} {p.name}</option>)}
        </select>
        <input ref={goalRef} value={goal} onChange={(e) => setGoal(e.target.value)} size={32} />
        <button onClick={start}>Create &amp; decompose (n)</button>
        <button disabled={!projectId}
          onClick={() => projectId && act(`/projects/${projectId}/run-ready`)}>
          Run all ready (r)</button>
        <input ref={searchRef} placeholder="Search tasks (/)" value={query}
          onChange={(e) => setQuery(e.target.value)} size={16} />
        <select value={statusFilter} aria-label="Status filter"
          onChange={(e) => setStatusFilter(e.target.value as Status | "")}>
          <option value="">All statuses</option>
          {(Object.keys(COLORS) as Status[]).map((s) =>
            <option key={s} value={s}>{s}</option>)}
        </select>
        <button onClick={() => setPanel("activity")}>Activity</button>
        <button onClick={loadSettings}>Settings</button>
        <button disabled={!projectId} onClick={exportProject}>Export</button>
        <label className="import">
          Import<input type="file" accept="application/json" hidden
            onChange={(e) => e.target.files?.[0] && importProject(e.target.files[0])} />
        </label>
        <button disabled={!projectId} onClick={() => {
          if (projectId && confirm("Delete this project and its tasks?")) {
            act(`/projects/${projectId}`, { method: "DELETE" })
              .then(() => { setProjectId(null); setTasks([]); setStats(null); });
          }
        }}>Delete project</button>
        {stats && (
          <span className="stats">
            {stats.completed}/{stats.total} completed · {stats.ready} ready ·{" "}
            {stats.awaiting_validation} awaiting · {stats.blocked} blocked ·{" "}
            depth {stats.depth} · critical path {stats.critical_path}
          </span>
        )}
        {error && <span className="error">{error}</span>}
      </header>
      <main>
        <section className="graph">
          {!projectId ? (
            <div className="onboarding">
              <h2>Welcome</h2>
              <p>Describe a project goal above and press
                <b> Create &amp; decompose</b>: the platform builds a task
                graph, agents execute ready tasks in parallel, and only
                your validation turns a task green.</p>
              <p>Green = completed (human-validated) · orange = in progress ·
                red = blocked · grey = pending · amber = awaiting validation.</p>
              <p>{projects.length
                ? `Or reopen one of your ${projects.length} existing project(s) from the list above.`
                : "No project yet — your first graph is one goal away."}</p>
              <p>Shortcuts: <kbd>n</kbd> new goal · <kbd>/</kbd> search ·
                <kbd>r</kbd> run ready · <kbd>v</kbd> validate selected ·
                <kbd>?</kbd> help · <kbd>Esc</kbd> deselect.</p>
            </div>
          ) : (
            <Suspense fallback={<p>Loading graph…</p>}>
              <Graph tasks={visible} onSelect={onSelect} />
            </Suspense>
          )}
        </section>
        <aside>
          {panel === "help" && (
            <>
              <h2>Keyboard shortcuts</h2>
              <p><kbd>n</kbd> focus goal · <kbd>/</kbd> search tasks ·
                <kbd>r</kbd> run all ready · <kbd>v</kbd> validate selected ·
                <kbd>?</kbd> this help · <kbd>Esc</kbd> deselect / blur.</p>
            </>
          )}
          {panel === "activity" && (
            <>
              <h2>Activity</h2>
              {activity.length === 0 && <p>No activity yet for this project.</p>}
              {activity.map((a) => (
                <p key={a.id} className="activity">
                  <span className="stats">{a.created_at}</span><br />
                  <b>{a.event}</b> {a.detail}
                </p>
              ))}
            </>
          )}
          {panel === "settings" && (
            <>
              <h2>Settings</h2>
              <p className="stats">Stored locally in SQLite. Secrets are
                shown masked and never logged. Environment variables
                override these values.</p>
              {SETTING_KEYS.map((k) => (
                <label key={k} className="setting">{k}
                  <input value={settings[k] ?? ""}
                    type={k.includes("KEY") ? "password" : "text"}
                    onChange={(e) => setSettings({ ...settings, [k]: e.target.value })} />
                </label>
              ))}
              <button onClick={async () => {
                setSettings(await api<Record<string, string>>("/settings", {
                  method: "PUT", body: JSON.stringify({ settings }),
                }).catch((e) => { setError(String(e)); return settings; }));
              }}>Save settings</button>
            </>
          )}
          {panel === "task" && (selected ? (
            <>
              <h2>#{selected.id} {selected.title}</h2>
              <p>Status: <b style={{ color: COLORS[selected.status] }}>{selected.status}</b>
                 {selected.ready ? " · ready" : ""}
                 {selected.depends_on.length
                   ? ` · depends on ${selected.depends_on.map((d) => `#${d}`).join(", ")}` : ""}</p>
              <label className="setting">Title
                <input value={editTitle} onChange={(e) => setEditTitle(e.target.value)} /></label>
              <label className="setting">Description
                <textarea value={editDesc} rows={3}
                  onChange={(e) => setEditDesc(e.target.value)} /></label>
              <label className="setting">Agent
                <select value={selected.agent_id ?? "mock"}
                  onChange={(e) => act(`/tasks/${selected.id}`, {
                    method: "PATCH",
                    body: JSON.stringify({ agent_id: e.target.value }),
                  })}>
                  {agents.map((a) =>
                    <option key={a.id} value={a.id}>{a.name} ({a.id})</option>)}
                </select></label>
              <button onClick={() => act(`/tasks/${selected.id}`, {
                method: "PATCH",
                body: JSON.stringify({ title: editTitle, description: editDesc }),
              })}>Save edits</button>
              {selected.result && <pre>{selected.result}</pre>}
              <button disabled={!selected.ready && selected.status !== "blocked"}
                onClick={() => act(`/tasks/${selected.id}/run?agent_id=${selected.agent_id ?? "mock"}`)}>
                Run with agent</button>
              {selected.status === "blocked" && (
                <button onClick={() => act(`/tasks/${selected.id}/retry?agent_id=${selected.agent_id ?? "mock"}`)}>
                  Retry blocked</button>
              )}
              {selected.status === "awaiting_validation" && (
                <>
                  <button onClick={() => act(`/tasks/${selected.id}/validate`, post({ approved: true }))}>
                    Validate ✓ (human, v)</button>
                  <button onClick={() => act(`/tasks/${selected.id}/validate`, post({ approved: false, note: "redo" }))}>
                    Reject</button>
                </>
              )}
              <h3>Diff review</h3>
              <input value={repo} onChange={(e) => setRepo(e.target.value)}
                placeholder="Repo path" size={24} />
              <button onClick={async () => {
                try {
                  setDiff(await api<DiffReport>(
                    `/tasks/${selected.id}/diff?repo=${encodeURIComponent(repo)}`));
                } catch (e) { setError(String(e)); }
              }}>Load diff</button>
              {diff && (
                <>
                  <p className="stats">{diff.branch}
                    {diff.truncated ? " · patch truncated" : ""}</p>
                  {diff.stat && <pre>{diff.stat}</pre>}
                  <pre className="diff">{diff.patch || "(no changes)"}</pre>
                </>
              )}
              <h3>Add dependency</h3>
              <select value={newDep} onChange={(e) => setNewDep(e.target.value)}>
                <option value="">Depends on…</option>
                {tasks.filter((t) => t.id !== selected.id).map((t) =>
                  <option key={t.id} value={t.id}>#{t.id} {t.title}</option>)}
              </select>
              <button disabled={!newDep} onClick={() =>
                act(`/tasks/${selected.id}/dependencies`,
                    post({ depends_on_id: Number(newDep) }))}>
                Add dependency</button>
              <div>
                <button className="danger" onClick={() => {
                  if (confirm(`Delete task #${selected.id}?`)) {
                    act(`/tasks/${selected.id}`, { method: "DELETE" });
                    setSelected(null);
                  }
                }}>Delete task</button>
              </div>
            </>
          ) : (
            <>
              <p>Select a task node. Green = completed (human-validated),
                orange = in progress, red = blocked, grey = pending.</p>
              {projectId && (
                <>
                  <h3>Add task manually</h3>
                  <input value={newTitle} placeholder="Task title"
                    onChange={(e) => setNewTitle(e.target.value)} size={24} />
                  <button disabled={!newTitle.trim()} onClick={() => {
                    act(`/projects/${projectId}/tasks`, post({ title: newTitle }));
                    setNewTitle("");
                  }}>Add task</button>
                </>
              )}
            </>
          ))}
        </aside>
      </main>
    </div>
  );
}
