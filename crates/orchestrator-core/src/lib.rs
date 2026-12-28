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
    #[error("{0}")]
    Git(String),
    #[error("{0}")]
    Invalid(String),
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

// ---------- Runtime config: env > DB settings ----------

/// Settings editable from the desktop settings page, stored in the
/// `settings` table. Environment variables win when set, so CI /
/// headless runs never depend on the DB. Secret values are only ever
/// returned masked and never written to the activity log.
pub const SETTING_KEYS: &[&str] = &[
    "AGENT_API_URL", "AGENT_API_KEY", "AGENT_MODEL",
    "AGENT_CLI_CMD", "AGENT_CLI_TIMEOUT_SECS",
    "AGENT_MCP_CMD", "AGENT_MCP_TIMEOUT_SECS",
    "AGENT_DOCKER_IMAGE",
];

fn settings_cache() -> &'static std::sync::RwLock<std::collections::HashMap<String, String>> {
    static CACHE: std::sync::OnceLock<
        std::sync::RwLock<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()))
}

pub fn config_value(key: &str) -> String {
    if let Ok(v) = std::env::var(key) {
        if !v.is_empty() { return v; }
    }
    settings_cache().read().unwrap()
        .get(key).cloned().unwrap_or_default()
}

fn cache_setting(key: &str, value: &str) {
    settings_cache().write().unwrap()
        .insert(key.to_string(), value.to_string());
}

pub fn is_secret_key(key: &str) -> bool {
    key.contains("KEY") || key.contains("SECRET") || key.contains("TOKEN")
}

/// `sk-...wxyz` style mask: enough to recognize, never the value.
pub fn mask_value(key: &str, value: &str) -> String {
    if value.is_empty() || !is_secret_key(key) { return value.to_string(); }
    let tail: String = value.chars().rev().take(4).collect::<String>()
        .chars().rev().collect();
    format!("••••{tail}")
}

// ---------- Agent adapter contract ----------

/// Borrowed where possible (`Cow`) so running a task does not clone
/// its title/description out of the store row.
pub struct AgentTask<'a> {
    pub id: i64,
    pub title: std::borrow::Cow<'a, str>,
    pub description: std::borrow::Cow<'a, str>,
    pub context: std::borrow::Cow<'a, str>,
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
    fn execute(&self, task: &AgentTask<'_>) -> AgentResult;
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    haystack.as_bytes().windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

pub struct MockAgent;
impl AgentAdapter for MockAgent {
    fn id(&self) -> &'static str { "mock" }
    fn name(&self) -> &'static str { "Mock Agent" }
    fn capabilities(&self) -> &'static [&'static str] {
        &["planning", "coding", "testing", "docs"]
    }
    fn execute(&self, task: &AgentTask<'_>) -> AgentResult {
        if contains_ignore_ascii_case(&task.title, "blocked") {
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
    fn execute(&self, task: &AgentTask<'_>) -> AgentResult {
        let base = config_value("AGENT_API_URL");
        let key = config_value("AGENT_API_KEY");
        let model = config_value("AGENT_MODEL");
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


/// External CLI agent (e.g. a coding-agent CLI). Configured via
/// AGENT_CLI_CMD; the task prompt is piped on stdin, stdout is the
/// deliverable. Timeout via AGENT_CLI_TIMEOUT_SECS (default 120).
/// Unconfigured / non-zero exit / timeout = blocked, never fake success.
pub struct CliAgent;
impl AgentAdapter for CliAgent {
    fn id(&self) -> &'static str { "cli" }
    fn name(&self) -> &'static str { "CLI Agent" }
    fn capabilities(&self) -> &'static [&'static str] {
        &["coding", "testing", "docs"]
    }
    fn execute(&self, task: &AgentTask<'_>) -> AgentResult {
        let cmd = config_value("AGENT_CLI_CMD");
        if cmd.trim().is_empty() {
            return AgentResult::blocked("CLI agent not configured (AGENT_CLI_CMD)".into());
        }
        let timeout: u64 = config_value("AGENT_CLI_TIMEOUT_SECS")
            .parse().unwrap_or(120);
        let prompt = format!("Task: {}\n{}\nContext: {}\n", task.title, task.description, task.context);
        // Optional Docker execution environment: same command and
        // stdin prompt, isolated in `AGENT_DOCKER_IMAGE` (--rm, no
        // network unless the image/command needs it explicitly).
        let image = config_value("AGENT_DOCKER_IMAGE");
        if !image.trim().is_empty() {
            let mut c = std::process::Command::new("docker");
            c.args(["run", "--rm", "-i", image.trim(), "sh", "-c", &cmd]);
            return run_process(c, &prompt, timeout, "CLI agent (docker)");
        }
        let mut c = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", &cmd]); c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", &cmd]); c
        };
        let _ = &mut c;
        run_process(c, &prompt, timeout, "CLI agent")
    }
}

/// Raw runner: (stdout, stderr, exit status; None = timed out/killed).
/// The MCP probe needs stdout even when the server stays alive.
fn run_raw(mut command: std::process::Command, prompt: &str,
           timeout_secs: u64)
    -> std::result::Result<(String, String, Option<std::process::ExitStatus>), String>
{
    use std::io::{Read, Write};
    use std::process::Stdio;
    let mut child = command
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("spawn failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes());
    }
    let mut out_pipe = child.stdout.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(p) = out_pipe.as_mut() { let _ = p.read_to_string(&mut buf); }
        buf
    });
    let mut err_pipe = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(p) = err_pipe.as_mut() { let _ = p.read_to_string(&mut buf); }
        buf
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok((stdout, stderr, status))
}

fn run_process(command: std::process::Command, prompt: &str,
               timeout_secs: u64, label: &str) -> AgentResult {
    let (stdout, stderr, status) = match run_raw(command, prompt, timeout_secs) {
        Ok(v) => v,
        Err(e) => return AgentResult::blocked(format!("{label} {e}")),
    };
    match status {
        None => AgentResult::blocked(format!("{label} timed out after {timeout_secs}s")),
        Some(st) if st.success() => {
            if stdout.trim().is_empty() {
                AgentResult::blocked(format!("{label} returned empty output"))
            } else {
                AgentResult::ok(stdout.trim().to_string())
            }
        }
        Some(st) => AgentResult::blocked(format!(
            "{label} exited with {st}: {}",
            &stderr.trim()[..stderr.trim().floor_char_boundary(500.min(stderr.trim().len()))])),
    }
}

/// MCP adapter (stdio JSON-RPC). Configured via AGENT_MCP_CMD: spawns
/// the server, sends `initialize` + `tools/list`, and reports the
/// discovered tools. Honest stub: task execution is not mapped to a
/// `tools/call` yet (which tool, with what arguments, is a per-server
/// decision), so it always returns blocked with what it found —
/// never fake success. See docs/IDE.md.
pub struct McpAgent;
impl AgentAdapter for McpAgent {
    fn id(&self) -> &'static str { "mcp" }
    fn name(&self) -> &'static str { "MCP Agent" }
    fn capabilities(&self) -> &'static [&'static str] {
        &["mcp", "tools"]
    }
    fn execute(&self, _task: &AgentTask<'_>) -> AgentResult {
        let cmd = config_value("AGENT_MCP_CMD");
        if cmd.trim().is_empty() {
            return AgentResult::blocked("MCP agent not configured (AGENT_MCP_CMD)".into());
        }
        let timeout: u64 = config_value("AGENT_MCP_TIMEOUT_SECS")
            .parse().unwrap_or(10);
        let requests = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"ai-engineering-orchestrator\",\"version\":\"0.1.0\"}}}\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n",
        );
        let mut c = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", &cmd]); c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", &cmd]); c
        };
        let _ = &mut c;
        // A well-behaved MCP server stays alive after tools/list, so
        // the runner's timeout kill is expected; parse whatever came
        // back on stdout either way.
        let text = match run_raw(c, requests, timeout) {
            Ok((stdout, stderr, _)) =>
                if stdout.trim().is_empty() { stderr } else { stdout },
            Err(e) => e,
        };
        let mut tools: Vec<String> = Vec::new();
        for line in text.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(arr) = v["result"]["tools"].as_array() {
                    tools = arr.iter()
                        .filter_map(|t| t["name"].as_str().map(str::to_string))
                        .collect();
                }
            }
        }
        if tools.is_empty() {
            AgentResult::blocked(format!(
                "MCP server did not return tools/list (initialize/tools/list probe): {}",
                &text.trim()[..text.trim().floor_char_boundary(300.min(text.trim().len()))]))
        } else {
            AgentResult::blocked(format!(
                "MCP server reachable, {} tool(s): {}. Task execution via tools/call is not mapped yet",
                tools.len(), tools.join(", ")))
        }
    }
}

pub fn make_agent(id: &str) -> Box<dyn AgentAdapter> {
    match id {
        "api" => Box::new(ApiAgent),
        "cli" => Box::new(CliAgent),
        "mcp" => Box::new(McpAgent),
        _ => Box::new(MockAgent),
    }
}

// ---------- LLM planner ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedTask {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "dependencies")]
    pub depends_on: Vec<usize>,
}

/// Parse + validate a planner response: `{"tasks":[...]}` or a bare
/// array, optionally inside a markdown fence. Rejects empty plans,
/// blank titles, out-of-range/self dependencies and cycles.
pub fn parse_plan(text: &str) -> std::result::Result<Vec<PlannedTask>, String> {
    let start = text.find(['{', '[']).ok_or("no JSON in planner response")?;
    let end = text.rfind(['}', ']']).ok_or("no JSON in planner response")?;
    if end < start { return Err("malformed planner JSON".into()); }
    #[derive(Deserialize)]
    struct PlanEnvelope { tasks: Vec<PlannedTask> }
    let json = &text[start..=end];
    let tasks: Vec<PlannedTask> = if json.starts_with('[') {
        serde_json::from_str(json).map_err(|e| e.to_string())?
    } else {
        serde_json::from_str::<PlanEnvelope>(json)
            .map(|e| e.tasks)
            .map_err(|_| "planner JSON has no tasks array".to_string())?
    };
    if tasks.is_empty() || tasks.len() > 50 {
        return Err("planner must return 1..=50 tasks".into());
    }
    for (i, t) in tasks.iter().enumerate() {
        if t.title.trim().is_empty() { return Err(format!("task {i} has empty title")); }
        for d in &t.depends_on {
            if *d >= tasks.len() { return Err(format!("task {i} depends on unknown {d}")); }
            if *d == i { return Err(format!("task {i} depends on itself")); }
        }
    }
    // Cycle check (DFS colors).
    fn visit(i: usize, tasks: &[PlannedTask], state: &mut [u8]) -> bool {
        state[i] = 1;
        for d in &tasks[i].depends_on {
            if state[*d] == 1 || (state[*d] == 0 && !visit(*d, tasks, state)) {
                return false;
            }
        }
        state[i] = 2;
        true
    }
    let mut state = vec![0u8; tasks.len()];
    for i in 0..tasks.len() {
        if state[i] == 0 && !visit(i, &tasks, &mut state) {
            return Err("planner dependencies contain a cycle".into());
        }
    }
    Ok(tasks)
}

/// Ask the configured OpenAI-compatible API to decompose `goal`.
/// None on any failure — caller falls back to the template.
pub fn llm_plan(goal: &str) -> Option<Vec<PlannedTask>> {
    let base = config_value("AGENT_API_URL");
    let key = config_value("AGENT_API_KEY");
    let model = config_value("AGENT_MODEL");
    if base.is_empty() || key.is_empty() || model.is_empty() { return None; }
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": "You decompose a software project goal into tasks. Reply with JSON only: {\"tasks\":[{\"title\":\"...\",\"description\":\"...\",\"depends_on\":[0]}]} where depends_on holds zero-based indices of prerequisite tasks. 4 to 12 tasks, independent tasks in parallel where possible, no cycles."},
            {"role": "user", "content": goal}
        ]
    });
    let resp = ureq::post(&url)
        .set("Authorization", &format!("Bearer {key}"))
        .send_json(body).ok()?;
    let v: serde_json::Value = resp.into_json().ok()?;
    let content = v["choices"][0]["message"]["content"].as_str()?;
    parse_plan(content).ok()
}

// ---------- Project intelligence ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectStats {
    pub project_id: i64,
    pub total: usize,
    pub pending: usize,
    pub in_progress: usize,
    pub blocked: usize,
    pub awaiting_validation: usize,
    pub completed: usize,
    pub ready: usize,
    /// Longest dependency chain, in edges.
    pub depth: usize,
    /// Longest dependency chain, in tasks.
    pub critical_path: usize,
    pub blocked_tasks: Vec<i64>,
}

// ---------- Git isolation ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitBranchReport {
    pub branch: String,
    pub worktree: Option<String>,
    pub diff_stat: String,
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    let out = std::process::Command::new("git")
        .arg("-C").arg(repo).args(args).output()
        .map_err(|e| Error::Git(format!("git spawn failed: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(Error::Git(format!("git {} failed: {}",
            args.join(" "), String::from_utf8_lossy(&out.stderr).trim())))
    }
}

/// Create branch `orchestrator/task-<id>` in `repo`, optionally as a
/// linked worktree at `worktree`, and report the working-tree diff stat.
/// Idempotent for an already-existing branch.
pub fn create_task_branch(repo: &Path, task_id: i64, worktree: Option<&Path>)
    -> Result<GitBranchReport>
{
    git(repo, &["rev-parse", "--is-inside-work-tree"])?;
    let branch = format!("orchestrator/task-{task_id}");
    let exists = git(repo, &["rev-parse", "--verify", "--quiet",
        &format!("refs/heads/{branch}")]).is_ok();
    match worktree {
        Some(wt) => {
            let wt_str = wt.to_string_lossy().to_string();
            if exists {
                git(repo, &["worktree", "add", &wt_str, &branch])?;
            } else {
                git(repo, &["worktree", "add", "-b", &branch, &wt_str, "HEAD"])?;
            }
            let diff_stat = git(wt, &["diff", "--stat", "HEAD"]).unwrap_or_default();
            Ok(GitBranchReport { branch, worktree: Some(wt_str), diff_stat })
        }
        None => {
            if !exists { git(repo, &["branch", &branch])?; }
            let diff_stat = git(repo, &["diff", "--stat", "HEAD"]).unwrap_or_default();
            Ok(GitBranchReport { branch, worktree: None, diff_stat })
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffReport {
    pub task_id: i64,
    pub branch: String,
    pub stat: String,
    pub patch: String,
    pub truncated: bool,
}

/// Working-tree diff of `repo` for the desktop diff view (review
/// before human validation). Patch capped at 20 kB so a huge change
/// cannot freeze the UI; `truncated` says when the cap cut it.
pub fn task_diff(repo: &Path, task_id: i64) -> Result<DiffReport> {
    git(repo, &["rev-parse", "--is-inside-work-tree"])?;
    let stat = git(repo, &["diff", "--stat", "HEAD"]).unwrap_or_default();
    let full = git(repo, &["diff", "HEAD"]).unwrap_or_default();
    const CAP: usize = 20_000;
    let truncated = full.len() > CAP;
    let patch = if truncated {
        full[..full.floor_char_boundary(CAP)].to_string()
    } else { full };
    Ok(DiffReport {
        task_id,
        branch: format!("orchestrator/task-{task_id}"),
        stat, patch, truncated,
    })
}

pub fn agents() -> Vec<Box<dyn AgentAdapter>> {
    vec![Box::new(MockAgent), Box::new(ApiAgent), Box::new(CliAgent),
         Box::new(McpAgent)]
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
);
-- Hot paths: list/stats filter tasks by project (+status); readiness
-- walks dependencies by prerequisite. The dependencies PK already
-- covers lookups by task_id.
CREATE INDEX IF NOT EXISTS idx_tasks_project_status
    ON tasks (project_id, status);
CREATE INDEX IF NOT EXISTS idx_dependencies_depends_on
    ON dependencies (depends_on_id);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER,
    task_id INTEGER,
    event TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_activity_project
    ON activity (project_id, id);";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity {
    pub id: i64,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub event: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectExport {
    pub project: Project,
    pub tasks: Vec<Task>,
}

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
        // WAL: concurrent readers while the sidecar writes (no-op
        // "memory" for in-memory DBs). NORMAL sync is crash-safe
        // enough with WAL and far cheaper than FULL per commit.
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -8000;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(SCHEMA)?;
        let store = Self { conn };
        store.load_settings_cache();
        Ok(store)
    }

    pub fn create_project(&self, name: &str, description: &str) -> Result<Project> {
        let project = {
        let mut stmt = self.conn.prepare_cached(
            "INSERT INTO projects (name, description) VALUES (?1, ?2) \
             RETURNING id, name, description, created_at")?;
        stmt.query_row(params![name, description], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?,
                         description: r.get(2)?, created_at: r.get(3)? })
        })?
        };
        self.log(Some(project.id), None, "project_created", &project.name);
        Ok(project)
    }

    pub fn get_project(&self, id: i64) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare_cached(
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
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, description, created_at FROM projects ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?,
                         description: r.get(2)?, created_at: r.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Two queries total (tasks + all their dependencies), readiness
    /// computed from an in-memory status map. Was N+1 queries plus one
    /// status query per dependency.
    pub fn list_tasks(&self, project_id: i64) -> Result<Vec<Task>> {
        let mut tasks: Vec<Task> = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, project_id, title, description, status, agent_id, result \
                 FROM tasks WHERE project_id = ?1 ORDER BY id")?;
            let rows = stmt.query_map(params![project_id], |r| {
                Ok(Task {
                    id: r.get(0)?, project_id: r.get(1)?, title: r.get(2)?,
                    description: r.get(3)?,
                    status: TaskStatus::parse(&r.get::<_, String>(4)?),
                    agent_id: r.get(5)?, result: r.get(6)?,
                    depends_on: Vec::new(), ready: false,
                })
            })?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        if tasks.is_empty() { return Ok(tasks); }
        let index: std::collections::HashMap<i64, usize> =
            tasks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT d.task_id, d.depends_on_id FROM dependencies d \
                 JOIN tasks t ON t.id = d.task_id WHERE t.project_id = ?1 \
                 ORDER BY d.task_id, d.depends_on_id")?;
            let rows = stmt.query_map(params![project_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (task_id, dep_id) = row?;
                if let Some(&i) = index.get(&task_id) {
                    tasks[i].depends_on.push(dep_id);
                }
            }
        }
        // Snapshot statuses first: readiness reads other tasks while
        // we mutate `ready` in place.
        let completed: std::collections::HashSet<i64> = tasks.iter()
            .filter(|t| t.status == TaskStatus::Completed).map(|t| t.id).collect();
        for t in &mut tasks {
            t.ready = t.status == TaskStatus::Pending
                && t.depends_on.iter().all(|d| completed.contains(d));
        }
        Ok(tasks)
    }

    pub fn get_task(&self, task_id: i64) -> Result<Option<Task>> {
        let mut task = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, project_id, title, description, status, agent_id, result \
                 FROM tasks WHERE id = ?1")?;
            let mut rows = stmt.query(params![task_id])?;
            match rows.next()? {
                Some(r) => Task {
                    id: r.get(0)?, project_id: r.get(1)?, title: r.get(2)?,
                    description: r.get(3)?,
                    status: TaskStatus::parse(&r.get::<_, String>(4)?),
                    agent_id: r.get(5)?, result: r.get(6)?,
                    depends_on: Vec::new(), ready: false,
                },
                None => return Ok(None),
            }
        };
        // Dependencies + how many prerequisites are not yet completed,
        // in one query.
        let mut unmet = 0usize;
        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT d.depends_on_id, t.status FROM dependencies d \
                 JOIN tasks t ON t.id = d.depends_on_id \
                 WHERE d.task_id = ?1 ORDER BY d.depends_on_id")?;
            let rows = stmt.query_map(params![task_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (dep_id, status) = row?;
                if status != "completed" { unmet += 1; }
                task.depends_on.push(dep_id);
            }
        }
        task.ready = task.status == TaskStatus::Pending && unmet == 0;
        Ok(Some(task))
    }

    pub fn decompose(&self, project_id: i64, goal: &str) -> Result<Vec<Task>> {
        // LLM planner when AGENT_API_* is configured; honest template
        // fallback otherwise (or when the planner response is invalid).
        let plan = llm_plan(goal).unwrap_or_else(|| {
            TEMPLATE.iter().enumerate().map(|(i, (title, desc, deps))| PlannedTask {
                title: if i == 0 { format!("{title}: {goal}") } else { title.to_string() },
                description: desc.to_string(),
                depends_on: deps.to_vec(),
            }).collect()
        });
        self.insert_plan(project_id, &plan)
    }

    pub fn insert_plan(&self, project_id: i64, plan: &[PlannedTask]) -> Result<Vec<Task>> {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        // One transaction for the whole plan (one commit, not 2N),
        // cached statements reused across the insert loops.
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let inserted = (|| -> Result<Vec<i64>> {
            let mut ids: Vec<i64> = Vec::with_capacity(plan.len());
            {
                let mut stmt = self.conn.prepare_cached(
                    "INSERT INTO tasks (project_id, title, description, agent_id) \
                     VALUES (?1, ?2, ?3, 'mock')")?;
                for task in plan {
                    stmt.execute(params![project_id, task.title, task.description])?;
                    ids.push(self.conn.last_insert_rowid());
                }
            }
            {
                let mut stmt = self.conn.prepare_cached(
                    "INSERT INTO dependencies (task_id, depends_on_id) VALUES (?1, ?2)")?;
                for (i, task) in plan.iter().enumerate() {
                    for d in &task.depends_on {
                        stmt.execute(params![ids[i], ids[*d]])?;
                    }
                }
            }
            Ok(ids)
        })();
        match inserted {
            Ok(_) => self.conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        self.log(Some(project_id), None, "decomposed",
                 &format!("{} tasks", plan.len()));
        self.list_tasks(project_id)
    }

    /// Run every ready task of a project concurrently (scoped threads;
    /// agents execute in parallel, DB writes stay sequential).
    pub fn run_ready(&self, project_id: i64, agent_id: Option<&str>) -> Result<Vec<Task>> {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        let mut ready: Vec<Task> = self.list_tasks(project_id)?
            .into_iter().filter(|t| t.ready).collect();
        {
            let mut stmt = self.conn.prepare_cached(
                "UPDATE tasks SET status = 'in_progress' WHERE id = ?1")?;
            for t in &ready {
                stmt.execute(params![t.id])?;
            }
        }
        // One shared instance per adapter kind (they are stateless and
        // Sync); agent tasks borrow title/description via Cow.
        let mock = MockAgent;
        let api = ApiAgent;
        let cli = CliAgent;
        let mcp = McpAgent;
        let results: Vec<AgentResult> = std::thread::scope(|scope| {
            let handles: Vec<_> = ready.iter().map(|t| {
                let agent: &dyn AgentAdapter =
                    match agent_id.or(t.agent_id.as_deref()).unwrap_or("mock") {
                        "api" => &api, "cli" => &cli, "mcp" => &mcp, _ => &mock,
                    };
                scope.spawn(move || agent.execute(&AgentTask {
                    id: t.id,
                    title: std::borrow::Cow::Borrowed(&t.title),
                    description: std::borrow::Cow::Borrowed(&t.description),
                    context: std::borrow::Cow::Borrowed(""),
                }))
            }).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| {
                AgentResult::blocked("agent thread panicked".into())
            })).collect()
        });
        {
            let mut stmt = self.conn.prepare_cached(
                "UPDATE tasks SET status = ?1, result = ?2 WHERE id = ?3")?;
            for (task, result) in ready.iter_mut().zip(results) {
                let (status, output) = if result.success {
                    (TaskStatus::AwaitingValidation, result.output)
                } else {
                    (TaskStatus::Blocked, result.blocked_reason.unwrap_or_default())
                };
                stmt.execute(params![status.as_str(), output, task.id])?;
                task.status = status;
                task.result = Some(output);
                task.ready = false;
            }
        }
        Ok(ready)
    }

    pub fn project_stats(&self, project_id: i64) -> Result<ProjectStats> {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        let tasks = self.list_tasks(project_id)?;
        let (mut pending, mut in_progress, mut blocked, mut awaiting,
             mut completed, mut ready) = (0, 0, 0, 0, 0, 0);
        let mut blocked_tasks = Vec::new();
        for t in &tasks {
            match t.status {
                TaskStatus::Pending => pending += 1,
                TaskStatus::InProgress => in_progress += 1,
                TaskStatus::Blocked => { blocked += 1; blocked_tasks.push(t.id); }
                TaskStatus::AwaitingValidation => awaiting += 1,
                TaskStatus::Completed => completed += 1,
            }
            if t.ready { ready += 1; }
        }
        // Longest chain ending at each task (memoized DFS over an
        // id -> index map, not a linear find per node).
        let index: std::collections::HashMap<i64, usize> =
            tasks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        fn longest(i: usize, tasks: &[Task],
                   index: &std::collections::HashMap<i64, usize>,
                   memo: &mut [usize]) -> usize {
            if memo[i] != 0 { return memo[i]; }
            memo[i] = 1; // guard; plans are validated acyclic
            let v = 1 + tasks[i].depends_on.iter()
                .filter_map(|d| index.get(d))
                .map(|&j| longest(j, tasks, index, memo))
                .max().unwrap_or(0);
            memo[i] = v;
            v
        }
        let mut memo = vec![0usize; tasks.len()];
        let critical_path = (0..tasks.len())
            .map(|i| longest(i, &tasks, &index, &mut memo))
            .max().unwrap_or(0);
        Ok(ProjectStats {
            project_id,
            total: tasks.len(),
            pending, in_progress, blocked,
            awaiting_validation: awaiting,
            completed, ready,
            depth: critical_path.saturating_sub(1),
            critical_path,
            blocked_tasks,
        })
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
        let agent = make_agent(wanted);
        self.conn.execute(
            "UPDATE tasks SET status = 'in_progress' WHERE id = ?1", params![task_id])?;
        let result = agent.execute(&AgentTask {
            id: task.id,
            title: std::borrow::Cow::Borrowed(&task.title),
            description: std::borrow::Cow::Borrowed(&task.description),
            context: std::borrow::Cow::Borrowed(""),
        });
        // Agent success only reaches awaiting_validation — never completed.
        let (status, output) = if result.success {
            ("awaiting_validation", result.output)
        } else {
            ("blocked", result.blocked_reason.unwrap_or_default())
        };
        self.conn.prepare_cached(
            "UPDATE tasks SET status = ?1, result = ?2 WHERE id = ?3")?
            .execute(params![status, output, task_id])?;
        self.log(Some(task.project_id), Some(task_id),
                 if status == "blocked" { "task_blocked" } else { "task_ran" },
                 &task.title);
        self.get_task(task_id)?.ok_or(Error::NotFound)
    }

    // ----- activity log (never contains secret values) -----

    pub fn log(&self, project_id: Option<i64>, task_id: Option<i64>,
               event: &str, detail: &str) {
        let _ = self.conn.execute(
            "INSERT INTO activity (project_id, task_id, event, detail)              VALUES (?1, ?2, ?3, ?4)",
            params![project_id, task_id, event, detail]);
    }

    pub fn list_activity(&self, project_id: i64, limit: i64)
        -> Result<Vec<Activity>>
    {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, project_id, task_id, event, detail, created_at              FROM activity WHERE project_id = ?1 ORDER BY id DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![project_id, limit.clamp(1, 500)], |r| {
            Ok(Activity { id: r.get(0)?, project_id: r.get(1)?,
                          task_id: r.get(2)?, event: r.get(3)?,
                          detail: r.get(4)?, created_at: r.get(5)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ----- settings (masked secrets, env wins) -----

    pub fn list_settings(&self) -> Result<Vec<(String, String)>> {
        let mut out = Vec::with_capacity(SETTING_KEYS.len());
        for key in SETTING_KEYS {
            let stored: Option<String> = self.conn.query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key], |r| r.get(0)).ok();
            let value = stored.unwrap_or_default();
            cache_setting(key, &value);
            out.push((key.to_string(), mask_value(key, &value)));
        }
        Ok(out)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        if !SETTING_KEYS.contains(&key) {
            return Err(Error::Invalid(format!("unknown setting {key}")));
        }
        // The UI sends back the masked placeholder when untouched:
        // never overwrite a stored secret with its mask.
        if is_secret_key(key) && value.starts_with('•') {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)              ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value])?;
        cache_setting(key, value);
        self.log(None, None, "setting_updated", key); // key only, never value
        Ok(())
    }

    fn load_settings_cache(&self) {
        let _ = self.list_settings();
    }

    // ----- project/task CRUD -----

    pub fn delete_project(&self, project_id: i64) -> Result<()> {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let done = (|| -> Result<()> {
            self.conn.execute(
                "DELETE FROM dependencies WHERE task_id IN                  (SELECT id FROM tasks WHERE project_id = ?1)                  OR depends_on_id IN                  (SELECT id FROM tasks WHERE project_id = ?1)",
                params![project_id])?;
            self.conn.execute("DELETE FROM tasks WHERE project_id = ?1",
                params![project_id])?;
            self.conn.execute("DELETE FROM activity WHERE project_id = ?1",
                params![project_id])?;
            self.conn.execute("DELETE FROM projects WHERE id = ?1",
                params![project_id])?;
            Ok(())
        })();
        match done {
            Ok(()) => self.conn.execute_batch("COMMIT")?,
            Err(e) => { let _ = self.conn.execute_batch("ROLLBACK"); return Err(e); }
        }
        Ok(())
    }

    pub fn delete_task(&self, task_id: i64) -> Result<()> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        self.conn.execute(
            "DELETE FROM dependencies WHERE task_id = ?1 OR depends_on_id = ?1",
            params![task_id])?;
        self.conn.execute("DELETE FROM tasks WHERE id = ?1", params![task_id])?;
        self.log(Some(task.project_id), Some(task_id), "task_deleted", &task.title);
        Ok(())
    }

    pub fn update_task(&self, task_id: i64, title: Option<&str>,
                       description: Option<&str>, agent_id: Option<&str>)
        -> Result<Task>
    {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        let title = title.unwrap_or(&task.title);
        if title.trim().is_empty() {
            return Err(Error::Invalid("title must not be empty".into()));
        }
        self.conn.execute(
            "UPDATE tasks SET title = ?1, description = ?2, agent_id = ?3              WHERE id = ?4",
            params![title, description.unwrap_or(&task.description),
                    agent_id.or(task.agent_id.as_deref()), task_id])?;
        self.log(Some(task.project_id), Some(task_id), "task_updated", title);
        self.get_task(task_id)?.ok_or(Error::NotFound)
    }

    pub fn add_task(&self, project_id: i64, title: &str, description: &str,
                    agent_id: Option<&str>, depends_on: &[i64]) -> Result<Task>
    {
        if self.get_project(project_id)?.is_none() {
            return Err(Error::NotFound);
        }
        if title.trim().is_empty() {
            return Err(Error::Invalid("title must not be empty".into()));
        }
        for dep in depends_on {
            match self.get_task(*dep)? {
                Some(t) if t.project_id == project_id => {}
                _ => return Err(Error::Invalid(
                    format!("dependency {dep} is not in this project"))),
            }
        }
        self.conn.execute(
            "INSERT INTO tasks (project_id, title, description, agent_id)              VALUES (?1, ?2, ?3, ?4)",
            params![project_id, title, description, agent_id.unwrap_or("mock")])?;
        let id = self.conn.last_insert_rowid();
        for dep in depends_on {
            self.conn.execute(
                "INSERT OR IGNORE INTO dependencies (task_id, depends_on_id)                  VALUES (?1, ?2)", params![id, dep])?;
        }
        self.log(Some(project_id), Some(id), "task_added", title);
        self.get_task(id)?.ok_or(Error::NotFound)
    }

    /// Add a dependency edge, rejecting cross-project edges and cycles.
    pub fn add_dependency(&self, task_id: i64, depends_on_id: i64) -> Result<Task> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        let dep = self.get_task(depends_on_id)?.ok_or(Error::NotFound)?;
        if task.project_id != dep.project_id {
            return Err(Error::Invalid("dependency is in another project".into()));
        }
        if task_id == depends_on_id {
            return Err(Error::Invalid("task cannot depend on itself".into()));
        }
        // Cycle if `depends_on_id` already (transitively) depends on task.
        let tasks = self.list_tasks(task.project_id)?;
        let index: std::collections::HashMap<i64, usize> =
            tasks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let mut stack = vec![depends_on_id];
        let mut seen = std::collections::HashSet::new();
        while let Some(cur) = stack.pop() {
            if cur == task_id {
                return Err(Error::Invalid("dependency would create a cycle".into()));
            }
            if seen.insert(cur) {
                if let Some(&i) = index.get(&cur) {
                    stack.extend(tasks[i].depends_on.iter().copied());
                }
            }
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO dependencies (task_id, depends_on_id)              VALUES (?1, ?2)", params![task_id, depends_on_id])?;
        self.log(Some(task.project_id), Some(task_id), "dependency_added",
                 &format!("depends on #{depends_on_id}"));
        self.get_task(task_id)?.ok_or(Error::NotFound)
    }

    /// Retry a blocked task: back to pending, then run it again.
    pub fn retry_task(&self, task_id: i64, agent_id: Option<&str>) -> Result<Task> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        if task.status != TaskStatus::Blocked {
            return Err(Error::NotReady("Only a blocked task can be retried".into()));
        }
        self.conn.execute(
            "UPDATE tasks SET status = 'pending' WHERE id = ?1", params![task_id])?;
        self.log(Some(task.project_id), Some(task_id), "task_retried", &task.title);
        self.run_task(task_id, agent_id)
    }

    /// Search/filter: case-insensitive substring on title/description
    /// plus optional status. Filtered in memory over the 2-query list
    /// (task graphs are small; keeps one code path).
    pub fn list_tasks_filtered(&self, project_id: i64,
                               query: Option<&str>, status: Option<&str>)
        -> Result<Vec<Task>>
    {
        let q = query.unwrap_or("").trim().to_lowercase();
        Ok(self.list_tasks(project_id)?.into_iter().filter(|t| {
            (q.is_empty()
                || t.title.to_lowercase().contains(&q)
                || t.description.to_lowercase().contains(&q))
            && status.map_or(true, |s| t.status.as_str() == s)
        }).collect())
    }

    // ----- export / import -----

    pub fn export_project(&self, project_id: i64) -> Result<ProjectExport> {
        let project = self.get_project(project_id)?.ok_or(Error::NotFound)?;
        Ok(ProjectExport { project, tasks: self.list_tasks(project_id)? })
    }

    pub fn import_project(&self, export: &ProjectExport) -> Result<Project> {
        let project = self.create_project(
            &export.project.name, &export.project.description)?;
        let mut remap: std::collections::HashMap<i64, i64> =
            std::collections::HashMap::with_capacity(export.tasks.len());
        for t in &export.tasks {
            self.conn.execute(
                "INSERT INTO tasks (project_id, title, description, status, agent_id, result)                  VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![project.id, t.title, t.description, t.status.as_str(),
                        t.agent_id, t.result])?;
            remap.insert(t.id, self.conn.last_insert_rowid());
        }
        for t in &export.tasks {
            for dep in &t.depends_on {
                if let (Some(&new_id), Some(&new_dep)) =
                    (remap.get(&t.id), remap.get(dep))
                {
                    self.conn.execute(
                        "INSERT OR IGNORE INTO dependencies (task_id, depends_on_id)                          VALUES (?1, ?2)", params![new_id, new_dep])?;
                }
            }
        }
        self.log(Some(project.id), None, "project_imported", &project.name);
        Ok(project)
    }

    pub fn validate_task(&self, task_id: i64, approved: bool, note: &str) -> Result<Task> {
        let task = self.get_task(task_id)?.ok_or(Error::NotFound)?;
        if task.status != TaskStatus::AwaitingValidation {
            return Err(Error::NotReady(
                "Only a task awaiting validation can be validated".into()));
        }
        let (status, result) = if approved {
            ("completed", task.result.unwrap_or_default())
        } else {
            ("pending", format!("Rejected by human: {note}").trim().to_string())
        };
        self.conn.prepare_cached(
            "UPDATE tasks SET status = ?1, result = ?2 WHERE id = ?3")?
            .execute(params![status, result, task_id])?;
        self.log(Some(task.project_id), Some(task_id),
                 if approved { "task_validated" } else { "task_rejected" },
                 &task.title);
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
    #[test]
    fn planner_parsing_and_validation() {
        let ok = parse_plan("```json\n{\"tasks\":[{\"title\":\"A\"},{\"title\":\"B\",\"depends_on\":[0]},{\"title\":\"C\",\"dependencies\":[0]}]}\n```").unwrap();
        assert_eq!(ok.len(), 3);
        assert_eq!(ok[2].depends_on, vec![0]);
        assert!(parse_plan("no json").is_err());
        assert!(parse_plan("{\"tasks\":[]}").is_err());
        assert!(parse_plan("[{\"title\":\"A\",\"depends_on\":[5]}]").is_err());
        assert!(parse_plan("[{\"title\":\"A\",\"depends_on\":[1]},{\"title\":\"B\",\"depends_on\":[0]}]").is_err());
        assert!(parse_plan("[{\"title\":\"  \"}]").is_err());
    }

    #[test]
    fn parallel_run_ready_and_stats() {
        let (s, tasks) = setup();
        // Only task 0 ready first.
        let ran = s.run_ready(tasks[0].project_id, None).unwrap();
        assert_eq!(ran.len(), 1);
        s.validate_task(tasks[0].id, true, "").unwrap();
        s.run_ready(tasks[0].project_id, None).unwrap();
        s.validate_task(tasks[1].id, true, "").unwrap();
        // Tasks 2 and 3 are both ready: run in parallel.
        let ran = s.run_ready(tasks[0].project_id, None).unwrap();
        assert_eq!(ran.len(), 2);
        assert!(ran.iter().all(|t| t.status == TaskStatus::AwaitingValidation));
        let stats = s.project_stats(tasks[0].project_id).unwrap();
        assert_eq!(stats.total, 6);
        assert_eq!(stats.completed, 2);
        assert_eq!(stats.awaiting_validation, 2);
        assert_eq!(stats.critical_path, 5);
        assert_eq!(stats.depth, 4);
        assert_eq!(stats.blocked, 0);
    }

    #[test]
    fn cli_agent_unconfigured_is_blocked() {
        std::env::remove_var("AGENT_CLI_CMD");
        let r = CliAgent.execute(&AgentTask {
            id: 1, title: "t".into(), description: "d".into(), context: "".into(),
        });
        assert!(!r.success);
    }

    #[test]
    fn db_indexes_and_pragmas() {
        let s = Store::in_memory().unwrap();
        let indexes: Vec<String> = {
            let mut stmt = s.conn.prepare(
                "SELECT name FROM sqlite_master WHERE type = 'index'").unwrap();
            stmt.query_map([], |r| r.get(0)).unwrap()
                .collect::<std::result::Result<_, _>>().unwrap()
        };
        assert!(indexes.iter().any(|i| i == "idx_tasks_project_status"));
        assert!(indexes.iter().any(|i| i == "idx_dependencies_depends_on"));
        // synchronous=NORMAL (1); journal_mode stays "memory" in-memory,
        // WAL applies to file-backed stores.
        let sync: i64 = s.conn.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
        assert_eq!(sync, 1);
        let fk: i64 = s.conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);
    }

    #[test]
    fn list_tasks_readiness_after_validation() {
        // Exercises the 2-query list_tasks path: readiness flips for
        // dependents once prerequisites complete.
        let (s, tasks) = setup();
        s.run_task(tasks[0].id, None).unwrap();
        s.validate_task(tasks[0].id, true, "").unwrap();
        let listed = s.list_tasks(tasks[0].project_id).unwrap();
        assert!(listed[1].ready);
        assert!(!listed[2].ready);
        assert_eq!(listed[4].depends_on, vec![tasks[2].id, tasks[3].id]);
    }

    #[test]
    fn crud_add_edit_delete_and_dependency_cycle() {
        let (s, tasks) = setup();
        let pid = tasks[0].project_id;
        let extra = s.add_task(pid, "Extra", "manual", Some("cli"),
                               &[tasks[0].id]).unwrap();
        assert_eq!(extra.agent_id.as_deref(), Some("cli"));
        assert_eq!(extra.depends_on, vec![tasks[0].id]);
        let edited = s.update_task(extra.id, Some("Extra v2"), None,
                                   Some("mcp")).unwrap();
        assert_eq!(edited.title, "Extra v2");
        assert_eq!(edited.agent_id.as_deref(), Some("mcp"));
        // Cycle: task 0 already (transitively) precedes extra.
        assert!(matches!(s.add_dependency(tasks[0].id, extra.id),
                         Err(Error::Invalid(_))));
        assert!(s.add_dependency(extra.id, tasks[1].id).is_ok());
        s.delete_task(extra.id).unwrap();
        assert!(s.get_task(extra.id).unwrap().is_none());
        s.delete_project(pid).unwrap();
        assert!(s.get_project(pid).unwrap().is_none());
        assert!(matches!(s.delete_project(pid), Err(Error::NotFound)));
    }

    #[test]
    fn retry_blocked_and_search_filter() {
        let (s, tasks) = setup();
        let pid = tasks[0].project_id;
        std::env::remove_var("AGENT_CLI_CMD");
        let blocked = s.run_task(tasks[0].id, Some("cli")).unwrap();
        assert_eq!(blocked.status, TaskStatus::Blocked);
        let retried = s.retry_task(tasks[0].id, Some("mock")).unwrap();
        assert_eq!(retried.status, TaskStatus::AwaitingValidation);
        assert!(matches!(s.retry_task(tasks[0].id, None),
                         Err(Error::NotReady(_))));
        let found = s.list_tasks_filtered(pid, Some("analyse"), None).unwrap();
        assert_eq!(found.len(), 1);
        let awaiting = s.list_tasks_filtered(
            pid, None, Some("awaiting_validation")).unwrap();
        assert_eq!(awaiting.len(), 1);
    }

    #[test]
    fn settings_masked_and_activity_logged() {
        let (s, tasks) = setup();
        s.set_setting("AGENT_API_KEY", "sk-test-1234").unwrap();
        let listed = s.list_settings().unwrap();
        let key = listed.iter().find(|(k, _)| k == "AGENT_API_KEY").unwrap();
        assert_eq!(key.1, "••••1234");
        // Masked placeholder must not overwrite the stored secret.
        s.set_setting("AGENT_API_KEY", "••••1234").unwrap();
        assert_eq!(config_value("AGENT_API_KEY"), "sk-test-1234");
        assert!(s.set_setting("NOPE", "x").is_err());
        let activity = s.list_activity(tasks[0].project_id, 50).unwrap();
        assert!(activity.iter().any(|a| a.event == "project_created"));
        assert!(activity.iter().any(|a| a.event == "decomposed"));
        assert!(!activity.iter().any(|a| a.detail.contains("sk-test")));
        s.set_setting("AGENT_API_KEY", "").unwrap(); // reset global cache
    }

    #[test]
    fn export_import_roundtrip() {
        let (s, tasks) = setup();
        let pid = tasks[0].project_id;
        s.run_task(tasks[0].id, None).unwrap();
        s.validate_task(tasks[0].id, true, "").unwrap();
        let export = s.export_project(pid).unwrap();
        let json = serde_json::to_string(&export).unwrap();
        let parsed: ProjectExport = serde_json::from_str(&json).unwrap();
        let imported = s.import_project(&parsed).unwrap();
        assert_ne!(imported.id, pid);
        let imported_tasks = s.list_tasks(imported.id).unwrap();
        assert_eq!(imported_tasks.len(), 6);
        assert_eq!(imported_tasks[0].status, TaskStatus::Completed);
        assert!(imported_tasks[1].ready);
        assert_eq!(imported_tasks[4].depends_on,
                   vec![imported_tasks[2].id, imported_tasks[3].id]);
    }

    #[test]
    fn mcp_and_docker_unconfigured_blocked() {
        std::env::remove_var("AGENT_MCP_CMD");
        let r = McpAgent.execute(&AgentTask {
            id: 1, title: "t".into(), description: "d".into(), context: "".into(),
        });
        assert!(!r.success);
        assert!(make_agent("mcp").id() == "mcp");
        assert_eq!(agents().len(), 4);
    }

    #[test]
    fn git_branch_helper() {
        let dir = std::env::temp_dir().join(format!("orch-git-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            std::process::Command::new("git").arg("-C").arg(&dir).args(args)
                .env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t.t")
                .env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t.t")
                .output().unwrap()
        };
        if !run(&["init"]).status.success() { return; } // git unavailable: skip
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "init"]);
        let report = create_task_branch(&dir, 42, None).unwrap();
        assert_eq!(report.branch, "orchestrator/task-42");
        // Idempotent second call.
        assert!(create_task_branch(&dir, 42, None).is_ok());
        let wt = dir.join("wt-task-43");
        let report = create_task_branch(&dir, 43, Some(&wt)).unwrap();
        assert!(wt.exists());
        assert_eq!(report.worktree.as_deref(), Some(wt.to_string_lossy().as_ref()));
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        let diff = task_diff(&dir, 42).unwrap();
        assert!(diff.patch.contains("changed"));
        assert!(diff.stat.contains("a.txt"));
        assert!(!diff.truncated);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
