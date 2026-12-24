use crate::acp::{AcpClient, Incoming};
use crate::config::{self, Config};
use crate::session::SessionSnapshot;
use crate::voice;
use crate::wsl;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, Mutex};
use uuid::Uuid;

pub struct Workspace {
    pub cwd: String,
    pub client: Arc<AcpClient>,
    pub agent: Option<String>,
    pub skip_perms: bool,
}

pub struct SessionHandle {
    pub cwd: String,
    pub client: Arc<AcpClient>,
    pub snapshot: Mutex<SessionSnapshot>,
    pub prompting: Mutex<bool>,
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
    pub voice_models: Mutex<Option<Arc<tinyasr::Models>>>,
    pub voice_recorder: Mutex<Option<voice::Recorder>>,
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
            voice_models: Mutex::new(None),
            voice_recorder: Mutex::new(None),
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
        let mut stale: Option<Arc<Workspace>> = None;
        {
            let maps = self.workspaces.lock().await;
            if let Some(ws) = maps.get(cwd) {
                if ws.agent == agent && ws.skip_perms == skip {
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
        if let Some(a) = &agent {
            extra.push("--agent".into());
            extra.push(a.clone());
        }
        let child = wsl::spawn_acp(&self.distro, cwd, &agy, &extra)?;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let client = AcpClient::new(child, tx)?;
        let state = self.clone();
        let client_for_task = client.clone();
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
            .map_err(|e| format!("initialize failed: {e}"))?;

        let ws = Arc::new(Workspace {
            cwd: cwd.to_string(),
            client,
            agent,
            skip_perms: skip,
        });
        self.workspaces.lock().await.insert(cwd.to_string(), ws.clone());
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
        Ok(res.get("sessions").cloned().unwrap_or(json!([])))
    }

    pub async fn create_session(self: &Arc<Self>, cwd: &str, overrides: &Value) -> Result<SessionSnapshot, String> {
        let ws = self.ensure_workspace(cwd).await?;
        let cfg = self.config.lock().await.clone();
        let mut params = json!({"cwd": cwd, "mcpServers": []});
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
        });
        self.sessions
            .lock()
            .await
            .insert(session_id.to_string(), handle.clone());
        let mut params = json!({"sessionId": session_id, "cwd": cwd, "mcpServers": []});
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

    pub async fn prompt(self: &Arc<Self>, session_id: &str, blocks: Vec<Value>) -> Result<(), String> {
        let handle = self
            .sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| "session not found".to_string())?;
        {
            let mut prompting = handle.prompting.lock().await;
            if *prompting {
                return Err("a prompt is already running for this session".into());
            }
            *prompting = true;
        }
        let text = blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        let user_message = {
            let mut snap = handle.snapshot.lock().await;
            snap.running = true;
            snap.stop_reason = None;
            snap.error = None;
            snap.push_user_message(text, blocks.clone());
            let msg = snap.messages.last().cloned().unwrap_or(Value::Null);
            snap.begin_assistant_turn();
            msg
        };
        self.emit(json!({"type": "session/user_message", "sessionId": session_id, "message": user_message}));
        self.emit(json!({"type": "session/running", "sessionId": session_id, "running": true}));

        let state = self.clone();
        let sid = session_id.to_string();
        tokio::spawn(async move {
            let result = handle
                .client
                .request_timeout(
                    "session/prompt",
                    json!({"sessionId": sid, "prompt": blocks}),
                    None,
                )
                .await;
            {
                let mut prompting = handle.prompting.lock().await;
                *prompting = false;
            }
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
                    }));
                }
                Err(e) => {
                    {
                        let mut snap = handle.snapshot.lock().await;
                        snap.running = false;
                        snap.add_error(&e);
                    }
                    state.emit(json!({
                        "type": "session/prompt_done",
                        "sessionId": sid,
                        "error": e,
                    }));
                }
            }
        });
        Ok(())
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
        let res = handle
            .client
            .request(
                "session/fork",
                json!({"sessionId": session_id, "cwd": handle.cwd, "mcpServers": []}),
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
        drop(cfg);
        *self.agy_path.lock().await = None;
        *self.agy_switch_path.lock().await = None;
        self.emit(json!({"type": "config/changed", "config": out}));
        Ok(out)
    }

    fn read_host_json(&self, relative: &str) -> Option<Value> {
        let path = format!(
            "{}/{}",
            self.home.trim_end_matches('/'),
            relative.trim_start_matches('/')
        );
        let host = wsl::to_host_path(&self.distro, &path);
        std::fs::read_to_string(host)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    }

    fn accounts_dir_linux(&self) -> String {
        format!("{}/.gemini/accounts", self.home.trim_end_matches('/'))
    }

    fn token_paths_linux(&self) -> Vec<String> {
        let home = self.home.trim_end_matches('/');
        vec![
            format!("{home}/.gemini/antigravity-cli/antigravity-oauth-token"),
            format!("{home}/.gemini/jetski-standalone-oauth-token"),
        ]
    }

    fn read_linux_json(&self, linux_path: &str) -> Option<Value> {
        let host = wsl::to_host_path(&self.distro, linux_path);
        std::fs::read_to_string(host)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    }

    fn write_linux_text(&self, linux_path: &str, text: &str) -> Result<(), String> {
        let host = wsl::to_host_path(&self.distro, linux_path);
        if let Some(parent) = host.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(host, text).map_err(|e| format!("cannot write {linux_path}: {e}"))
    }

    fn read_manifest(&self) -> Value {
        self.read_host_json(".gemini/accounts/manifest.json")
            .unwrap_or_else(|| json!({}))
    }

    fn write_manifest(&self, manifest: &Value) -> Result<(), String> {
        let path = format!("{}/manifest.json", self.accounts_dir_linux());
        let text = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
        self.write_linux_text(&path, &text)
    }

    fn invalidate_quota_cache(&self) {
        let path = format!("{}/.quota_cache.json", self.accounts_dir_linux());
        let host = wsl::to_host_path(&self.distro, &path);
        let _ = std::fs::remove_file(host);
    }

    fn read_active_token(&self) -> Option<Value> {
        for path in self.token_paths_linux() {
            if let Some(data) = self.read_linux_json(&path) {
                if data.get("token").map(|t| t.is_object()).unwrap_or(false) {
                    return Some(data);
                }
            }
        }
        None
    }

    fn sync_token_to_paths(&self, payload: &Value) -> Result<(), String> {
        let text = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())?;
        let mut ok = false;
        let mut last_err: Option<String> = None;
        for path in self.token_paths_linux() {
            match wsl::write_secure_text(&self.distro, &path, &text) {
                Ok(()) => ok = true,
                Err(e) => last_err = Some(e),
            }
        }
        if ok {
            Ok(())
        } else {
            Err(last_err.unwrap_or_else(|| "failed to write token files".into()))
        }
    }

    fn resolve_account_key(manifest: &Value, identifier: &str) -> Option<String> {
        let accounts: Vec<String> = manifest
            .as_object()
            .map(|obj| {
                obj.keys()
                    .filter(|k| !k.starts_with("__"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(idx) = identifier.parse::<usize>() {
            if idx >= 1 && idx <= accounts.len() {
                return Some(accounts[idx - 1].clone());
            }
        }
        if manifest.get(identifier).is_some() && !identifier.starts_with("__") {
            return Some(identifier.to_string());
        }
        let matches: Vec<String> = accounts
            .into_iter()
            .filter(|k| k.to_lowercase().contains(&identifier.to_lowercase()))
            .collect();
        if matches.len() == 1 {
            return Some(matches[0].clone());
        }
        None
    }

    fn account_token_path(&self, manifest: &Value, key: &str) -> String {
        manifest
            .get(key)
            .and_then(|v| v.get("path"))
            .and_then(Value::as_str)
            .filter(|p| !p.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}/{key}.json", self.accounts_dir_linux()))
    }

    fn activate_account(&self, manifest: &mut Value, key: &str) -> Result<(), String> {
        let path = self.account_token_path(manifest, key);
        let mut data = self
            .read_linux_json(&path)
            .ok_or_else(|| format!("Token file for '{key}' is missing at {path}"))?;
        if data.get("token").map(|t| t.is_object()).unwrap_or(false) == false {
            return Err(format!("Token file for '{key}' is invalid"));
        }
        if let Some(obj) = data.as_object_mut() {
            if !obj.contains_key("auth_method") {
                obj.insert("auth_method".into(), json!("consumer"));
            }
        }
        let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
        let _ = wsl::write_secure_text(&self.distro, &path, &text);
        self.sync_token_to_paths(&data)?;
        if let Some(obj) = manifest.as_object_mut() {
            obj.insert("__active__".into(), json!(key));
        }
        Ok(())
    }

    fn base64url_decode(input: &str) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf: u32 = 0;
        let mut bits: u32 = 0;
        for b in input.bytes() {
            let val = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'-' | b'+' => 62,
                b'_' | b'/' => 63,
                b'=' => break,
                _ => continue,
            };
            buf = (buf << 6) | val as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
                buf &= if bits == 0 { 0 } else { (1u32 << bits) - 1 };
            }
        }
        Some(out)
    }

    fn email_from_token(payload: &Value) -> Option<String> {
        let id_token = payload.get("id_token").and_then(Value::as_str)?;
        let payload_part = id_token.split('.').nth(1)?;
        let bytes = Self::base64url_decode(payload_part)?;
        let data: Value = serde_json::from_slice(&bytes).ok()?;
        data.get("email").and_then(Value::as_str).map(str::to_string)
    }

    pub async fn accounts_overview(&self) -> Value {
        let manifest = self.read_host_json(".gemini/accounts/manifest.json");
        let cache = self.read_host_json(".gemini/accounts/.quota_cache.json");
        let mut active: Option<String> = None;
        let mut accounts: Vec<Value> = Vec::new();
        if let Some(m) = &manifest {
            active = m
                .get("__active__")
                .and_then(Value::as_str)
                .map(str::to_string);
            if let Some(obj) = m.as_object() {
                for (key, val) in obj {
                    if key.starts_with("__") {
                        continue;
                    }
                    let email = val
                        .get("email")
                        .and_then(Value::as_str)
                        .unwrap_or(key)
                        .to_string();
                    let saved_at = val.get("saved_at").cloned().unwrap_or(Value::Null);
                    let quota = cache
                        .as_ref()
                        .and_then(|c| c.get("usages"))
                        .and_then(|u| u.get(key))
                        .cloned()
                        .unwrap_or(Value::Null);
                    accounts.push(json!({
                        "name": key,
                        "email": email,
                        "savedAt": saved_at,
                        "active": active.as_deref() == Some(key.as_str()),
                        "quota": quota,
                    }));
                }
            }
        }
        accounts.sort_by(|a, b| {
            let aa = a.get("active").and_then(Value::as_bool).unwrap_or(false);
            let ba = b.get("active").and_then(Value::as_bool).unwrap_or(false);
            ba.cmp(&aa).then_with(|| {
                let an = a.get("name").and_then(Value::as_str).unwrap_or("");
                let bn = b.get("name").and_then(Value::as_str).unwrap_or("");
                an.cmp(bn)
            })
        });
        let cache_ts = cache
            .as_ref()
            .and_then(|c| c.get("timestamp"))
            .and_then(Value::as_f64);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        json!({
            "accounts": accounts,
            "active": active,
            "quotaCachedAt": cache_ts,
            "quotaAgeSeconds": cache_ts.map(|t| (now - t).max(0.0)),
            "switchPath": Value::Null,
            "available": true,
            "native": true,
            "error": Value::Null,
        })
    }

    async fn reset_workspaces(&self) {
        let old: Vec<Arc<Workspace>> = {
            let mut map = self.workspaces.lock().await;
            map.drain().map(|(_, w)| w).collect()
        };
        self.sessions.lock().await.clear();
        self.pending_permissions.lock().await.clear();
        self.orphan_updates.lock().await.clear();
        for ws in old {
            let client = ws.client.clone();
            tokio::spawn(async move { client.kill().await });
        }
    }

    pub async fn accounts_switch(self: &Arc<Self>, name: &str) -> Result<Value, String> {
        let mut manifest = self.read_manifest();
        let key = Self::resolve_account_key(&manifest, name)
            .ok_or_else(|| format!("Account '{name}' not found"))?;
        self.activate_account(&mut manifest, &key)?;
        self.write_manifest(&manifest)?;
        self.reset_workspaces().await;
        *self.status_cache.lock().await = None;
        self.emit(json!({"type": "accounts/changed", "reason": "switch", "active": key, "reset": true}));
        Ok(json!({"ok": true, "active": key, "output": format!("Switched to: {key}")}))
    }

    pub async fn accounts_save(self: &Arc<Self>, name: Option<String>) -> Result<Value, String> {
        let mut data = self
            .read_active_token()
            .ok_or("No active token found. Please login once using agy before saving.")?;
        if let Some(obj) = data.as_object_mut() {
            if !obj.contains_key("auth_method") {
                obj.insert("auth_method".into(), json!("consumer"));
            }
        }
        let label = name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| Self::email_from_token(&data))
            .ok_or("Account label cannot be empty")?;
        let safe: String = label
            .chars()
            .map(|c| if c == '/' || c == '\\' || c == ':' { '_' } else { c })
            .collect();
        let dest = format!("{}/{}.json", self.accounts_dir_linux(), safe);
        let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
        wsl::write_secure_text(&self.distro, &dest, &text)?;
        self.sync_token_to_paths(&data)?;
        let mut manifest = self.read_manifest();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(obj) = manifest.as_object_mut() {
            obj.insert(
                label.clone(),
                json!({
                    "email": label,
                    "path": dest,
                    "saved_at": now_secs.to_string(),
                }),
            );
            obj.insert("__active__".into(), json!(label));
        }
        self.write_manifest(&manifest)?;
        self.invalidate_quota_cache();
        self.emit(json!({"type": "accounts/changed", "reason": "save", "reset": false}));
        Ok(json!({"ok": true, "active": label, "output": format!("Saved and activated: {label}")}))
    }

    pub async fn accounts_delete(self: &Arc<Self>, name: &str) -> Result<Value, String> {
        let mut manifest = self.read_manifest();
        let key = Self::resolve_account_key(&manifest, name)
            .ok_or_else(|| format!("Account '{name}' not found"))?;
        let acc_path = self.account_token_path(&manifest, &key);
        if let Some(obj) = manifest.as_object_mut() {
            obj.remove(&key);
        }
        let _ = std::fs::remove_file(wsl::to_host_path(&self.distro, &acc_path));
        let was_active = manifest.get("__active__").and_then(Value::as_str) == Some(key.as_str());
        if was_active {
            let remaining: Vec<String> = manifest
                .as_object()
                .map(|obj| {
                    obj.keys()
                        .filter(|k| !k.starts_with("__"))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if let Some(next) = remaining.first() {
                if let Some(obj) = manifest.as_object_mut() {
                    obj.insert("__active__".into(), json!(next));
                }
                if let Err(e) = self.activate_account(&mut manifest, next) {
                    self.write_manifest(&manifest)?;
                    self.invalidate_quota_cache();
                    return Err(e);
                }
            } else {
                if let Some(obj) = manifest.as_object_mut() {
                    obj.remove("__active__");
                }
                for p in self.token_paths_linux() {
                    let _ = std::fs::remove_file(wsl::to_host_path(&self.distro, &p));
                }
            }
        }
        self.write_manifest(&manifest)?;
        self.invalidate_quota_cache();
        self.reset_workspaces().await;
        *self.status_cache.lock().await = None;
        self.emit(json!({"type": "accounts/changed", "reason": "delete", "active": Value::Null, "reset": true}));
        Ok(json!({"ok": true, "output": format!("Deleted account: {key}")}))
    }

    pub async fn accounts_refresh(self: &Arc<Self>) -> Result<Value, String> {
        let manifest = self.read_manifest();
        let keys: Vec<String> = manifest
            .as_object()
            .map(|obj| {
                obj.keys()
                    .filter(|k| !k.starts_with("__"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if keys.is_empty() {
            return Ok(json!({"ok": true, "output": "No saved accounts"}));
        }
        let agy = self.resolve_agy().await?;
        let distro = self.distro.clone();
        let mut tasks = Vec::new();
        for key in keys {
            let token_path = self.account_token_path(&manifest, &key);
            let host_ok = std::fs::metadata(wsl::to_host_path(&distro, &token_path)).is_ok();
            let distro = distro.clone();
            let agy = agy.clone();
            tasks.push(async move {
                if !host_ok {
                    return (key, json!({"error": "Missing token file"}));
                }
                let res = tokio::task::spawn_blocking(move || {
                    fetch_account_usage_blocking(&distro, &agy, &token_path)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                let value = match res {
                    Ok(v) => v,
                    Err(e) => json!({"error": e}),
                };
                (key, value)
            });
        }
        let results = futures_util::future::join_all(tasks).await;
        let mut usages = serde_json::Map::new();
        for (key, value) in results {
            usages.insert(key, value);
        }
        let cache = json!({
            "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0),
            "usages": usages,
        });
        let cache_path = format!("{}/.quota_cache.json", self.accounts_dir_linux());
        self.write_linux_text(&cache_path, &serde_json::to_string_pretty(&cache).map_err(|e| e.to_string())?)?;
        self.emit(json!({"type": "accounts/changed", "reason": "refresh", "reset": false}));
        Ok(json!({"ok": true, "output": "Quota updated"}))
    }

    pub async fn accounts_logout(self: &Arc<Self>) -> Result<Value, String> {
        for p in self.token_paths_linux() {
            let _ = std::fs::remove_file(wsl::to_host_path(&self.distro, &p));
        }
        self.invalidate_quota_cache();
        self.reset_workspaces().await;
        *self.status_cache.lock().await = None;
        self.emit(json!({"type": "accounts/changed", "reason": "logout", "reset": true}));
        Ok(json!({"ok": true, "output": "Logged out. Run agy login with your new account."}))
    }

    pub async fn cli(self: &Arc<Self>, cwd: Option<String>, args: Vec<String>) -> Result<Value, String> {
        const ALLOWED: &[&str] = &[
            "mcp",
            "plugin",
            "plugins",
            "agents",
            "agent",
            "conversations",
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
        let out = tokio::task::spawn_blocking(move || wsl::run_agy_cli(&distro, &workdir, &agy, &args))
            .await
            .map_err(|e| e.to_string())??;
        Ok(json!({
            "code": out.code,
            "stdout": out.stdout,
            "stderr": out.stderr,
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

    pub async fn ensure_voice_models(&self) -> Result<Arc<tinyasr::Models>, String> {
        {
            let guard = self.voice_models.lock().await;
            if let Some(models) = guard.as_ref() {
                return Ok(models.clone());
            }
        }
        let models = tokio::task::spawn_blocking(voice::load_models)
            .await
            .map_err(|e| e.to_string())??;
        let mut guard = self.voice_models.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        *guard = Some(models.clone());
        Ok(models)
    }

    pub async fn voice_start(self: &Arc<Self>) -> Result<Value, String> {
        let mut guard = self.voice_recorder.lock().await;
        if guard.is_some() {
            return Err("recording is already in progress".into());
        }
        let recorder = voice::Recorder::start()?;
        *guard = Some(recorder);
        drop(guard);
        let state = self.clone();
        tokio::spawn(async move {
            let _ = state.ensure_voice_models().await;
        });
        Ok(json!({"ok": true}))
    }

    pub async fn voice_cancel(&self) -> Result<Value, String> {
        let recorder = self.voice_recorder.lock().await.take();
        if let Some(recorder) = recorder {
            let _ = tokio::task::spawn_blocking(move || recorder.cancel()).await;
        }
        Ok(json!({"ok": true}))
    }

    pub async fn voice_stop(self: &Arc<Self>) -> Result<Value, String> {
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
        let lang = {
            let cfg = self.config.lock().await;
            if cfg.voice_language == "en" {
                "en".to_string()
            } else {
                "fa".to_string()
            }
        };
        let models = self.ensure_voice_models().await?;
        let started = Instant::now();
        let lang_out = lang.clone();
        let text = tokio::task::spawn_blocking(move || {
            if rate == 0 || raw.len() < (rate as usize / 10).max(1) {
                return Ok::<String, String>(String::new());
            }
            let pcm = voice::resample_to_16k(&raw, rate);
            voice::transcribe_samples(&models, &pcm, &lang)
        })
        .await
        .map_err(|e| e.to_string())??;
        Ok(json!({
            "text": text,
            "durationMs": duration_ms,
            "elapsedMs": started.elapsed().as_millis() as u64,
            "lang": lang_out,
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

fn fetch_account_usage_blocking(distro: &str, agy: &str, token_path: &str) -> Result<Value, String> {
    let script = r#"set -e
agy="$1"
src="$2"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/.gemini/antigravity-cli"
cp "$src" "$tmp/.gemini/antigravity-cli/antigravity-oauth-token"
chmod 600 "$tmp/.gemini/antigravity-cli/antigravity-oauth-token"
HOME="$tmp" timeout 12 "$agy" -p /usage --output-format json 2>/dev/null
"#;
    let args = vec![agy.to_string(), token_path.to_string()];
    let out = wsl::run_bash_script(distro, script, &args)?;
    if out.code != 0 {
        let msg = if !out.stderr.trim().is_empty() {
            out.stderr.trim().to_string()
        } else {
            format!("usage fetch failed (code {})", out.code)
        };
        return Err(msg);
    }
    let root: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|e| format!("invalid usage response: {e}"))?;
    let groups = root
        .pointer("/command/data/groups")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut stats = json!({
        "gemini_5h": [100, null],
        "gemini_weekly": [100, null],
        "claude_5h": [100, null],
        "claude_weekly": [100, null],
    });
    for g in groups {
        let gname = g
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        let buckets = g
            .get("buckets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for b in buckets {
            let bid = b.get("id").and_then(Value::as_str).unwrap_or("");
            let window = b.get("window").and_then(Value::as_str).unwrap_or("");
            let rem = (b
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                * 100.0) as i64;
            let reset = b.get("reset_time").cloned().unwrap_or(Value::Null);
            let key = if gname.contains("gemini") {
                if window == "5h" || bid.contains("5h") {
                    Some("gemini_5h")
                } else if window == "weekly" || bid.contains("weekly") {
                    Some("gemini_weekly")
                } else {
                    None
                }
            } else if gname.contains("claude") || gname.contains("3p") || gname.contains("gpt") {
                if window == "5h" || bid.contains("5h") {
                    Some("claude_5h")
                } else if window == "weekly" || bid.contains("weekly") {
                    Some("claude_weekly")
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(k) = key {
                stats[k] = json!([rem, reset]);
            }
        }
    }
    Ok(stats)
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
        state
            .orphan_updates
            .lock()
            .await
            .entry(sid.to_string())
            .or_default()
            .push(update);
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
