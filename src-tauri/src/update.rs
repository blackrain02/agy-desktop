use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::Command;
use std::time::Duration;

const REPO: &str = "blackrain02/agy-desktop";
const RELEASE_ASSET_PREFIX: &str = "https://github.com/blackrain02/agy-desktop/releases/download/";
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

/// Extract the lowercase SHA-256 hex digest for `filename` from a `sha256sum`-style file.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        let name = name.trim_start_matches('*');
        if name == filename
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn validate_release_url(url: &str) -> Result<(), String> {
    if !url.starts_with(RELEASE_ASSET_PREFIX) || url.contains("..") || url.contains(' ') {
        return Err("refusing to download from untrusted URL".into());
    }
    Ok(())
}

pub async fn check_update() -> Result<Value, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let args = vec![
        "-fsSL".to_string(),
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
    let checksums_url = assets
        .iter()
        .find(|a| {
            matches!(
                a.get("name").and_then(Value::as_str),
                Some("SHA256SUMS") | Some("SHA256SUMS.txt")
            )
        })
        .and_then(|a| a.get("browser_download_url"))
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(json!({
        "current": CURRENT_VERSION,
        "latest": latest,
        "updateAvailable": !latest.is_empty() && is_newer(&latest, CURRENT_VERSION),
        "notes": data.get("body").and_then(Value::as_str).unwrap_or(""),
        "releaseUrl": data.get("html_url").and_then(Value::as_str),
        "assetUrl": asset_url,
        "assetSize": asset_size,
        "checksumsUrl": checksums_url,
    }))
}

#[cfg(not(windows))]
fn verify_downloaded_update(_asset_url: &str, _checksums_url: &str) -> Result<(), String> {
    Err("self-update is only supported in the Windows app".into())
}

#[cfg(windows)]
fn verify_downloaded_update(asset_url: &str, checksums_url: &str) -> Result<std::path::PathBuf, String> {
    validate_release_url(asset_url)?;
    validate_release_url(checksums_url)?;
    let checksum_args = vec!["-fsSL".to_string(), checksums_url.to_string()];
    let (code, checksums, err) =
        run_capture("curl", &checksum_args).map_err(|e| e.to_string())?;
    if code != 0 {
        return Err(format!("failed to download SHA256SUMS: {}", err.trim()));
    }
    let expected = parse_sha256sums(&checksums, "agy-desktop.exe")
        .ok_or("SHA256SUMS does not contain an entry for agy-desktop.exe")?;
    let new_exe = std::env::temp_dir().join("agy-desktop-update.exe");
    let args = vec![
        "-fsSL".to_string(),
        "-o".to_string(),
        new_exe.to_string_lossy().to_string(),
        asset_url.to_string(),
    ];
    let (code, _out, err) = run_capture("curl", &args).map_err(|e| e.to_string())?;
    if code != 0 {
        return Err(format!("download failed: {}", err.trim()));
    }
    let bytes = std::fs::read(&new_exe).map_err(|e| format!("cannot read update: {e}"))?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        let _ = std::fs::remove_file(&new_exe);
        return Err(format!(
            "downloaded update failed SHA-256 verification (expected {expected}, got {actual})"
        ));
    }
    Ok(new_exe)
}

pub async fn install_update(asset_url: &str, checksums_url: &str) -> Result<Value, String> {
    validate_release_url(asset_url)?;
    validate_release_url(checksums_url)?;
    #[cfg(not(windows))]
    {
        let _ = (asset_url, checksums_url);
        return Err("self-update is only supported in the Windows app".into());
    }
    #[cfg(windows)]
    {
        let asset_url_owned = asset_url.to_string();
        let checksums_url_owned = checksums_url.to_string();
        let new_exe = tokio::task::spawn_blocking(move || {
            verify_downloaded_update(&asset_url_owned, &checksums_url_owned)
        })
        .await
        .map_err(|e| e.to_string())??;
        let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
        let pid = std::process::id();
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
    use super::{is_newer, parse_sha256sums, validate_release_url};

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.5", "0.2.4"));
        assert!(is_newer("0.3.0", "0.2.9"));
        assert!(!is_newer("0.2.5", "0.2.5"));
        assert!(!is_newer("v0.2.0", "0.2.4"));
        assert!(is_newer("1.0.0", "0.9.9"));
    }

    #[test]
    fn parses_checksums() {
        let sums = "abc  other.zip\n0C45A0CB44B782D34832C59F96C75B83C164612A873D96756C2D1DC922AD6893  agy-desktop.exe\n";
        assert_eq!(
            parse_sha256sums(sums, "agy-desktop.exe").as_deref(),
            Some("0c45a0cb44b782d34832c59f96c75b83c164612a873d96756c2d1dc922ad6893")
        );
        assert_eq!(parse_sha256sums(sums, "missing.exe"), None);
        assert_eq!(parse_sha256sums("nothex  agy-desktop.exe", "agy-desktop.exe"), None);
    }

    #[test]
    fn validates_release_urls() {
        assert!(validate_release_url(
            "https://github.com/blackrain02/agy-desktop/releases/download/v0.4.4/agy-desktop.exe"
        )
        .is_ok());
        assert!(validate_release_url("https://github.com/evil/repo/releases/download/v1/a.exe").is_err());
        assert!(validate_release_url("https://github.com/blackrain02/agy-desktop/releases/download/../x").is_err());
        assert!(validate_release_url("http://example.com/a.exe").is_err());
    }
}
