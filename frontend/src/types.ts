export type Status =
  | "pending" | "in_progress" | "blocked" | "awaiting_validation" | "completed";

export interface Task {
  id: number; project_id: number; title: string; description: string;
  status: Status; agent_id: string | null; result: string | null;
  depends_on: number[]; ready: boolean;
}

// Validated status colors: green completed, orange in progress,
// red blocked, grey pending. Awaiting validation = amber outline.
export const COLORS: Record<Status, string> = {
  completed: "#22c55e", in_progress: "#f97316", blocked: "#ef4444",
  pending: "#6b7280", awaiting_validation: "#eab308",
};
