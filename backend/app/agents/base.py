"""Agent adapter contract.

Every agent — mock, API, CLI, MCP — implements this interface so the
orchestration engine never depends on a specific provider. An agent can
report work done, but it can never validate its own task: only a human
moves a task to `completed`.
"""
from dataclasses import dataclass
from typing import Protocol


@dataclass
class AgentTask:
    id: int
    title: str
    description: str
    context: str = ""


@dataclass
class AgentResult:
    success: bool
    output: str
    blocked_reason: str | None = None


class AgentAdapter(Protocol):
    id: str
    name: str
    capabilities: list[str]

    def execute(self, task: AgentTask) -> AgentResult:
        """Run one task and return its result. Must not raise for a
        normal failure — return success=False with blocked_reason."""
        ...
