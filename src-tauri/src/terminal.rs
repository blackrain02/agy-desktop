use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Value};

impl AppState {
    pub async fn terminal_run(
        &self,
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
        let distro = self.distro.clone();
        let secs = timeout_secs.unwrap_or(300).clamp(5, 3600).to_string();
        let script = r#"cwd="$1"; cmd="$2"; limit="$3"
cd "$cwd" 2>/dev/null || exit 3
timeout "$limit" bash -lc "$cmd" 2>&1
exit $?
"#;
        let args = vec![cwd, command, secs];
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        if out.code == 3 {
            return Err("Project folder does not exist".into());
        }
        const LIMIT: usize = 512_000;
        let mut output = out.stdout;
        if out.stderr.trim().len() > 0 && !output.contains(out.stderr.trim()) {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str(&out.stderr);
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
            "code": out.code,
            "output": output,
            "timedOut": out.code == 124,
            "truncated": truncated,
        }))
    }
}
