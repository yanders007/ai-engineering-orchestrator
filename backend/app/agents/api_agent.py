import os

import httpx

from .base import AgentResult, AgentTask


class ApiAgent:
    """OpenAI-compatible chat-completions adapter (stub).

    Configured only through environment variables actually read here:
    AGENT_API_URL (e.g. https://api.openai.com/v1), AGENT_API_KEY,
    AGENT_MODEL. Without them the agent reports blocked instead of
    pretending to work.
    """

    id = "api"
    name = "API Agent"
    capabilities = ["coding", "reasoning", "docs"]

    def execute(self, task: AgentTask) -> AgentResult:
        base_url = os.environ.get("AGENT_API_URL", "").rstrip("/")
        api_key = os.environ.get("AGENT_API_KEY", "")
        model = os.environ.get("AGENT_MODEL", "")
        if not (base_url and api_key and model):
            return AgentResult(
                False, "",
                blocked_reason="API agent not configured (AGENT_API_URL / AGENT_API_KEY / AGENT_MODEL)",
            )
        try:
            resp = httpx.post(
                f"{base_url}/chat/completions",
                headers={"Authorization": f"Bearer {api_key}"},
                json={
                    "model": model,
                    "messages": [
                        {"role": "system", "content": "You are an agent executing one software task. Return the deliverable only."},
                        {"role": "user", "content": f"Task: {task.title}\n{task.description}\nContext: {task.context}"},
                    ],
                },
                timeout=60,
            )
            resp.raise_for_status()
            output = resp.json()["choices"][0]["message"]["content"]
            return AgentResult(True, output)
        except Exception as exc:  # provider failure = blocked, never fake success
            return AgentResult(False, "", blocked_reason=f"API agent error: {exc}")
