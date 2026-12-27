use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../dist");

pub struct ApiError(pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(json!({ "error": self.0 }))).into_response()
    }
}

impl From<String> for ApiError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ApiError {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({"ok": true})) }))
        .route("/api/config", get(get_config).patch(patch_config))
        .route("/api/defaults", get(get_defaults))
        .route("/api/status", get(get_status))
        .route("/api/usage", get(get_usage))
        .route("/api/models", get(get_models))
        .route("/api/agents", get(get_agents))
        .route("/api/sessions", get(list_sessions))
        .route("/api/sessions/new", post(new_session))
        .route("/api/sessions/load", post(load_session))
        .route("/api/sessions/search", get(search_sessions))
        .route("/api/agent-view", get(agent_view))
        .route("/api/sessions/{id}", get(get_session))
        .route("/api/sessions/{id}/prompt", post(prompt_session))
        .route("/api/sessions/{id}/cancel", post(cancel_session))
        .route("/api/sessions/{id}/queue/remove", post(remove_queued))
        .route("/api/sessions/{id}/config", post(set_config))
        .route("/api/sessions/{id}/fork", post(fork_session))
        .route("/api/sessions/{id}/close", post(close_session))
        .route("/api/sessions/{id}/delete", post(delete_session))
        .route("/api/agy/update", post(update_agy))
        .route("/api/agy/settings", get(get_agy_settings).patch(patch_agy_settings))
        .route("/api/voice/start", post(voice_start))
        .route("/api/voice/stop", post(voice_stop))
        .route("/api/voice/cancel", post(voice_cancel))
        .route("/api/voice/devices", get(voice_devices))
        .route("/api/host/context", post(host_context))
        .route("/api/workspace/context", get(workspace_context))
        .route("/api/app/update/check", post(app_update_check))
        .route("/api/app/update/install", post(app_update_install))
        .route("/api/notify", post(notify))
        .route("/api/permissions/{id}", post(resolve_permission))
        .route("/api/cli", post(run_cli))
        .route("/api/fs/list", get(fs_list))
        .route("/api/fs/read", get(fs_read))
        .route("/api/fs/raw", get(fs_raw))
        .route("/api/files", get(project_files))
        .route("/api/mcp", get(mcp_list))
        .route("/api/git/status", get(git_status))
        .route("/api/git/diff", post(git_diff))
        .route("/api/git/stage", post(git_stage))
        .route("/api/git/unstage", post(git_unstage))
        .route("/api/git/discard", post(git_discard))
        .route("/api/git/commit", post(git_commit))
        .route("/api/worktrees", post(worktree_create))
        .route("/api/terminal/run", post(terminal_run))
        .route("/api/terminal/cancel", post(terminal_cancel))
        .route("/api/fs/write", post(fs_write))
        .route("/api/skills", get(project_skills))
        .route("/api/open", post(open_path))
        .route("/api/open-url", post(open_url))
        .route("/api/login/open", post(open_login))
        .route("/api/logout", post(logout))
        .route("/api/accounts", get(get_accounts))
        .route("/api/accounts/switch", post(switch_account))
        .route("/api/accounts/save", post(save_account))
        .route("/api/accounts/delete", post(delete_account))
        .route("/api/accounts/refresh", post(refresh_accounts))
        .route("/api/accounts/logout", post(logout_account))
        .route("/ws", get(ws_handler))
        .route("/ws/terminal", get(terminal_ws_handler))
        .fallback(static_handler)
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .with_state(state)
}

fn query_token_allowed(path: &str) -> bool {
    // Query-string tokens are only accepted for WebSocket and raw file/image endpoints
    // (iframes/images/WebSockets cannot send Authorization headers).
    path == "/ws" || path.starts_with("/ws/") || path == "/api/fs/raw"
}

fn token_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

fn auth_allowed(path: &str, header: Option<&str>, query: Option<&str>, expected: &str) -> bool {
    let header_ok = header.map(|t| token_eq(t, expected)).unwrap_or(false);
    let query_ok = query_token_allowed(path)
        && query.map(|t| token_eq(t, expected)).unwrap_or(false);
    header_ok || query_ok
}

#[cfg(test)]
mod tests {
    use super::{auth_allowed, query_token_allowed, token_eq};

    #[test]
    fn token_comparison_is_exact() {
        assert!(token_eq("secret", "secret"));
        assert!(!token_eq("secret", "secreT"));
        assert!(!token_eq("secret", "secret1"));
        assert!(!token_eq("", "secret"));
    }

    #[test]
    fn query_tokens_only_allowed_for_ws_and_raw() {
        assert!(query_token_allowed("/ws"));
        assert!(query_token_allowed("/ws/terminal"));
        assert!(query_token_allowed("/api/fs/raw"));
        assert!(!query_token_allowed("/api/config"));
        assert!(!query_token_allowed("/api/fs/write"));
    }

    #[test]
    fn header_and_query_auth_rules() {
        assert!(auth_allowed("/api/config", Some("tok"), None, "tok"));
        assert!(!auth_allowed("/api/config", None, Some("tok"), "tok"));
        assert!(auth_allowed("/ws", None, Some("tok"), "tok"));
        assert!(auth_allowed("/api/fs/raw", None, Some("tok"), "tok"));
        assert!(!auth_allowed("/api/config", Some("bad"), None, "tok"));
        assert!(auth_allowed("/ws", Some("tok"), Some("bad"), "tok"));
        assert!(!auth_allowed("/ws", Some("bad"), Some("bad"), "tok"));
    }
}

async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    if !path.starts_with("/api") && path != "/ws" {
        return next.run(req).await;
    }
    if let Some(origin) = req.headers().get("origin").and_then(|v| v.to_str().ok()) {
        let host = req
            .headers()
            .get("host")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let ok = origin == format!("http://{host}") || origin == format!("https://{host}");
        if !ok {
            return (StatusCode::FORBIDDEN, Json(json!({"error": "forbidden origin"}))).into_response();
        }
    }
    let header_tok = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    let query_tok = if query_token_allowed(&path) {
        req.uri().query().and_then(|q| {
            q.split('&')
                .find_map(|p| p.strip_prefix("token="))
        })
    } else {
        None
    };
    if !auth_allowed(&path, header_tok, query_tok, &state.api_token) {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "unauthorized"}))).into_response();
    }
    next.run(req).await
}

async fn get_config(State(state): State<Arc<AppState>>) -> ApiResult {
    let cfg = state.config.lock().await.clone();
    Ok(Json(json!(cfg)))
}

async fn patch_config(State(state): State<Arc<AppState>>, Json(patch): Json<Value>) -> ApiResult {
    let cfg = state.update_config(patch).await?;
    Ok(Json(json!(cfg)))
}

async fn get_defaults() -> ApiResult {
    Ok(Json(AppState::defaults()))
}

async fn get_status(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(state.status().await))
}

async fn get_usage(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.cli(None, vec!["usage".into()]).await?;
    Ok(Json(out))
}

async fn get_models(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").cloned();
    let out = state.cli(cwd, vec!["models".into()]).await?;
    let code = out.get("code").and_then(Value::as_i64).unwrap_or(-1);
    let stdout = out.get("stdout").and_then(Value::as_str).unwrap_or("");
    let stderr = out.get("stderr").and_then(Value::as_str).unwrap_or("");
    let mut models = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Fetching") || line.starts_with("Error") {
            continue;
        }
        if let Some((id, name)) = line.split_once('\t') {
            models.push(json!({"modelId": id.trim(), "name": name.trim()}));
        }
    }
    let error = if code != 0 {
        Some(if !stderr.trim().is_empty() { stderr.trim() } else { stdout.trim() }.to_string())
    } else {
        None
    };
    Ok(Json(json!({"models": models, "error": error, "code": code})))
}

async fn get_agents(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let out = state.cli(q.get("cwd").cloned(), vec!["agents".into()]).await?;
    Ok(Json(out))
}

async fn list_sessions(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q
        .get("cwd")
        .cloned()
        .unwrap_or_else(|| state.home.clone());
    let sessions = state.list_sessions(&cwd).await?;
    Ok(Json(json!({"sessions": sessions})))
}

async fn host_context(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    state.update_host_context(body).await;
    Ok(Json(json!({"ok": true})))
}

async fn workspace_context(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").map(String::as_str).unwrap_or("");
    Ok(Json(state.workspace_context(cwd).await))
}

async fn search_sessions(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let query = q.get("q").map(String::as_str).unwrap_or("");
    let sessions = state.search_sessions(query).await?;
    Ok(Json(json!({ "sessions": sessions })))
}

async fn new_session(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let cwd = body
        .get("cwd")
        .and_then(Value::as_str)
        .ok_or("cwd is required")?
        .to_string();
    let snap = state.create_session(&cwd, &body).await?;
    Ok(Json(json!(snap)))
}

async fn load_session(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let cwd = body
        .get("cwd")
        .and_then(Value::as_str)
        .ok_or("cwd is required")?
        .to_string();
    let sid = body
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("sessionId is required")?
        .to_string();
    let snap = state.load_session(&cwd, &sid).await?;
    Ok(Json(json!(snap)))
}

async fn get_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let snap = state.get_snapshot(&id).await.ok_or("session not loaded")?;
    Ok(Json(json!(snap)))
}

async fn prompt_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let blocks = body
        .get("blocks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    state.prompt(&id, blocks).await?;
    Ok(Json(json!({"ok": true})))
}

async fn remove_queued(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let item_id = body.get("id").and_then(Value::as_str).ok_or("id is required")?;
    let out = state.remove_queued(&id, item_id).await?;
    Ok(Json(out))
}

async fn cancel_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    state.cancel(&id).await?;
    Ok(Json(json!({"ok": true})))
}

async fn set_config(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("");
    let value = body
        .get("value")
        .and_then(Value::as_str)
        .ok_or("value is required")?;
    let out = match kind {
        "model" => state.set_model(&id, value).await?,
        "mode" => state.set_mode(&id, value).await?,
        "thought" | "thought_level" => state.set_thought_level(&id, value).await?,
        _ => return Err(ApiError("unknown config kind".into())),
    };
    Ok(Json(out))
}

async fn fork_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let snap = state.fork_session(&id).await?;
    Ok(Json(json!(snap)))
}

async fn close_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    state.close_session(&id).await?;
    Ok(Json(json!({"ok": true})))
}

async fn delete_session(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let cwd = body
        .get("cwd")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let out = state.delete_session(&cwd, &id).await?;
    Ok(Json(out))
}

async fn update_agy(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.agy_update().await?;
    Ok(Json(out))
}

async fn agent_view(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(state.agent_view().await))
}

async fn get_agy_settings(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(state.agy_permissions_get().await?))
}

async fn patch_agy_settings(
    State(state): State<Arc<AppState>>,
    Json(patch): Json<Value>,
) -> ApiResult {
    Ok(Json(state.agy_permissions_patch(&patch).await?))
}

async fn voice_start(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.voice_start().await?;
    Ok(Json(out))
}

async fn voice_stop(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.voice_stop().await?;
    Ok(Json(out))
}

async fn voice_cancel(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.voice_cancel().await?;
    Ok(Json(out))
}

async fn voice_devices(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(state.voice_devices().await))
}

async fn app_update_check() -> ApiResult {
    let out = crate::update::check_update().await?;
    Ok(Json(out))
}

async fn app_update_install(Json(body): Json<Value>) -> ApiResult {
    let url = body
        .get("assetUrl")
        .and_then(Value::as_str)
        .ok_or("assetUrl is required")?;
    let checksums_url = body
        .get("checksumsUrl")
        .and_then(Value::as_str)
        .ok_or("checksumsUrl is required")?;
    let out = crate::update::install_update(url, checksums_url).await?;
    Ok(Json(out))
}

async fn notify(Json(body): Json<Value>) -> ApiResult {
    let title = body.get("title").and_then(Value::as_str).unwrap_or("agy desktop");
    let message = body.get("body").and_then(Value::as_str).unwrap_or("");
    crate::wsl::notify(title, message)?;
    Ok(Json(json!({"ok": true})))
}

async fn resolve_permission(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let option_id = body
        .get("optionId")
        .and_then(Value::as_str)
        .map(str::to_string);
    state.resolve_permission(&id, option_id).await?;
    Ok(Json(json!({"ok": true})))
}

async fn run_cli(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let args: Vec<String> = body
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let cwd = body
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::to_string);
    let out = state.cli(cwd, args).await?;
    Ok(Json(out))
}

async fn fs_list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let path = q.get("path").map(String::as_str).unwrap_or("");
    let out = state.list_dir(path).await?;
    Ok(Json(out))
}

async fn fs_read(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let path = q.get("path").ok_or("path is required")?;
    let out = state.read_host_file(path, 12 * 1024 * 1024).await?;
    Ok(Json(out))
}

async fn fs_raw(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, ApiError> {
    let path = q.get("path").ok_or("path is required")?;
    let (bytes, mime) = state.read_host_bytes(path, 24 * 1024 * 1024).await?;
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "private, max-age=60")
        .body(axum::body::Body::from(bytes))
        .map_err(|e| ApiError(e.to_string()))?;
    Ok(resp)
}

async fn project_files(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").map(String::as_str).unwrap_or("");
    let query = q.get("q").map(String::as_str).unwrap_or("");
    let files = state.project_files(cwd, query).await?;
    Ok(Json(json!({"files": files})))
}

async fn project_skills(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").map(String::as_str).unwrap_or("");
    let skills = state.list_skills(cwd).await?;
    Ok(Json(json!({"skills": skills})))
}


async fn git_stage(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let paths = paths_from_body(&body);
    Ok(Json(state.git_stage(cwd, paths).await?))
}

async fn git_unstage(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let paths = paths_from_body(&body);
    Ok(Json(state.git_unstage(cwd, paths).await?))
}

async fn git_discard(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let paths = paths_from_body(&body);
    let untracked = body.get("untracked").and_then(Value::as_bool).unwrap_or(false);
    Ok(Json(state.git_discard(cwd, paths, untracked).await?))
}

async fn git_commit(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let message = body.get("message").and_then(Value::as_str).unwrap_or("");
    Ok(Json(state.git_commit(cwd, message).await?))
}

fn paths_from_body(body: &Value) -> Vec<String> {
    body.get("paths")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

async fn worktree_create(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let branch = body.get("branch").and_then(Value::as_str);
    let name = body.get("name").and_then(Value::as_str);
    Ok(Json(state.worktree_create(cwd, branch, name).await?))
}

async fn terminal_run(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let command = body.get("command").and_then(Value::as_str).unwrap_or("");
    let id = body.get("id").and_then(Value::as_str).map(str::to_string);
    let timeout_secs = body.get("timeoutSecs").and_then(Value::as_u64);
    Ok(Json(state.terminal_run(id, cwd, command, timeout_secs).await?))
}

async fn terminal_cancel(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let id = body.get("id").and_then(Value::as_str).unwrap_or("");
    Ok(Json(state.terminal_cancel(id).await?))
}

async fn fs_write(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let path = body.get("path").and_then(Value::as_str).ok_or("path is required")?;
    let content = body.get("content").and_then(Value::as_str).unwrap_or("");
    Ok(Json(state.write_host_file(path, content).await?))
}

async fn mcp_list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").map(String::as_str).unwrap_or("");
    Ok(Json(state.mcp_list(cwd).await))
}

async fn git_status(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let cwd = q.get("cwd").map(String::as_str).unwrap_or("");
    let out = state.git_status(cwd).await?;
    Ok(Json(out))
}

async fn git_diff(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let cwd = body.get("cwd").and_then(Value::as_str).unwrap_or("");
    let path = body.get("path").and_then(Value::as_str).ok_or("path is required")?;
    let staged = body.get("staged").and_then(Value::as_bool).unwrap_or(false);
    let out = state.git_diff(cwd, path, staged).await?;
    Ok(Json(out))
}

async fn open_path(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let path = body
        .get("path")
        .and_then(Value::as_str)
        .ok_or("path is required")?;
    state.open_path(path).await?;
    Ok(Json(json!({"ok": true})))
}

async fn open_url(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let url = body
        .get("url")
        .and_then(Value::as_str)
        .ok_or("url is required")?;
    state.open_url(url).await?;
    Ok(Json(json!({"ok": true})))
}

async fn open_login(State(state): State<Arc<AppState>>) -> ApiResult {
    state.open_login().await?;
    Ok(Json(json!({"ok": true})))
}

async fn get_accounts(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(state.accounts_overview().await))
}

async fn switch_account(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .ok_or("name is required")?;
    let out = state.accounts_switch(name).await?;
    Ok(Json(out))
}

async fn save_account(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let out = state.accounts_save(name).await?;
    Ok(Json(out))
}

async fn delete_account(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .ok_or("name is required")?;
    let out = state.accounts_delete(name).await?;
    Ok(Json(out))
}

async fn refresh_accounts(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.accounts_refresh().await?;
    Ok(Json(out))
}

async fn logout_account(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.accounts_logout().await?;
    Ok(Json(out))
}

async fn logout(State(state): State<Arc<AppState>>) -> ApiResult {
    let out = state.logout().await?;
    Ok(Json(out))
}

async fn terminal_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let cwd = q.get("cwd").cloned().unwrap_or_default();
    let cols = q
        .get("cols")
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(120)
        .clamp(20, 400);
    let rows = q
        .get("rows")
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(30)
        .clamp(2, 200);
    ws.on_upgrade(move |socket| crate::terminal::run_terminal_pty_ws(state, socket, cwd, cols, rows))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.events.subscribe();
    let hello = json!({"type": "hello"});
    if sender
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            ev = rx.recv() => {
                match ev {
                    Ok(v) => {
                        if sender.send(Message::Text(v.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        let _ = sender.send(Message::Text(json!({"type":"lagged","skipped":n}).to_string().into())).await;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
}

async fn static_handler(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    let path = if raw_path.is_empty() { "index.html" } else { raw_path };

    if let Ok(dir) = std::env::var("AGY_DESKTOP_DIST_DIR") {
        let base = PathBuf::from(dir);
        let candidate = base.join(path);
        if candidate.is_file() {
            if let Ok(bytes) = std::fs::read(&candidate) {
                return file_response(mime_for(path), bytes);
            }
        }
        let index = base.join("index.html");
        if let Ok(bytes) = std::fs::read(index) {
            return file_response("text/html; charset=utf-8", bytes);
        }
    }

    if let Some(file) = DIST.get_file(path) {
        return file_response(mime_for(path), file.contents().to_vec());
    }
    if let Some(index) = DIST.get_file("index.html") {
        return file_response("text/html; charset=utf-8", index.contents().to_vec());
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn file_response(content_type: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-cache")
        .body(axum::body::Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "map" => "application/json",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
