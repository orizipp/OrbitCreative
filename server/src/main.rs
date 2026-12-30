mod ai;
mod db;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rusqlite::Connection;
use shared::*;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

const AI_COOLDOWN_SECS: u64 = 15;
const YT_SYNC_COOLDOWN_SECS: u64 = 5;
const YT_VIDEOS_COOLDOWN_SECS: u64 = 10;

#[derive(Clone)]
struct AppState {
    conn: Arc<Mutex<Connection>>,
    last_ai_call: Arc<Mutex<Option<Instant>>>,
    last_yt_sync: Arc<Mutex<Option<Instant>>>,
    last_yt_videos_sync: Arc<Mutex<Option<Instant>>>,
}

#[derive(Debug, serde::Deserialize)]
struct SnapshotRangeQuery {
    range: Option<String>,
}

fn check_and_stamp_cooldown(slot: &Mutex<Option<Instant>>, cooldown_secs: u64) -> Result<(), u64> {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(last) = *guard {
        let elapsed = now.saturating_duration_since(last);
        let limit = Duration::from_secs(cooldown_secs);
        if elapsed < limit {
            let remaining = (limit - elapsed).as_secs_f64().ceil() as u64;
            return Err(remaining.max(1));
        }
    }
    *guard = Some(now);
    Ok(())
}

fn cooldown_response(retry_after: u64, action: &str) -> axum::response::Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(serde_json::json!({
            "error": format!("Espera {retry_after} segundos antes de volver a {action}."),
            "retry_after": retry_after
        })),
    )
        .into_response()
}

fn internal_err<E: std::fmt::Display>(err: E) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": err.to_string() })),
    )
}

fn lock_db(
    state: &AppState,
) -> Result<std::sync::MutexGuard<'_, Connection>, (StatusCode, Json<serde_json::Value>)> {
    state
        .conn
        .lock()
        .map_err(|_| internal_err("Database lock poisoned"))
}

fn resolve_dist_dir() -> std::path::PathBuf {
    use std::path::{Path, PathBuf};

    if let Ok(env_dir) = std::env::var("ORBIT_DIST_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.is_dir() {
                return candidate;
            }
            tracing::warn!(
                "ORBIT_DIST_DIR apunta a un directorio inexistente: {}",
                candidate.display()
            );
        }
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let exe_dist = exe_dir.join("dist");
            if exe_dist.is_dir() {
                return exe_dist;
            }
        }
    }

    let dev_parent_dist = PathBuf::from("../dist");
    if dev_parent_dist.is_dir() {
        return dev_parent_dist;
    }

    let manifest_dist = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("dist");
    if manifest_dist.is_dir() {
        return manifest_dist;
    }

    PathBuf::from("dist")
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let db_path = db::canonical_db_path();
    let db_path_str = db_path.to_string_lossy().into_owned();
    let conn = db::init_db(&db_path_str)
        .unwrap_or_else(|e| panic!("No se pudo inicializar SQLite en {db_path_str}: {e}"));
    let state = AppState {
        conn: Arc::new(Mutex::new(conn)),
        last_ai_call: Arc::new(Mutex::new(None)),
        last_yt_sync: Arc::new(Mutex::new(None)),
        last_yt_videos_sync: Arc::new(Mutex::new(None)),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/health", get(health))
        // Ideas
        .route("/ideas", get(get_ideas).post(post_idea))
        .route("/ideas/generate", post(generate_ideas))
        .route("/ideas/{id}", put(put_idea).delete(delete_idea))
        // Videos
        .route("/videos", get(get_videos).post(post_video))
        .route("/videos/{id}", put(put_video).delete(delete_video))
        // Titles
        .route("/titles", get(get_titles).post(post_title))
        .route("/titles/generate", post(generate_titles))
        .route("/titles/{id}", put(put_title).delete(delete_title))
        // Scripts
        .route("/scripts", get(get_scripts).post(post_script))
        .route("/scripts/generate", post(generate_scripts))
        .route("/scripts/{id}", put(put_script).delete(delete_script))
        .route("/scripts/{id}/markdown", get(get_script_markdown))
        // Checklists
        .route("/checklists", get(get_checklists).post(post_checklist))
        .route(
            "/checklists/{id}",
            put(put_checklist).delete(delete_checklist),
        )
        // Snapshots & KPIs
        .route("/snapshots", get(get_snapshots).post(post_snapshot))
        .route("/snapshots/{id}", axum::routing::delete(delete_snapshot))
        .route("/kpis", get(get_kpis))
        .route("/youtube/sync", post(sync_youtube))
        .route("/youtube/snapshots", get(get_kpi_snapshots))
        .route("/youtube/videos", get(get_channel_videos))
        .route("/youtube/videos/sync", post(sync_youtube_videos))
        // Settings (always masked on GET)
        .route("/settings", get(get_settings).put(put_settings))
        .route("/settings/test", post(test_settings))
        .route("/usage/ai", get(get_ai_usage))
        .route("/help/chat", post(support_chat))
        // Export / Import
        .route("/export/json", get(export_json))
        .route("/export/csv", get(export_csv))
        .route("/import/json", post(import_json));

    let dist_dir = resolve_dist_dir();
    tracing::info!("Sirviendo assets estáticos desde: {}", dist_dir.display());

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(ServeDir::new(dist_dir))
        .layer(cors)
        .with_state(state);

    let port: u16 = std::env::var("ORBIT_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(3000);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("Orbit Creative server escuchando en http://{addr} (DB: {db_path_str})");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| panic!("No se pudo enlazar {addr}: {e}"));
    axum::serve(listener, app)
        .await
        .expect("Error en servidor Axum");
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok", "service": "orbit-creative-server" }))
}

// --- Ideas ---
async fn get_ideas(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_ideas(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn post_idea(
    State(state): State<AppState>,
    Json(req): Json<CreateIdeaRequest>,
) -> impl IntoResponse {
    if req.title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El título es obligatorio" })),
        )
            .into_response();
    }
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_idea(&conn, req) {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn put_idea(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateIdeaRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_idea(&conn, &id, req) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_idea(State(state): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_idea(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn generate_ideas(
    State(state): State<AppState>,
    Json(req): Json<GenerateIdeasRequest>,
) -> impl IntoResponse {
    let niche = if req.niche.trim().is_empty() {
        "creación de contenido".to_string()
    } else {
        req.niche.trim().to_string()
    };
    let count = req.count.unwrap_or(3).clamp(1, 5);

    let (ai_key, existing_titles, mut ai_calls_today) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        let key = db::get_raw_ai_key(&conn).unwrap_or_default();
        let prev: Vec<String> = db::list_ideas(&conn)
            .unwrap_or_default()
            .into_iter()
            .map(|i| i.title)
            .collect();
        let today = db::get_ai_daily_usage(&conn).map(|u| u.count).unwrap_or(0);
        (key, prev, today)
    };

    let (candidates, source, mut message) = if !ai_key.trim().is_empty() {
        if let Err(wait) = check_and_stamp_cooldown(&state.last_ai_call, AI_COOLDOWN_SECS) {
            return cooldown_response(wait, "generar");
        }
        if let Ok(conn) = lock_db(&state) {
            ai_calls_today = db::increment_ai_daily_usage(&conn).unwrap_or(ai_calls_today + 1);
        }
        match ai::generate_ideas_with_ai(&ai_key, &niche, count, &existing_titles).await {
            Ok((items, provider)) => (
                items,
                "ai".to_string(),
                format!("Ideas generadas con IA ({provider})."),
            ),
            Err(err) => {
                tracing::error!("Error en POST /api/ideas/generate: {err}");
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::json!({
                        "error": err,
                        "source": "error",
                        "retry_after": AI_COOLDOWN_SECS,
                        "ai_calls_today": ai_calls_today
                    })),
                )
                    .into_response();
            }
        }
    } else {
        let fallback_items = ai::generate_ideas_fallback(&niche, count)
            .into_iter()
            .map(|(t, d)| {
                (
                    t,
                    d,
                    "Local".to_string(),
                    vec!["local".to_string(), niche.to_lowercase()],
                )
            })
            .collect();
        (
            fallback_items,
            "fallback".to_string(),
            "Sin API Key de IA configurada; usando variantes locales.".to_string(),
        )
    };

    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let mut seen: std::collections::HashSet<String> = existing_titles
        .into_iter()
        .map(|t| t.trim().to_lowercase())
        .collect();
    let mut created = Vec::new();
    let mut skipped_dups = 0usize;
    for (title, description, category, tags) in candidates {
        let normalized = title.trim().to_lowercase();
        if normalized.is_empty() || !seen.insert(normalized) {
            skipped_dups += 1;
            continue;
        }
        match db::create_idea(
            &conn,
            CreateIdeaRequest {
                title,
                description,
                category,
                status: IdeaStatus::Activa,
                tags,
            },
        ) {
            Ok(idea) => created.push(idea),
            Err(e) => return internal_err(e).into_response(),
        }
    }
    if skipped_dups > 0 {
        message = format!("{message} ({skipped_dups} duplicado(s) omitido(s)).");
    }
    (
        StatusCode::CREATED,
        Json(GenerateIdeasResponse {
            ideas: created,
            source,
            message,
            ai_calls_today,
        }),
    )
        .into_response()
}

// --- Videos ---
async fn get_videos(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_videos(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn post_video(
    State(state): State<AppState>,
    Json(req): Json<CreateVideoRequest>,
) -> impl IntoResponse {
    if req.title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El título es obligatorio" })),
        )
            .into_response();
    }
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_video(&conn, req) {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn put_video(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateVideoRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_video(&conn, &id, req) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_video(State(state): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_video(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Titles ---
async fn get_titles(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_titles(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn post_title(
    State(state): State<AppState>,
    Json(req): Json<CreateTitleRequest>,
) -> impl IntoResponse {
    if req.text.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El texto es obligatorio" })),
        )
            .into_response();
    }
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_title(&conn, req) {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn generate_titles(
    State(state): State<AppState>,
    Json(req): Json<GenerateTitlesRequest>,
) -> impl IntoResponse {
    let topic = if req.topic.trim().is_empty() {
        "edición de video".to_string()
    } else {
        req.topic.trim().to_string()
    };

    let (ai_key, existing_texts, mut ai_calls_today) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        let key = db::get_raw_ai_key(&conn).unwrap_or_default();
        let existing: std::collections::HashSet<String> = db::list_titles(&conn)
            .unwrap_or_default()
            .into_iter()
            .map(|t| t.text.trim().to_lowercase())
            .collect();
        let today = db::get_ai_daily_usage(&conn).map(|u| u.count).unwrap_or(0);
        (key, existing, today)
    };
    let existing_count = existing_texts.len();

    let (generated, source, mut message) = if !ai_key.trim().is_empty() {
        if let Err(wait) = check_and_stamp_cooldown(&state.last_ai_call, AI_COOLDOWN_SECS) {
            return cooldown_response(wait, "generar");
        }
        if let Ok(conn) = lock_db(&state) {
            ai_calls_today = db::increment_ai_daily_usage(&conn).unwrap_or(ai_calls_today + 1);
        }
        match ai::generate_titles_with_ai(&ai_key, &topic).await {
            Ok((titles, provider)) => (
                titles,
                "ai".to_string(),
                format!("Títulos generados con IA ({provider})."),
            ),
            Err(err) => {
                tracing::error!("Error en POST /api/titles/generate: {err}");
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::json!({
                        "error": err,
                        "source": "error",
                        "retry_after": AI_COOLDOWN_SECS,
                        "ai_calls_today": ai_calls_today
                    })),
                )
                    .into_response();
            }
        }
    } else {
        (
            ai::generate_titles_fallback(&topic, existing_count),
            "fallback".to_string(),
            "Sin API Key de IA configurada; usando variantes locales de respaldo.".to_string(),
        )
    };

    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let mut seen = existing_texts;
    let mut created = Vec::new();
    let mut skipped_dups = 0usize;
    for (angle, text) in generated {
        let normalized = text.trim().to_lowercase();
        if normalized.is_empty() || !seen.insert(normalized) {
            skipped_dups += 1;
            continue;
        }
        match db::create_title(
            &conn,
            CreateTitleRequest {
                video_id: req.video_id.clone(),
                topic: topic.clone(),
                angle,
                text,
            },
        ) {
            Ok(t) => created.push(t),
            Err(e) => return internal_err(e).into_response(),
        }
    }
    if skipped_dups > 0 {
        message = format!("{message} ({skipped_dups} duplicado(s) omitido(s)).");
    }
    (
        StatusCode::CREATED,
        Json(GenerateTitlesResponse {
            titles: created,
            source,
            message,
            ai_calls_today,
        }),
    )
        .into_response()
}

async fn put_title(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateTitleRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_title(&conn, &id, req) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_title(State(state): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_title(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Scripts ---
async fn get_scripts(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_scripts(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn generate_scripts(
    State(state): State<AppState>,
    Json(req): Json<GenerateScriptsRequest>,
) -> impl IntoResponse {
    let target_ppm = req.target_ppm.unwrap_or(155).clamp(60, 300);
    let min_chars = req.min_chars.unwrap_or(850).clamp(200, 4000);
    let count = req.count.unwrap_or(3).clamp(1, 5);

    let (ai_key, mut ai_calls_today) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        let key = db::get_raw_ai_key(&conn).unwrap_or_default();
        let today = db::get_ai_daily_usage(&conn).map(|u| u.count).unwrap_or(0);
        (key, today)
    };

    let (variations, source, message) = if !ai_key.trim().is_empty() {
        if let Err(wait) = check_and_stamp_cooldown(&state.last_ai_call, AI_COOLDOWN_SECS) {
            return cooldown_response(wait, "generar");
        }
        if let Ok(conn) = lock_db(&state) {
            ai_calls_today = db::increment_ai_daily_usage(&conn).unwrap_or(ai_calls_today + 1);
        }
        match ai::generate_scripts_with_ai(
            &ai_key,
            &req.title,
            &req.hook,
            &req.development,
            &req.cuts_broll,
            target_ppm,
            min_chars,
            count,
        )
        .await
        {
            Ok((items, provider)) => (
                items,
                "ai".to_string(),
                format!("Variaciones generadas con IA ({provider})."),
            ),
            Err(err) => {
                tracing::error!("Error en POST /api/scripts/generate: {err}");
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::json!({
                        "error": err,
                        "source": "error",
                        "retry_after": AI_COOLDOWN_SECS,
                        "ai_calls_today": ai_calls_today
                    })),
                )
                    .into_response();
            }
        }
    } else {
        (
            ai::generate_scripts_fallback(
                &req.title,
                &req.hook,
                &req.development,
                &req.cuts_broll,
                target_ppm,
                min_chars,
                count,
            ),
            "fallback".to_string(),
            "Sin API Key de IA configurada; usando variaciones locales.".to_string(),
        )
    };

    (
        StatusCode::CREATED,
        Json(GenerateScriptsResponse {
            variations,
            source,
            message,
            ai_calls_today,
            target_words: target_ppm,
            min_chars,
        }),
    )
        .into_response()
}

async fn post_script(
    State(state): State<AppState>,
    Json(req): Json<CreateScriptRequest>,
) -> impl IntoResponse {
    if req.title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El título es obligatorio" })),
        )
            .into_response();
    }
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_script(&conn, req) {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn put_script(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateScriptRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_script(&conn, &id, req) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_script(State(state): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_script(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn get_script_markdown(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_scripts(&conn) {
        Ok(items) => match items.into_iter().find(|s| s.id == id) {
            Some(s) => (
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/markdown; charset=utf-8"),
                )],
                s.to_markdown(),
            )
                .into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        },
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Checklists ---
async fn get_checklists(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_checklists(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn post_checklist(
    State(state): State<AppState>,
    Json(req): Json<CreateChecklistRequest>,
) -> impl IntoResponse {
    if req.video_title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El título del video es obligatorio" })),
        )
            .into_response();
    }
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_checklist(&conn, req) {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn put_checklist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateChecklistRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_checklist(&conn, &id, req) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_checklist(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_checklist(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Snapshots & KPIs ---
async fn get_snapshots(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_snapshots(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn post_snapshot(
    State(state): State<AppState>,
    Json(req): Json<CreateSnapshotRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::create_snapshot(&conn, req) {
        Ok(item) => {
            if let Ok(kpis) = db::get_kpis(&conn) {
                let ctr_opt = if item.ctr > 0.0 { Some(item.ctr) } else { None };
                let _ = db::update_manual_ctr_kpi(&conn, item.ctr);
                let _ = db::insert_kpi_snapshot_dedup(
                    &conn,
                    kpis.subscribers,
                    kpis.total_views,
                    kpis.video_count,
                    ctr_opt,
                    None,
                    "manual",
                );
            }
            (StatusCode::CREATED, Json(item)).into_response()
        }
        Err(e) => internal_err(e).into_response(),
    }
}

async fn delete_snapshot(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::delete_snapshot(&conn, &id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn get_kpis(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::get_kpis(&conn) {
        Ok(kpis) => Json(kpis).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn sync_youtube(State(state): State<AppState>) -> impl IntoResponse {
    let (handle, yt_key) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        match db::get_raw_youtube_key(&conn) {
            Ok(v) => v,
            Err(e) => return internal_err(e).into_response(),
        }
    };

    if yt_key.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No hay YouTube API Key configurada. Abre 'Configurar API' para añadirla.",
                "configured": false
            })),
        )
            .into_response();
    }

    if let Err(wait) = check_and_stamp_cooldown(&state.last_yt_sync, YT_SYNC_COOLDOWN_SECS) {
        return cooldown_response(wait, "sincronizar");
    }

    match ai::fetch_youtube_channel_stats(&yt_key, &handle).await {
        Ok(stats) => {
            let conn = match lock_db(&state) {
                Ok(c) => c,
                Err(e) => return e.into_response(),
            };
            match db::update_kpis_from_youtube(
                &conn,
                &stats.handle,
                stats.subscribers,
                stats.total_views,
                stats.video_count,
            ) {
                Ok(kpis) => {
                    let _ = db::insert_kpi_snapshot_dedup(
                        &conn,
                        stats.subscribers,
                        stats.total_views,
                        stats.video_count,
                        None,
                        None,
                        "youtube_api_v3",
                    );
                    Json(SyncResponse {
                        kpis,
                        message: format!(
                            "Sincronizado {} desde YouTube Data API v3 ({} subs, {} vistas, {} videos).",
                            stats.handle, stats.subscribers, stats.total_views, stats.video_count
                        ),
                        configured: true,
                    })
                    .into_response()
                }
                Err(e) => internal_err(e).into_response(),
            }
        }
        Err(err) => {
            tracing::error!("Error en POST /api/youtube/sync: {err}");
            if let Ok(conn) = lock_db(&state) {
                let _ = db::mark_kpis_error(&conn, &handle);
            }
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({
                    "error": err,
                    "configured": true
                })),
            )
                .into_response()
        }
    }
}

async fn get_kpi_snapshots(
    State(state): State<AppState>,
    Query(query): Query<SnapshotRangeQuery>,
) -> impl IntoResponse {
    let range = query.range.unwrap_or_else(|| "30d".to_string());
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_kpi_snapshots(&conn, &range) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn get_channel_videos(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_channel_videos(&conn) {
        Ok(items) => Json(items).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn sync_youtube_videos(State(state): State<AppState>) -> impl IntoResponse {
    let (handle, yt_key) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        match db::get_raw_youtube_key(&conn) {
            Ok(v) => v,
            Err(e) => return internal_err(e).into_response(),
        }
    };

    if yt_key.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No hay YouTube API Key configurada. Abre 'Configurar API' para añadirla."
            })),
        )
            .into_response();
    }

    if let Err(wait) = check_and_stamp_cooldown(&state.last_yt_videos_sync, YT_VIDEOS_COOLDOWN_SECS)
    {
        return cooldown_response(wait, "sincronizar videos");
    }

    match ai::fetch_youtube_channel_videos(&yt_key, &handle).await {
        Ok(videos) => {
            let conn = match lock_db(&state) {
                Ok(c) => c,
                Err(e) => return e.into_response(),
            };
            if let Err(e) = db::upsert_channel_videos(&conn, &videos) {
                return internal_err(e).into_response();
            }
            let all = db::list_channel_videos(&conn).unwrap_or(videos);
            let count = all.len();
            Json(SyncVideosResponse {
                videos: all,
                count,
                message: format!("Sincronizados {count} videos desde YouTube Data API v3."),
            })
            .into_response()
        }
        Err(err) => {
            tracing::error!("Error en POST /api/youtube/videos/sync: {err}");
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({
                    "error": err,
                    "retry_after": YT_VIDEOS_COOLDOWN_SECS
                })),
            )
                .into_response()
        }
    }
}

async fn test_settings(
    State(state): State<AppState>,
    Json(req): Json<TestSettingsRequest>,
) -> impl IntoResponse {
    let (saved_handle, saved_yt, saved_ai) = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        match db::get_raw_all_settings(&conn) {
            Ok(v) => v,
            Err(e) => return internal_err(e).into_response(),
        }
    };

    let handle = req
        .channel_handle
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved_handle);
    let yt_key = req
        .youtube_api_key
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved_yt);
    let ai_key = req
        .ai_api_key
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved_ai);

    let (youtube, ai) = tokio::join!(
        ai::test_youtube_connection(&yt_key, &handle),
        ai::test_ai_connection(&ai_key)
    );

    Json(TestSettingsResponse { youtube, ai }).into_response()
}

async fn support_chat(
    State(state): State<AppState>,
    Json(req): Json<SupportChatRequest>,
) -> impl IntoResponse {
    let messages: Vec<SupportChatMessage> = req
        .messages
        .into_iter()
        .filter(|m| !m.content.trim().is_empty() && (m.role == "user" || m.role == "assistant"))
        .collect();

    if messages.len() > 40 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Demasiados mensajes en esta conversación." })),
        )
            .into_response();
    }
    let Some(last) = messages.last() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Escribe una pregunta para el asistente." })),
        )
            .into_response();
    };
    if last.role != "user" {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El último mensaje debe ser del usuario." })),
        )
            .into_response();
    }
    let question = last.content.trim().to_string();

    let ai_key = {
        let conn = match lock_db(&state) {
            Ok(c) => c,
            Err(e) => return e.into_response(),
        };
        db::get_raw_ai_key(&conn).unwrap_or_default()
    };

    if ai_key.trim().is_empty() {
        return Json(SupportChatResponse {
            reply: ai::support_chat_fallback(&question, &messages),
            source: "fallback".to_string(),
            message: "Sin API Key de IA configurada; respondiendo con la guía local.".to_string(),
        })
        .into_response();
    }

    match ai::support_chat_with_ai(&ai_key, &messages).await {
        Ok((reply, provider)) => Json(SupportChatResponse {
            reply,
            source: "ai".to_string(),
            message: format!("Respuesta generada con IA ({provider})."),
        })
        .into_response(),
        Err(err) => {
            tracing::error!("Error en POST /api/help/chat: {err}");
            let clean = if err.contains("HTTP 429") {
                "Gemini alcanzó el límite o la cuota."
            } else if err.contains("Error de red") {
                "No hay conexión con Gemini. Revisa tu internet."
            } else if err.contains("HTTP 401") || err.contains("HTTP 403") {
                "La API Key de Gemini no es válida o no tiene permisos."
            } else {
                "No se pudo consultar Gemini."
            };
            Json(SupportChatResponse {
                reply: ai::support_chat_fallback(&question, &messages),
                source: "fallback".to_string(),
                message: format!("{clean} Respondiendo con la guía local."),
            })
            .into_response()
        }
    }
}

async fn get_ai_usage(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::get_ai_daily_usage(&conn) {
        Ok(usage) => Json(usage).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Settings ---
async fn get_settings(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::get_settings_public(&conn) {
        Ok(s) => Json(s).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

async fn put_settings(
    State(state): State<AppState>,
    Json(req): Json<UpdateAppSettingsRequest>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::update_settings(&conn, req) {
        Ok(s) => Json(s).into_response(),
        Err(e) => internal_err(e).into_response(),
    }
}

// --- Export / Import ---
async fn export_json(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::build_export_bundle(&conn) {
        Ok(bundle) => {
            let body = serde_json::to_string_pretty(&bundle).unwrap_or_default();
            (
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json; charset=utf-8"),
                    ),
                    (
                        header::CONTENT_DISPOSITION,
                        HeaderValue::from_static(
                            "attachment; filename=\"orbit-creative-export.json\"",
                        ),
                    ),
                ],
                body,
            )
                .into_response()
        }
        Err(e) => internal_err(e).into_response(),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

async fn export_csv(State(state): State<AppState>) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match db::list_snapshots(&conn) {
        Ok(snaps) => {
            let mut out = String::from(
                "id,label,window,views,likes,comments,ctr,avg_view_duration_sec,subscribers_gained,recorded_at\n",
            );
            for s in snaps {
                out.push_str(&format!(
                    "{},{},{},{},{},{},{:.2},{},{},{}\n",
                    csv_escape(&s.id),
                    csv_escape(&s.label),
                    s.window.as_str(),
                    s.views,
                    s.likes,
                    s.comments,
                    s.ctr,
                    s.avg_view_duration_sec,
                    s.subscribers_gained,
                    csv_escape(&s.recorded_at)
                ));
            }
            (
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/csv; charset=utf-8"),
                    ),
                    (
                        header::CONTENT_DISPOSITION,
                        HeaderValue::from_static(
                            "attachment; filename=\"orbit-creative-snapshots.csv\"",
                        ),
                    ),
                ],
                out,
            )
                .into_response()
        }
        Err(e) => internal_err(e).into_response(),
    }
}

async fn import_json(
    State(state): State<AppState>,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let conn = match lock_db(&state) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let mut imported_ideas = 0usize;
    let mut imported_snapshots = 0usize;

    if let Some(arr) = payload.get("ideas").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(req) = serde_json::from_value::<CreateIdeaRequest>(item.clone()) {
                if !req.title.trim().is_empty() && db::create_idea(&conn, req).is_ok() {
                    imported_ideas += 1;
                }
            }
        }
    }

    if let Some(arr) = payload.get("snapshots").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(req) = serde_json::from_value::<CreateSnapshotRequest>(item.clone()) {
                if !req.label.trim().is_empty() && db::create_snapshot(&conn, req).is_ok() {
                    imported_snapshots += 1;
                }
            }
        }
    } else if let Ok(req) = serde_json::from_value::<CreateSnapshotRequest>(payload) {
        if !req.label.trim().is_empty() && db::create_snapshot(&conn, req).is_ok() {
            imported_snapshots += 1;
        }
    }

    Json(ImportResponse {
        imported_ideas,
        imported_snapshots,
        message: format!("Importados {imported_snapshots} snapshots y {imported_ideas} ideas."),
    })
    .into_response()
}
