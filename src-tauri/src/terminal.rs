use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Value};
use std::process::Stdio;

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
        let run_id = id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let distro = self.distro.clone();
        let secs = timeout_secs.unwrap_or(300).clamp(5, 3600).to_string();
        let script = r#"cwd="$1"; cmd="$2"; limit="$3"
cd "$cwd" 2>/dev/null || exit 3
timeout --foreground "$limit" bash -lc "$cmd" 2>&1
exit $?
"#;
        let args = vec![cwd, command, secs];
        let mut cmd = wsl::bash_command(&distro, script, &args);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = cmd.spawn().map_err(|e| format!("failed to start command: {e}"))?;
        let pid = child.id();
        self.terminal_cancels.lock().await.insert(run_id.clone(), pid);
        let out = tokio::task::spawn_blocking(move || {
            let mut child = child;
            child.wait_with_output()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("terminal process error: {e}"))?;
        // If cancel removed the entry, mark the run as cancelled.
        let cancelled = {
            let mut map = self.terminal_cancels.lock().await;
            if map.remove(&run_id).is_none() {
                true
            } else {
                false
            }
        };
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
            "timedOut": code == 124,
            "truncated": truncated,
            "cancelled": cancelled,
        }))
    }

    pub async fn terminal_cancel(&self, id: &str) -> Result<Value, String> {
        let id = id.trim();
        if id.is_empty() {
            return Err("id is required".into());
        }
        let pid = self.terminal_cancels.lock().await.remove(id);
        if let Some(pid) = pid {
            let _ = tokio::task::spawn_blocking(move || kill_pid(pid)).await;
        }
        Ok(json!({"ok": true, "cancelled": pid.is_some()}))
    }
}
