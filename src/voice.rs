use crate::config::AppConfig;
#[cfg(not(target_arch = "wasm32"))]
use serde::Deserialize;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{BufRead, BufReader};
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Child, Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

#[derive(Debug, Clone)]
pub enum VoiceEvent {
    Ready,
    Wake(String),
    Transcript(String),
    Error(String),
    Stopped,
}

#[derive(Debug, Clone)]
pub enum VoiceAction {
    PlayMusic(Option<String>),
    PauseMusic,
    ResumeMusic,
    StopMusic,
    NextTrack,
    PrevTrack,
    OpenTab(&'static str),
    SearchWiki(String),
    LaunchApp(String),
    KeepAwake(bool),
    AskAi(String),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Deserialize)]
struct RawHelperEvent {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct VoiceController {
    child: Option<Child>,
    rx: Option<Receiver<VoiceEvent>>,
    pub mode_wake: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl VoiceController {
    pub fn new() -> Self {
        Self {
            child: None,
            rx: None,
            mode_wake: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.child.is_some()
    }

    pub fn start(&mut self, cfg: &AppConfig, wake_mode: bool) -> Result<(), String> {
        self.stop();
        if !cfg.voice.enabled {
            return Err("Microphone & Voice is switched off in settings.".to_string());
        }
        if cfg.voice.helper_cmd.is_empty() {
            return Err("No voice helper_cmd configured in config.json".to_string());
        }
        let bin = cfg.expand(&cfg.voice.helper_cmd[0]);
        let mut cmd = Command::new(&bin);
        for arg in &cfg.voice.helper_cmd[1..] {
            cmd.arg(cfg.expand(arg));
        }
        cmd.args([
            "--mode",
            if wake_mode { "wake" } else { "once" },
            "--wake-word",
            cfg.voice.wake_word.trim(),
        ]);
        if !cfg.voice.input_device.trim().is_empty() {
            cmd.args(["--device", cfg.voice.input_device.trim()]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed starting voice helper ({}): {}", bin, e))?;
        let stdout = child.stdout.take().ok_or("Missing stdout on voice helper")?;

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(ev) = serde_json::from_str::<RawHelperEvent>(trimmed) {
                    let mapped = match ev.kind.as_str() {
                        "ready" => VoiceEvent::Ready,
                        "wake" => VoiceEvent::Wake(ev.text),
                        "transcript" => VoiceEvent::Transcript(ev.text),
                        "error" => VoiceEvent::Error(ev.text),
                        _ => continue,
                    };
                    if tx.send(mapped).is_err() {
                        break;
                    }
                }
            }
            let _ = tx.send(VoiceEvent::Stopped);
        });

        self.child = Some(child);
        self.rx = Some(rx);
        self.mode_wake = wake_mode;
        Ok(())
    }

    pub fn poll(&mut self) -> Vec<VoiceEvent> {
        let mut events = Vec::new();
        let mut stopped = false;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                if matches!(ev, VoiceEvent::Stopped) {
                    stopped = true;
                }
                events.push(ev);
            }
        }
        if stopped {
            self.stop();
        }
        events
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.rx = None;
        self.mode_wake = false;
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for VoiceController {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_audio_inputs() -> Vec<(String, String)> {
    #[cfg(target_os = "linux")]
    {
        let Ok(out) = Command::new("pactl").args(["list", "sources"]).output() else {
            return vec![];
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut inputs = Vec::new();
        for blk in text.split("Source #").skip(1) {
            let mut name = String::new();
            let mut desc = String::new();
            for line in blk.lines() {
                let s = line.trim();
                if let Some(rest) = s.strip_prefix("Name:") {
                    name = rest.trim().to_string();
                } else if let Some(rest) = s.strip_prefix("Description:") {
                    desc = rest.trim().to_string();
                }
            }
            if !name.is_empty() && !name.ends_with(".monitor") {
                let label = if desc.is_empty() { name.clone() } else { desc };
                inputs.push((name, label));
            }
        }
        return inputs;
    }

    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("system_profiler")
            .args(["SPAudioDataType"])
            .output()
        else {
            return vec![];
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut inputs = Vec::new();
        let mut current_dev = String::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if line.starts_with("        ") && !line.starts_with("          ") && trimmed.ends_with(':') {
                current_dev = trimmed.trim_end_matches(':').to_string();
            } else if trimmed.starts_with("Input Channels:") && !current_dev.is_empty() {
                inputs.push((current_dev.clone(), current_dev.clone()));
            }
        }
        return inputs;
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        vec![]
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn speak_text(cfg: &AppConfig, text: &str) {
    if cfg.voice.tts_cmd.is_empty() || text.trim().is_empty() {
        return;
    }
    let clean: String = text.chars().take(500).collect();
    let bin = cfg.expand(&cfg.voice.tts_cmd[0]);
    let mut cmd = Command::new(&bin);
    for arg in &cfg.voice.tts_cmd[1..] {
        cmd.arg(cfg.expand(arg));
    }
    cmd.arg(clean)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
}

#[cfg(target_arch = "wasm32")]
pub struct VoiceController {
    pub mode_wake: bool,
}

#[cfg(target_arch = "wasm32")]
impl VoiceController {
    pub fn new() -> Self {
        Self { mode_wake: false }
    }

    pub fn is_running(&self) -> bool {
        false
    }

    pub fn start(&mut self, _cfg: &AppConfig, _wake_mode: bool) -> Result<(), String> {
        Err("Microphone voice control runs in the native Linux/macOS binary.".to_string())
    }

    pub fn poll(&mut self) -> Vec<VoiceEvent> {
        Vec::new()
    }

    pub fn stop(&mut self) {
        self.mode_wake = false;
    }
}

#[cfg(target_arch = "wasm32")]
pub fn list_audio_inputs() -> Vec<(String, String)> {
    Vec::new()
}

#[cfg(target_arch = "wasm32")]
pub fn speak_text(_cfg: &AppConfig, _text: &str) {}

pub fn parse_voice_command(raw: &str) -> VoiceAction {
    let text = raw.trim();
    let low = text.to_lowercase();

    if low == "pause" || low == "pause music" {
        return VoiceAction::PauseMusic;
    }
    if low == "resume" || low == "resume music" || low == "unpause" {
        return VoiceAction::ResumeMusic;
    }
    if low == "stop" || low == "stop music" {
        return VoiceAction::StopMusic;
    }
    if low == "next" || low == "next track" || low == "skip" {
        return VoiceAction::NextTrack;
    }
    if low == "previous" || low == "prev" || low == "previous track" || low == "back" {
        return VoiceAction::PrevTrack;
    }
    if low == "play" || low == "play music" {
        return VoiceAction::PlayMusic(None);
    }
    if let Some(rest) = low.strip_prefix("play ") {
        let q = rest.trim().to_string();
        if !q.is_empty() {
            return VoiceAction::PlayMusic(Some(q));
        }
    }
    for prefix in ["search wiki for ", "wiki ", "look up "] {
        if let Some(idx) = low.find(prefix) {
            if idx == 0 {
                let q = text[prefix.len()..].trim().to_string();
                if !q.is_empty() {
                    return VoiceAction::SearchWiki(q);
                }
            }
        }
    }
    for prefix in ["open ", "go to ", "show "] {
        if low.starts_with(prefix) {
            let target = low[prefix.len()..].trim();
            if target.contains("music") {
                return VoiceAction::OpenTab("music");
            }
            if target.contains("photo") || target.contains("media") || target.contains("gallery") {
                return VoiceAction::OpenTab("media");
            }
            if target.contains("vault") || target.contains("files") {
                return VoiceAction::OpenTab("vault");
            }
            if target.contains("research") || target.contains("notes") {
                return VoiceAction::OpenTab("research");
            }
            if target.contains("wiki") {
                return VoiceAction::OpenTab("wiki");
            }
            if target.contains("ai") || target.contains("voice") || target.contains("assistant") {
                return VoiceAction::OpenTab("ai");
            }
            if target.contains("app") || target.contains("studio") || target.contains("game") {
                return VoiceAction::OpenTab("apps");
            }
            if target.contains("system") || target.contains("setting") || target.contains("control") {
                return VoiceAction::OpenTab("system");
            }
            if target.contains("hub") || target.contains("home") {
                return VoiceAction::OpenTab("hub");
            }
        }
    }
    if let Some(rest) = low.strip_prefix("launch ") {
        let name = rest.trim().to_string();
        if !name.is_empty() {
            return VoiceAction::LaunchApp(name);
        }
    }
    if low.contains("keep awake on") || low.contains("stay awake") {
        return VoiceAction::KeepAwake(true);
    }
    if low.contains("keep awake off") || low.contains("allow sleep") {
        return VoiceAction::KeepAwake(false);
    }

    VoiceAction::AskAi(text.to_string())
}
