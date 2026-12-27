use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};

static CONTEXT_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

const SERVER_SCRIPT: &str = r#"
import socket, sys, threading, json
ctx_path = sys.argv[1]
server_version = sys.argv[2] if len(sys.argv) > 2 else '0'
TOOLS = [
    {"name": "get_active_file", "description": "Get the path and current content of the file open in the agy desktop Files editor (sensitive files are redacted).", "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}},
    {"name": "get_diff_comments", "description": "Get the review comments added on project change diffs in agy desktop.", "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}},
    {"name": "get_terminal_output", "description": "Get the last output from the agy desktop terminal panel (sensitive lines are redacted).", "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}},
    {"name": "get_workspace_context", "description": "Get the active project path, git changes, MCP servers, skills and current host UI context.", "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}},
]
def load_ctx():
    try:
        with open(ctx_path, 'r', encoding='utf-8') as f:
            return json.load(f)
    except Exception:
        return {}
def text_result(text):
    return {"content": [{"type": "text", "text": text}], "isError": False}
def handle(msg):
    method = msg.get('method')
    mid = msg.get('id')
    if method == 'notifications/initialized':
        return None
    if mid is None:
        return None
    if method == 'initialize':
        proto = (msg.get('params') or {}).get('protocolVersion') or '2024-11-05'
        return {"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": proto, "capabilities": {"tools": {}}, "serverInfo": {"name": "agy-desktop-host", "version": server_version}}}
    if method == 'ping':
        return {"jsonrpc": "2.0", "id": mid, "result": {}}
    if method == 'tools/list':
        return {"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS}}
    if method == 'tools/call':
        name = (msg.get('params') or {}).get('name') or ''
        ctx = load_ctx()
        hc = ctx.get('hostContext') or {}
        if name == 'get_active_file':
            v = hc.get('activeFile')
            text = json.dumps(v, ensure_ascii=False, indent=2) if v else 'No file is currently open in the agy desktop editor.'
        elif name == 'get_diff_comments':
            v = hc.get('diffComments')
            text = json.dumps(v, ensure_ascii=False, indent=2) if v else 'No diff review comments.'
        elif name == 'get_terminal_output':
            v = hc.get('terminalOutput')
            text = json.dumps(v, ensure_ascii=False, indent=2) if v else 'No terminal command output.'
        elif name == 'get_workspace_context':
            text = json.dumps(ctx, ensure_ascii=False, indent=2)
        else:
            text = 'Unknown tool: ' + name
        return {"jsonrpc": "2.0", "id": mid, "result": text_result(text)}
    return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "Method not found: " + str(method)}}
def pipe_conn(conn):
    buf = b''
    try:
        while True:
            data = conn.recv(8192)
            if not data:
                break
            buf += data
            while b'\n' in buf:
                line, buf = buf.split(b'\n', 1)
                line = line.strip()
                if not line:
                    continue
                try:
                    msg = json.loads(line.decode('utf-8'))
                except Exception:
                    continue
                resp = handle(msg)
                if resp is not None:
                    conn.sendall((json.dumps(resp, ensure_ascii=False) + '\n').encode('utf-8'))
    except Exception:
        pass
    finally:
        try:
            conn.close()
        except Exception:
            pass
srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(('127.0.0.1', 0))
srv.listen(8)
print(srv.getsockname()[1], flush=True)
while True:
    try:
        conn, _ = srv.accept()
    except Exception:
        break
    threading.Thread(target=pipe_conn, args=(conn,), daemon=True).start()
"#;

fn redact_secrets(text: &str) -> String {
    let needles = [
        "password", "passwd", "secret", "token", "api_key", "apikey", "authorization",
        "private key", "bearer ",
    ];
    text.lines()
        .map(|line| {
            let lower = line.to_lowercase();
            if needles.iter().any(|n| lower.contains(n)) {
                "[redacted sensitive line]".to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn windows_to_wsl_path(host_path: &std::path::Path) -> String {
    let raw = host_path.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let normalized = raw.replace('\\', "/");
        let bytes = normalized.as_bytes();
        if bytes.len() >= 2 && bytes[1] == b':' {
            let drive = (bytes[0] as char).to_ascii_lowercase();
            return format!("/mnt/{drive}{}", &normalized[2..]);
        }
        normalized
    }
    #[cfg(not(windows))]
    {
        raw
    }
}

impl AppState {
    fn write_host_context_file(&self, ctx: &Value) {
        let payload = json!({
            "hostContext": ctx,
            "workspace": self.workspace_snapshot.try_lock().ok().map(|g| g.clone()).unwrap_or(Value::Null),
        });
        if let Ok(text) = serde_json::to_string(&payload) {
            let seq = CONTEXT_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = self
                .host_context_file_host
                .with_extension(format!("{}.{seq}.tmp", std::process::id()));
            if std::fs::write(&tmp, &text).is_ok() {
                if std::fs::rename(&tmp, &self.host_context_file_host).is_err() {
                    let _ = std::fs::write(&self.host_context_file_host, &text);
                    let _ = std::fs::remove_file(&tmp);
                }
            } else {
                let _ = std::fs::write(&self.host_context_file_host, &text);
            }
        }
    }

    pub async fn ensure_host_mcp_port(self: &Arc<Self>) -> Result<u16, String> {
        {
            let guard = self.host_mcp_port.lock().await;
            if let Some(port) = *guard {
                return Ok(port);
            }
        }
        // Refresh the workspace snapshot before taking the port lock (workspace_context reads
        // the port too, so calling it while holding the lock would deadlock).
        let cfg = self.config.lock().await.clone();
        let cwd = cfg.active_project.unwrap_or_else(|| self.home.clone());
        let initial_ws = self.workspace_context(&cwd).await;
        let mut guard = self.host_mcp_port.lock().await;
        if let Some(port) = *guard {
            return Ok(port);
        }
        *self.workspace_snapshot.lock().await = initial_ws;
        self.write_host_context_file(&self.host_context.lock().await.clone());

        let ctx_wsl = self.host_context_file_wsl.clone();
        let mut cmd = {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let mut c = tokio::process::Command::new("wsl.exe");
                c.args([
                    "-d",
                    &self.distro,
                    "-e",
                    "python3",
                    "-u",
                    "-c",
                    SERVER_SCRIPT,
                    &ctx_wsl,
                    env!("CARGO_PKG_VERSION"),
                ]);
                c.creation_flags(0x08000000);
                c
            }
            #[cfg(not(windows))]
            {
                let _ = &self.distro;
                let mut c = tokio::process::Command::new("python3");
                c.args(["-u", "-c", SERVER_SCRIPT, &ctx_wsl, env!("CARGO_PKG_VERSION")]);
                c
            }
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to start host MCP server: {e}"))?;
        let stdout = child.stdout.take().ok_or("host MCP server has no stdout")?;
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let read = tokio::time::timeout(Duration::from_secs(6), reader.read_line(&mut line))
            .await
            .map_err(|_| "host MCP server startup timed out".to_string())?;
        if read.is_err() {
            let _ = child.kill().await;
            return Err("host MCP server failed to start".into());
        }
        let port: u16 = match line.trim().parse() {
            Ok(p) => p,
            Err(_) => {
                let _ = child.kill().await;
                return Err(format!("host MCP server returned invalid port: {}", line.trim()));
            }
        };
        *self.ide_mcp_relay.lock().await = Some(child);
        *guard = Some(port);
        Ok(port)
    }

    pub async fn update_host_context(self: &Arc<Self>, patch: Value) {
        let final_ctx = {
            let mut guard = self.host_context.lock().await;
            if let (Some(dst), Some(src)) = (guard.as_object_mut(), patch.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            } else if patch.is_object() {
                *guard = patch;
            }
            // Redact sensitive terminal lines while still holding the mutex.
            if let Some(term) = guard.get_mut("terminalOutput") {
                if let Some(text) = term.get("output").and_then(Value::as_str).map(str::to_string) {
                    if let Some(tobj) = term.as_object_mut() {
                        tobj.insert("output".into(), json!(redact_secrets(&text)));
                    }
                }
            }
            guard.clone()
        };
        self.write_host_context_file(&final_ctx);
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
        let (sandbox_enabled, extra_dirs, include_default_customizations, ide_mcp_enabled) =
            cfg.effective_project_options(&cwd);
        let value = json!({
            "cwd": cwd,
            "files": files,
            "skills": skills,
            "mcp": mcp,
            "git": git,
            "persianRulesEnabled": cfg.persian_rules_enabled,
            "sandboxEnabled": sandbox_enabled,
            "extraDirs": extra_dirs,
            "includeDefaultCustomizations": include_default_customizations,
            "ideMcpEnabled": ide_mcp_enabled,
            "ideMcpPort": *self.host_mcp_port.lock().await,
            "hasProjectOverride": cfg
                .project_overrides
                .contains_key(&crate::config::normalize_project_key(&cwd)),
        });
        *self.workspace_snapshot.lock().await = value.clone();
        self.write_host_context_file(&self.host_context.lock().await.clone());
        value
    }
}

pub fn context_paths() -> (PathBuf, String) {
    #[cfg(windows)]
    {
        let host = std::env::temp_dir().join(format!("agy-desktop-host-ctx-{}.json", std::process::id()));
        let wsl = windows_to_wsl_path(&host);
        (host, wsl)
    }
    #[cfg(not(windows))]
    {
        let host = std::env::temp_dir().join(format!("agy-desktop-host-ctx-{}.json", std::process::id()));
        let wsl = host.to_string_lossy().to_string();
        (host, wsl)
    }
}

#[cfg(test)]
mod tests {
    use super::redact_secrets;

    #[test]
    fn redacts_sensitive_lines() {
        let out = redact_secrets("user=alice\npassword=hunter2\ntoken: abc\nsafe line");
        assert!(out.contains("user=alice"));
        assert!(out.contains("safe line"));
        assert!(!out.contains("hunter2"));
        assert!(!out.contains("abc"));
    }
}
