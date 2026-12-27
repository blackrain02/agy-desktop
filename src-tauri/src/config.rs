use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_PERSIAN_RULES: &str = r#"When you write in Persian, strictly follow modern Persian orthography and style:
- Use Persian ی (U+06CC) and ک (U+06A9); never Arabic ي or ك.
- Never write Arabic letters ة or ؤ; write their Persian forms (ة -> ه, ؤ -> و), for example سوال، موثر.
- Never use هٔ (heh + hamza above) for ezafe. Write a plain ه instead: سهمیه، خانه، برنامه. Do not put any diacritic on ه.
- The only allowed diacritic (اعراب) is fathatan ً, as in واقعاً، معمولاً، حتماً. Do not use َ ُ ِ ّ ٌ ٍ anywhere else.
- Avoid the letter ء in new text; only established words such as جزء، امضاء، شیء are exceptions. ئ is fine (مسئله).
- Use ZWNJ (نیم‌فاصله) correctly: می‌شود، می‌کنم، خانه‌ها، برنامه‌ای، بی‌خبر.
- Write natural, fluent, professional Persian. Keep code, shell commands, file paths, identifiers, URLs and technical terms in English and LTR; do not translate them.
- Do not answer in Arabic or Dari; use standard Iranian Persian unless the user asks otherwise."#;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_projects")]
    pub projects: Vec<String>,
    #[serde(default)]
    pub active_project: Option<String>,
    #[serde(default = "default_distro")]
    pub wsl_distro: String,
    #[serde(default)]
    pub agy_bin: String,
    #[serde(default)]
    pub agy_switch_bin: String,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_mode: Option<String>,
    #[serde(default)]
    pub default_thought_level: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default = "default_true")]
    pub persian_rules_enabled: bool,
    #[serde(default = "default_rules")]
    pub persian_rules: String,
    #[serde(default = "default_true")]
    pub normalize_persian: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default)]
    pub dangerously_skip_permissions: bool,
    #[serde(default)]
    pub pinned_sessions: Vec<String>,
    #[serde(default)]
    pub session_titles: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default = "default_voice_language")]
    pub voice_language: String,
    #[serde(default = "default_voice_max_seconds")]
    pub voice_max_seconds: u32,
    #[serde(default)]
    pub voice_input_device: Option<String>,
    #[serde(default)]
    pub voice_push_to_talk: bool,
    #[serde(default = "default_queued_messages")]
    pub queued_messages: String,
    #[serde(default)]
    pub close_to_tray: bool,
    #[serde(default)]
    pub sandbox_enabled: bool,
    #[serde(default)]
    pub extra_dirs: Vec<String>,
    #[serde(default = "default_true")]
    pub include_default_customizations: bool,
    #[serde(default = "default_true")]
    pub ide_mcp_enabled: bool,
}

fn default_queued_messages() -> String {
    "queue".into()
}

fn default_voice_max_seconds() -> u32 {
    120
}

fn default_voice_language() -> String {
    "fa".into()
}

fn default_language() -> String {
    "en".into()
}
fn default_projects() -> Vec<String> {
    Vec::new()
}
fn default_distro() -> String {
    "auto".into()
}
fn default_true() -> bool {
    true
}
fn default_rules() -> String {
    DEFAULT_PERSIAN_RULES.into()
}
fn default_theme() -> String {
    "dark".into()
}
fn default_font_size() -> u32 {
    15
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "en".into(),
            projects: default_projects(),
            active_project: None,
            wsl_distro: default_distro(),
            agy_bin: String::new(),
            agy_switch_bin: String::new(),
            default_model: None,
            default_mode: None,
            default_thought_level: None,
            agent: None,
            persian_rules_enabled: true,
            persian_rules: default_rules(),
            normalize_persian: true,
            theme: default_theme(),
            font_size: default_font_size(),
            dangerously_skip_permissions: false,
            pinned_sessions: Vec::new(),
            session_titles: HashMap::new(),
            sound_enabled: true,
            voice_language: default_voice_language(),
            voice_max_seconds: default_voice_max_seconds(),
            voice_input_device: None,
            voice_push_to_talk: false,
            queued_messages: default_queued_messages(),
            close_to_tray: false,
            sandbox_enabled: false,
            extra_dirs: Vec::new(),
            include_default_customizations: true,
            ide_mcp_enabled: true,
        }
    }
}

impl Config {
    pub fn patch(&mut self, patch: &Value) {
        if let Some(v) = patch.get("language").and_then(Value::as_str) {
            self.language = v.to_string();
        }
        if let Some(arr) = patch.get("projects").and_then(Value::as_array) {
            self.projects = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(v) = patch.get("activeProject") {
            self.active_project = v.as_str().map(str::to_string);
        }
        if let Some(v) = patch.get("wslDistro").and_then(Value::as_str) {
            self.wsl_distro = v.to_string();
        }
        if let Some(v) = patch.get("agyBin").and_then(Value::as_str) {
            self.agy_bin = v.to_string();
        }
        if let Some(v) = patch.get("agySwitchBin").and_then(Value::as_str) {
            self.agy_switch_bin = v.to_string();
        }
        if let Some(v) = patch.get("defaultModel") {
            self.default_model = v.as_str().map(str::to_string);
        }
        if let Some(v) = patch.get("defaultMode") {
            self.default_mode = v.as_str().map(str::to_string);
        }
        if let Some(v) = patch.get("defaultThoughtLevel") {
            self.default_thought_level = v.as_str().map(str::to_string);
        }
        if let Some(v) = patch.get("agent") {
            self.agent = v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        }
        if let Some(v) = patch.get("persianRulesEnabled").and_then(Value::as_bool) {
            self.persian_rules_enabled = v;
        }
        if let Some(v) = patch.get("persianRules").and_then(Value::as_str) {
            self.persian_rules = v.to_string();
        }
        if let Some(v) = patch.get("normalizePersian").and_then(Value::as_bool) {
            self.normalize_persian = v;
        }
        if let Some(v) = patch.get("theme").and_then(Value::as_str) {
            self.theme = v.to_string();
        }
        if let Some(v) = patch.get("fontSize").and_then(Value::as_u64) {
            self.font_size = v.clamp(11, 24) as u32;
        }
        if let Some(v) = patch.get("dangerouslySkipPermissions").and_then(Value::as_bool) {
            self.dangerously_skip_permissions = v;
        }
        if let Some(arr) = patch.get("pinnedSessions").and_then(Value::as_array) {
            self.pinned_sessions = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(obj) = patch.get("sessionTitles").and_then(Value::as_object) {
            self.session_titles = obj
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect();
        }
        if let Some(v) = patch.get("soundEnabled").and_then(Value::as_bool) {
            self.sound_enabled = v;
        }
        if let Some(v) = patch.get("voiceLanguage").and_then(Value::as_str) {
            if v == "fa" || v == "en" || v == "auto" {
                self.voice_language = v.to_string();
            }
        }
        if let Some(v) = patch.get("voiceMaxSeconds").and_then(Value::as_u64) {
            self.voice_max_seconds = (v as u32).clamp(10, 600);
        }
        if let Some(v) = patch.get("voiceInputDevice") {
            self.voice_input_device = v
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
        }
        if let Some(v) = patch.get("voicePushToTalk").and_then(Value::as_bool) {
            self.voice_push_to_talk = v;
        }
        if let Some(v) = patch.get("closeToTray").and_then(Value::as_bool) {
            self.close_to_tray = v;
        }
        if let Some(v) = patch.get("sandboxEnabled").and_then(Value::as_bool) {
            self.sandbox_enabled = v;
        }
        if let Some(arr) = patch.get("extraDirs").and_then(Value::as_array) {
            self.extra_dirs = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
        if let Some(v) = patch.get("includeDefaultCustomizations").and_then(Value::as_bool) {
            self.include_default_customizations = v;
        }
        if let Some(v) = patch.get("ideMcpEnabled").and_then(Value::as_bool) {
            self.ide_mcp_enabled = v;
        }
        if let Some(v) = patch.get("queuedMessages").and_then(Value::as_str) {
            self.queued_messages = match v {
                "send-immediately" | "sendImmediately" | "immediate" | "now" => {
                    "send-immediately".into()
                }
                _ => "queue".into(),
            };
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("agy-desktop");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("agy-desktop");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config").join("agy-desktop")
}

pub fn load_or_init() -> (Config, PathBuf) {
    let dir = app_data_dir();
    let path = dir.join("config.json");
    let cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Config>(&s).ok())
        .unwrap_or_default();
    (cfg, path)
}

pub fn save(path: &PathBuf, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}
