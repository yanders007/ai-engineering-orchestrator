import { memo, useMemo } from "react";
import {
  Background, Controls, Handle, Position, ReactFlow,
  type Edge, type Node, type NodeProps,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { COLORS, type Task } from "./types";

interface TaskNodeData {
  label: string;
  color: string;
  [key: string]: unknown;
}

// Memoized custom node: React Flow re-renders nodes on selection /
// viewport changes; unchanged task nodes skip re-rendering.
const TaskNode = memo(function TaskNode({ data }: NodeProps<Node<TaskNodeData>>) {
  return (
    <div
      style={{
        background: "#111827", color: "#f9fafb", whiteSpace: "pre-line",
        border: `2px solid ${data.color}`, borderRadius: 10, width: 220,
        padding: "10px 12px", fontSize: 12, boxSizing: "border-box", textAlign: "center",
      }}
    >
      <Handle type="target" position={Position.Left} />
      {data.label}
      <Handle type="source" position={Position.Right} />
    </div>
  );
});

// Stable identity across renders (React Flow warns otherwise).
const nodeTypes = { task: TaskNode };

export default function Graph({
  tasks, onSelect,
}: {
  tasks: Task[];
  onSelect: (task: Task | null) => void;
}) {
  const { nodes, edges } = useMemo(() => {
    const depth = new Map<number, number>();
    const byId = new Map(tasks.map((t) => [t.id, t]));
    const calc = (t: Task): number => {
      const cached = depth.get(t.id);
      if (cached !== undefined) return cached;
      // Filtered views may hide prerequisites: ignore missing deps.
      const deps = t.depends_on.filter((id) => byId.has(id));
      const d = deps.length
        ? Math.max(...deps.map((id) => calc(byId.get(id)!))) + 1 : 0;
      depth.set(t.id, d); return d;
    };
    const perDepth = new Map<number, number>();
    const nodes: Node<TaskNodeData>[] = tasks.map((t) => {
      const d = calc(t);
      const i = perDepth.get(d) ?? 0; perDepth.set(d, i + 1);
      return {
        id: String(t.id),
        type: "task",
        position: { x: d * 260, y: i * 130 },
        data: {
          label: `${t.title}\n[${t.status}${t.ready ? " · ready" : ""}]`,
          color: COLORS[t.status],
        },
      };
    });
    const edges: Edge[] = tasks.flatMap((t) =>
      t.depends_on.filter((d) => byId.has(d))
        .map((d) => ({ id: `${d}-${t.id}`, source: String(d), target: String(t.id) })));
    return { nodes, edges };
  }, [tasks]);

  return (
    <ReactFlow
      nodes={nodes} edges={edges} nodeTypes={nodeTypes} fitView
      onNodeClick={(_, n) => onSelect(tasks.find((t) => t.id === Number(n.id)) ?? null)}
    >
      <Background /><Controls />
    </ReactFlow>
  );
}
