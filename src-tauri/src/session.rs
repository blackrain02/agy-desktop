use serde::Serialize;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn uid() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub thought_level: Option<String>,
    pub models: Vec<Value>,
    pub modes: Vec<Value>,
    pub config_options: Vec<Value>,
    pub messages: Vec<Value>,
    pub commands: Vec<Value>,
    pub usage: Option<Value>,
    pub running: bool,
    pub stop_reason: Option<String>,
    pub error: Option<String>,
    pub tier: Option<Value>,
    pub agent: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl SessionSnapshot {
    pub fn new(session_id: String, cwd: String, agent: Option<String>) -> Self {
        let now = now_ms();
        Self {
            session_id,
            cwd,
            title: String::new(),
            model: None,
            mode: None,
            thought_level: None,
            models: Vec::new(),
            modes: Vec::new(),
            config_options: Vec::new(),
            messages: Vec::new(),
            commands: Vec::new(),
            usage: None,
            running: false,
            stop_reason: None,
            error: None,
            tier: None,
            agent,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn apply_result(&mut self, result: &Value) {
        if let Some(models) = result.get("models") {
            if let Some(arr) = models.get("availableModels").and_then(Value::as_array) {
                self.models = arr.clone();
            }
            if let Some(cur) = models.get("currentModelId").and_then(Value::as_str) {
                self.model = Some(cur.to_string());
            }
        }
        if let Some(modes) = result.get("modes") {
            if let Some(arr) = modes.get("availableModes").and_then(Value::as_array) {
                self.modes = arr.clone();
            }
            if let Some(cur) = modes.get("currentModeId").and_then(Value::as_str) {
                self.mode = Some(cur.to_string());
            }
        }
        if let Some(arr) = result.get("configOptions").and_then(Value::as_array) {
            self.config_options = arr.clone();
            self.derive_from_config_options();
        }
        if let Some(tier) = result.pointer("/_meta/antigravity/tier") {
            self.tier = Some(tier.clone());
        }
        self.updated_at = now_ms();
    }

    pub fn derive_from_config_options(&mut self) {
        let mut base_model: Option<String> = None;
        let mut thought: Option<String> = None;
        let mut mode: Option<String> = None;
        for opt in &self.config_options {
            let id = opt.get("id").and_then(Value::as_str).unwrap_or("");
            let category = opt.get("category").and_then(Value::as_str).unwrap_or("");
            let current = opt.get("currentValue").and_then(Value::as_str);
            if id == "thought_level" || category == "thought_level" {
                thought = current.map(str::to_string);
            } else if id == "mode" || category == "mode" {
                mode = current.map(str::to_string);
            } else if id == "model" || category == "model" {
                base_model = current.map(str::to_string);
            }
        }
        if let Some(t) = thought.clone() {
            self.thought_level = Some(t);
        }
        if let Some(m) = mode {
            self.mode = Some(m);
        }
        if let (Some(base), Some(level)) = (base_model, thought) {
            let full = format!("{base}-{level}");
            let exists = self
                .models
                .iter()
                .any(|m| m.get("modelId").and_then(Value::as_str) == Some(full.as_str()));
            self.model = Some(if exists { full } else { base });
        }
    }

    fn set_config_option_current(&mut self, matcher: &dyn Fn(&Value) -> bool, value: &str) {
        for opt in self.config_options.iter_mut() {
            if matcher(opt) {
                if let Some(obj) = opt.as_object_mut() {
                    obj.insert("currentValue".to_string(), json!(value));
                }
            }
        }
    }

    pub fn set_model_local(&mut self, full: &str) {
        let thought_levels: Vec<String> = self
            .config_options
            .iter()
            .find(|o| {
                o.get("id").and_then(Value::as_str) == Some("thought_level")
                    || o.get("category").and_then(Value::as_str) == Some("thought_level")
            })
            .and_then(|o| o.get("options").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("value").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();

        let mut base = full.to_string();
        let mut level: Option<String> = None;
        for lvl in &thought_levels {
            let suffix = format!("-{lvl}");
            if full.ends_with(&suffix) && full.len() > suffix.len() {
                base = full[..full.len() - suffix.len()].to_string();
                level = Some(lvl.clone());
                break;
            }
        }
        self.model = Some(full.to_string());
        self.set_config_option_current(
            &|o| {
                o.get("id").and_then(Value::as_str) == Some("model")
                    || o.get("category").and_then(Value::as_str) == Some("model")
            },
            &base,
        );
        if let Some(lvl) = level {
            self.thought_level = Some(lvl.clone());
            self.set_config_option_current(
                &|o| {
                    o.get("id").and_then(Value::as_str) == Some("thought_level")
                        || o.get("category").and_then(Value::as_str) == Some("thought_level")
                },
                &lvl,
            );
        }
        self.updated_at = now_ms();
    }

    pub fn set_mode_local(&mut self, mode: &str) {
        self.mode = Some(mode.to_string());
        self.set_config_option_current(
            &|o| {
                o.get("id").and_then(Value::as_str) == Some("mode")
                    || o.get("category").and_then(Value::as_str) == Some("mode")
            },
            mode,
        );
        let updated = self.mode.clone();
        if let Some(m) = updated {
            if self.modes.iter().all(|x| x.get("id").and_then(Value::as_str) != Some(m.as_str())) {
                // keep as is; modes list comes from session/new
            }
        }
        self.updated_at = now_ms();
    }

    pub fn set_thought_local(&mut self, level: &str) {
        self.thought_level = Some(level.to_string());
        self.set_config_option_current(
            &|o| {
                o.get("id").and_then(Value::as_str) == Some("thought_level")
                    || o.get("category").and_then(Value::as_str) == Some("thought_level")
            },
            level,
        );
        let base = self
            .config_options
            .iter()
            .find(|o| {
                o.get("id").and_then(Value::as_str) == Some("model")
                    || o.get("category").and_then(Value::as_str) == Some("model")
            })
            .and_then(|o| o.get("currentValue").and_then(Value::as_str))
            .map(str::to_string);
        if let Some(base) = base {
            let full = format!("{base}-{level}");
            let exists = self
                .models
                .iter()
                .any(|m| m.get("modelId").and_then(Value::as_str) == Some(full.as_str()));
            self.model = Some(if exists { full } else { base });
        }
        self.updated_at = now_ms();
    }

    pub fn push_user_message(&mut self, text: String, blocks: Vec<Value>) {
        let msg = json!({
            "id": uid(),
            "role": "user",
            "text": text,
            "blocks": blocks,
            "parts": [],
            "createdAt": now_ms(),
        });
        self.messages.push(msg);
        self.updated_at = now_ms();
    }

    pub fn begin_assistant_turn(&mut self) {
        let msg = json!({
            "id": uid(),
            "role": "assistant",
            "text": "",
            "blocks": [],
            "parts": [],
            "createdAt": now_ms(),
        });
        self.messages.push(msg);
    }

    fn ensure_assistant_message(&mut self) {
        let last_role = self
            .messages
            .last()
            .and_then(|m| m.get("role"))
            .and_then(Value::as_str);
        if last_role != Some("assistant") {
            self.begin_assistant_turn();
        }
    }

    fn push_text_part(&mut self, kind: &str, delta: &str) {
        self.ensure_assistant_message();
        let Some(last) = self.messages.last_mut() else { return };
        let parts = last
            .as_object_mut()
            .and_then(|o| o.get_mut("parts"))
            .and_then(Value::as_array_mut);
        let Some(parts) = parts else { return };
        if let Some(last_part) = parts.last_mut() {
            if last_part.get("type").and_then(Value::as_str) == Some(kind) {
                let current = last_part
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Some(obj) = last_part.as_object_mut() {
                    obj.insert("text".to_string(), json!(format!("{current}{delta}")));
                }
                return;
            }
        }
        parts.push(json!({"id": uid(), "type": kind, "text": delta}));
    }

    fn push_user_chunk(&mut self, text: &str) {
        let last_is_user = self
            .messages
            .last()
            .and_then(|m| m.get("role"))
            .and_then(Value::as_str)
            == Some("user");
        if last_is_user {
            if let Some(last) = self.messages.last_mut() {
                let current = last.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(obj) = last.as_object_mut() {
                    obj.insert("text".to_string(), json!(format!("{current}{text}")));
                }
            }
        } else {
            let msg = json!({
                "id": uid(),
                "role": "user",
                "text": text,
                "blocks": [{"type": "text", "text": text}],
                "parts": [],
                "createdAt": now_ms(),
            });
            self.messages.push(msg);
        }
    }

    fn merge_tool_part(&mut self, update: &Value) {
        self.ensure_assistant_message();
        let tool_call_id = update
            .get("toolCallId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut data = update.clone();
        if let Some(obj) = data.as_object_mut() {
            obj.remove("sessionUpdate");
        }
        for msg in self.messages.iter_mut().rev() {
            if msg.get("role").and_then(Value::as_str) != Some("assistant") {
                continue;
            }
            let Some(parts) = msg.get_mut("parts").and_then(Value::as_array_mut) else {
                continue;
            };
            for part in parts.iter_mut().rev() {
                if part.get("type").and_then(Value::as_str) == Some("tool")
                    && part.get("toolCallId").and_then(Value::as_str) == Some(tool_call_id.as_str())
                {
                    if let (Some(dst), Some(src)) = (part.as_object_mut(), data.as_object()) {
                        for (k, v) in src {
                            dst.insert(k.clone(), v.clone());
                        }
                    }
                    return;
                }
            }
        }
        let parts = self
            .messages
            .last_mut()
            .and_then(|m| m.get_mut("parts"))
            .and_then(Value::as_array_mut);
        if let Some(parts) = parts {
            let mut part = data;
            if let Some(obj) = part.as_object_mut() {
                obj.insert("id".to_string(), json!(uid()));
                obj.insert("type".to_string(), json!("tool"));
            }
            parts.push(part);
        }
    }

    fn set_plan(&mut self, entries: Value) {
        self.ensure_assistant_message();
        let parts = self
            .messages
            .last_mut()
            .and_then(|m| m.get_mut("parts"))
            .and_then(Value::as_array_mut);
        let Some(parts) = parts else { return };
        if let Some(plan) = parts
            .iter_mut()
            .find(|p| p.get("type").and_then(Value::as_str) == Some("plan"))
        {
            if let Some(obj) = plan.as_object_mut() {
                obj.insert("entries".to_string(), entries);
            }
        } else {
            parts.push(json!({"id": uid(), "type": "plan", "entries": entries}));
        }
    }

    pub fn add_error(&mut self, message: &str) {
        self.ensure_assistant_message();
        if let Some(parts) = self
            .messages
            .last_mut()
            .and_then(|m| m.get_mut("parts"))
            .and_then(Value::as_array_mut)
        {
            parts.push(json!({"id": uid(), "type": "error", "message": message}));
        }
        self.error = Some(message.to_string());
        self.updated_at = now_ms();
    }

    pub fn apply_update(&mut self, update: &Value) {
        let kind = update
            .get("sessionUpdate")
            .and_then(Value::as_str)
            .unwrap_or("");
        match kind {
            "user_message_chunk" => {
                if let Some(text) = content_text(update) {
                    self.push_user_chunk(&text);
                }
            }
            "agent_message_chunk" => {
                if let Some(text) = content_text(update) {
                    self.push_text_part("text", &text);
                }
            }
            "agent_thought_chunk" => {
                if let Some(text) = content_text(update) {
                    self.push_text_part("thought", &text);
                }
            }
            "tool_call" | "tool_call_update" => {
                self.merge_tool_part(update);
            }
            "plan" => {
                if let Some(entries) = update.get("entries") {
                    self.set_plan(entries.clone());
                }
            }
            "available_commands_update" => {
                if let Some(arr) = update.get("availableCommands").and_then(Value::as_array) {
                    self.commands = arr.clone();
                }
            }
            "session_info_update" => {
                if let Some(title) = update.get("title").and_then(Value::as_str) {
                    self.title = title.to_string();
                }
            }
            "usage_update" => {
                let mut u = json!({
                    "used": update.get("used").cloned().unwrap_or(Value::Null),
                    "size": update.get("size").cloned().unwrap_or(Value::Null),
                });
                if let Some(turn) = update.pointer("/_meta/antigravity/turnUsage") {
                    u["turnUsage"] = turn.clone();
                }
                self.usage = Some(u);
            }
            "config_option_update" => {
                if let Some(arr) = update.get("configOptions").and_then(Value::as_array) {
                    self.config_options = arr.clone();
                    self.derive_from_config_options();
                }
            }
            "current_mode_update" => {
                if let Some(mode) = update.get("currentModeId").and_then(Value::as_str) {
                    self.set_mode_local(mode);
                }
            }
            _ => {}
        }
        self.updated_at = now_ms();
    }
}

fn content_text(update: &Value) -> Option<String> {
    let content = update.get("content")?;
    if content.get("type").and_then(Value::as_str) == Some("text") {
        return content.get("text").and_then(Value::as_str).map(str::to_string);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducer_groups_chunks_and_tools() {
        let mut snap = SessionSnapshot::new("s1".into(), "/tmp".into(), None);
        snap.push_user_message("hi".into(), vec![]);
        snap.begin_assistant_turn();
        snap.apply_update(&json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"think "}}));
        snap.apply_update(&json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"more"}}));
        snap.apply_update(&json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello "}}));
        snap.apply_update(&json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"world"}}));
        snap.apply_update(&json!({"sessionUpdate":"tool_call","toolCallId":"c1","name":"run_command","status":"in_progress","rawInput":{"CommandLine":"sleep 1"}}));
        snap.apply_update(&json!({"sessionUpdate":"tool_call_update","toolCallId":"c1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"done"}}]}));
        let assistant = &snap.messages[1];
        let parts = assistant["parts"].as_array().unwrap();
        assert_eq!(parts[0]["type"], "thought");
        assert_eq!(parts[0]["text"], "think more");
        assert_eq!(parts[1]["type"], "text");
        assert_eq!(parts[1]["text"], "hello world");
        assert_eq!(parts[2]["type"], "tool");
        assert_eq!(parts[2]["status"], "completed");
        assert_eq!(parts[2]["rawInput"]["CommandLine"], "sleep 1");
        assert_eq!(parts[2]["content"][0]["content"]["text"], "done");
    }

    #[test]
    fn config_options_derivation_sets_model() {
        let mut snap = SessionSnapshot::new("s1".into(), "/tmp".into(), None);
        snap.models = vec![
            json!({"modelId":"gemini-helium-low","name":"Helium Low"}),
            json!({"modelId":"gemini-4-hydrogen-high","name":"Hydrogen High"}),
        ];
        snap.apply_update(&json!({
            "sessionUpdate":"config_option_update",
            "configOptions":[
                {"id":"model","category":"model","currentValue":"gemini-4-hydrogen"},
                {"id":"thought_level","category":"thought_level","currentValue":"high"},
                {"id":"mode","category":"mode","currentValue":"auto"}
            ]
        }));
        assert_eq!(snap.model.as_deref(), Some("gemini-4-hydrogen-high"));
        assert_eq!(snap.thought_level.as_deref(), Some("high"));
        assert_eq!(snap.mode.as_deref(), Some("auto"));
    }
}
