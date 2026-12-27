use std::path::PathBuf;
use std::process::Stdio;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const BASH_EXEC: &str = r#"cd "$1" || exit 90; shift; exec "$@""#;

pub fn is_windows_host() -> bool {
    cfg!(windows)
}

#[cfg(windows)]
fn decode_wsl_output(bytes: &[u8]) -> String {
    // wsl.exe -l emits UTF-16LE on Windows.
    if bytes.len() >= 2 && bytes.iter().skip(1).step_by(2).take(8).any(|b| *b == 0) {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

pub fn detect_distro() -> String {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-l", "-q"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            let text = decode_wsl_output(&out.stdout);
            for line in text.lines() {
                let line = line.trim().trim_matches('\0');
                if !line.is_empty() {
                    return line.to_string();
                }
            }
        }
        "Ubuntu".into()
    }
    #[cfg(not(windows))]
    {
        "local".into()
    }
}

pub fn resolve_agy(distro: &str, override_bin: &str) -> Result<String, String> {
    if !override_bin.trim().is_empty() {
        return Ok(override_bin.trim().to_string());
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args([
            "-d",
            distro,
            "-e",
            "bash",
            "-lc",
            "command -v agy || true",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("cannot run wsl.exe: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            return Ok(line.to_string());
        }
        Err("agy executable not found inside WSL. Install it in the distro or set agyBin in settings.".into())
    }
    #[cfg(not(windows))]
    {
        let out = std::process::Command::new("sh")
            .args(["-lc", "command -v agy || true"])
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            return Ok(line.to_string());
        }
        Err("agy executable not found in PATH".into())
    }
}

pub fn resolve_agy_switch(distro: &str, override_bin: &str) -> Result<String, String> {
    if !override_bin.trim().is_empty() {
        return Ok(override_bin.trim().to_string());
    }
    let script = r#"command -v agy-switch 2>/dev/null || { [ -x "$HOME/bin/agy-switch" ] && echo "$HOME/bin/agy-switch"; }"#;
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-d", distro, "-e", "bash", "-lc", script]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("cannot run wsl.exe: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            return Ok(line.to_string());
        }
        Err("agy-switch not found inside WSL. Install it or set agySwitchBin in settings.".into())
    }
    #[cfg(not(windows))]
    {
        let out = std::process::Command::new("sh")
            .args(["-lc", script])
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            return Ok(line.to_string());
        }
        Err("agy-switch not found in PATH".into())
    }
}

pub fn spawn_acp(
    distro: &str,
    cwd: &str,
    agy: &str,
    extra_args: &[String],
) -> Result<tokio::process::Child, String> {
    #[cfg(windows)]
    {
        let mut cmd = tokio::process::Command::new("wsl.exe");
        cmd.args([
            "-d",
            distro,
            "-e",
            "bash",
            "-lc",
            BASH_EXEC,
            "bash",
            cwd,
            agy,
            "acp",
        ]);
        cmd.args(extra_args);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| format!("failed to spawn wsl agy acp: {e}"))
    }
    #[cfg(not(windows))]
    {
        let mut cmd = tokio::process::Command::new(agy);
        cmd.arg("acp").args(extra_args);
        cmd.current_dir(cwd);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn().map_err(|e| format!("failed to spawn agy acp: {e}"))
    }
}

pub struct CliOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_agy_cli(
    distro: &str,
    cwd: &str,
    agy: &str,
    args: &[String],
) -> Result<CliOutput, String> {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args([
            "-d",
            distro,
            "-e",
            "bash",
            "-lc",
            BASH_EXEC,
            "bash",
            cwd,
            agy,
        ]);
        cmd.args(args);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("wsl.exe failed: {e}"))?;
        Ok(CliOutput {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
    #[cfg(not(windows))]
    {
        let mut cmd = std::process::Command::new(agy);
        cmd.args(args);
        if !cwd.is_empty() {
            cmd.current_dir(cwd);
        }
        let out = cmd.output().map_err(|e| format!("failed to run agy: {e}"))?;
        Ok(CliOutput {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
}

/// Run a bash script inside WSL (Windows) or locally (Linux dev). Extra args become $1, $2...
pub fn bash_command(distro: &str, script: &str, args: &[String]) -> std::process::Command {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-d", distro, "-e", "bash", "-lc", script, "bash"]);
        cmd.args(args);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        let _ = distro;
        let mut cmd = std::process::Command::new("bash");
        cmd.args(["-lc", script, "bash"]);
        cmd.args(args);
        cmd.process_group(0);
        cmd
    }
}

pub fn run_bash_script(distro: &str, script: &str, args: &[String]) -> Result<CliOutput, String> {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-d", distro, "-e", "bash", "-lc", script, "bash"]);
        cmd.args(args);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("wsl.exe failed: {e}"))?;
        Ok(CliOutput {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        let mut cmd = std::process::Command::new("bash");
        cmd.args(["-lc", script, "bash"]);
        cmd.args(args);
        let out = cmd.output().map_err(|e| format!("bash failed: {e}"))?;
        Ok(CliOutput {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
}

fn b64_encode(bytes: &[u8]) -> String {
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

/// Write a file inside WSL atomically with mode 0600 (used for OAuth tokens and settings.json).
/// On Windows, content is streamed over stdin (not argv) to avoid command-line limits and
/// exposing sensitive payloads in process arguments.
pub fn write_secure_text(distro: &str, linux_path: &str, content: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let script = r#"set -e
[ ! -L "$1" ] || { echo "refusing to write symlink: $1" >&2; exit 2; }
if [ -e "$1" ] && [ ! -f "$1" ]; then echo "refusing to write non-regular file: $1" >&2; exit 2; fi
dir="$(dirname "$1")"
mkdir -p "$dir"
umask 077
tmp="$(mktemp "$dir/.agy-tmp.XXXXXX")"
trap 'rm -f "$tmp"' EXIT
cat > "$tmp"
chmod 600 "$tmp"
mv -f "$tmp" "$1"
"#;
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-d", distro, "-e", "bash", "-lc", script, "bash", linux_path]);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = cmd.spawn().map_err(|e| format!("wsl.exe failed: {e}"))?;
        let stdin = child.stdin.take();
        let payload = content.to_string();
        let writer = std::thread::spawn(move || -> std::io::Result<()> {
            if let Some(mut stdin) = stdin {
                use std::io::Write;
                stdin.write_all(payload.as_bytes())?;
                stdin.flush()?;
            }
            Ok(())
        });
        let out = child
            .wait_with_output()
            .map_err(|e| format!("wsl.exe failed: {e}"))?;
        let write_res = writer
            .join()
            .map_err(|_| "stdin writer thread panicked".to_string())?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            return Err(format!(
                "failed to write {linux_path}: {}",
                if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                }
            ));
        }
        write_res.map_err(|e| format!("failed to stream content to {linux_path}: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        use std::sync::atomic::{AtomicU64, Ordering};
        static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);
        let _ = distro;
        let path = std::path::Path::new(linux_path);
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing to write symlink: {linux_path}"));
            }
            if !meta.is_file() {
                return Err(format!("refusing to write non-regular file: {linux_path}"));
            }
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("invalid path: {linux_path}"))?;
        let mut last_err: Option<std::io::Error> = None;
        let mut created: Option<(std::path::PathBuf, std::fs::File)> = None;
        for _ in 0..8 {
            let seq = WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = parent.join(format!(
                ".{file_name}.{}.{}.tmp",
                std::process::id(),
                seq
            ));
            match std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)
            {
                Ok(f) => {
                    created = Some((tmp, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    last_err = Some(e);
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        let (tmp, mut f) = created.ok_or_else(|| {
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "failed to create temp file".to_string())
        })?;
        let write_res: Result<(), String> = (|| {
            f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
            f.flush().map_err(|e| e.to_string())?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        drop(f);
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }
}

/// Read a small UTF-8 file inside WSL without following symlinks.
/// Returns `Ok(None)` when the file does not exist.
pub fn read_secure_text(distro: &str, linux_path: &str) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let script = r#"if [ -L "$1" ]; then echo "refusing to read symlink: $1" >&2; exit 2; fi
if [ ! -e "$1" ]; then exit 44; fi
if [ ! -f "$1" ]; then echo "refusing to read non-regular file: $1" >&2; exit 2; fi
cat -- "$1"
"#;
        let out = run_bash_script(distro, script, &[linux_path.to_string()])?;
        if out.code == 44 {
            return Ok(None);
        }
        if out.code != 0 {
            let stderr = out.stderr.trim();
            let stdout = out.stdout.trim();
            return Err(format!(
                "failed to read {linux_path}: {}",
                if !stderr.is_empty() { stderr } else { stdout }
            ));
        }
        Ok(Some(out.stdout))
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        let path = std::path::Path::new(linux_path);
        match std::fs::symlink_metadata(path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!("refusing to read symlink: {linux_path}"));
                }
                if !meta.is_file() {
                    return Err(format!("refusing to read non-regular file: {linux_path}"));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        std::fs::read_to_string(path).map(Some).map_err(|e| e.to_string())
    }
}

pub fn wsl_home(distro: &str) -> String {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args([
            "-d",
            distro,
            "-e",
            "bash",
            "-lc",
            "printf %s \"$HOME\"",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !home.is_empty() {
                return home;
            }
        }
        "/".into()
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        std::env::var("HOME").unwrap_or_else(|_| "/".into())
    }
}

pub fn to_host_path(distro: &str, linux_path: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let rest = linux_path.trim_start_matches('/').replace('/', "\\");
        PathBuf::from(format!("\\\\wsl.localhost\\{distro}\\{rest}"))
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        PathBuf::from(linux_path)
    }
}

pub fn list_project_files(distro: &str, cwd: &str) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        let script = r#"cd "$1" || exit 90
if command -v rg >/dev/null 2>&1; then
  rg --files --hidden --no-ignore -g '!.git/**' -g '!node_modules/**' -g '!vendor/**' -g '!dist/**' -g '!storage/**' 2>/dev/null
else
  find . -type f -not -path './.git/*' -not -path './node_modules/*' -not -path './vendor/*' -not -path './dist/*' 2>/dev/null | sed 's|^\./||'
fi"#;
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-d", distro, "-e", "bash", "-lc", script, "bash", cwd]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        let rg = std::process::Command::new("rg")
            .args([
                "--files",
                "--hidden",
                "--no-ignore",
                "-g",
                "!.git/**",
                "-g",
                "!node_modules/**",
                "-g",
                "!vendor/**",
                "-g",
                "!dist/**",
                "-g",
                "!storage/**",
            ])
            .current_dir(cwd)
            .output();
        if let Ok(out) = rg {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                return Ok(text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect());
            }
        }
        let out = std::process::Command::new("find")
            .args([".", "-type", "f", "-not", "-path", "./.git/*"])
            .current_dir(cwd)
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(text
            .lines()
            .map(|l| l.trim_start_matches("./"))
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }
}

#[cfg(windows)]
fn win_quote_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".into();
    }
    if !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            out.push_str(&"\\".repeat(backslashes));
            out.push_str("\\\"");
            backslashes = 0;
        } else {
            if backslashes > 0 {
                out.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
            }
            out.push(ch);
        }
    }
    out.push_str(&"\\".repeat(backslashes));
    out.push('"');
    out
}

#[cfg(windows)]
fn shell_execute(operation: &str, file: &str, params: Option<&str>) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let op = wide(operation);
    let file_w = wide(file);
    let params_w = params.map(wide);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file_w.as_ptr(),
            params_w
                .as_ref()
                .map_or(std::ptr::null(), |v| v.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code <= 32 {
        Err(format!("Windows shell execute failed (code {code})"))
    } else {
        Ok(())
    }
}

pub fn open_login_terminal(distro: &str, agy: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let params = format!(
            "-d {} -e {} login",
            win_quote_arg(distro),
            win_quote_arg(agy)
        );
        shell_execute("open", "wsl.exe", Some(&params))
    }
    #[cfg(not(windows))]
    {
        let _ = (distro, agy);
        Err("Login window is only available in the Windows app. Run `agy login` in a terminal.".into())
    }
}

pub fn notify(title: &str, body: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let title = title.replace('\'', "''");
        let body = body.replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $n = New-Object System.Windows.Forms.NotifyIcon; $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; $n.ShowBalloonTip(5000, '{title}', '{body}', [System.Windows.Forms.ToolTipIcon]::Info); Start-Sleep -Seconds 1; $n.Dispose()"
        );
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &script]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
        Ok(())
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("only http(s) urls are allowed".into());
    }
    #[cfg(windows)]
    {
        shell_execute("open", url, None)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn open_in_host(distro: &str, linux_path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let path = to_host_path(distro, linux_path);
        let is_dir = path.is_dir();
        let path_str = path.to_string_lossy().to_string();
        let mut cmd = std::process::Command::new("cmd.exe");
        if is_dir {
            cmd.args(["/C", "explorer.exe", &path_str]);
        } else {
            cmd.args(["/C", "start", "", &path_str]);
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        std::process::Command::new("xdg-open")
            .arg(linux_path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
