from .base import AgentResult, AgentTask


class MockAgent:
    """Deterministic agent proving orchestration without any provider."""

    id = "mock"
    name = "Mock Agent"
    capabilities = ["planning", "coding", "testing", "docs"]

    def execute(self, task: AgentTask) -> AgentResult:
        if "blocked" in task.title.lower():
            return AgentResult(False, "", blocked_reason="Mock agent cannot handle this task")
        return AgentResult(True, f"[mock] Completed '{task.title}': {task.description}")
