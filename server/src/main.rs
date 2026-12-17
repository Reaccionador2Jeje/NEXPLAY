mod incus;
mod runtime;
mod sessions;
mod streaming;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get},
    Json, Router,
};
use serde::Deserialize;
use std::{net::SocketAddr, sync::Arc};
use tokio::sync::Mutex;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone)]
struct AppState {
    sessions: Arc<Mutex<sessions::SessionStore>>,
    api_token: Option<String>,
}

fn authorized(headers: &HeaderMap, token: &Option<String>) -> bool {
    match token {
        None => true,
        Some(expected) => headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            == Some(expected.as_str()),
    }
}

// Infrastructure endpoints fail closed, even when the general API token is absent.
fn infrastructure_authorized(headers: &HeaderMap, token: &Option<String>) -> bool {
    token.as_ref().is_some_and(|expected| {
        headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            == Some(expected.as_str())
    })
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "nexplay-server",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn runtime_status() -> Json<runtime::RuntimeStatus> {
    Json(runtime::inspect())
}

async fn streaming_status() -> Json<streaming::StreamingStatus> {
    Json(streaming::inspect())
}

async fn incus_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<incus::IncusStatus>, StatusCode> {
    if !infrastructure_authorized(&headers, &state.api_token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(Json(incus::status().await))
}

async fn incus_instances(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<incus::Instance>>, (StatusCode, String)> {
    if !infrastructure_authorized(&headers, &state.api_token) {
        return Err((StatusCode::UNAUTHORIZED, "infrastructure API requires NEXPLAY_API_TOKEN".into()));
    }
    incus::list_instances().await.map(Json).map_err(|error| {
        tracing::warn!(error = %incus::error_message(error), "Incus list failed");
        (StatusCode::SERVICE_UNAVAILABLE, "Incus is unavailable".into())
    })
}

#[derive(Deserialize)]
struct CreateInstance {
    name: String,
}

async fn create_incus_instance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateInstance>,
) -> Result<(StatusCode, Json<incus::Instance>), (StatusCode, String)> {
    if !infrastructure_authorized(&headers, &state.api_token) {
        return Err((StatusCode::UNAUTHORIZED, "infrastructure API requires NEXPLAY_API_TOKEN".into()));
    }
    incus::create_instance(input.name.trim()).await
        .map(|instance| (StatusCode::CREATED, Json(instance)))
        .map_err(|error| {
            let message = incus::error_message(error);
            let code = if message.starts_with("invalid") { StatusCode::BAD_REQUEST } else { StatusCode::SERVICE_UNAVAILABLE };
            tracing::warn!(%message, "Incus create failed");
            (code, message)
        })
}

async fn delete_incus_instance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    if !infrastructure_authorized(&headers, &state.api_token) {
        return Err((StatusCode::UNAUTHORIZED, "infrastructure API requires NEXPLAY_API_TOKEN".into()));
    }
    incus::delete_instance(&name).await.map(|_| StatusCode::NO_CONTENT).map_err(|error| {
        let message = incus::error_message(error);
        let code = if message == "NEXPLAY instance not found" { StatusCode::NOT_FOUND } else { StatusCode::BAD_REQUEST };
        (code, message)
    })
}

async fn list_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<sessions::GameSession>>, StatusCode> {
    if !authorized(&headers, &state.api_token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(Json(state.sessions.lock().await.list()))
}

#[derive(Deserialize)]
struct CreateSession {
    game: String,
    launcher: sessions::Launcher,
}

async fn create_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateSession>,
) -> Result<(StatusCode, Json<sessions::GameSession>), (StatusCode, String)> {
    if !authorized(&headers, &state.api_token) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    if input.game.trim().is_empty() || input.game.len() > 160 {
        return Err((StatusCode::BAD_REQUEST, "invalid game identifier".into()));
    }

    let result = state
        .sessions
        .lock()
        .await
        .create(input.game.trim().to_owned(), input.launcher);

    match result {
        Ok(session) => Ok((StatusCode::CREATED, Json(session))),
        Err(sessions::LaunchError::InvalidGameId) => {
            Err((StatusCode::BAD_REQUEST, "invalid game identifier for launcher".into()))
        }
        Err(sessions::LaunchError::UnsupportedLauncher) => {
            Err((StatusCode::NOT_IMPLEMENTED, "other launcher is not enabled yet".into()))
        }
        Err(sessions::LaunchError::LauncherUnavailable(message)
            | sessions::LaunchError::SpawnFailed(message)) => {
            tracing::warn!(%message, "could not start game launcher");
            Err((StatusCode::SERVICE_UNAVAILABLE, "launcher could not be started".into()))
        }
    }
}

async fn delete_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    if !authorized(&headers, &state.api_token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if state.sessions.lock().await.remove(&id) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let bind: SocketAddr = std::env::var("NEXPLAY_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".into())
        .parse()
        .expect("NEXPLAY_BIND must be host:port");

    let state = AppState {
        sessions: Arc::new(Mutex::new(sessions::SessionStore::default())),
        api_token: std::env::var("NEXPLAY_API_TOKEN")
            .ok()
            .filter(|value| !value.is_empty()),
    };

    let app = Router::new()
        .route("/healthz", get(health))
        .route("/api/v1/runtime", get(runtime_status))
        .route("/api/v1/streaming", get(streaming_status))
        .route("/api/v1/infrastructure/incus", get(incus_status))
        .route("/api/v1/infrastructure/incus/instances", get(incus_instances).post(create_incus_instance))
        .route("/api/v1/infrastructure/incus/instances/:name", delete(delete_incus_instance))
        .route("/api/v1/sessions", get(list_sessions).post(create_session))
        .route("/api/v1/sessions/:id", delete(delete_session))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    tracing::info!(%bind, "NEXPLAY control plane listening");
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .expect("bind failed");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server failed");
}
