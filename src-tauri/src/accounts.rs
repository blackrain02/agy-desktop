use crate::state::{AppState, Workspace};
use crate::wsl;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

impl AppState {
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
        // Write to a sibling temp file and rename so manifest/cache writes are atomic.
        let tmp = host.with_extension("tmp-write");
        if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &host).is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(&host, text).map_err(|e| format!("cannot write {linux_path}: {e}"))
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

    pub(crate) fn resolve_account_key(manifest: &Value, identifier: &str) -> Option<String> {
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

    /// Persist a token refreshed by a running `agy` process (e.g. during normal
    /// usage) back into the saved account file of the currently active account.
    fn token_identity(data: &Value) -> Option<String> {
        data.get("id_token_email")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| AppState::email_from_token(data))
    }

    fn sync_active_saved_token(&self, manifest: &Value) {
        let Some(active_key) = manifest
            .get("__active__")
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
        else {
            return;
        };
        let Some(live) = self.read_active_token() else {
            return;
        };
        let dest = self.account_token_path(manifest, active_key);
        let Some(existing) = self.read_linux_json(&dest) else {
            return;
        };
        // If the live token belongs to a different account (e.g. logged in externally via
        // `agy login` without saving it), do not overwrite the saved account's token.
        // Fail closed: only overwrite the saved token when both identities are known and match.
        let (Some(live_id), Some(saved_id)) =
            (Self::token_identity(&live), Self::token_identity(&existing))
        else {
            if std::env::var("AGY_DESKTOP_DEBUG").is_ok() {
                eprintln!("[accounts] skipping token write-back: cannot verify account identity");
            }
            return;
        };
        if live_id != saved_id {
            return;
        }
        if let Ok(text) = serde_json::to_string_pretty(&live) {
            let _ = wsl::write_secure_text(&self.distro, &dest, &text);
        }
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
        let _guard = self.accounts_lock.lock().await;
        let mut manifest = self.read_manifest();
        let key = Self::resolve_account_key(&manifest, name)
            .ok_or_else(|| format!("Account '{name}' not found"))?;
        self.sync_active_saved_token(&manifest);
        self.activate_account(&mut manifest, &key)?;
        self.write_manifest(&manifest)?;
        self.reset_workspaces().await;
        *self.status_cache.lock().await = None;
        self.emit(json!({"type": "accounts/changed", "reason": "switch", "active": key, "reset": true}));
        Ok(json!({"ok": true, "active": key, "output": format!("Switched to: {key}")}))
    }

    pub async fn accounts_save(self: &Arc<Self>, name: Option<String>) -> Result<Value, String> {
        let _guard = self.accounts_lock.lock().await;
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
        if safe.trim().is_empty() || safe.trim_matches('.').is_empty() {
            return Err("Invalid account label".into());
        }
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
        let _guard = self.accounts_lock.lock().await;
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
        let _guard = self.accounts_lock.lock().await;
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
        let active_key = manifest.get("__active__").and_then(Value::as_str).map(str::to_string);
        for (key, value) in results {
            if Some(&key) == active_key.as_ref() && value.get("error").is_none() {
                let saved_path = self.account_token_path(&manifest, &key);
                if let Some(token) = self.read_linux_json(&saved_path) {
                    let _ = self.sync_token_to_paths(&token);
                }
            }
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
        let _guard = self.accounts_lock.lock().await;
        for p in self.token_paths_linux() {
            let _ = std::fs::remove_file(wsl::to_host_path(&self.distro, &p));
        }
        self.invalidate_quota_cache();
        self.reset_workspaces().await;
        *self.status_cache.lock().await = None;
        self.emit(json!({"type": "accounts/changed", "reason": "logout", "reset": true}));
        Ok(json!({"ok": true, "output": "Logged out. Run agy login with your new account."}))
    }

}

fn parse_usage_output(stdout: &str) -> Result<Value, String> {
    let root: Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("invalid usage response: {e}"))?;
    if let Some(status) = root.get("status").and_then(Value::as_str) {
        if status != "SUCCESS" {
            let msg = root
                .get("response")
                .and_then(Value::as_str)
                .unwrap_or(status)
                .trim()
                .to_string();
            return Err(format!("usage request failed: {msg}"));
        }
    }
    let groups = root
        .pointer("/command/data/groups")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if groups.is_empty() {
        return Err("usage response contained no quota groups".into());
    }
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

fn fetch_account_usage_blocking(distro: &str, agy: &str, token_path: &str) -> Result<Value, String> {
    let script = r#"set -e
agy="$1"
src="$2"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/.gemini/antigravity-cli"
cp "$src" "$tmp/.gemini/antigravity-cli/antigravity-oauth-token"
chmod 600 "$tmp/.gemini/antigravity-cli/antigravity-oauth-token"
set +e
HOME="$tmp" timeout 20 "$agy" -p /usage --output-format json
status=$?
set -e
refreshed="$tmp/.gemini/antigravity-cli/antigravity-oauth-token"
if [ -s "$refreshed" ] && ! cmp -s "$refreshed" "$src" && grep -q '"access_token"' "$refreshed" 2>/dev/null; then
  cp "$refreshed" "$src"
  chmod 600 "$src"
fi
exit "$status"
"#;
    let args = vec![agy.to_string(), token_path.to_string()];
    let out = wsl::run_bash_script(distro, script, &args)?;
    let stdout = out.stdout.trim();
    // WSL sometimes reports a non-zero wrapper exit even though agy printed the complete
    // JSON payload successfully. Prefer parsing valid stdout before treating it as an error.
    if let Ok(parsed) = parse_usage_output(stdout) {
        return Ok(parsed);
    }
    if out.code != 0 && stdout.is_empty() {
        let msg = if !out.stderr.trim().is_empty() {
            out.stderr.trim().to_string()
        } else {
            format!("usage fetch failed (code {})", out.code)
        };
        return Err(msg);
    }
    parse_usage_output(stdout).map_err(|e| {
        if !out.stderr.trim().is_empty() {
            format!("{e}: {}", out.stderr.trim())
        } else {
            e
        }
    })
}

#[cfg(test)]
mod tests {
    use super::parse_usage_output;
    use serde_json::json;

    #[test]
    fn parses_usage_groups_into_stats() {
        let out = r#"{"status":"SUCCESS","command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.9236,"reset_time":"2026-12-29T10:43:50Z"},{"id":"gemini-5h","window":"5h","remaining_fraction":0.7273,"reset_time":"2026-12-27T11:42:05Z"}]}]}}}"#;
        let stats = parse_usage_output(out).expect("parse");
        assert_eq!(stats["gemini_weekly"], json!([92, "2026-12-29T10:43:50Z"]));
        assert_eq!(stats["gemini_5h"], json!([72, "2026-12-27T11:42:05Z"]));
    }

    #[test]
    fn reports_usage_errors_and_missing_groups() {
        assert!(parse_usage_output("not json").is_err());
        let failed = r#"{"status":"ERROR","response":"quota unavailable"}"#;
        assert!(parse_usage_output(failed).unwrap_err().contains("quota unavailable"));
        let empty = r#"{"status":"SUCCESS","command":{"data":{"groups":[]}}}"#;
        assert!(parse_usage_output(empty).is_err());
    }
}
