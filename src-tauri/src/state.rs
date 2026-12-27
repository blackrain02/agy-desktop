use crate::acp::{AcpClient, Incoming};
use crate::config::{self, Config};
use crate::session::SessionSnapshot;
use crate::voice;
use crate::wsl;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, Mutex};
use uuid::Uuid;

pub struct Workspace {
    pub cwd: String,
    pub client: Arc<AcpClient>,
    pub agent: Option<String>,
    pub skip_perms: bool,
    pub sandbox: bool,
    pub extra_dirs: Vec<String>,
    pub include_defaults: bool,
    pub ide_port: u16,
}

#[derive(Clone)]
pub struct QueuedPrompt {
    pub id: String,
    pub blocks: Vec<Value>,
    pub text: String,
}

pub struct SessionHandle {
    pub cwd: String,
    pub client: Arc<AcpClient>,
    pub snapshot: Mutex<SessionSnapshot>,
    pub prompting: Mutex<bool>,
    pub queued: Mutex<VecDeque<QueuedPrompt>>,
}

fn text_from_blocks(blocks: &[Value]) -> String {
    blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn queued_items_json(q: &VecDeque<QueuedPrompt>) -> Vec<Value> {
    q.iter()
        .map(|item| json!({"id": item.id, "text": item.text}))
        .collect()
}

fn first_user_text(snap: &SessionSnapshot) -> String {
    for m in &snap.messages {
        if m.get("role").and_then(Value::as_str) == Some("user") {
            if let Some(t) = m.get("text").and_then(Value::as_str) {
                let clean = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if !clean.is_empty() {
                    return clean.chars().take(80).collect();
                }
            }
        }
    }
    String::new()
}

fn resolve_project_write_path(distro: &str, root: &str, target: &str) -> Result<String, String> {
    let script = r#"root="$1"; target="$2"
root_real=$(realpath "$root" 2>/dev/null) || { printf 'BAD_ROOT'; exit 0; }
parent=$(dirname "$target")
[ -d "$parent" ] || { printf 'NO_PARENT'; exit 0; }
parent_real=$(realpath "$parent" 2>/dev/null) || { printf 'BAD_PARENT'; exit 0; }
base=$(basename "$target")
candidate="$parent_real/$base"
if [ -e "$candidate" ] || [ -L "$candidate" ]; then
  resolved=$(realpath "$candidate" 2>/dev/null) || { printf 'BAD_TARGET'; exit 0; }
else
  resolved="$parent_real/$base"
fi
if [ "$root_real" = "/" ]; then prefix="/"; else prefix="$root_real/"; fi
case "$resolved" in
  "$prefix"*) printf '%s' "$resolved" ;;
  *) printf 'OUTSIDE' ;;
esac
"#;
    let args = vec![root.to_string(), target.to_string()];
    let out = wsl::run_bash_script(distro, script, &args)?;
    match out.stdout.trim() {
        "BAD_ROOT" => Err("Project root does not exist".into()),
        "NO_PARENT" => Err("parent folder does not exist".into()),
        "BAD_PARENT" => Err("Cannot resolve parent folder".into()),
        "BAD_TARGET" => Err("Cannot resolve target file".into()),
        "OUTSIDE" => Err("writing outside the active project is not allowed".into()),
        other if other.starts_with('/') => Ok(other.to_string()),
        other => Err(format!("cannot resolve write target: {other}")),
    }
}

fn normalize_linux_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

pub struct PendingPermission {
    pub session_id: String,
    pub rpc_id: Value,
    pub client: Arc<AcpClient>,
}

pub struct AppState {
    pub config_path: PathBuf,
    pub config: Mutex<Config>,
    pub distro: String,
    pub home: String,
    pub agy_path: Mutex<Option<String>>,
    pub agy_switch_path: Mutex<Option<String>>,
    pub workspaces: Mutex<HashMap<String, Arc<Workspace>>>,
    pub workspace_spawn_lock: Mutex<()>,
    pub sessions: Mutex<HashMap<String, Arc<SessionHandle>>>,
    pub orphan_updates: Mutex<HashMap<String, Vec<Value>>>,
    pub pending_permissions: Mutex<HashMap<String, PendingPermission>>,
    pub events: broadcast::Sender<Value>,
    pub status_cache: Mutex<Option<(Instant, Value)>>,
    pub voice_engine: Mutex<Option<Arc<voice::VoiceEngine>>>,
    pub voice_recorder: Mutex<Option<voice::Recorder>>,
    pub voice_live_stop: Mutex<Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>>,
    pub api_token: String,
    pub accounts_lock: Mutex<()>,
    pub terminal_cancels: Mutex<HashMap<String, (u32, Arc<AtomicBool>, String)>>,
    pub close_to_tray: Arc<AtomicBool>,
    pub host_mcp_port: Mutex<Option<u16>>,
    pub ide_mcp_relay: Mutex<Option<tokio::process::Child>>,
    pub host_context: Mutex<Value>,
    pub host_context_file_host: PathBuf,
    pub host_context_file_wsl: String,
    pub workspace_snapshot: Mutex<Value>,
    pub mcp_status_cache: Mutex<Option<(Instant, HashMap<String, String>)>>,
    pub agy_settings_lock: Mutex<()>,
}

impl AppState {
    pub fn new() -> Arc<Self> {
        let (mut cfg, path) = config::load_or_init();
        let distro = if cfg.wsl_distro.trim().is_empty() || cfg.wsl_distro == "auto" {
            wsl::detect_distro()
        } else {
            cfg.wsl_distro.clone()
        };
        let home = wsl::wsl_home(&distro);
        if cfg.projects.is_empty() {
            cfg.projects.push(home.clone());
            if cfg.active_project.is_none() {
                cfg.active_project = Some(home.clone());
            }
        }
        let close_to_tray_initial = cfg.close_to_tray;
        let (host_context_file_host, host_context_file_wsl) = crate::host_mcp::context_paths();
        let _ = std::fs::write(&host_context_file_host, "{}");
        let (tx, _) = broadcast::channel(4096);
        Arc::new(Self {
            config_path: path,
            config: Mutex::new(cfg),
            distro,
            home,
            agy_path: Mutex::new(None),
            agy_switch_path: Mutex::new(None),
            workspaces: Mutex::new(HashMap::new()),
            workspace_spawn_lock: Mutex::new(()),
            sessions: Mutex::new(HashMap::new()),
            orphan_updates: Mutex::new(HashMap::new()),
            pending_permissions: Mutex::new(HashMap::new()),
            events: tx,
            status_cache: Mutex::new(None),
            voice_engine: Mutex::new(None),
            voice_recorder: Mutex::new(None),
            voice_live_stop: Mutex::new(None),
            accounts_lock: Mutex::new(()),
            terminal_cancels: Mutex::new(HashMap::new()),
            close_to_tray: Arc::new(AtomicBool::new(close_to_tray_initial)),
            host_mcp_port: Mutex::new(None),
            ide_mcp_relay: Mutex::new(None),
            host_context: Mutex::new(json!({})),
            host_context_file_host,
            host_context_file_wsl,
            workspace_snapshot: Mutex::new(json!({})),
            mcp_status_cache: Mutex::new(None),
            agy_settings_lock: Mutex::new(()),
            api_token: std::env::var("AGY_DESKTOP_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
        })
    }

    pub fn emit(&self, event: Value) {
        let _ = self.events.send(event);
    }

    pub async fn resolve_agy(&self) -> Result<String, String> {
        let cfg = self.config.lock().await.clone();
        {
            let cache = self.agy_path.lock().await;
            if let Some(p) = cache.as_ref() {
                if cfg.agy_bin.trim().is_empty() || p == &cfg.agy_bin {
                    return Ok(p.clone());
                }
            }
        }
        let resolved = wsl::resolve_agy(&self.distro, &cfg.agy_bin)?;
        *self.agy_path.lock().await = Some(resolved.clone());
        Ok(resolved)
    }

    pub async fn ensure_workspace(self: &Arc<Self>, cwd: &str) -> Result<Arc<Workspace>, String> {
        let _spawn_guard = self.workspace_spawn_lock.lock().await;
        let cfg = self.config.lock().await.clone();
        let agent = cfg.agent.clone().filter(|s| !s.is_empty());
        let skip = cfg.dangerously_skip_permissions;
        let (sandbox, extra_dirs, include_defaults, ide_mcp_enabled) =
            cfg.effective_project_options(cwd);
        let ide_port = if ide_mcp_enabled {
            match self.ensure_host_mcp_port().await {
                Ok(port) => port,
                Err(e) => {
                    if std::env::var("AGY_DESKTOP_DEBUG").is_ok() {
                        eprintln!("[host-mcp] unavailable: {e}");
                    }
                    0
                }
            }
        } else {
            0
        };
        let mut stale: Option<Arc<Workspace>> = None;
        {
            let maps = self.workspaces.lock().await;
            if let Some(ws) = maps.get(cwd) {
                if ws.agent == agent
                    && ws.skip_perms == skip
                    && ws.sandbox == sandbox
                    && ws.extra_dirs == extra_dirs
                    && ws.include_defaults == include_defaults
                    && ws.ide_port == ide_port
                {
                    return Ok(ws.clone());
                }
                stale = Some(ws.clone());
            }
        }
        if let Some(old) = stale {
            self.workspaces.lock().await.remove(cwd);
            tokio::spawn(async move { old.client.kill().await });
        }

        let agy = self.resolve_agy().await?;
        // Isolate sessions in separate worker processes so concurrent sessions can run and switch
        // without cancelling or blocking each other.
        let mut extra: Vec<String> = vec!["--process-per-session".to_string()];
        if skip {
            extra.push("--dangerously-skip-permissions".into());
        }
        if sandbox {
            extra.push("--sandbox".into());
        }
        for dir in &extra_dirs {
            extra.push("--add-dir".into());
            extra.push(dir.clone());
        }
        if !include_defaults {
            extra.push("--include-default-customizations=false".into());
        }
        if ide_port > 0 {
            extra.push("--ide-mcp-port".into());
            extra.push(ide_port.to_string());
        }
        if let Some(a) = &agent {
            extra.push("--agent".into());
            extra.push(a.clone());
        }
        let child = wsl::spawn_acp(&self.distro, cwd, &agy, &extra)?;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let client = AcpClient::new(child, tx)?;
        let state = self.clone();
        let client_for_task = client.clone();
        let client_for_err = client.clone();
        let cwd_task = cwd.to_string();
        self.emit(json!({"type": "agy/status", "cwd": cwd, "status": "connecting"}));
        tokio::spawn(async move {
            while let Some(inc) = rx.recv().await {
                if let Incoming::Notification { method, params } = &inc {
                    if method == "session/update" {
                        let sid = params
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let update = params.get("update").cloned().unwrap_or(Value::Null);
                        handle_session_update(&state, &sid, update).await;
                    }
                } else if let Incoming::Request { id, method, params } = inc {
                    if method == "session/request_permission" {
                        handle_permission_request(&state, &client_for_task, id, params).await;
                    } else {
                        client_for_task
                            .respond_error(id, -32601, "method not supported by client")
                            .await;
                    }
                }
            }
            {
                let mut maps = state.workspaces.lock().await;
                if let Some(ws) = maps.get(&cwd_task) {
                    if Arc::ptr_eq(&ws.client, &client_for_task) {
                        maps.remove(&cwd_task);
                    }
                }
            }
            // Evict sessions bound to the dead ACP client so reopening them reloads from disk.
            let dead: Vec<(String, Arc<SessionHandle>)> = {
                let mut sessions = state.sessions.lock().await;
                let ids: Vec<String> = sessions
                    .iter()
                    .filter(|(_, h)| Arc::ptr_eq(&h.client, &client_for_task))
                    .map(|(id, _)| id.clone())
                    .collect();
                let mut out = Vec::new();
                for id in ids {
                    if let Some(h) = sessions.remove(&id) {
                        out.push((id, h));
                    }
                }
                out
            };
            for (sid, handle) in dead {
                let was_running = {
                    let mut snap = handle.snapshot.lock().await;
                    let was = snap.running;
                    snap.running = false;
                    if was {
                        snap.error = Some("agy connection closed".into());
                    }
                    was
                };
                state
                    .pending_permissions
                    .lock()
                    .await
                    .retain(|_, p| p.session_id != sid);
                if was_running {
                    state.emit(json!({
                        "type": "session/prompt_done",
                        "sessionId": sid,
                        "error": "agy connection closed",
                    }));
                }
            }
            state.emit(json!({
                "type": "agy/status",
                "cwd": cwd_task,
                "status": "offline",
                "error": "agy connection closed"
            }));
        });

        let init = client
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": {"readTextFile": false, "writeTextFile": false},
                        "terminal": false
                    },
                    "clientInfo": {"name": "agy-desktop", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
            .await
            .map_err(|e| {
                let client = client_for_err.clone();
                tokio::spawn(async move { client.kill().await });
                format!("initialize failed: {e}")
            })?;

        let ws = Arc::new(Workspace {
            cwd: cwd.to_string(),
            client,
            agent,
            skip_perms: skip,
            sandbox,
            extra_dirs,
            include_defaults,
            ide_port,
        });
        self.workspaces.lock().await.insert(cwd.to_string(), ws.clone());
        self.emit(json!({"type": "agy/status", "cwd": cwd, "status": "ready"}));
        if std::env::var("AGY_DESKTOP_DEBUG").is_ok() {
            eprintln!(
                "[agy] workspace ready cwd={cwd} agent={:?} init={}",
                ws.agent,
                init.get("agentInfo").cloned().unwrap_or(Value::Null)
            );
        }
        Ok(ws)
    }

    pub async fn list_sessions(self: &Arc<Self>, cwd: &str) -> Result<Value, String> {
        let ws = self.ensure_workspace(cwd).await?;
        let res = ws
            .client
            .request("session/list", json!({"cwd": cwd}))
            .await?;
        let mut sessions = res
            .get("sessions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // agy's session/list can be stale while a freshly created session is still running.
        // Merge loaded in-memory sessions for this project so the sidebar shows them immediately.
        let handles: Vec<Arc<SessionHandle>> = self.sessions.lock().await.values().cloned().collect();
        for handle in handles {
            let snap = handle.snapshot.lock().await.clone();
            if snap.cwd.trim_end_matches('/') != cwd.trim_end_matches('/') {
                continue;
            }
            let sid = snap.session_id.clone();
            let title = if !snap.title.trim().is_empty() {
                snap.title.trim().to_string()
            } else {
                first_user_text(&snap)
            };
            if let Some(item) = sessions
                .iter_mut()
                .find(|s| s.get("sessionId").and_then(Value::as_str) == Some(sid.as_str()))
            {
                let existing_title = item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if existing_title.is_empty() && !title.is_empty() {
                    item["title"] = json!(title);
                }
            } else {
                sessions.insert(
                    0,
                    json!({
                        "sessionId": sid,
                        "cwd": snap.cwd,
                        "title": title,
                        "updatedAt": snap.updated_at,
                    }),
                );
            }
        }
        Ok(json!(sessions))
    }

    pub async fn search_sessions(self: &Arc<Self>, query: &str) -> Result<Value, String> {
        let cfg = self.config.lock().await.clone();
        let ws_cwd = cfg.active_project.unwrap_or_else(|| self.home.clone());
        let ws = self.ensure_workspace(&ws_cwd).await?;
        // Passing an empty params object returns sessions across all projects, each with its cwd.
        let res = ws.client.request("session/list", json!({})).await?;
        let mut sessions = res
            .get("sessions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let handles: Vec<Arc<SessionHandle>> = self.sessions.lock().await.values().cloned().collect();
        for handle in handles {
            let snap = handle.snapshot.lock().await.clone();
            if sessions
                .iter()
                .any(|s| s.get("sessionId").and_then(Value::as_str) == Some(snap.session_id.as_str()))
            {
                continue;
            }
            let title = if !snap.title.trim().is_empty() {
                snap.title.trim().to_string()
            } else {
                first_user_text(&snap)
            };
            sessions.insert(
                0,
                json!({
                    "sessionId": snap.session_id,
                    "cwd": snap.cwd,
                    "title": title,
                    "updatedAt": snap.updated_at,
                }),
            );
        }
        let q = query.trim().to_lowercase();
        let filtered: Vec<Value> = sessions
            .into_iter()
            .filter(|s| {
                if q.is_empty() {
                    return true;
                }
                let title = s.get("title").and_then(Value::as_str).unwrap_or("").to_lowercase();
                let cwd = s.get("cwd").and_then(Value::as_str).unwrap_or("").to_lowercase();
                title.contains(&q) || cwd.contains(&q)
            })
            .take(100)
            .collect();
        Ok(json!(filtered))
    }

    pub async fn create_session(self: &Arc<Self>, cwd: &str, overrides: &Value) -> Result<SessionSnapshot, String> {
        let ws = self.ensure_workspace(cwd).await?;
        let cfg = self.config.lock().await.clone();
        let mcp_servers = self.acp_mcp_servers(cwd);
        let mut params = json!({"cwd": cwd, "mcpServers": mcp_servers});
        if cfg.persian_rules_enabled && !cfg.persian_rules.trim().is_empty() {
            params["_meta"] = json!({
                "antigravity": {"systemPrompt": {"append": cfg.persian_rules}}
            });
        }
        let res = ws.client.request("session/new", params).await?;
        let sid = res
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("session/new returned no sessionId")?
            .to_string();
        let mut snap = SessionSnapshot::new(sid.clone(), cwd.to_string(), ws.agent.clone());
        snap.apply_result(&res);
        let handle = Arc::new(SessionHandle {
            cwd: cwd.to_string(),
            client: ws.client.clone(),
            snapshot: Mutex::new(snap),
            prompting: Mutex::new(false),
            queued: Mutex::new(VecDeque::new()),
        });
        self.sessions.lock().await.insert(sid.clone(), handle.clone());
        {
            let orphans = self.orphan_updates.lock().await.remove(&sid).unwrap_or_default();
            if !orphans.is_empty() {
                let mut snap = handle.snapshot.lock().await;
                for u in orphans {
                    snap.apply_update(&u);
                }
            }
        }

        let desired_model = overrides
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or(cfg.default_model.clone());
        let desired_mode = overrides
            .get("mode")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or(cfg.default_mode.clone());
        let desired_thought = overrides
            .get("thoughtLevel")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or(cfg.default_thought_level.clone());

        if let Some(model) = desired_model {
            let cur = handle.snapshot.lock().await.model.clone();
            if cur.as_deref() != Some(model.as_str()) {
                let _ = handle
                    .client
                    .request(
                        "session/set_model",
                        json!({"sessionId": sid, "modelId": model}),
                    )
                    .await;
                handle.snapshot.lock().await.set_model_local(&model);
            }
        }
        if let Some(thought) = desired_thought {
            let cur = handle.snapshot.lock().await.thought_level.clone();
            if cur.as_deref() != Some(thought.as_str()) {
                let _ = handle
                    .client
                    .request(
                        "session/set_config_option",
                        json!({"sessionId": sid, "configId": "thought_level", "value": thought}),
                    )
                    .await;
                handle.snapshot.lock().await.set_thought_local(&thought);
            }
        }
        if let Some(mode) = desired_mode {
            let cur = handle.snapshot.lock().await.mode.clone();
            if cur.as_deref() != Some(mode.as_str()) {
                let _ = handle
                    .client
                    .request(
                        "session/set_mode",
                        json!({"sessionId": sid, "modeId": mode}),
                    )
                    .await;
                handle.snapshot.lock().await.set_mode_local(&mode);
            }
        }
        let snap = handle.snapshot.lock().await.clone();
        self.emit(json!({"type": "sessions/changed", "cwd": cwd}));
        Ok(snap)
    }

    pub async fn load_session(self: &Arc<Self>, cwd: &str, session_id: &str) -> Result<SessionSnapshot, String> {
        // If this session is already loaded (possibly still running a prompt), return its live
        // in-memory snapshot instead of calling ACP session/load again. Calling session/load on an
        // active session can interrupt its turn and reset its state.
        if let Some(existing) = self.sessions.lock().await.get(session_id).cloned() {
            let snap = existing.snapshot.lock().await.clone();
            return Ok(snap);
        }
        let ws = self.ensure_workspace(cwd).await?;
        let cfg = self.config.lock().await.clone();
        let handle = Arc::new(SessionHandle {
            cwd: cwd.to_string(),
            client: ws.client.clone(),
            snapshot: Mutex::new(SessionSnapshot::new(
                session_id.to_string(),
                cwd.to_string(),
                ws.agent.clone(),
            )),
            prompting: Mutex::new(false),
            queued: Mutex::new(VecDeque::new()),
        });
        self.sessions
            .lock()
            .await
            .insert(session_id.to_string(), handle.clone());
        let mcp_servers = self.acp_mcp_servers(cwd);
        let mut params = json!({"sessionId": session_id, "cwd": cwd, "mcpServers": mcp_servers});
        if cfg.persian_rules_enabled && !cfg.persian_rules.trim().is_empty() {
            params["_meta"] = json!({
                "antigravity": {"systemPrompt": {"append": cfg.persian_rules}}
            });
        }
        let res = match ws.client.request("session/load", params).await {
            Ok(r) => r,
            Err(e) => {
                self.sessions.lock().await.remove(session_id);
                return Err(e);
            }
        };
        {
            let mut snap = handle.snapshot.lock().await;
            let orphans = self.orphan_updates.lock().await.remove(session_id).unwrap_or_default();
            for u in orphans {
                snap.apply_update(&u);
            }
            snap.apply_result(&res);
        }
        let snap = handle.snapshot.lock().await.clone();
        Ok(snap)
    }

    pub async fn prompt(self: &Arc<Self>, session_id: &str, blocks: Vec<Value>) -> Result<Value, String> {
        let handle = self
            .sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| "session not found".to_string())?;
        let immediate = self.config.lock().await.queued_messages == "send-immediately";
        let mut prompting = handle.prompting.lock().await;
        if *prompting {
            let text = text_from_blocks(&blocks);
            let id = Uuid::new_v4().to_string();
            if immediate {
                self.emit(json!({
                    "type": "session/steering",
                    "sessionId": session_id,
                    "id": id,
                    "text": text,
                }));
                {
                    let mut q = handle.queued.lock().await;
                    q.push_front(QueuedPrompt {
                        id: id.clone(),
                        blocks,
                        text,
                    });
                }
                // Send cancel before releasing the prompting lock so the sequence task cannot
                // start the new prompt in between and accidentally receive this cancel.
                let _ = handle
                    .client
                    .notify("session/cancel", json!({"sessionId": session_id}))
                    .await;
                drop(prompting);
                return Ok(json!({
                    "ok": true,
                    "queued": false,
                    "interrupting": true,
                    "id": id,
                }));
            }
            let (count, items) = {
                let mut q = handle.queued.lock().await;
                q.push_back(QueuedPrompt {
                    id: id.clone(),
                    blocks,
                    text,
                });
                (q.len(), queued_items_json(&q))
            };
            drop(prompting);
            self.emit(json!({
                "type": "session/queued",
                "sessionId": session_id,
                "count": count,
                "items": items,
            }));
            return Ok(json!({"ok": true, "queued": true, "count": count, "id": id}));
        }
        *prompting = true;
        drop(prompting);
        self.spawn_prompt_sequence(handle, session_id.to_string(), blocks);
        Ok(json!({"ok": true, "queued": false}))
    }

    fn spawn_prompt_sequence(
        self: &Arc<Self>,
        handle: Arc<SessionHandle>,
        sid: String,
        blocks: Vec<Value>,
    ) {
        let state = self.clone();
        tokio::spawn(async move {
            let mut current = blocks;
            loop {
                let text = text_from_blocks(&current);
                let user_message = {
                    let mut snap = handle.snapshot.lock().await;
                    snap.running = true;
                    snap.stop_reason = None;
                    snap.error = None;
                    snap.push_user_message(text, current.clone());
                    let msg = snap.messages.last().cloned().unwrap_or(Value::Null);
                    snap.begin_assistant_turn();
                    msg
                };
                state.emit(json!({"type": "session/user_message", "sessionId": sid, "message": user_message}));
                state.emit(json!({"type": "session/running", "sessionId": sid, "running": true}));

                let turn_started = Instant::now();
                let result = handle
                    .client
                    .request_timeout(
                        "session/prompt",
                        json!({"sessionId": sid, "prompt": current}),
                        None,
                    )
                    .await;
                let duration_ms = turn_started.elapsed().as_millis() as u64;

                let (next_prompt, queued_items) = {
                    let mut prompting = handle.prompting.lock().await;
                    let mut q = handle.queued.lock().await;
                    let next = q.pop_front();
                    let items = queued_items_json(&q);
                    if next.is_none() {
                        *prompting = false;
                    }
                    (next, items)
                };

                match result {
                    Ok(res) => {
                        let stop_reason = res
                            .get("stopReason")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let usage = res.get("usage").cloned();
                        {
                            let mut snap = handle.snapshot.lock().await;
                            snap.running = false;
                            snap.stop_reason = stop_reason.clone();
                            if let Some(last) = snap.messages.last_mut() {
                                if let Some(obj) = last.as_object_mut() {
                                    obj.insert("durationMs".into(), json!(duration_ms));
                                    if let Some(u) = &usage {
                                        obj.insert("turnUsage".into(), u.clone());
                                    }
                                }
                            }
                            if let Some(u) = &usage {
                                if let Some(map) = u.as_object() {
                                    let used = snap
                                        .usage
                                        .as_ref()
                                        .and_then(|x| x.get("used"))
                                        .cloned()
                                        .unwrap_or(Value::Null);
                                    let size = snap
                                        .usage
                                        .as_ref()
                                        .and_then(|x| x.get("size"))
                                        .cloned()
                                        .unwrap_or(Value::Null);
                                    snap.usage = Some(json!({"used": used, "size": size, "turnUsage": map}));
                                }
                            }
                        }
                        state.emit(json!({
                            "type": "session/prompt_done",
                            "sessionId": sid,
                            "stopReason": stop_reason,
                            "usage": usage,
                            "durationMs": duration_ms,
                        }));
                    }
                    Err(e) => {
                        {
                            let mut snap = handle.snapshot.lock().await;
                            snap.running = false;
                            snap.add_error(&e);
                            if let Some(last) = snap.messages.last_mut() {
                                if let Some(obj) = last.as_object_mut() {
                                    obj.insert("durationMs".into(), json!(duration_ms));
                                }
                            }
                        }
                        state.emit(json!({
                            "type": "session/prompt_done",
                            "sessionId": sid,
                            "error": e,
                            "durationMs": duration_ms,
                        }));
                    }
                }
                state.emit(json!({
                    "type": "session/queued",
                    "sessionId": sid,
                    "count": queued_items.len(),
                    "items": queued_items,
                }));
                if let Some(next) = next_prompt {
                    current = next.blocks;
                } else {
                    break;
                }
            }
        });
    }

    pub async fn cancel(&self, session_id: &str) -> Result<(), String> {
        let handle = self
            .sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| "session not found".to_string())?;
        handle
            .client
            .notify("session/cancel", json!({"sessionId": session_id}))
            .await
    }

    pub async fn remove_queued(&self, session_id: &str, item_id: &str) -> Result<Value, String> {
        let handle = self.get_handle(session_id).await?;
        let (count, items) = {
            let mut q = handle.queued.lock().await;
            q.retain(|item| item.id != item_id);
            (q.len(), queued_items_json(&q))
        };
        self.emit(json!({
            "type": "session/queued",
            "sessionId": session_id,
            "count": count,
            "items": items,
        }));
        Ok(json!({"ok": true, "count": count}))
    }

    pub async fn set_model(&self, session_id: &str, model: &str) -> Result<Value, String> {
        let handle = self.get_handle(session_id).await?;
        handle
            .client
            .request(
                "session/set_model",
                json!({"sessionId": session_id, "modelId": model}),
            )
            .await?;
        let mut snap = handle.snapshot.lock().await;
        snap.set_model_local(model);
        let out = config_event(session_id, &snap);
        self.emit(out.clone());
        Ok(out)
    }

    pub async fn set_mode(&self, session_id: &str, mode: &str) -> Result<Value, String> {
        let handle = self.get_handle(session_id).await?;
        handle
            .client
            .request(
                "session/set_mode",
                json!({"sessionId": session_id, "modeId": mode}),
            )
            .await?;
        let mut snap = handle.snapshot.lock().await;
        snap.set_mode_local(mode);
        let out = config_event(session_id, &snap);
        self.emit(out.clone());
        Ok(out)
    }

    pub async fn set_thought_level(&self, session_id: &str, level: &str) -> Result<Value, String> {
        let handle = self.get_handle(session_id).await?;
        handle
            .client
            .request(
                "session/set_config_option",
                json!({"sessionId": session_id, "configId": "thought_level", "value": level}),
            )
            .await?;
        let mut snap = handle.snapshot.lock().await;
        snap.set_thought_local(level);
        let out = config_event(session_id, &snap);
        self.emit(out.clone());
        Ok(out)
    }

    pub async fn fork_session(self: &Arc<Self>, session_id: &str) -> Result<SessionSnapshot, String> {
        let handle = self.get_handle(session_id).await?;
        let mcp_servers = self.acp_mcp_servers(&handle.cwd);
        let res = handle
            .client
            .request(
                "session/fork",
                json!({"sessionId": session_id, "cwd": handle.cwd, "mcpServers": mcp_servers}),
            )
            .await?;
        let new_id = res
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("fork returned no sessionId")?
            .to_string();
        let mut snap = handle.snapshot.lock().await.clone();
        snap.session_id = new_id.clone();
        snap.running = false;
        snap.stop_reason = None;
        snap.error = None;
        snap.apply_result(&res);
        let new_handle = Arc::new(SessionHandle {
            cwd: handle.cwd.clone(),
            client: handle.client.clone(),
            snapshot: Mutex::new(snap.clone()),
            prompting: Mutex::new(false),
            queued: Mutex::new(VecDeque::new()),
        });
        self.sessions.lock().await.insert(new_id, new_handle);
        self.emit(json!({"type": "sessions/changed", "cwd": handle.cwd}));
        Ok(snap)
    }

    pub async fn close_session(&self, session_id: &str) -> Result<(), String> {
        let handle = self.sessions.lock().await.remove(session_id);
        self.pending_permissions
            .lock()
            .await
            .retain(|_, p| p.session_id != session_id);
        if let Some(h) = handle {
            let _ = h
                .client
                .request("session/close", json!({"sessionId": session_id}))
                .await;
            self.emit(json!({"type": "sessions/changed", "cwd": h.cwd}));
        }
        Ok(())
    }

    pub async fn delete_session(self: &Arc<Self>, cwd: &str, session_id: &str) -> Result<Value, String> {
        let handle = self.sessions.lock().await.remove(session_id);
        self.pending_permissions
            .lock()
            .await
            .retain(|_, p| p.session_id != session_id);
        let workdir = handle
            .as_ref()
            .map(|h| h.cwd.clone())
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| cwd.to_string());
        if let Some(h) = &handle {
            let _ = h
                .client
                .request("session/close", json!({"sessionId": session_id}))
                .await;
        }
        let out = self
            .cli(
                Some(workdir.clone()),
                vec![
                    "conversations".into(),
                    "clean".into(),
                    "-y".into(),
                    session_id.to_string(),
                ],
            )
            .await?;
        let code = out.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 {
            let stdout = out.get("stdout").and_then(Value::as_str).unwrap_or("");
            let stderr = out.get("stderr").and_then(Value::as_str).unwrap_or("");
            let msg = if !stderr.trim().is_empty() {
                stderr.trim()
            } else if !stdout.trim().is_empty() {
                stdout.trim()
            } else {
                "failed to delete conversation"
            };
            return Err(msg.to_string());
        }
        self.emit(json!({"type": "sessions/changed", "cwd": workdir}));
        Ok(out)
    }

    pub async fn agy_update(self: &Arc<Self>) -> Result<Value, String> {
        let agy = self.resolve_agy().await?;
        let distro = self.distro.clone();
        let cwd = self.home.clone();
        let out = tokio::task::spawn_blocking(move || {
            wsl::run_agy_cli(&distro, &cwd, &agy, &["update".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;
        *self.status_cache.lock().await = None;
        *self.agy_path.lock().await = None;
        Ok(json!({
            "code": out.code,
            "stdout": out.stdout,
            "stderr": out.stderr,
        }))
    }

    pub async fn get_snapshot(&self, session_id: &str) -> Option<SessionSnapshot> {
        let handle = self.sessions.lock().await.get(session_id).cloned()?;
        let snap = handle.snapshot.lock().await.clone();
        Some(snap)
    }

    async fn get_handle(&self, session_id: &str) -> Result<Arc<SessionHandle>, String> {
        self.sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| "session not found".into())
    }

    pub async fn resolve_permission(
        &self,
        permission_id: &str,
        option_id: Option<String>,
    ) -> Result<(), String> {
        let pending = self
            .pending_permissions
            .lock()
            .await
            .remove(permission_id)
            .ok_or("permission request not found")?;
        let result = match option_id {
            Some(id) => json!({"outcome": {"outcome": "selected", "optionId": id}}),
            None => json!({"outcome": {"outcome": "cancelled"}}),
        };
        pending.client.respond(pending.rpc_id, result).await;
        self.emit(json!({"type": "permission/resolved", "id": permission_id}));
        Ok(())
    }

    pub async fn update_config(self: &Arc<Self>, patch: Value) -> Result<Config, String> {
        let mut cfg = self.config.lock().await;
        cfg.patch(&patch);
        config::save(&self.config_path, &cfg)?;
        let out = cfg.clone();
        self.close_to_tray
            .store(out.close_to_tray, Ordering::Relaxed);
        drop(cfg);
        *self.agy_path.lock().await = None;
        *self.agy_switch_path.lock().await = None;
        self.emit(json!({"type": "config/changed", "config": out}));
        Ok(out)
    }

    pub async fn cli(self: &Arc<Self>, cwd: Option<String>, args: Vec<String>) -> Result<Value, String> {
        const ALLOWED: &[&str] = &[
            "mcp",
            "plugin",
            "plugins",
            "agents",
            "agent",
            "conversations",
            "server",
            "remote-control",
            "models",
            "usage",
            "changelog",
            "help",
            "--version",
            "--help",
        ];
        let first = args.first().ok_or("no command given")?;
        if !ALLOWED.contains(&first.as_str()) {
            return Err(format!("command not allowed: {first}"));
        }
        let cfg = self.config.lock().await.clone();
        let workdir = cwd
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| {
                cfg.active_project
                    .clone()
                    .unwrap_or_else(|| self.home.clone())
            });
        let agy = self.resolve_agy().await?;
        let distro = self.distro.clone();
        let is_mcp = args.first().map(|s| s == "mcp").unwrap_or(false);
        let out = tokio::task::spawn_blocking(move || wsl::run_agy_cli(&distro, &workdir, &agy, &args))
            .await
            .map_err(|e| e.to_string())??;
        if is_mcp {
            *self.mcp_status_cache.lock().await = None;
        }
        Ok(json!({
            "code": out.code,
            "stdout": out.stdout,
            "stderr": out.stderr,
        }))
    }

    pub async fn agent_view(self: &Arc<Self>) -> Value {
        let pending: Vec<Value> = {
            let map = self.pending_permissions.lock().await;
            map.iter()
                .map(|(id, p)| json!({"id": id, "sessionId": p.session_id}))
                .collect()
        };
        let handles: Vec<Arc<SessionHandle>> = self.sessions.lock().await.values().cloned().collect();
        let mut items: Vec<Value> = Vec::new();
        for h in handles {
            let snap = h.snapshot.lock().await.clone();
            let pending_count = pending
                .iter()
                .filter(|p| p.get("sessionId").and_then(Value::as_str) == Some(snap.session_id.as_str()))
                .count();
            let queued_count = h.queued.lock().await.len();
            let has_error = snap.error.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
            let needs_attention = pending_count > 0 || has_error;
            let title = if !snap.title.trim().is_empty() {
                snap.title.trim().to_string()
            } else {
                first_user_text(&snap)
            };
            items.push(json!({
                "sessionId": snap.session_id,
                "cwd": snap.cwd,
                "title": title,
                "running": snap.running,
                "queuedCount": queued_count,
                "pendingPermissions": pending_count,
                "error": snap.error,
                "needsAttention": needs_attention,
                "updatedAt": snap.updated_at,
            }));
        }
        items.sort_by(|a, b| {
            let pa = a.get("pendingPermissions").and_then(Value::as_u64).unwrap_or(0) > 0;
            let pb = b.get("pendingPermissions").and_then(Value::as_u64).unwrap_or(0) > 0;
            pb.cmp(&pa).then_with(|| {
                let ra = a.get("running").and_then(Value::as_bool).unwrap_or(false);
                let rb = b.get("running").and_then(Value::as_bool).unwrap_or(false);
                rb.cmp(&ra)
            }).then_with(|| {
                let ta = a.get("updatedAt").and_then(Value::as_i64).unwrap_or(0);
                let tb = b.get("updatedAt").and_then(Value::as_i64).unwrap_or(0);
                tb.cmp(&ta)
            })
        });
        json!({ "sessions": items })
    }

    fn agy_settings_path(&self) -> String {
        format!(
            "{}/.gemini/antigravity-cli/settings.json",
            self.home.trim_end_matches('/')
        )
    }

    pub async fn agy_permissions_get(&self) -> Value {
        let path = self.agy_settings_path();
        let host = wsl::to_host_path(&self.distro, &path);
        let root = std::fs::read_to_string(&host)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_else(|| json!({}));
        let perms = extract_permissions_lists(&root);
        json!({
            "path": path,
            "allow": perms.0,
            "ask": perms.1,
            "deny": perms.2,
        })
    }

    pub async fn agy_permissions_patch(&self, patch: &Value) -> Result<Value, String> {
        let _guard = self.agy_settings_lock.lock().await;
        let path = self.agy_settings_path();
        let host = wsl::to_host_path(&self.distro, &path);
        if let Ok(meta) = std::fs::symlink_metadata(&host) {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing to write symlinked settings file: {path}"));
            }
        }
        let mut root = match std::fs::read_to_string(&host) {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .map_err(|e| format!("cannot parse {path}: {e}"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
            Err(e) => return Err(format!("cannot read {path}: {e}")),
        };
        apply_permissions_patch(&mut root, patch)?;
        let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
        wsl::write_secure_text(&self.distro, &path, &text)?;
        let perms = extract_permissions_lists(&root);
        Ok(json!({
            "ok": true,
            "path": path,
            "allow": perms.0,
            "ask": perms.1,
            "deny": perms.2,
        }))
    }

    pub async fn status(self: &Arc<Self>) -> Value {
        {
            let cache = self.status_cache.lock().await;
            if let Some((at, val)) = cache.as_ref() {
                if at.elapsed() < Duration::from_secs(5) {
                    return val.clone();
                }
            }
        }
        let agy = self.resolve_agy().await;
        let (logged_in, version, mut path_ok, error) = match &agy {
            Ok(path) => {
                let p = path.clone();
                let d = self.distro.clone();
                let cwd = self.home.clone();
                let join = tokio::task::spawn_blocking(move || {
                    let login = wsl::run_agy_cli(&d, &cwd, &p, &["login".into(), "--status".into()]);
                    let ver = wsl::run_agy_cli(&d, &cwd, &p, &["--version".into()]);
                    (login, ver)
                })
                .await;
                match join {
                    Ok((login_res, ver_res)) => match (login_res, ver_res) {
                        (Ok(l), Ok(v)) => (
                            l.code == 0,
                            v.stdout.trim().to_string(),
                            true,
                            None,
                        ),
                        (l, _) => {
                            let err = match l {
                                Ok(o) => Some(o.stderr.trim().to_string()),
                                Err(e) => Some(e),
                            };
                            (false, String::new(), true, err)
                        }
                    },
                    Err(e) => (false, String::new(), true, Some(e.to_string())),
                }
            }
            Err(e) => (false, String::new(), false, Some(e.clone())),
        };
        if !path_ok {
            path_ok = false;
        }
        let val = json!({
            "loggedIn": logged_in,
            "version": version,
            "agyPath": agy.as_ref().ok().cloned(),
            "agyFound": agy.is_ok(),
            "error": error,
            "distro": self.distro,
            "home": self.home,
            "platform": if cfg!(windows) { "windows" } else { "linux" },
        });
        *self.status_cache.lock().await = Some((Instant::now(), val.clone()));
        val
    }

    pub async fn list_dir(&self, path: &str) -> Result<Value, String> {
        let target = if path.trim().is_empty() {
            self.home.clone()
        } else {
            path.to_string()
        };
        let host = wsl::to_host_path(&self.distro, &target);
        let mut entries = Vec::new();
        let rd = std::fs::read_dir(&host).map_err(|e| format!("cannot open {target}: {e}"))?;
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let child = if target.ends_with('/') {
                format!("{target}{name}")
            } else {
                format!("{target}/{name}")
            };
            entries.push(json!({"name": name, "path": child, "isDir": is_dir}));
            if entries.len() >= 800 {
                break;
            }
        }
        entries.sort_by(|a, b| {
            let ad = a.get("isDir").and_then(Value::as_bool).unwrap_or(false);
            let bd = b.get("isDir").and_then(Value::as_bool).unwrap_or(false);
            bd.cmp(&ad).then_with(|| {
                let an = a.get("name").and_then(Value::as_str).unwrap_or("").to_lowercase();
                let bn = b.get("name").and_then(Value::as_str).unwrap_or("").to_lowercase();
                an.cmp(&bn)
            })
        });
        let parent = target
            .trim_end_matches('/')
            .rsplit_once('/')
            .map(|(p, _)| if p.is_empty() { "/".to_string() } else { p.to_string() });
        Ok(json!({"path": target, "parent": parent, "entries": entries}))
    }

    pub async fn read_host_bytes(&self, linux_path: &str, max_bytes: usize) -> Result<(Vec<u8>, String), String> {
        let host = wsl::to_host_path(&self.distro, linux_path);
        let meta = std::fs::metadata(&host).map_err(|e| format!("cannot read {linux_path}: {e}"))?;
        if meta.len() as usize > max_bytes {
            return Err(format!("file too large ({} bytes)", meta.len()));
        }
        let bytes = std::fs::read(&host).map_err(|e| e.to_string())?;
        Ok((bytes, mime_for_path(linux_path).to_string()))
    }

    pub async fn read_host_file(&self, linux_path: &str, max_bytes: usize) -> Result<Value, String> {
        let host = wsl::to_host_path(&self.distro, linux_path);
        let meta = std::fs::metadata(&host).map_err(|e| format!("cannot read {linux_path}: {e}"))?;
        if meta.len() as usize > max_bytes {
            return Err(format!("file too large ({} bytes)", meta.len()));
        }
        let bytes = std::fs::read(&host).map_err(|e| e.to_string())?;
        let ext = linux_path
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_lowercase();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            "pdf" => "application/pdf",
            _ => "",
        };
        if mime.starts_with("image/") || mime == "application/pdf" {
            let b64 = base64_encode(&bytes);
            return Ok(json!({"isImage": mime.starts_with("image/"), "mime": mime, "base64": b64, "size": bytes.len()}));
        }
        let text = String::from_utf8_lossy(&bytes).to_string();
        Ok(json!({"isImage": false, "mime": "text/plain", "text": text, "size": bytes.len()}))
    }

    pub async fn write_host_file(&self, linux_path: &str, content: &str) -> Result<Value, String> {
        if content.len() > 4 * 1024 * 1024 {
            return Err("file is too large to save (max 4 MB)".into());
        }
        let root = {
            let cfg = self.config.lock().await;
            cfg.active_project
                .clone()
                .or_else(|| cfg.projects.first().cloned())
                .ok_or("No active project selected")?
        };
        let normalized = normalize_linux_path(linux_path);
        let root_norm = normalize_linux_path(root.trim_end_matches('/'));
        let prefix = if root_norm == "/" {
            "/".to_string()
        } else {
            format!("{root_norm}/")
        };
        if !normalized.starts_with(&prefix) {
            return Err("writing outside the active project is not allowed".into());
        }
        let distro = self.distro.clone();
        let root_arg = root.clone();
        let target_arg = normalized.clone();
        let resolved = tokio::task::spawn_blocking(move || {
            resolve_project_write_path(&distro, &root_arg, &target_arg)
        })
        .await
        .map_err(|e| e.to_string())??;
        let host = wsl::to_host_path(&self.distro, &resolved);
        let target = std::path::Path::new(&host);
        if let Some(parent) = target.parent() {
            if !parent.exists() {
                return Err("parent folder does not exist".into());
            }
        }
        std::fs::write(target, content.as_bytes())
            .map_err(|e| format!("cannot write {linux_path}: {e}"))?;
        if normalized.ends_with("/.mcp.json") || normalized.ends_with("/mcp.json") {
            *self.mcp_status_cache.lock().await = None;
        }
        Ok(json!({"ok": true, "size": content.len()}))
    }

    pub async fn project_files(&self, cwd: &str, query: &str) -> Result<Vec<String>, String> {
        let distro = self.distro.clone();
        let cwd_owned = cwd.to_string();
        let files = tokio::task::spawn_blocking(move || wsl::list_project_files(&distro, &cwd_owned))
            .await
            .map_err(|e| e.to_string())??;
        let q = query.to_lowercase();
        let out = files
            .into_iter()
            .filter(|f| q.is_empty() || f.to_lowercase().contains(&q))
            .take(200)
            .collect();
        Ok(out)
    }

    pub async fn list_skills(&self, cwd: &str) -> Result<Vec<Value>, String> {
        use std::collections::HashSet;
        let mut roots: Vec<(String, &str)> = vec![
            (format!("{cwd}/.agents/skills"), "project"),
            (format!("{cwd}/.claude/skills"), "project"),
            (format!("{cwd}/.ai/skills"), "project"),
        ];
        let global = format!("{}/.gemini/antigravity-cli/skills", self.home.trim_end_matches('/'));
        roots.push((global, "global"));
        let mut seen: HashSet<String> = HashSet::new();
        let mut out: Vec<Value> = Vec::new();
        for (dir, source) in roots {
            let host = wsl::to_host_path(&self.distro, &dir);
            let Ok(rd) = std::fs::read_dir(&host) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let skill_md = path.join("SKILL.md");
                let Ok(text) = std::fs::read_to_string(&skill_md) else { continue };
                let dir_name = entry.file_name().to_string_lossy().to_string();
                let (fm_name, fm_desc) = parse_skill_frontmatter(&text);
                let name = fm_name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| dir_name.clone());
                if !seen.insert(name.clone()) {
                    continue;
                }
                out.push(json!({
                    "name": name,
                    "description": fm_desc.unwrap_or_default(),
                    "source": source,
                    "path": format!("{dir}/{dir_name}/SKILL.md"),
                }));
            }
        }
        out.sort_by(|a, b| {
            a.get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .cmp(b.get("name").and_then(Value::as_str).unwrap_or(""))
        });
        Ok(out)
    }

    pub async fn ensure_voice_engine(&self) -> Result<Arc<voice::VoiceEngine>, String> {
        {
            let guard = self.voice_engine.lock().await;
            if let Some(engine) = guard.as_ref() {
                return Ok(engine.clone());
            }
        }
        let engine = tokio::task::spawn_blocking(voice::load_engine)
            .await
            .map_err(|e| e.to_string())??;
        let mut guard = self.voice_engine.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        *guard = Some(engine.clone());
        Ok(engine)
    }

    pub async fn voice_devices(&self) -> Value {
        let devices = tokio::task::spawn_blocking(voice::list_input_devices)
            .await
            .unwrap_or_default();
        json!({"devices": devices})
    }

    pub async fn voice_start(self: &Arc<Self>) -> Result<Value, String> {
        let mut guard = self.voice_recorder.lock().await;
        if guard.is_some() {
            return Err("recording is already in progress".into());
        }
        let engine = self.ensure_voice_engine().await?;
        let cfg = self.config.lock().await.clone();
        let recorder = voice::Recorder::start(
            cfg.voice_max_seconds.clamp(10, 600),
            cfg.voice_input_device.clone(),
        )?;
        let shared = recorder.shared.clone();
        *guard = Some(recorder);
        drop(guard);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let state = self.clone();
        let language = cfg.voice_language.clone();
        let handle = std::thread::Builder::new()
            .name("voice-live".into())
            .spawn(move || {
                voice::run_live_session(engine, shared, language, stop_thread, move |ev| {
                    state.emit(ev);
                });
            })
            .map_err(|e| format!("failed to spawn live voice thread: {e}"))?;
        *self.voice_live_stop.lock().await = Some((stop, handle));
        Ok(json!({"ok": true}))
    }

    async fn stop_voice_live(&self) {
        let pair = self.voice_live_stop.lock().await.take();
        if let Some((stop, handle)) = pair {
            stop.store(true, Ordering::Relaxed);
            let _ = tokio::task::spawn_blocking(move || {
                let _ = handle.join();
            })
            .await;
        }
    }

    pub async fn voice_cancel(&self) -> Result<Value, String> {
        self.stop_voice_live().await;
        let recorder = self.voice_recorder.lock().await.take();
        if let Some(recorder) = recorder {
            let _ = tokio::task::spawn_blocking(move || recorder.cancel()).await;
        }
        Ok(json!({"ok": true}))
    }

    pub async fn voice_stop(self: &Arc<Self>) -> Result<Value, String> {
        self.stop_voice_live().await;
        let recorder = self
            .voice_recorder
            .lock()
            .await
            .take()
            .ok_or("not recording")?;
        let (raw, rate) = tokio::task::spawn_blocking(move || recorder.stop())
            .await
            .map_err(|e| e.to_string())??;
        let duration_ms = if rate > 0 {
            (raw.len() as u64 * 1000 / rate as u64) as u32
        } else {
            0
        };
        let pref = self.config.lock().await.voice_language.clone();
        let engine = self.ensure_voice_engine().await?;
        let started = Instant::now();
        let (text, lang) = tokio::task::spawn_blocking(move || {
            if rate == 0 || raw.len() < (rate as usize / 10).max(1) {
                return Ok::<(String, String), String>((String::new(), "fa".into()));
            }
            let pcm = voice::resample_to_16k(&raw, rate);
            let lang = engine.resolve_language(&pcm, &pref);
            let text = voice::transcribe_samples(&engine.models, &pcm, &lang)?;
            Ok((text, lang))
        })
        .await
        .map_err(|e| e.to_string())??;
        Ok(json!({
            "text": text,
            "durationMs": duration_ms,
            "elapsedMs": started.elapsed().as_millis() as u64,
            "lang": lang,
        }))
    }

    pub async fn open_path(&self, path: &str) -> Result<(), String> {
        wsl::open_in_host(&self.distro, path)
    }

    pub fn defaults() -> Value {
        json!({
            "persianRules": config::DEFAULT_PERSIAN_RULES,
            "defaultConfig": Config::default(),
        })
    }

    pub async fn shutdown(&self) {
        let workspaces: Vec<Arc<Workspace>> = self
            .workspaces
            .lock()
            .await
            .drain()
            .map(|(_, w)| w)
            .collect();
        self.sessions.lock().await.clear();
        let kills = workspaces.into_iter().map(|ws| async move {
            ws.client.kill().await;
        });
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            futures_util::future::join_all(kills),
        )
        .await;
        if let Some(mut relay) = self.ide_mcp_relay.lock().await.take() {
            let _ = relay.kill().await;
        }
        let _ = std::fs::remove_file(&self.host_context_file_host);
    }

    pub async fn open_url(&self, url: &str) -> Result<(), String> {
        wsl::open_url(url)
    }

    pub async fn open_login(&self) -> Result<(), String> {
        let agy = self.resolve_agy().await?;
        wsl::open_login_terminal(&self.distro, &agy)
    }

    pub async fn logout(self: &Arc<Self>) -> Result<Value, String> {
        let agy = self.resolve_agy().await?;
        let distro = self.distro.clone();
        let workdir = self.home.clone();
        let out = tokio::task::spawn_blocking(move || {
            wsl::run_agy_cli(&distro, &workdir, &agy, &["logout".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;
        *self.status_cache.lock().await = None;
        Ok(json!({"code": out.code, "stdout": out.stdout, "stderr": out.stderr}))
    }
}

fn parse_skill_frontmatter(text: &str) -> (Option<String>, Option<String>) {
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut lines = text.lines().peekable();
    let first = lines.next().unwrap_or("").trim();
    if first != "---" {
        return (name, description);
    }
    let mut current_key: Option<String> = None;
    let mut buffer: Vec<String> = Vec::new();
    let flush = |key: &Option<String>,
                 buf: &mut Vec<String>,
                 name: &mut Option<String>,
                 description: &mut Option<String>| {
        if let Some(k) = key {
            let joined = buf
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if k == "name" && !joined.is_empty() {
                *name = Some(joined.trim_matches(|c| c == '\'' || c == '"').to_string());
            } else if k == "description" && !joined.is_empty() {
                *description =
                    Some(joined.trim_matches(|c| c == '\'' || c == '"').to_string());
            }
        }
        buf.clear();
    };
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            flush(&current_key, &mut buffer, &mut name, &mut description);
            current_key = Some("name".into());
            buffer.push(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("description:") {
            flush(&current_key, &mut buffer, &mut name, &mut description);
            current_key = Some("description".into());
            let v = rest.trim();
            if v != ">" && v != ">-" && v != "|" && v != "|-" && !v.is_empty() {
                buffer.push(v.to_string());
            }
        } else if line.starts_with(' ') || line.starts_with('\t') {
            if current_key.is_some() {
                buffer.push(line.trim().to_string());
            }
        }
    }
    flush(&current_key, &mut buffer, &mut name, &mut description);
    (name, description)
}

fn mime_for_path(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "json" => "application/json; charset=utf-8",
        "txt" | "md" | "log" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn config_event(session_id: &str, snap: &SessionSnapshot) -> Value {
    json!({
        "type": "session/config",
        "sessionId": session_id,
        "model": snap.model,
        "mode": snap.mode,
        "thoughtLevel": snap.thought_level,
        "configOptions": snap.config_options,
        "models": snap.models,
        "modes": snap.modes,
    })
}

async fn handle_session_update(state: &Arc<AppState>, sid: &str, update: Value) {
    let handle = state.sessions.lock().await.get(sid).cloned();
    if let Some(handle) = handle {
        {
            let mut snap = handle.snapshot.lock().await;
            snap.apply_update(&update);
        }
        state.emit(json!({"type": "session/update", "sessionId": sid, "update": update}));
    } else {
        let mut map = state.orphan_updates.lock().await;
        let list = map.entry(sid.to_string()).or_default();
        list.push(update);
        if list.len() > 200 {
            let drop_n = list.len() - 200;
            list.drain(0..drop_n);
        }
        if map.len() > 200 {
            if let Some(key) = map.keys().find(|k| k.as_str() != sid).cloned() {
                map.remove(&key);
            }
        }
    }
}

async fn handle_permission_request(
    state: &Arc<AppState>,
    client: &Arc<AcpClient>,
    rpc_id: Value,
    params: Value,
) {
    let session_id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let tool_call = params.get("toolCall").cloned().unwrap_or(Value::Null);
    let options = params.get("options").cloned().unwrap_or(json!([]));
    let id = Uuid::new_v4().to_string();
    state.pending_permissions.lock().await.insert(
        id.clone(),
        PendingPermission {
            session_id: session_id.clone(),
            rpc_id,
            client: client.clone(),
        },
    );
    state.emit(json!({
        "type": "permission/request",
        "permission": {
            "id": id,
            "sessionId": session_id,
            "toolCall": tool_call,
            "options": options,
        }
    }));
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    if i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        out.push('=');
    }
    out
}

fn string_list_at(root: &Value, key: &str) -> Vec<String> {
    root.get("permissions")
        .and_then(|p| p.get(key))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn extract_permissions_lists(root: &Value) -> (Vec<String>, Vec<String>, Vec<String>) {
    (
        string_list_at(root, "allow"),
        string_list_at(root, "ask"),
        string_list_at(root, "deny"),
    )
}

fn sanitize_rule_list(arr: &[Value], key: &str) -> Result<Vec<String>, String> {
    const MAX_RULES: usize = 500;
    const MAX_RULE_LEN: usize = 1024;
    if arr.len() > MAX_RULES {
        return Err(format!("too many rules in {key} (max {MAX_RULES})"));
    }
    let mut cleaned = Vec::new();
    for item in arr {
        let Some(raw) = item.as_str() else {
            return Err(format!("rules in {key} must be strings"));
        };
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        if s.len() > MAX_RULE_LEN {
            return Err(format!("rule in {key} is too long (max {MAX_RULE_LEN} bytes)"));
        }
        if s.chars().any(|c| c.is_control()) {
            return Err(format!("rule in {key} contains invalid control characters"));
        }
        if !cleaned.iter().any(|existing: &String| existing == s) {
            cleaned.push(s.to_string());
        }
    }
    Ok(cleaned)
}

fn apply_permissions_patch(root: &mut Value, patch: &Value) -> Result<(), String> {
    let root_obj = root
        .as_object_mut()
        .ok_or("settings.json root must be a JSON object")?;
    let perms = root_obj
        .entry("permissions".to_string())
        .or_insert_with(|| json!({}));
    let perms_obj = perms
        .as_object_mut()
        .ok_or("settings.json permissions must be a JSON object")?;
    for key in ["allow", "ask", "deny"] {
        if let Some(arr) = patch.get(key).and_then(Value::as_array) {
            let cleaned = sanitize_rule_list(arr, key)?;
            perms_obj.insert(key.to_string(), json!(cleaned));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skill_frontmatter() {
        let text = "---\nname: my-skill\ndescription: >-\n  First line\n  second line\n---\n# Body";
        let (name, desc) = parse_skill_frontmatter(text);
        assert_eq!(name.as_deref(), Some("my-skill"));
        assert_eq!(desc.as_deref(), Some("First line second line"));
    }

    #[cfg(not(windows))]
    #[test]
    fn write_path_resolution_blocks_symlink_escape() {
        let base = std::env::temp_dir().join(format!("agy-write-test-{}", std::process::id()));
        let proj = base.join("proj");
        let outside = base.join("outside");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let outside_file = outside.join("target.txt");
        std::fs::write(&outside_file, "x").unwrap();
        let proj_s = proj.to_string_lossy().to_string();
        let ok_target = proj.join("new.txt");
        let resolved =
            resolve_project_write_path("local", &proj_s, &ok_target.to_string_lossy()).unwrap();
        assert!(resolved.ends_with("/proj/new.txt"));
        let outside_target = outside.join("new.txt");
        assert!(resolve_project_write_path("local", &proj_s, &outside_target.to_string_lossy()).is_err());
        let link = proj.join("link.txt");
        std::os::unix::fs::symlink(&outside_file, &link).unwrap();
        assert!(resolve_project_write_path("local", &proj_s, &link.to_string_lossy()).is_err());
        let root_target = std::env::temp_dir().join(format!("agy-root-test-{}.txt", std::process::id()));
        assert!(resolve_project_write_path("local", "/", &root_target.to_string_lossy()).is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn normalizes_linux_paths_and_blocks_traversal() {
        assert_eq!(normalize_linux_path("/home/a/b/../c"), "/home/a/c");
        assert_eq!(normalize_linux_path("/home/a/./x//y"), "/home/a/x/y");
        assert_eq!(normalize_linux_path("/home/a/../../etc"), "/etc");
    }

    #[test]
    fn patches_agy_permissions_preserving_other_keys() {
        let mut root = json!({
            "model": "Gemini Helium (High)",
            "permissions": {
                "allow": ["command(ls)"],
                "ask": ["command(rm *)"],
                "extraKey": true
            }
        });
        apply_permissions_patch(
            &mut root,
            &json!({
                "allow": [" command(ls) ", "", "command(git status)"],
                "deny": ["file(/etc/shadow)"]
            }),
        )
        .unwrap();
        assert_eq!(root["model"], json!("Gemini Helium (High)"));
        assert_eq!(root["permissions"]["extraKey"], json!(true));
        let (allow, ask, deny) = extract_permissions_lists(&root);
        assert_eq!(allow, vec!["command(ls)", "command(git status)"]);
        assert_eq!(ask, vec!["command(rm *)"]);
        assert_eq!(deny, vec!["file(/etc/shadow)"]);
        assert!(apply_permissions_patch(&mut root, &json!({"allow": ["bad\nrule"]})).is_err());
        assert!(apply_permissions_patch(&mut root, &json!({"deny": [123]})).is_err());
        apply_permissions_patch(&mut root, &json!({"allow": ["dup", " dup "]})).unwrap();
        assert_eq!(extract_permissions_lists(&root).0, vec!["dup"]);
    }

    #[test]
    fn resolves_account_keys() {
        let manifest = json!({
            "alice": {"email":"alice"},
            "bob@example.com": {"email":"bob@example.com"},
            "__active__": "alice"
        });
        assert_eq!(AppState::resolve_account_key(&manifest, "1").as_deref(), Some("alice"));
        assert_eq!(AppState::resolve_account_key(&manifest, "bob").as_deref(), Some("bob@example.com"));
        assert_eq!(AppState::resolve_account_key(&manifest, "nope"), None);
    }
}
