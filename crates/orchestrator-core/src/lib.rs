//! Orchestration core: projects, task graph, dependency readiness,
//! agent adapters and the human validation gate.
//!
//! An agent can report work done, but it can never validate its own
//! task: only a human moves a task to `Completed` (green).

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    NotReady(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,            // grey
    InProgress,         // orange
    Blocked,            // red
    AwaitingValidation, // agent done, human must validate
    Completed,          // green, human-validated only
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Blocked => "blocked",
            Self::AwaitingValidation => "awaiting_validation",
            Self::Completed => "completed",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "in_progress" => Self::InProgress,
            "blocked" => Self::Blocked,
            "awaiting_validation" => Self::AwaitingValidation,
            "completed" => Self::Completed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    pub agent_id: Option<String>,
    pub result: Option<String>,
    pub depends_on: Vec<i64>,
    pub ready: bool,
}

// ---------- Agent adapter contract ----------

pub struct AgentTask {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub context: String,
}

pub struct AgentResult {
    pub success: bool,
    pub output: String,
    pub blocked_reason: Option<String>,
}

impl AgentResult {
    pub fn ok(output: String) -> Self {
        Self { success: true, output, blocked_reason: None }
    }
    pub fn blocked(reason: String) -> Self {
        Self { success: false, output: String::new(), blocked_reason: Some(reason) }
    }
}

/// Every agent — mock, API, CLI, MCP — implements this trait so the
/// engine never depends on a specific provider.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> &'static [&'static str];
    /// Must not panic on normal failure: return `AgentResult::blocked`.
    fn execute(&self, task: &AgentTask) -> AgentResult;
}

pub struct MockAgent;
impl AgentAdapter for MockAgent {
    fn id(&self) -> &'static str { "mock" }
    fn name(&self) -> &'static str { "Mock Agent" }
    fn capabilities(&self) -> &'static [&'static str] {
        &["planning", "coding", "testing", "docs"]
    }
    fn execute(&self, task: &AgentTask) -> AgentResult {
        if task.title.to_lowercase().contains("blocked") {
            return AgentResult::blocked("Mock agent cannot handle this task".into());
        }
        AgentResult::ok(format!("[mock] Completed '{}': {}", task.title, task.description))
    }
}

/// OpenAI-compatible chat-completions adapter. Configured only via
/// AGENT_API_URL / AGENT_API_KEY / AGENT_MODEL; unconfigured = blocked,
/// never fake success.
pub struct ApiAgent;
impl AgentAdapter for ApiAgent {
    fn id(&self) -> &'static str { "api" }
    fn name(&self) -> &'static str { "API Agent" }
    fn capabilities(&self) -> &'static [&'static str] {
        &["coding", "reasoning", "docs"]
    }
    fn execute(&self, task: &AgentTask) -> AgentResult {
        let base = std::env::var("AGENT_API_URL").unwrap_or_default();
        let key = std::env::var("AGENT_API_KEY").unwrap_or_default();
        let model = std::env::var("AGENT_MODEL").unwrap_or_default();
        if base.is_empty() || key.is_empty() || model.is_empty() {
            return AgentResult::blocked(
                "API agent not configured (AGENT_API_URL / AGENT_API_KEY / AGENT_MODEL)".into(),
            );
        }
        let url = format!("{}/chat/completions", base.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": "You are an agent executing one software task. Return the deliverable only."},
                {"role": "user", "content": format!("Task: {}\n{}\nContext: {}", task.title, task.description, task.context)}
            ]
        });
        match ureq::post(&url)
            .set("Authorization", &format!("Bearer {key}"))
            .send_json(body)
        {
            Ok(resp) => match resp.into_json::<serde_json::Value>() {
                Ok(v) => {
                    let out = v["choices"][0]["message"]["content"]
                        .as_str().unwrap_or_default().to_string();
                    if out.is_empty() {
                        AgentResult::blocked("API agent returned empty output".into())
                    } else {
                        AgentResult::ok(out)
                    }
                }
                Err(e) => AgentResult::blocked(format!("API agent error: {e}")),
            },
            Err(e) => AgentResult::blocked(format!("API agent error: {e}")),
        }
    }
}

pub fn agents() -> Vec<Box<dyn AgentAdapter>> {
    vec![Box::new(MockAgent), Box::new(ApiAgent)]
}

// ---------- Store ----------

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE IF NOT EXISTS tasks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id),
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending',
    agent_id TEXT,
    result TEXT
);
CREATE TABLE IF NOT EXISTS dependencies (
    task_id INTEGER NOT NULL REFERENCES tasks(id),
    depends_on_id INTEGER NOT NULL REFERENCES tasks(id),
    PRIMARY KEY (task_id, depends_on_id)
);";

// Decomposition stub: fixed honest template. LLM planner replaces this
// later; the graph/dependency contract stays.
const TEMPLATE: &[(&str, &str, &[usize])] = &[
    ("Analyse the goal", "Scope, constraints and acceptance criteria", &[]),
    ("Design the solution", "Architecture and interfaces", &[0]),
    ("Implement core", "Main implementation", &[1]),
    ("Write tests", "Unit and integration tests", &[1]),
    ("Integrate and verify", "Merge results, run tests, check criteria", &[2, 3]),
    ("Document", "README and usage notes", &[4]),
];

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }
    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn create_project(&self, name: &str, description: &str) -> Result<Project> {
        self.conn.execute(
            "INSERT INTO projects (name, description) VALUES (?1, ?2)",
            params![name, description],
        )?;
        let id = self.conn.last_insert_rowid();
        self.get_project(id)?.ok_or(Error::NotFound)
    }

    pub fn get_project(&self, id: i64) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description, created_at FROM projects WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        match rows.next()? {
            Some(r) => Ok(Some(Project {
                id: r.get(0)?, name: r.get(1)?,
                description: r.get(2)?, created_at: r.get(3)?,
            })),
            None => Ok(None),
        }
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description, created_at FROM projects ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?,
                         description: r.get(2)?, created_at: r.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn row_to_task(&self, id: i64, project_id: i64, title: String,
                   description: String, status: &str,
                   agent_id: Option<String>, result: Option<String>) -> Result<Task> {
        let mut stmt = self.conn.prepare(
            "SELECT depends_on_id FROM dependencies WHERE task_id = ?1")?;
        let deps: Vec<i64> = stmt
            .query_map(params![id], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        let status = TaskStatus::parse(status);
        let ready = status == TaskStatus::Pending && deps.iter().all(|d| {
            self.conn.query_row(
                "SELECT status FROM tasks WHERE id = ?1", params![d],
                |r| r.get::<_, String>(0))
                .map(|s| s == "completed").unwrap_or(false)
        });
        Ok(Task { id, project_id, title, description, status,
                  agent_id, result, depends_on: deps, ready })
    }

    pub fn list_tasks(&self, project_id: i64) -> Result<Vec<Task>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, title, description, status, agent_id, result \
             FROM tasks WHERE project_id = ?1 ORDER BY id")?;
        let raw: Vec<(i64, i64, String, String, String, Option<String>, Option<String>)> =
            stmt.query_map(params![project_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                    r.get(4)?, r.get(5)?, r.get(6)?))
            })?.collect::<std::result::Result<_, _>>()?;
        raw.into_iter()
            .map(|(id, pid, t, d, s, a, res)| self.row_to_task(id, pid, t, d, &s, a, res))
            .collect()
    }

    pub fn get_task(&self, task_id: i64) -> Result<Option<Task>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, title, description, status, agent_id, result \
             FROM tasks WHERE id = ?1")?;
        let raw = {
            let mut rows = stmt.query(params![task_id])?;
            match rows.next()? {
                Some(r) => Some((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?, r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?)),
                None => None,
            }
        };
        match raw {
            Some((id, pid, t, d, st, a, res)) =>
                Ok(Some(self.row_to_task(id, pid, t, d, &st, a, res)?)),
            None => Ok(None),
        }
    }

    pub fn decompose(&self, project_id: i64, goal: &str) -> Result<Vec<Task>> {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        let mut ids: Vec<i64> = Vec::new();
        for (i, (title, desc, dep_idx)) in TEMPLATE.iter().enumerate() {
            let title = if i == 0 { format!("{title}: {goal}") } else { title.to_string() };
            self.conn.execute(
                "INSERT INTO tasks (project_id, title, description, agent_id) \
                 VALUES (?1, ?2, ?3, 'mock')",
                params![project_id, title, desc],
            )?;
            ids.push(self.conn.last_insert_rowid());
            for d in *dep_idx {
                self.conn.execute(
                    "INSERT INTO dependencies (task_id, depends_on_id) VALUES (?1, ?2)",
                    params![ids[i], ids[*d]],
                )?;
            }
        }
        self.list_tasks(project_id)
    }

    pub fn run_task(&self, task_id: i64, agent_id: Option<&str>) -> Result<Task> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        if task.status == TaskStatus::Completed {
            return Err(Error::NotReady("Task already completed".into()));
        }
        if task.status == TaskStatus::Pending && !task.ready {
            return Err(Error::NotReady("Prerequisites are not completed yet".into()));
        }
        let wanted = agent_id.or(task.agent_id.as_deref()).unwrap_or("mock");
        let all = agents();
        let agent = all.iter().find(|a| a.id() == wanted)
            .unwrap_or(&all[0]);
        self.conn.execute(
            "UPDATE tasks SET status = 'in_progress' WHERE id = ?1", params![task_id])?;
        let result = agent.execute(&AgentTask {
            id: task.id, title: task.title.clone(),
            description: task.description.clone(), context: String::new(),
        });
        // Agent success only reaches awaiting_validation — never completed.
        let (status, output) = if result.success {
            ("awaiting_validation", result.output)
        } else {
            ("blocked", result.blocked_reason.unwrap_or_default())
        };
        self.conn.execute(
            "UPDATE tasks SET status = ?1, result = ?2 WHERE id = ?3",
            params![status, output, task_id])?;
        self.get_task(task_id)?.ok_or(Error::NotFound)
    }

    pub fn validate_task(&self, task_id: i64, approved: bool, note: &str) -> Result<Task> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        if task.status != TaskStatus::AwaitingValidation {
            return Err(Error::NotReady(
                "Only a task awaiting validation can be validated".into()));
        }
        let (status, result) = if approved {
            ("completed", task.result.clone().unwrap_or_default())
        } else {
            ("pending", format!("Rejected by human: {note}").trim().to_string())
        };
        self.conn.execute(
            "UPDATE tasks SET status = ?1, result = ?2 WHERE id = ?3",
            params![status, result, task_id])?;
        self.get_task(task_id)?.ok_or(Error::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Store, Vec<Task>) {
        let store = Store::in_memory().unwrap();
        let p = store.create_project("demo", "").unwrap();
        let tasks = store.decompose(p.id, "Build a REST API").unwrap();
        (store, tasks)
    }

    #[test]
    fn decomposition_graph_and_dependencies() {
        let (_s, tasks) = setup();
        assert_eq!(tasks.len(), 6);
        assert!(tasks[0].ready);
        assert!(!tasks[1].ready);
        assert_eq!(tasks[4].depends_on, vec![tasks[2].id, tasks[3].id]);
    }

    #[test]
    fn dependent_task_not_ready() {
        let (s, tasks) = setup();
        match s.run_task(tasks[1].id, None) {
            Err(Error::NotReady(_)) => {}
            other => panic!("expected NotReady (409), got {other:?}"),
        }
    }

    #[test]
    fn validation_gate_unlocks_dependents() {
        let (s, tasks) = setup();
        let ran = s.run_task(tasks[0].id, None).unwrap();
        assert_eq!(ran.status, TaskStatus::AwaitingValidation); // never self-completed
        let done = s.validate_task(tasks[0].id, true, "").unwrap();
        assert_eq!(done.status, TaskStatus::Completed);
        assert!(s.get_task(tasks[1].id).unwrap().unwrap().ready);
    }

    #[test]
    fn human_rejection_returns_to_pending() {
        let (s, tasks) = setup();
        s.run_task(tasks[0].id, None).unwrap();
        let rejected = s.validate_task(tasks[0].id, false, "redo").unwrap();
        assert_eq!(rejected.status, TaskStatus::Pending);
        assert!(rejected.result.unwrap().contains("redo"));
    }

    #[test]
    fn validate_guard_and_unconfigured_api_agent() {
        let (s, tasks) = setup();
        assert!(matches!(s.validate_task(tasks[0].id, true, ""),
                         Err(Error::NotReady(_))));
        std::env::remove_var("AGENT_API_URL");
        std::env::remove_var("AGENT_API_KEY");
        std::env::remove_var("AGENT_MODEL");
        let blocked = s.run_task(tasks[0].id, Some("api")).unwrap();
        assert_eq!(blocked.status, TaskStatus::Blocked);
    }
}
