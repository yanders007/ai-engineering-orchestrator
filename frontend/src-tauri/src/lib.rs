use std::process::{Child, Command};
use std::sync::Mutex;
use tauri::Manager;

/// Backend sidecar: the desktop shell launches the bundled Rust
/// `orchestrator` binary (`orchestrator serve`, axum + SQLite), so the
/// graph UI and the CLI share one engine and one database. Lookup:
/// ORCHESTRATOR_BACKEND_CMD override, then the sidecar next to the app
/// executable (Tauri `bundle.externalBin`), then `orchestrator` on PATH.
struct Backend(Mutex<Option<Child>>);

fn spawn_backend() -> Option<Child> {
    if let Ok(cmd) = std::env::var("ORCHESTRATOR_BACKEND_CMD") {
        let mut parts = cmd.split_whitespace();
        if let Some(bin) = parts.next() {
            return Command::new(bin).args(parts).spawn().ok();
        }
        return None;
    }
    let exe_name = if cfg!(windows) { "orchestrator.exe" } else { "orchestrator" };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sidecar = dir.join(exe_name);
            if sidecar.exists() {
                if let Ok(child) = Command::new(&sidecar)
                    .args(["serve", "--host", "127.0.0.1", "--port", "8000"])
                    .spawn()
                {
                    return Some(child);
                }
            }
        }
    }
    Command::new("orchestrator")
        .args(["serve", "--host", "127.0.0.1", "--port", "8000"])
        .spawn()
        .ok()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let child = spawn_backend();
            if child.is_none() {
                eprintln!(
                    "orchestrator CLI not found on PATH; install it (see README) \
                     or set ORCHESTRATOR_BACKEND_CMD. UI will show backend offline."
                );
            }
            app.manage(Backend(Mutex::new(child)));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building AI Engineering Orchestrator")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<Backend>() {
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some(mut child) = guard.take() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        });
}
