export type Status =
  | "pending" | "in_progress" | "blocked" | "awaiting_validation" | "completed";

export interface Task {
  id: number; project_id: number; title: string; description: string;
  status: Status; agent_id: string | null; result: string | null;
  depends_on: number[]; ready: boolean;
}

export interface Project {
  id: number; name: string; description: string; created_at: string;
}

export interface AgentInfo { id: string; name: string; capabilities: string[] }

export interface Activity {
  id: number; project_id: number | null; task_id: number | null;
  event: string; detail: string; created_at: string;
}

export interface DiffReport {
  task_id: number; branch: string; stat: string; patch: string;
  truncated: boolean;
}

// Validated status colors: green completed, orange in progress,
// red blocked, grey pending. Awaiting validation = amber outline.
export const COLORS: Record<Status, string> = {
  completed: "#22c55e", in_progress: "#f97316", blocked: "#ef4444",
  pending: "#6b7280", awaiting_validation: "#eab308",
};
