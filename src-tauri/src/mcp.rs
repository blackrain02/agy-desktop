use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn env_or_headers_array(value: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    match value {
        Some(Value::Object(map)) => {
            for (k, v) in map {
                let val = match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                out.push(json!({"name": k, "value": val}));
            }
        }
        Some(Value::Array(arr)) => {
            for item in arr {
                if let (Some(n), Some(v)) = (
                    item.get("name").and_then(Value::as_str),
                    item.get("value").and_then(Value::as_str),
                ) {
                    out.push(json!({"name": n, "value": v}));
                }
            }
        }
        _ => {}
    }
    out
}

impl AppState {
    fn read_mcp_servers(&self, linux_path: &str) -> Map<String, Value> {
        let host = wsl::to_host_path(&self.distro, linux_path);
        let Ok(text) = std::fs::read_to_string(host) else {
            return Map::new();
        };
        let Ok(data) = serde_json::from_str::<Value>(&text) else {
            return Map::new();
        };
        data.get("mcpServers")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    fn project_mcp_paths(&self, cwd: &str) -> Vec<String> {
        let cwd = cwd.trim_end_matches('/');
        vec![
            format!("{cwd}/.mcp.json"),
            format!("{cwd}/.agents/mcp.json"),
        ]
    }

    fn global_mcp_path(&self) -> String {
        format!(
            "{}/.gemini/config/mcp_config.json",
            self.home.trim_end_matches('/')
        )
    }

    fn merged_mcp_servers(&self, cwd: &str) -> Vec<(String, Value, &'static str, String)> {
        let mut merged: BTreeMap<String, (Value, &'static str, String)> = BTreeMap::new();
        let global_path = self.global_mcp_path();
        for (name, cfg) in self.read_mcp_servers(&global_path) {
            merged.insert(name, (cfg, "global", global_path.clone()));
        }
        for path in self.project_mcp_paths(cwd) {
            let host = wsl::to_host_path(&self.distro, &path);
            if !std::path::Path::new(&host).is_file() {
                continue;
            }
            for (name, cfg) in self.read_mcp_servers(&path) {
                merged.insert(name, (cfg, "project", path.clone()));
            }
        }
        merged
            .into_iter()
            .map(|(name, (cfg, scope, source))| (name, cfg, scope, source))
            .collect()
    }

    /// Build the ACP `mcpServers` array for session/new, session/load and session/fork.
    pub fn acp_mcp_servers(&self, cwd: &str) -> Vec<Value> {
        let mut out = Vec::new();
        for (name, cfg, _scope, _source) in self.merged_mcp_servers(cwd) {
            let url = cfg.get("url").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
            if let Some(url) = url {
                let cfg_type = cfg.get("type").and_then(Value::as_str).unwrap_or("http");
                let kind = if cfg_type == "sse" { "sse" } else { "http" };
                let mut item = json!({"name": name, "type": kind, "url": url});
                let headers = env_or_headers_array(cfg.get("headers"));
                if !headers.is_empty() {
                    item["headers"] = json!(headers);
                }
                out.push(item);
                continue;
            }
            let Some(command) = cfg.get("command").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let args: Vec<String> = cfg
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let mut item = json!({"name": name, "command": command, "args": args});
            let env = env_or_headers_array(cfg.get("env"));
            if !env.is_empty() {
                item["env"] = json!(env);
            }
            out.push(item);
        }
        out
    }

    pub async fn mcp_list(&self, cwd: &str) -> Value {
        let statuses: std::collections::HashMap<String, String> = {
            let cached = self.mcp_status_cache.lock().await.clone();
            match cached {
                Some((at, map)) if at.elapsed() < std::time::Duration::from_secs(12) => map,
                _ => {
                    let mut map = std::collections::HashMap::new();
                    if let Ok(agy) = self.resolve_agy().await {
                        let distro = self.distro.clone();
                        let workdir = if cwd.trim().is_empty() {
                            self.home.clone()
                        } else {
                            cwd.to_string()
                        };
                        let args = vec!["mcp".to_string(), "list".to_string()];
                        if let Ok(Ok(out)) = tokio::task::spawn_blocking(move || {
                            wsl::run_agy_cli(&distro, &workdir, &agy, &args)
                        })
                        .await
                        {
                            if out.code == 0 {
                                for line in out.stdout.lines().skip(1) {
                                    let parts: Vec<&str> = line.split_whitespace().collect();
                                    if parts.len() >= 3 {
                                        map.insert(parts[0].to_string(), parts[2].to_string());
                                    }
                                }
                            }
                        }
                    }
                    *self.mcp_status_cache.lock().await =
                        Some((std::time::Instant::now(), map.clone()));
                    map
                }
            }
        };
        let mut servers: Vec<Value> = Vec::new();
        for (name, cfg, scope, source) in self.merged_mcp_servers(cwd) {
            let url = cfg.get("url").and_then(Value::as_str).unwrap_or("");
            let is_http = !url.trim().is_empty();
            let cfg_type = cfg.get("type").and_then(Value::as_str).unwrap_or("");
            let kind = if is_http {
                if cfg_type == "sse" { "sse" } else { "http" }
            } else {
                "stdio"
            };
            let command = cfg.get("command").and_then(Value::as_str).unwrap_or("");
            let args: Vec<String> = cfg
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let command_line = if is_http {
                url.to_string()
            } else if args.is_empty() {
                command.to_string()
            } else {
                format!("{command} {}", args.join(" "))
            };
            let status = statuses
                .get(&name)
                .cloned()
                .unwrap_or_else(|| "enabled".to_string());
            let enabled = status == "enabled";
            servers.push(json!({
                "name": name,
                "scope": scope,
                "type": kind,
                "command": command,
                "args": args,
                "url": url,
                "commandLine": command_line,
                "sourceFile": source,
                "enabled": enabled,
                "status": status,
            }));
        }
        servers.sort_by(|a, b| {
            let sa = a.get("scope").and_then(Value::as_str).unwrap_or("");
            let sb = b.get("scope").and_then(Value::as_str).unwrap_or("");
            sa.cmp(sb).then_with(|| {
                a.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .cmp(b.get("name").and_then(Value::as_str).unwrap_or(""))
            })
        });
        json!({
            "servers": servers,
            "projectFile": self.project_mcp_paths(cwd).into_iter().next().unwrap_or_default(),
            "globalFile": self.global_mcp_path(),
        })
    }
}
