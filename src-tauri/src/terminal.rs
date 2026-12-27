use crate::state::AppState;
use crate::wsl;
use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn sanitize_run_id(input: &str) -> String {
    let safe: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .take(64)
        .collect();
    if safe.trim_matches('.').is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        safe
    }
}

fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("taskkill.exe");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        cmd.creation_flags(0x08000000);
        let _ = cmd.output();
    }
    #[cfg(not(windows))]
    {
        // The command was started in its own process group (pgid == pid), so kill the whole tree.
        let _ = std::process::Command::new("kill")
            .args(["-TERM", "--", &format!("-{pid}")])
            .status();
    }
}

pub async fn kill_wsl_process_group(distro: &str, run_id: &str) {
    let script = r#"pid_dir="${TMPDIR:-/tmp}/agy-desktop-term"
pidfile="$pid_dir/$1.pid"
if [ -s "$pidfile" ]; then
  pid=$(cat "$pidfile" 2>/dev/null)
  if [ -n "$pid" ]; then
    kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
  fi
  rm -f "$pidfile"
fi
"#;
    let args = vec![run_id.to_string()];
    let distro = distro.to_string();
    let _ = tokio::task::spawn_blocking(move || {
        wsl::run_bash_script(&distro, script, &args)
    })
    .await;
}

impl AppState {
    pub async fn terminal_run(
        &self,
        id: Option<String>,
        cwd: &str,
        command: &str,
        timeout_secs: Option<u64>,
    ) -> Result<Value, String> {
        let cwd = cwd.trim().to_string();
        let command = command.trim().to_string();
        if cwd.is_empty() {
            return Err("cwd is required".into());
        }
        if command.is_empty() {
            return Err("command is required".into());
        }
        let run_id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let safe_id = sanitize_run_id(&run_id);
        let distro = self.distro.clone();
        let secs = timeout_secs.unwrap_or(300).clamp(5, 3600).to_string();
        let script = r#"cwd="$1"; cmd="$2"; limit="$3"; run="$4"
cd "$cwd" 2>/dev/null || exit 3
pid_dir="${TMPDIR:-/tmp}/agy-desktop-term"
mkdir -p "$pid_dir"
pidfile="$pid_dir/$run.pid"
echo $$ > "$pidfile"
trap 'rm -f "$pidfile"' EXIT
timeout --foreground "$limit" bash -lc "$cmd" 2>&1
exit $?
"#;
        let args = vec![cwd, command, secs, safe_id.clone()];
        let mut cmd = wsl::bash_command(&distro, script, &args);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = cmd.spawn().map_err(|e| format!("failed to start command: {e}"))?;
        let pid = child.id();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.terminal_cancels
            .lock()
            .await
            .insert(run_id.clone(), (pid, cancel_flag.clone(), safe_id));
        let out = tokio::task::spawn_blocking(move || {
            let mut child = child;
            child.wait_with_output()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("terminal process error: {e}"))?;
        let _ = self.terminal_cancels.lock().await.remove(&run_id);
        let cancelled = cancel_flag.load(Ordering::SeqCst);
        let code = out.status.code().unwrap_or(-1);
        if code == 3 {
            return Err("Project folder does not exist".into());
        }
        const LIMIT: usize = 512_000;
        let mut output = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        if !stderr.trim().is_empty() && !output.contains(stderr.trim()) {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str(&stderr);
        }
        let truncated = output.len() > LIMIT;
        if truncated {
            let mut end = LIMIT;
            while end > 0 && !output.is_char_boundary(end) {
                end -= 1;
            }
            output.truncate(end);
        }
        Ok(json!({
            "code": code,
            "output": output,
            "timedOut": code == 124 && !cancelled,
            "truncated": truncated,
            "cancelled": cancelled,
        }))
    }

    pub async fn terminal_cancel(&self, id: &str) -> Result<Value, String> {
        let id = id.trim();
        if id.is_empty() {
            return Err("id is required".into());
        }
        let entry = self.terminal_cancels.lock().await.remove(id);
        if let Some((pid, flag, safe_id)) = entry {
            flag.store(true, Ordering::SeqCst);
            // Signal the WSL process group before killing wsl.exe/taskkill so the pidfile is
            // read and Linux grandchildren are terminated first.
            kill_wsl_process_group(&self.distro, &safe_id).await;
            let _ = tokio::task::spawn_blocking(move || kill_pid(pid)).await;
            Ok(json!({"ok": true, "cancelled": true}))
        } else {
            Ok(json!({"ok": true, "cancelled": false}))
        }
    }
}

pub async fn run_terminal_pty_ws(
    state: Arc<AppState>,
    socket: WebSocket,
    cwd: String,
    cols: u16,
    rows: u16,
) {
    let cwd = if cwd.trim().is_empty() {
        let cfg = state.config.lock().await;
        cfg.active_project
            .clone()
            .unwrap_or_else(|| state.home.clone())
    } else {
        cwd.trim().to_string()
    };
    let host_cwd = wsl::to_host_path(&state.distro, &cwd);
    if !std::path::Path::new(&host_cwd).is_dir() {
        let msg = format!("Project folder does not exist: {cwd}\r\n");
        let (mut sender, _) = socket.split();
        let _ = sender
            .send(Message::Text(
                format!("\r\n\x1b[31m{}\x1b[0m\r\n", msg.trim()).into(),
            ))
            .await;
        let _ = sender.send(Message::Close(None)).await;
        return;
    }
    let pty_system = native_pty_system();
    let pair = match pty_system.openpty(PtySize {
        rows: rows.max(2),
        cols: cols.max(20),
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(p) => p,
        Err(e) => {
            let _ = socket;
            eprintln!("pty open failed: {e}");
            return;
        }
    };
    #[cfg(windows)]
    let cmd = {
        let mut c = CommandBuilder::new("wsl.exe");
        c.arg("-d");
        c.arg(&state.distro);
        c.arg("-e");
        c.arg("bash");
        c.arg("-lc");
        c.arg(r#"cd "$1" || exit 90; exec bash -l"#);
        c.arg("bash");
        c.arg(&cwd);
        c
    };
    #[cfg(not(windows))]
    let cmd = {
        let _ = &state.distro;
        let mut c = CommandBuilder::new("bash");
        c.arg("-lc");
        c.arg(r#"cd "$1" || exit 90; exec bash -l"#);
        c.arg("bash");
        c.arg(&cwd);
        c
    };
    let mut child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            let _ = socket;
            eprintln!("pty spawn failed: {e}");
            return;
        }
    };
    drop(pair.slave);
    let mut master = pair.master;
    let mut reader = match master.try_clone_reader() {
        Ok(r) => r,
        Err(_) => {
            let _ = child.kill();
            return;
        }
    };
    let mut writer = match master.take_writer() {
        Ok(w) => w,
        Err(_) => {
            let _ = child.kill();
            return;
        }
    };
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if out_tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let (mut sender, mut receiver) = socket.split();
    loop {
        tokio::select! {
            out = out_rx.recv() => {
                match out {
                    Some(bytes) => {
                        if sender.send(Message::Binary(bytes.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(v) = serde_json::from_str::<Value>(text.as_str()) {
                            match v.get("type").and_then(Value::as_str) {
                                Some("input") => {
                                    if let Some(data) = v.get("data").and_then(Value::as_str) {
                                        let _ = writer.write_all(data.as_bytes());
                                        let _ = writer.flush();
                                    }
                                }
                                Some("resize") => {
                                    let cols = (v.get("cols").and_then(Value::as_u64).unwrap_or(120) as u16).clamp(20, 400);
                                    let rows = (v.get("rows").and_then(Value::as_u64).unwrap_or(30) as u16).clamp(2, 200);
                                    let _ = master.resize(PtySize {
                                        rows,
                                        cols,
                                        pixel_width: 0,
                                        pixel_height: 0,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Binary(bytes))) => {
                        let _ = writer.write_all(&bytes);
                        let _ = writer.flush();
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
    drop(writer);
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_run_ids() {
        assert_eq!(sanitize_run_id("tab1:123"), "tab1123");
        assert!(!sanitize_run_id("..").is_empty());
        assert!(!sanitize_run_id("......").is_empty());
    }

    #[tokio::test]
    async fn kill_pid_kills_process_group() {
        let mut cmd = wsl::bash_command("local", "sleep 30", &[]);
        cmd.stdin(Stdio::null());
        let child = cmd.spawn().unwrap();
        let pid = child.id();
        kill_pid(pid);
        let status = tokio::task::spawn_blocking(move || {
            let mut child = child;
            let start = std::time::Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(s)) => return Some(s),
                    Ok(None) => {
                        if start.elapsed() > Duration::from_secs(3) {
                            return None;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => return None,
                }
            }
        })
        .await
        .unwrap();
        assert!(status.is_some());
    }
}
