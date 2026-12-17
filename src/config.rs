use crate::eq::EqConfig;
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathRewrite {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherApp {
    pub id: String,
    pub name: String,
    pub category: String,
    pub desc: String,
    pub cmd: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    Ollama,
    LocalOpenAi,
    OpenAi,
    Gemini,
    Anthropic,
    Custom,
}

impl AiProvider {
    pub fn label(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "Local AI (Ollama)",
            AiProvider::LocalOpenAi => "Local OpenAI-Compatible",
            AiProvider::OpenAi => "OpenAI API",
            AiProvider::Gemini => "Google Gemini API",
            AiProvider::Anthropic => "Anthropic Claude API",
            AiProvider::Custom => "Custom OpenAI-Compatible API",
        }
    }

    pub fn default_base_url(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "http://127.0.0.1:11434",
            AiProvider::LocalOpenAi => "http://127.0.0.1:8080",
            AiProvider::OpenAi => "https://api.openai.com/v1",
            AiProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            AiProvider::Anthropic => "https://api.anthropic.com/v1",
            AiProvider::Custom => "http://127.0.0.1:8000/v1",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "qwen2.5:0.5b",
            AiProvider::LocalOpenAi => "local-model",
            AiProvider::OpenAi => "gpt-4o-mini",
            AiProvider::Gemini => "gemini-2.5-flash",
            AiProvider::Anthropic => "claude-3-5-haiku-latest",
            AiProvider::Custom => "default",
        }
    }

    pub fn needs_api_key(&self) -> bool {
        matches!(
            self,
            AiProvider::OpenAi | AiProvider::Gemini | AiProvider::Anthropic | AiProvider::Custom
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_system_prompt")]
    pub system_prompt: String,
    #[serde(default = "default_true")]
    pub ground_with_wiki: bool,
    #[serde(default)]
    pub speak_replies: bool,
}

fn default_system_prompt() -> String {
    "You are a helpful, concise offline-capable desktop assistant.".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProvider::Ollama,
            base_url: "http://127.0.0.1:11434".to_string(),
            model: "qwen2.5:0.5b".to_string(),
            api_key: String::new(),
            system_prompt: default_system_prompt(),
            ground_with_wiki: true,
            speak_replies: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_wake_word")]
    pub wake_word: String,
    #[serde(default)]
    pub input_device: String,
    #[serde(default)]
    pub helper_cmd: Vec<String>,
    #[serde(default)]
    pub tts_cmd: Vec<String>,
}

fn default_wake_word() -> String {
    "nexus".to_string()
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            wake_word: default_wake_word(),
            input_device: String::new(),
            helper_cmd: vec![],
            tts_cmd: default_tts_cmd(),
        }
    }
}

fn default_tts_cmd() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        vec!["/usr/bin/say".to_string()]
    }
    #[cfg(not(target_os = "macos"))]
    {
        vec!["/usr/bin/spd-say".to_string()]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_title")]
    pub app_title: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_player_mode")]
    pub player_mode: String,
    #[serde(default)]
    pub music_db_path: String,
    #[serde(default)]
    pub media_db_path: String,
    #[serde(default)]
    pub media_thumbs_dir: String,
    #[serde(default)]
    pub research_db_path: String,
    #[serde(default)]
    pub vault_root: String,
    #[serde(default)]
    pub path_rewrites: Vec<PathRewrite>,
    #[serde(default = "default_wiki_url")]
    pub wiki_url: String,
    #[serde(default)]
    pub keepawake_status_path: String,
    #[serde(default)]
    pub keepawake_force_path: String,
    #[serde(default)]
    pub touchscreen_device: String,
    #[serde(default = "default_services")]
    pub system_services: Vec<String>,
    #[serde(default)]
    pub apps: Vec<LauncherApp>,
    #[serde(default)]
    pub eq: EqConfig,
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default)]
    pub voice: VoiceConfig,
}

fn default_title() -> String {
    "Nexus Desktop".to_string()
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_player_mode() -> String {
    "bottom".to_string()
}

fn default_wiki_url() -> String {
    "http://127.0.0.1:8787".to_string()
}

fn default_services() -> Vec<String> {
    vec!["pipewire".to_string(), "ollama".to_string()]
}

impl Default for AppConfig {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        Self {
            app_title: default_title(),
            theme: default_theme(),
            player_mode: default_player_mode(),
            music_db_path: format!("{}/Music/navidrome.db", home),
            media_db_path: format!("{}/.local/share/nexus-media/media.sqlite3", home),
            media_thumbs_dir: format!("{}/.local/share/nexus-media/thumbnails", home),
            research_db_path: format!("{}/.local/share/nexus-research/research.sqlite3", home),
            vault_root: format!("{}/Vault", home),
            path_rewrites: vec![],
            wiki_url: default_wiki_url(),
            keepawake_status_path: format!("{}/.local/state/nexus/keepawake_status.json", home),
            keepawake_force_path: format!("{}/.local/state/nexus/keepawake_force", home),
            touchscreen_device: String::new(),
            system_services: default_services(),
            apps: vec![],
            eq: EqConfig::default(),
            ai: AiConfig::default(),
            voice: VoiceConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home)
            .join(".config")
            .join("nexus-desktop")
            .join("config.json")
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_or_default() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {}", e))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing config: {}", e))?;
        fs::write(&path, format!("{}\n", json))
            .map_err(|e| format!("Failed writing {}: {}", path.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn load_or_default() -> Self {
        Self {
            theme: "lcars".to_string(),
            ..Self::default()
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn save(&self) -> Result<(), String> {
        Ok(())
    }

    pub fn expand(&self, raw: &str) -> String {
        let mut out = raw.to_string();
        if let Some(rest) = out.strip_prefix("~/") {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            out = format!("{}/{}", home.trim_end_matches('/'), rest);
        }
        for rw in &self.path_rewrites {
            if !rw.from.is_empty() && out.starts_with(&rw.from) {
                let suffix = &out[rw.from.len()..];
                out = format!("{}{}", rw.to.trim_end_matches('/'), suffix);
                break;
            }
        }
        out
    }
}
