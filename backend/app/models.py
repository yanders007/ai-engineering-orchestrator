from enum import Enum
from pydantic import BaseModel, Field


class TaskStatus(str, Enum):
    pending = "pending"            # grey — waiting / prerequisites not met
    in_progress = "in_progress"    # orange — an agent is working
    blocked = "blocked"            # red — needs resolution
    awaiting_validation = "awaiting_validation"  # agent done, human must validate
    completed = "completed"        # green — validated by a human, never self-declared


class ProjectCreate(BaseModel):
    name: str = Field(min_length=1)
    description: str = ""


class Project(BaseModel):
    id: int
    name: str
    description: str
    created_at: str


class Task(BaseModel):
    id: int
    project_id: int
    title: str
    description: str
    status: TaskStatus
    agent_id: str | None = None
    result: str | None = None
    depends_on: list[int] = []
    ready: bool = False


class DecomposeRequest(BaseModel):
    goal: str = Field(min_length=1)


class ValidateRequest(BaseModel):
    approved: bool
    note: str = ""
