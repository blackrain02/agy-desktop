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

/// Write a file inside WSL with mode 0600 (used for OAuth token files).
pub fn write_secure_text(distro: &str, linux_path: &str, content: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let script = r#"set -e
mkdir -p "$(dirname "$1")"
umask 077
printf '%s' "$2" | base64 -d > "$1"
chmod 600 "$1"
"#;
        let b64 = b64_encode(content.as_bytes());
        let out = run_bash_script(distro, script, &[linux_path.to_string(), b64])?;
        if out.code != 0 {
            return Err(format!(
                "failed to write {linux_path}: {}",
                if !out.stderr.trim().is_empty() {
                    out.stderr.trim()
                } else {
                    out.stdout.trim()
                }
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(parent) = std::path::Path::new(linux_path).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(linux_path)
            .map_err(|e| e.to_string())?;
        f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        Ok(())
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

pub fn open_login_terminal(distro: &str, agy: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let inner = format!("wsl.exe -d {distro} -e {agy} login");
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args([
            "/C",
            "start",
            "agy login",
            "cmd.exe",
            "/K",
            &inner,
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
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
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/C", "start", "", url]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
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
