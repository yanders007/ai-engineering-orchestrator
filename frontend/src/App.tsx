import { useCallback, useEffect, useMemo, useState } from "react";
import { Background, Controls, ReactFlow, type Edge, type Node } from "@xyflow/react";

type Status = "pending" | "in_progress" | "blocked" | "awaiting_validation" | "completed";
interface Task {
  id: number; project_id: number; title: string; description: string;
  status: Status; agent_id: string | null; result: string | null;
  depends_on: number[]; ready: boolean;
}

// Validated status colors: green completed, orange in progress,
// red blocked, grey pending. Awaiting validation = amber outline.
const COLORS: Record<Status, string> = {
  completed: "#22c55e", in_progress: "#f97316", blocked: "#ef4444",
  pending: "#6b7280", awaiting_validation: "#eab308",
};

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

  const refresh = useCallback(async (pid: number) => {
    const t = await api<Task[]>(`/projects/${pid}/tasks`);
    setTasks(t);
    setSelected((s) => t.find((x) => x.id === s?.id) ?? null);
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

  useEffect(() => { /* graph loads after creating a project */ }, []);

  const { nodes, edges } = useMemo(() => {
    const depth = new Map<number, number>();
    const byId = new Map(tasks.map((t) => [t.id, t]));
    const calc = (t: Task): number => {
      if (depth.has(t.id)) return depth.get(t.id)!;
      const d = t.depends_on.length
        ? Math.max(...t.depends_on.map((id) => calc(byId.get(id)!))) + 1 : 0;
      depth.set(t.id, d); return d;
    };
    const perDepth = new Map<number, number>();
    const nodes: Node[] = tasks.map((t) => {
      const d = calc(t);
      const i = perDepth.get(d) ?? 0; perDepth.set(d, i + 1);
      return {
        id: String(t.id),
        position: { x: d * 260, y: i * 130 },
        data: { label: `${t.title}\n[${t.status}${t.ready ? " · ready" : ""}]` },
        style: {
          background: "#111827", color: "#f9fafb", whiteSpace: "pre-line",
          border: `2px solid ${COLORS[t.status]}`, borderRadius: 10, width: 220,
        },
      };
    });
    const edges: Edge[] = tasks.flatMap((t) =>
      t.depends_on.map((d) => ({ id: `${d}-${t.id}`, source: String(d), target: String(t.id) })));
    return { nodes, edges };
  }, [tasks]);

  const act = async (path: string, body?: unknown) => {
    if (!projectId) return;
    try {
      setError("");
      await api(path, { method: "POST", body: body ? JSON.stringify(body) : undefined });
      await refresh(projectId);
    } catch (e) { setError(String(e)); }
  };

  return (
    <div className="layout">
      <header>
        <h1>AI Engineering Orchestrator</h1>
        <input value={goal} onChange={(e) => setGoal(e.target.value)} size={40} />
        <button onClick={start}>Create project &amp; decompose</button>
        {error && <span className="error">{error}</span>}
      </header>
      <main>
        <section className="graph">
          <ReactFlow nodes={nodes} edges={edges} fitView
            onNodeClick={(_, n) => setSelected(tasks.find((t) => t.id === Number(n.id)) ?? null)}>
            <Background /><Controls />
          </ReactFlow>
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
