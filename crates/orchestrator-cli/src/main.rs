//! `orchestrator` — single Rust binary: CLI + local server sidecar
//! for the Tauri desktop app. Installed via npx / curl / cargo.

use clap::{Parser, Subcommand};
use orchestrator_core::{create_task_branch, Store, Task, TaskStatus};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "orchestrator", version, about = "AI Engineering Orchestrator")]
struct Cli {
    /// SQLite database path (default: $DATABASE_PATH or orchestrator.db)
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the local HTTP API (desktop sidecar)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8000)]
        port: u16,
    },
    /// Create a project and decompose a goal into a task graph
    Decompose {
        goal: String,
        #[arg(long, default_value = "Project")]
        name: String,
    },
    /// List tasks of a project
    Tasks { project_id: i64 },
    /// Run one ready task with an agent
    Run {
        task_id: i64,
        #[arg(long)]
        agent: Option<String>,
    },
    /// Run all ready tasks of a project concurrently
    RunReady {
        project_id: i64,
        #[arg(long)]
        agent: Option<String>,
    },
    /// Project intelligence: counts, depth, critical path, blocked
    Stats { project_id: i64 },
    /// Git isolation: create branch orchestrator/task-<id> (optional worktree)
    GitBranch {
        task_id: i64,
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        #[arg(long)]
        worktree: Option<PathBuf>,
    },
    /// Human validation gate: approve (green) or reject a task
    Validate {
        task_id: i64,
        #[arg(long)]
        reject: bool,
        #[arg(long, default_value = "")]
        note: String,
    },
}

fn mark(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Completed => "●",
        TaskStatus::InProgress => "◐",
        TaskStatus::Blocked => "✖",
        TaskStatus::AwaitingValidation => "?",
        TaskStatus::Pending => "○",
    }
}

fn print_tasks(tasks: &[Task]) {
    for t in tasks {
        let ready = if t.ready { " [ready]" } else { "" };
        println!("{} #{} {}{} (deps: {:?})", mark(t.status), t.id, t.title, ready, t.depends_on);
        if let Some(r) = &t.result {
            println!("    {r}");
        }
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let db_path = cli.db
        .or_else(|| std::env::var_os("DATABASE_PATH").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("orchestrator.db"));
    let store = match Store::open(&db_path) {
        Ok(s) => s,
        Err(e) => { eprintln!("error: {e}"); std::process::exit(1); }
    };
    let result: Result<(), Box<dyn std::error::Error>> = match cli.command {
        Command::Serve { host, port } => {
            orchestrator_server::serve(store, &host, port).await.map_err(Into::into)
        }
        Command::Decompose { goal, name } => (|| -> Result<(), Box<dyn std::error::Error>> {
            let p = store.create_project(&name, "")?;
            println!("Project #{} — {}", p.id, goal);
            print_tasks(&store.decompose(p.id, &goal)?);
            Ok(())
        })(),
        Command::Tasks { project_id } => (|| -> Result<(), Box<dyn std::error::Error>> {
            print_tasks(&store.list_tasks(project_id)?);
            Ok(())
        })(),
        Command::Run { task_id, agent } => (|| -> Result<(), Box<dyn std::error::Error>> {
            print_tasks(&[store.run_task(task_id, agent.as_deref())?]);
            Ok(())
        })(),
        Command::RunReady { project_id, agent } => (|| -> Result<(), Box<dyn std::error::Error>> {
            let ran = store.run_ready(project_id, agent.as_deref())?;
            println!("{} ready task(s) ran", ran.len());
            print_tasks(&ran);
            Ok(())
        })(),
        Command::Stats { project_id } => (|| -> Result<(), Box<dyn std::error::Error>> {
            let st = store.project_stats(project_id)?;
            println!("project #{}: {} tasks | completed {} | awaiting {} | in progress {} | blocked {} | pending {} | ready {}",
                st.project_id, st.total, st.completed, st.awaiting_validation,
                st.in_progress, st.blocked, st.pending, st.ready);
            println!("depth {} | critical path {} | blocked tasks {:?}",
                st.depth, st.critical_path, st.blocked_tasks);
            Ok(())
        })(),
        Command::GitBranch { task_id, repo, worktree } => (|| -> Result<(), Box<dyn std::error::Error>> {
            let report = create_task_branch(&repo, task_id, worktree.as_deref())?;
            println!("branch: {}", report.branch);
            if let Some(wt) = report.worktree { println!("worktree: {wt}"); }
            if !report.diff_stat.is_empty() { println!("diff stat:\n{}", report.diff_stat); }
            Ok(())
        })(),
        Command::Validate { task_id, reject, note } => (|| -> Result<(), Box<dyn std::error::Error>> {
            print_tasks(&[store.validate_task(task_id, !reject, &note)?]);
            Ok(())
        })(),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
