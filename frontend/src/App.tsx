import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { COLORS, type Task } from "./types";

// React Flow is the bulk of the bundle: split it (and its CSS) into a
// lazy chunk so the app shell paints before the graph code loads.
const Graph = lazy(() => import("./Graph"));

interface Stats {
  total: number; pending: number; in_progress: number; blocked: number;
  awaiting_validation: number; completed: number; ready: number;
  depth: number; critical_path: number; blocked_tasks: number[];
}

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
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).detail ?? r.statusText);
  return r.json();
}

export default function App() {
  const [projectId, setProjectId] = useState<number | null>(null);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [selected, setSelected] = useState<Task | null>(null);
  const [goal, setGoal] = useState("Build a REST API with tests");
  const [error, setError] = useState("");
  const [stats, setStats] = useState<Stats | null>(null);

  const refresh = useCallback(async (pid: number) => {
    const t = await api<Task[]>(`/projects/${pid}/tasks`);
    setTasks(t);
    setSelected((s) => t.find((x) => x.id === s?.id) ?? null);
    setStats(await api<Stats>(`/projects/${pid}/stats`).catch(() => null));
  }, []);

  const start = async () => {
    try {
      setError("");
      const p = await api<{ id: number }>("/projects", {
        method: "POST", body: JSON.stringify({ name: goal, description: "" }),
      });
      setProjectId(p.id);
      await api(`/projects/${p.id}/decompose`, {
        method: "POST", body: JSON.stringify({ goal }),
      });
      await refresh(p.id);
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

  const act = useCallback(async (path: string, body?: unknown) => {
    if (!projectId) return;
    try {
      setError("");
      await api(path, { method: "POST", body: body ? JSON.stringify(body) : undefined });
      await refresh(projectId);
    } catch (e) { setError(String(e)); }
  }, [projectId, refresh]);

  const onSelect = useCallback((t: Task | null) => setSelected(t), []);

  return (
    <div className="layout">
      <header>
        <h1>AI Engineering Orchestrator</h1>
        <input value={goal} onChange={(e) => setGoal(e.target.value)} size={40} />
        <button onClick={start}>Create project &amp; decompose</button>
        <button disabled={!projectId}
          onClick={() => projectId && act(`/projects/${projectId}/run-ready`)}>
          Run all ready tasks</button>
        {stats && (
          <span className="stats">
            {stats.completed}/{stats.total} completed · {stats.ready} ready ·{" "}
            {stats.awaiting_validation} awaiting validation · {stats.blocked} blocked ·{" "}
            depth {stats.depth} · critical path {stats.critical_path}
          </span>
        )}
        {error && <span className="error">{error}</span>}
      </header>
      <main>
        <section className="graph">
          <Suspense fallback={<p>Loading graph…</p>}>
            <Graph tasks={tasks} onSelect={onSelect} />
          </Suspense>
        </section>
        <aside>
          {selected ? (
            <>
              <h2>{selected.title}</h2>
              <p>{selected.description}</p>
              <p>Status: <b style={{ color: COLORS[selected.status] }}>{selected.status}</b>
                 {" · "}Agent: {selected.agent_id ?? "—"}{selected.ready ? " · ready" : ""}</p>
              {selected.result && <pre>{selected.result}</pre>}
              <button disabled={!selected.ready && selected.status !== "blocked"}
                onClick={() => act(`/tasks/${selected.id}/run`)}>Run with agent</button>
              {selected.status === "awaiting_validation" && (
                <>
                  <button onClick={() => act(`/tasks/${selected.id}/validate`, { approved: true })}>
                    Validate ✓ (human)</button>
                  <button onClick={() => act(`/tasks/${selected.id}/validate`, { approved: false, note: "redo" })}>
                    Reject</button>
                </>
              )}
            </>
          ) : <p>Select a task node. Green = completed (human-validated), orange = in progress,
                red = blocked, grey = pending.</p>}
        </aside>
      </main>
    </div>
  );
}
