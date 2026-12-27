use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

const PROTOCOL_VERSION: &str = "2024-11-05";

fn tool_defs() -> Value {
    json!([
        {
            "name": "get_active_file",
            "description": "Get the path and current content of the file open in the agy desktop Files editor.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "get_diff_comments",
            "description": "Get the review comments added on project change diffs in agy desktop.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "get_terminal_output",
            "description": "Get the last command and output from the agy desktop terminal panel.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "get_workspace_context",
            "description": "Get the active project path, git changes, MCP servers, skills and current host UI context.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ])
}

impl AppState {
    pub async fn ensure_host_mcp_port(self: &Arc<Self>) -> Result<u16, String> {
        let mut guard = self.host_mcp_port.lock().await;
        if let Some(port) = *guard {
            return Ok(port);
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("host MCP bind failed: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();
        let state = self.clone();
        tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let st = state.clone();
                        tokio::spawn(async move {
                            handle_conn(st, stream).await;
                        });
                    }
                    Err(_) => break,
                }
            }
        });
        *guard = Some(port);
        Ok(port)
    }

    pub async fn update_host_context(&self, patch: Value) {
        let mut guard = self.host_context.lock().await;
        if let (Some(dst), Some(src)) = (guard.as_object_mut(), patch.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        } else if patch.is_object() {
            *guard = patch;
        }
    }

    pub async fn workspace_context(self: &Arc<Self>, cwd: &str) -> Value {
        let cwd = if cwd.trim().is_empty() {
            self.config
                .lock()
                .await
                .active_project
                .clone()
                .unwrap_or_else(|| self.home.clone())
        } else {
            cwd.trim().to_string()
        };
        let root = cwd.trim_end_matches('/');
        let names = ["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".agents/skills.json", ".mcp.json"];
        let mut files = Vec::new();
        for name in names {
            let linux = format!("{root}/{name}");
            let host = wsl::to_host_path(&self.distro, &linux);
            let meta = std::fs::metadata(host).ok();
            files.push(json!({
                "name": name,
                "path": linux,
                "exists": meta.is_some(),
                "size": meta.map(|m| m.len()),
            }));
        }
        let skills = self.list_skills(&cwd).await.unwrap_or_default();
        let mcp = self.mcp_list(&cwd).await;
        let git = self
            .git_status(&cwd)
            .await
            .unwrap_or_else(|_| json!({"isRepo": false, "staged": [], "unstaged": [], "untracked": [], "total": 0}));
        let cfg = self.config.lock().await.clone();
        json!({
            "cwd": cwd,
            "files": files,
            "skills": skills,
            "mcp": mcp,
            "git": git,
            "persianRulesEnabled": cfg.persian_rules_enabled,
            "sandboxEnabled": cfg.sandbox_enabled,
            "extraDirs": cfg.extra_dirs,
            "includeDefaultCustomizations": cfg.include_default_customizations,
            "ideMcpEnabled": cfg.ide_mcp_enabled,
            "ideMcpPort": *self.host_mcp_port.lock().await,
        })
    }
}

async fn call_tool(state: &Arc<AppState>, name: &str) -> String {
    match name {
        "get_active_file" => {
            let ctx = state.host_context.lock().await.clone();
            match ctx.get("activeFile") {
                Some(v) if !v.is_null() => serde_json::to_string_pretty(v).unwrap_or_default(),
                _ => "No file is currently open in the agy desktop editor.".into(),
            }
        }
        "get_diff_comments" => {
            let ctx = state.host_context.lock().await.clone();
            match ctx.get("diffComments") {
                Some(v) if !v.is_null() => serde_json::to_string_pretty(v).unwrap_or_default(),
                _ => "No diff review comments.".into(),
            }
        }
        "get_terminal_output" => {
            let ctx = state.host_context.lock().await.clone();
            match ctx.get("terminalOutput") {
                Some(v) if !v.is_null() => serde_json::to_string_pretty(v).unwrap_or_default(),
                _ => "No terminal command output.".into(),
            }
        }
        "get_workspace_context" => {
            let cfg = state.config.lock().await.clone();
            let cwd = cfg.active_project.clone().unwrap_or_else(|| state.home.clone());
            let ws = state.workspace_context(&cwd).await;
            let ctx = state.host_context.lock().await.clone();
            serde_json::to_string_pretty(&json!({"workspace": ws, "hostContext": ctx})).unwrap_or_default()
        }
        other => format!("Unknown tool: {other}"),
    }
}

async fn handle_conn(state: Arc<AppState>, stream: TcpStream) {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            continue;
        };
        let id = msg.get("id").cloned();
        if method == "notifications/initialized" {
            continue;
        }
        let response = match method {
            "initialize" => {
                let protocol = msg
                    .pointer("/params/protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSION);
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": protocol,
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "agy-desktop-host", "version": env!("CARGO_PKG_VERSION")}
                    }
                })
            }
            "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
            "tools/list" => json!({"jsonrpc": "2.0", "id": id, "result": {"tools": tool_defs()}}),
            "tools/call" => {
                let name = msg
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let text = call_tool(&state, name).await;
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {"content": [{"type": "text", "text": text}], "isError": false}
                })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("Method not found: {method}")}
            }),
        };
        if id.is_none() {
            continue;
        }
        let mut line_out = serde_json::to_string(&response).unwrap_or_default();
        line_out.push('\n');
        if writer.write_all(line_out.as_bytes()).await.is_err() {
            break;
        }
        let _ = writer.flush().await;
    }
}

#[cfg(test)]
mod tests {
    use super::tool_defs;

    #[test]
    fn exposes_host_tools() {
        let defs = tool_defs();
        let names: Vec<&str> = defs
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t.get("name").and_then(|v| v.as_str()))
            .collect();
        assert!(names.contains(&"get_active_file"));
        assert!(names.contains(&"get_workspace_context"));
    }
}
