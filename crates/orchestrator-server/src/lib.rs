//! Local HTTP API (axum) — same endpoints as the legacy FastAPI version.
//! Serves the Tauri desktop shell on 127.0.0.1; not a hosted website.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderValue, Method, StatusCode},
    routing::{get, post},
    Json, Router,
};
use orchestrator_core::{agents, Error, Project, Store, Task};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use tower_http::cors::{AllowOrigin, CorsLayer};

pub type Shared = Arc<Mutex<Store>>;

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
    }
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "ok"}))
}

async fn list_agents() -> Json<serde_json::Value> {
    Json(serde_json::json!(agents().iter().map(|a| serde_json::json!({
        "id": a.id(), "name": a.name(), "capabilities": a.capabilities()
    })).collect::<Vec<_>>()))
}

async fn create_project(
    State(s): State<Shared>, Json(b): Json<ProjectCreate>,
) -> Result<(StatusCode, Json<Project>), (StatusCode, String)> {
    let store = s.lock().unwrap();
    store.create_project(&b.name, &b.description)
        .map(|p| (StatusCode::CREATED, Json(p))).map_err(err)
}

async fn list_projects(
    State(s): State<Shared>,
) -> Result<Json<Vec<Project>>, (StatusCode, String)> {
    s.lock().unwrap().list_projects().map(Json).map_err(err)
}

async fn decompose(
    State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<DecomposeRequest>,
) -> Result<Json<Vec<Task>>, (StatusCode, String)> {
    s.lock().unwrap().decompose(id, &b.goal).map(Json).map_err(err)
}

async fn tasks(
    State(s): State<Shared>, Path(id): Path<i64>,
) -> Result<Json<Vec<Task>>, (StatusCode, String)> {
    s.lock().unwrap().list_tasks(id).map(Json).map_err(err)
}

async fn run_task(
    State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<RunQuery>,
) -> Result<Json<Task>, (StatusCode, String)> {
    s.lock().unwrap().run_task(id, q.agent_id.as_deref()).map(Json).map_err(err)
}

async fn validate_task(
    State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<ValidateRequest>,
) -> Result<Json<Task>, (StatusCode, String)> {
    s.lock().unwrap().validate_task(id, b.approved, &b.note).map(Json).map_err(err)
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
    Router::new()
        .route("/health", get(health))
        .route("/agents", get(list_agents))
        .route("/projects", post(create_project).get(list_projects))
        .route("/projects/{id}/decompose", post(decompose))
        .route("/projects/{id}/tasks", get(tasks))
        .route("/tasks/{id}/run", post(run_task))
        .route("/tasks/{id}/validate", post(validate_task))
        .layer(cors)
        .with_state(Arc::new(Mutex::new(store)))
}

pub async fn serve(store: Store, host: &str, port: u16) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    println!("orchestrator serving on http://{host}:{port}");
    axum::serve(listener, router(store)).await
}
