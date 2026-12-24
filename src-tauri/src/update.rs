use serde_json::{json, Value};
use std::process::Command;
use std::time::Duration;

const REPO: &str = "blackrain02/agy-desktop";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

fn run_capture(program: &str, args: &[String]) -> Result<(i32, String, String), String> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(program);
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new(program);
    cmd.args(args);
    let out = cmd.output().map_err(|e| format!("failed to run {program}: {e}"))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let a = version_parts(latest);
    let b = version_parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

pub async fn check_update() -> Result<Value, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let args = vec![
        "-sL".to_string(),
        "-H".to_string(),
        "User-Agent: agy-desktop".into(),
        "-H".to_string(),
        "Accept: application/vnd.github+json".into(),
        url,
    ];
    let (code, stdout, stderr) = tokio::task::spawn_blocking(move || run_capture("curl", &args))
        .await
        .map_err(|e| e.to_string())??;
    if code != 0 {
        return Err(format!("update check failed: {}", stderr.trim()));
    }
    let data: Value = serde_json::from_str(&stdout)
        .map_err(|e| format!("invalid GitHub response: {e}"))?;
    let latest = data
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let assets = data
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let exe_asset = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("agy-desktop.exe"));
    let asset_url = exe_asset
        .and_then(|a| a.get("browser_download_url"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let asset_size = exe_asset
        .and_then(|a| a.get("size"))
        .and_then(Value::as_u64);
    Ok(json!({
        "current": CURRENT_VERSION,
        "latest": latest,
        "updateAvailable": !latest.is_empty() && is_newer(&latest, CURRENT_VERSION),
        "notes": data.get("body").and_then(Value::as_str).unwrap_or(""),
        "releaseUrl": data.get("html_url").and_then(Value::as_str),
        "assetUrl": asset_url,
        "assetSize": asset_size,
    }))
}

pub async fn install_update(asset_url: &str) -> Result<Value, String> {
    if !asset_url.starts_with("https://github.com/") {
        return Err("refusing to download from untrusted URL".into());
    }
    #[cfg(not(windows))]
    {
        let _ = asset_url;
        return Err("self-update is only supported in the Windows app".into());
    }
    #[cfg(windows)]
    {
        let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
        let pid = std::process::id();
        let temp_dir = std::env::temp_dir();
        let new_exe = temp_dir.join("agy-desktop-update.exe");
        let args = vec![
            "-sL".to_string(),
            "-o".to_string(),
            new_exe.to_string_lossy().to_string(),
            asset_url.to_string(),
        ];
        let (code, _out, err) = tokio::task::spawn_blocking(move || run_capture("curl", &args))
            .await
            .map_err(|e| e.to_string())??;
        if code != 0 {
            return Err(format!("download failed: {}", err.trim()));
        }
        let script = format!(
            "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300; Copy-Item -LiteralPath '{}' -Destination '{}' -Force; Start-Process -FilePath '{}'",
            new_exe.to_string_lossy().replace('\'', "''"),
            exe_path.to_string_lossy().replace('\'', "''"),
            exe_path.to_string_lossy().replace('\'', "''"),
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ]);
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.spawn().map_err(|e| format!("cannot start updater: {e}"))?;
        tokio::time::sleep(Duration::from_millis(200)).await;
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.5", "0.2.4"));
        assert!(is_newer("0.3.0", "0.2.9"));
        assert!(!is_newer("0.2.5", "0.2.5"));
        assert!(!is_newer("v0.2.0", "0.2.4"));
        assert!(is_newer("1.0.0", "0.9.9"));
    }
}
