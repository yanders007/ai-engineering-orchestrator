//! Local HTTP API (axum) + WebSocket task-state broadcast.
//! Serves the Tauri desktop shell on 127.0.0.1; not a hosted website.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{HeaderValue, Method, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use orchestrator_core::{agents, Error, Project, ProjectStats, Store, Task};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, CorsLayer};

pub struct AppState {
    store: Mutex<Store>,
    tx: broadcast::Sender<String>,
}

pub type Shared = Arc<AppState>;

#[derive(Deserialize)]
pub struct ProjectCreate {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Deserialize)]
pub struct DecomposeRequest {
    pub goal: String,
}

#[derive(Deserialize)]
pub struct ValidateRequest {
    pub approved: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize)]
pub struct RunQuery {
    pub agent_id: Option<String>,
}

fn err(e: Error) -> (StatusCode, String) {
    match e {
        Error::NotFound => (StatusCode::NOT_FOUND, "Not found".into()),
        Error::NotReady(m) => (StatusCode::CONFLICT, m),
        Error::Db(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Error::Git(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

fn broadcast(state: &Shared, event: &str, project_id: Option<i64>, task_id: Option<i64>) {
    let msg = serde_json::json!({
        "event": event, "project_id": project_id, "task_id": task_id
    })
    .to_string();
    let _ = state.tx.send(msg);
}

async fn health() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "application/json")],
     r#"{"status":"ok"}"#)
}

async fn list_agents() -> impl IntoResponse {
    // Adapter list is static: serialize once, serve the cached body.
    static BODY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let body = BODY.get_or_init(|| {
        serde_json::json!(agents().iter().map(|a| serde_json::json!({
            "id": a.id(), "name": a.name(), "capabilities": a.capabilities()
        })).collect::<Vec<_>>()).to_string()
    });
    ([(axum::http::header::CONTENT_TYPE, "application/json")], body.as_str())
}

async fn create_project(
    State(s): State<Shared>, Json(b): Json<ProjectCreate>,
) -> Result<(StatusCode, Json<Project>), (StatusCode, String)> {
    let p = s.store.lock().unwrap()
        .create_project(&b.name, &b.description).map_err(err)?;
    broadcast(&s, "project_created", Some(p.id), None);
    Ok((StatusCode::CREATED, Json(p)))
}

async fn list_projects(
    State(s): State<Shared>,
) -> Result<Json<Vec<Project>>, (StatusCode, String)> {
    s.store.lock().unwrap().list_projects().map(Json).map_err(err)
}

async fn decompose(
    State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<DecomposeRequest>,
) -> Result<Json<Vec<Task>>, (StatusCode, String)> {
    // LLM planner may do a network call: keep it off the async runtime.
    let state = s.clone();
    let tasks = tokio::task::spawn_blocking(move || {
        state.store.lock().unwrap().decompose(id, &b.goal)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(err)?;
    broadcast(&s, "tasks_changed", Some(id), None);
    Ok(Json(tasks))
}

async fn tasks(
    State(s): State<Shared>, Path(id): Path<i64>,
) -> Result<Json<Vec<Task>>, (StatusCode, String)> {
    s.store.lock().unwrap().list_tasks(id).map(Json).map_err(err)
}

async fn stats(
    State(s): State<Shared>, Path(id): Path<i64>,
) -> Result<Json<ProjectStats>, (StatusCode, String)> {
    s.store.lock().unwrap().project_stats(id).map(Json).map_err(err)
}

/// Run all ready tasks concurrently (core scoped threads, off-runtime).
async fn run_ready(
    State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<RunQuery>,
) -> Result<Json<Vec<Task>>, (StatusCode, String)> {
    let state = s.clone();
    let ran = tokio::task::spawn_blocking(move || {
        state.store.lock().unwrap().run_ready(id, q.agent_id.as_deref())
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(err)?;
    broadcast(&s, "tasks_changed", Some(id), None);
    Ok(Json(ran))
}

async fn run_task(
    State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<RunQuery>,
) -> Result<Json<Task>, (StatusCode, String)> {
    let state = s.clone();
    let task = tokio::task::spawn_blocking(move || {
        state.store.lock().unwrap().run_task(id, q.agent_id.as_deref())
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(err)?;
    broadcast(&s, "tasks_changed", Some(task.project_id), Some(task.id));
    Ok(Json(task))
}

async fn validate_task(
    State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<ValidateRequest>,
) -> Result<Json<Task>, (StatusCode, String)> {
    let task = s.store.lock().unwrap()
        .validate_task(id, b.approved, &b.note).map_err(err)?;
    broadcast(&s, "tasks_changed", Some(task.project_id), Some(task.id));
    Ok(Json(task))
}

async fn ws_handler(
    State(s): State<Shared>, ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| ws_session(socket, s))
}

async fn ws_session(mut socket: WebSocket, state: Shared) {
    let mut rx = state.tx.subscribe();
    let _ = socket
        .send(Message::Text(
            serde_json::json!({"event": "connected"}).to_string().into(),
        ))
        .await;
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(text) => {
                    if socket.send(Message::Text(text.into())).await.is_err() { break; }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {} // ignore client messages / pings handled by axum
                Some(Err(_)) => break,
            },
        }
    }
}

pub fn router(store: Store) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://tauri.localhost"),
            HeaderValue::from_static("https://tauri.localhost"),
            HeaderValue::from_static("tauri://localhost"),
        ]))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers(tower_http::cors::Any);
    let (tx, _) = broadcast::channel(128);
    Router::new()
        .route("/health", get(health))
        .route("/agents", get(list_agents))
        .route("/ws", get(ws_handler))
        .route("/projects", post(create_project).get(list_projects))
        .route("/projects/{id}/decompose", post(decompose))
        .route("/projects/{id}/tasks", get(tasks))
        .route("/projects/{id}/stats", get(stats))
        .route("/projects/{id}/run-ready", post(run_ready))
        .route("/tasks/{id}/run", post(run_task))
        .route("/tasks/{id}/validate", post(validate_task))
        .layer(cors)
        .with_state(Arc::new(AppState { store: Mutex::new(store), tx }))
}

pub async fn serve(store: Store, host: &str, port: u16) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    println!("orchestrator serving on http://{host}:{port}");
    axum::serve(listener, router(store)).await
}
