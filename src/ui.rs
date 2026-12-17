use crate::ai::{ask_ai_async, list_local_models, AiReply, ChatMessage};
use crate::audio::AudioPlayer;
use crate::config::{AiProvider, AppConfig};
use crate::data::{
    find_cover_in_track_dir, format_bytes, format_duration, format_ym_heading, launch_app,
    list_vault_dir, load_media_meta, load_music_catalog, load_research_catalog,
    open_with_system, query_media_assets, query_media_timeline, read_system_health,
    read_text_preview, search_research_passages, set_keepawake_force, sync_remote_dbs_async,
    toggle_touchscreen, MediaAsset, MediaCatalog, MusicCatalog, ResearchCatalog, ResearchPassage,
    SystemHealth, TimelineMonth, VaultEntry,
};
use crate::theme::ThemeMode;
use crate::voice::{
    list_audio_inputs, parse_voice_command, speak_text, VoiceAction, VoiceController, VoiceEvent,
};
use crate::wiki::{discover_book, fetch_article, search_wiki, WikiArticle, WikiHit};
use egui::{Color32, ColorImage, Key, RichText, TextureHandle, TextureOptions, Vec2};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Hub,
    Music,
    Media,
    Vault,
    Research,
    Wiki,
    AiVoice,
    Apps,
    System,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::Hub => "Hub",
            Tab::Music => "Music",
            Tab::Media => "Media & Photos",
            Tab::Vault => "Vault",
            Tab::Research => "Research",
            Tab::Wiki => "Offline Wiki",
            Tab::AiVoice => "AI & Voice",
            Tab::Apps => "Apps & Studio",
            Tab::System => "System & Settings",
        }
    }
}

pub struct NexusApp {
    cfg: AppConfig,
    tab: Tab,
    theme: ThemeMode,
    fullscreen: bool,
    maximized: bool,
    now_playing_full: bool,
    status_toast: Option<(String, Instant)>,

    // Music
    music: MusicCatalog,
    music_lib_filter: Option<i64>,
    music_playlist_filter: Option<String>,
    music_search: String,
    music_filtered: Vec<usize>,
    music_queue: Vec<usize>,
    music_queue_pos: Option<usize>,
    shuffle: bool,
    shuffle_seed: u64,
    audio: AudioPlayer,
    seek_drag: Option<f32>,
    cover_tex: Option<(String, TextureHandle)>,

    // Media & Photos + Timeline Scrubber
    media_meta: MediaCatalog,
    media_timeline: Vec<TimelineMonth>,
    media_collection: String,
    media_kind: String,
    media_ym_filter: Option<String>,
    media_current_ym: String,
    media_search: String,
    media_limit: usize,
    media_thumb_px: f32,
    media_items: Vec<MediaAsset>,
    media_dirty: bool,
    thumb_cache: HashMap<String, Option<TextureHandle>>,
    thumb_order: VecDeque<String>,
    lightbox_idx: Option<usize>,
    lightbox_tex: Option<(String, TextureHandle)>,

    // Vault
    vault_dir: PathBuf,
    vault_filter: String,
    vault_entries: Vec<VaultEntry>,
    vault_error: Option<String>,
    vault_preview: Option<(String, String)>,

    // Research
    research: ResearchCatalog,
    research_query: String,
    research_passages: Vec<ResearchPassage>,
    research_preview: Option<(String, String)>,

    // Offline Wiki
    wiki_book: Option<String>,
    wiki_error: Option<String>,
    wiki_query: String,
    wiki_hits: Vec<WikiHit>,
    wiki_article: Option<WikiArticle>,

    // AI & Voice
    ai_input: String,
    ai_history: Vec<ChatMessage>,
    ai_pending: Option<Receiver<AiReply>>,
    ai_models: Vec<String>,
    ai_models_status: String,
    show_api_key: bool,
    voice: VoiceController,
    voice_status: String,
    voice_last_heard: String,
    audio_inputs: Vec<(String, String)>,

    // System
    health: SystemHealth,
    last_health_poll: Instant,
    db_sync_done: Arc<AtomicBool>,
}

impl NexusApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: AppConfig, start_fullscreen: bool) -> Self {
        let theme = ThemeMode::from_key(&cfg.theme);
        theme.apply(&cc.egui_ctx);

        let music = load_music_catalog(&cfg);
        let media_meta = load_media_meta(&cfg);
        let media_timeline = media_meta.timeline.clone();
        let research = load_research_catalog(&cfg);
        let vault_root = cfg.expand(&cfg.vault_root);
        let vault_dir = PathBuf::from(&vault_root);
        let (vault_entries, vault_error) = match list_vault_dir(&cfg, &vault_dir, "") {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e)),
        };
        let health = read_system_health(&cfg);

        let (wiki_book, wiki_error) = if cfg.wiki_url.trim().is_empty() {
            (None, Some("No wiki_url configured".to_string()))
        } else {
            match discover_book(&cfg.wiki_url) {
                Ok(b) => (Some(b), None),
                Err(e) => (None, Some(e)),
            }
        };

        let voice_enabled = cfg.voice.enabled;
        let mut app = Self {
            cfg,
            tab: Tab::Hub,
            theme,
            fullscreen: start_fullscreen,
            maximized: false,
            now_playing_full: false,
            status_toast: None,
            music,
            music_lib_filter: None,
            music_playlist_filter: None,
            music_search: String::new(),
            music_filtered: Vec::new(),
            music_queue: Vec::new(),
            music_queue_pos: None,
            shuffle: false,
            shuffle_seed: 1,
            audio: AudioPlayer::new(),
            seek_drag: None,
            cover_tex: None,
            media_meta,
            media_timeline,
            media_collection: "All".to_string(),
            media_kind: "all".to_string(),
            media_ym_filter: None,
            media_current_ym: String::new(),
            media_search: String::new(),
            media_limit: 120,
            media_thumb_px: 184.0,
            media_items: Vec::new(),
            media_dirty: true,
            thumb_cache: HashMap::new(),
            thumb_order: VecDeque::new(),
            lightbox_idx: None,
            lightbox_tex: None,
            vault_dir,
            vault_filter: String::new(),
            vault_entries,
            vault_error,
            vault_preview: None,
            research,
            research_query: String::new(),
            research_passages: Vec::new(),
            research_preview: None,
            wiki_book,
            wiki_error,
            wiki_query: String::new(),
            wiki_hits: Vec::new(),
            wiki_article: None,
            ai_input: String::new(),
            ai_history: Vec::new(),
            ai_pending: None,
            ai_models: Vec::new(),
            ai_models_status: String::new(),
            show_api_key: false,
            voice: VoiceController::new(),
            voice_status: if voice_enabled {
                "Idle".to_string()
            } else {
                "Disabled".to_string()
            },
            voice_last_heard: String::new(),
            audio_inputs: list_audio_inputs(),
            health,
            last_health_poll: Instant::now(),
            db_sync_done: Arc::new(AtomicBool::new(false)),
        };
        app.rebuild_music_filter();
        app.refresh_media_query();
        sync_remote_dbs_async(&app.cfg, app.db_sync_done.clone());
        app
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    fn rebuild_music_filter(&mut self) {
        let q = self.music_search.trim().to_lowercase();
        let pl_ids = self.music_playlist_filter.as_ref().and_then(|pid| {
            self.music
                .playlists
                .iter()
                .find(|p| &p.id == pid)
                .map(|p| &p.track_ids)
        });
        self.music_filtered.clear();
        for (idx, t) in self.music.tracks.iter().enumerate() {
            if let Some(lib_id) = self.music_lib_filter {
                if t.library_id != lib_id {
                    continue;
                }
            }
            if let Some(set) = pl_ids {
                if !set.contains(&t.id) {
                    continue;
                }
            }
            if !q.is_empty() && !t.search_blob.contains(&q) {
                continue;
            }
            self.music_filtered.push(idx);
        }
    }

    fn play_track_at_filtered(&mut self, filtered_pos: usize) {
        if filtered_pos >= self.music_filtered.len() {
            return;
        }
        self.music_queue = self.music_filtered.clone();
        self.music_queue_pos = Some(filtered_pos);
        self.play_queue_pos(filtered_pos);
    }

    fn play_queue_pos(&mut self, qpos: usize) {
        if let Some(&track_idx) = self.music_queue.get(qpos) {
            if let Some(t) = self.music.tracks.get(track_idx) {
                let path = t.full_path.clone();
                if !Path::new(&path).exists() {
                    self.toast(format!("Missing file: {}", path));
                    return;
                }
                let cover = t
                    .cover_path
                    .clone()
                    .or_else(|| find_cover_in_track_dir(&path));
                self.cover_tex = None;
                self.audio.play(
                    t.id.clone(),
                    path,
                    t.title.clone(),
                    t.artist.clone(),
                    t.album.clone(),
                    cover,
                    t.duration_sec,
                    0.0,
                );
                self.music_queue_pos = Some(qpos);
            }
        }
    }

    fn play_next(&mut self) {
        if self.music_queue.is_empty() {
            return;
        }
        let next = if self.shuffle && self.music_queue.len() > 1 {
            self.shuffle_seed = self
                .shuffle_seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1);
            (self.shuffle_seed as usize) % self.music_queue.len()
        } else {
            let cur = self.music_queue_pos.unwrap_or(0);
            (cur + 1) % self.music_queue.len()
        };
        self.play_queue_pos(next);
    }

    fn play_prev(&mut self) {
        if self.music_queue.is_empty() {
            return;
        }
        let cur = self.music_queue_pos.unwrap_or(0);
        let prev = if cur == 0 {
            self.music_queue.len() - 1
        } else {
            cur - 1
        };
        self.play_queue_pos(prev);
    }

    fn refresh_media_query(&mut self) {
        self.media_timeline = query_media_timeline(
            &self.cfg,
            Some(&self.media_collection),
            Some(&self.media_kind),
        );
        self.media_items = query_media_assets(
            &self.cfg,
            Some(&self.media_collection),
            Some(&self.media_kind),
            self.media_ym_filter.as_deref(),
            &self.media_search,
            self.media_limit,
        );
        if let Some(first) = self.media_items.first() {
            self.media_current_ym = first.ym.clone();
        } else if let Some(ym) = &self.media_ym_filter {
            self.media_current_ym = ym.clone();
        } else {
            self.media_current_ym.clear();
        }
        self.media_dirty = false;
    }

    fn refresh_vault(&mut self) {
        match list_vault_dir(&self.cfg, &self.vault_dir, &self.vault_filter) {
            Ok(v) => {
                self.vault_entries = v;
                self.vault_error = None;
            }
            Err(e) => {
                self.vault_entries.clear();
                self.vault_error = Some(e);
            }
        }
    }

    fn get_or_load_thumb(
        &mut self,
        ctx: &egui::Context,
        asset: &MediaAsset,
        decode_budget: &mut usize,
    ) -> Option<TextureHandle> {
        if let Some(cached) = self.thumb_cache.get(&asset.id) {
            return cached.clone();
        }
        if *decode_budget == 0 {
            ctx.request_repaint();
            return None;
        }
        *decode_budget -= 1;
        let tex = load_texture_from_path(
            ctx,
            &format!("thumb_{}", asset.id),
            &asset.thumb_path,
            Some(280),
        );
        if self.thumb_order.len() >= 100 {
            if let Some(oldest) = self.thumb_order.pop_front() {
                self.thumb_cache.remove(&oldest);
            }
        }
        self.thumb_order.push_back(asset.id.clone());
        self.thumb_cache.insert(asset.id.clone(), tex.clone());
        tex
    }

    fn send_ai_prompt(&mut self, prompt: String) {
        let p = prompt.trim().to_string();
        if p.is_empty() || self.ai_pending.is_some() {
            return;
        }
        self.ai_history.push(ChatMessage {
            role: "user".to_string(),
            content: p.clone(),
        });
        let rx = ask_ai_async(self.cfg.clone(), self.ai_history.clone(), p);
        self.ai_pending = Some(rx);
    }

    fn run_wiki_search(&mut self, query: String) {
        self.wiki_query = query.clone();
        if self.wiki_book.is_none() && !self.cfg.wiki_url.trim().is_empty() {
            if let Ok(b) = discover_book(&self.cfg.wiki_url) {
                self.wiki_book = Some(b);
                self.wiki_error = None;
            }
        }
        if let Some(book) = &self.wiki_book {
            match search_wiki(&self.cfg.wiki_url, book, &query) {
                Ok(hits) => {
                    self.wiki_hits = hits;
                    self.wiki_error = None;
                }
                Err(e) => self.wiki_error = Some(e),
            }
        }
    }

    fn handle_voice_events(&mut self) {
        let events = self.voice.poll();
        for ev in events {
            match ev {
                VoiceEvent::Ready => {
                    self.voice_status = if self.voice.mode_wake {
                        format!("Listening for '{}'", self.cfg.voice.wake_word)
                    } else {
                        "Listening...".to_string()
                    };
                }
                VoiceEvent::Wake(w) => {
                    self.voice_status = format!("Wake '{}'! Speak command...", w);
                }
                VoiceEvent::Transcript(text) => {
                    self.voice_last_heard = text.clone();
                    self.voice_status = if self.voice.mode_wake {
                        format!("Listening for '{}'", self.cfg.voice.wake_word)
                    } else {
                        "Idle".to_string()
                    };
                    self.execute_voice_action(parse_voice_command(&text));
                }
                VoiceEvent::Error(err) => {
                    self.voice_status = format!("Voice error: {}", err);
                    self.toast(err);
                }
                VoiceEvent::Stopped => {
                    self.voice_status = "Idle".to_string();
                }
            }
        }
    }

    fn execute_voice_action(&mut self, action: VoiceAction) {
        match action {
            VoiceAction::PlayMusic(None) => {
                if self.audio.snapshot().track_id.is_empty() {
                    self.play_track_at_filtered(0);
                } else {
                    self.audio.set_paused(false);
                }
                self.toast("Voice: Play music");
            }
            VoiceAction::PlayMusic(Some(q)) => {
                self.music_search = q.clone();
                self.rebuild_music_filter();
                if !self.music_filtered.is_empty() {
                    self.play_track_at_filtered(0);
                    self.toast(format!("Voice: Playing '{}'", q));
                } else {
                    self.toast(format!("Voice: No tracks matching '{}'", q));
                }
            }
            VoiceAction::PauseMusic => {
                self.audio.set_paused(true);
                self.toast("Voice: Paused");
            }
            VoiceAction::ResumeMusic => {
                self.audio.set_paused(false);
                self.toast("Voice: Resumed");
            }
            VoiceAction::StopMusic => {
                self.audio.stop();
                self.toast("Voice: Stopped");
            }
            VoiceAction::NextTrack => {
                self.play_next();
                self.toast("Voice: Next track");
            }
            VoiceAction::PrevTrack => {
                self.play_prev();
                self.toast("Voice: Previous track");
            }
            VoiceAction::OpenTab(name) => {
                self.tab = match name {
                    "music" => Tab::Music,
                    "media" => Tab::Media,
                    "vault" => Tab::Vault,
                    "research" => Tab::Research,
                    "wiki" => Tab::Wiki,
                    "ai" => Tab::AiVoice,
                    "apps" => Tab::Apps,
                    "system" => Tab::System,
                    _ => Tab::Hub,
                };
                self.toast(format!("Voice: Opened {}", self.tab.label()));
            }
            VoiceAction::SearchWiki(q) => {
                self.tab = Tab::Wiki;
                self.run_wiki_search(q.clone());
                if let (Some(book), Some(first)) = (&self.wiki_book, self.wiki_hits.first().cloned()) {
                    if let Ok(art) = fetch_article(&self.cfg.wiki_url, book, &first.path, &first.title) {
                        self.wiki_article = Some(art);
                    }
                }
                self.toast(format!("Voice: Offline Wiki search '{}'", q));
            }
            VoiceAction::LaunchApp(name) => {
                let q = name.to_lowercase();
                if let Some(app) = self
                    .cfg
                    .apps
                    .iter()
                    .find(|a| a.name.to_lowercase().contains(&q) || a.id.to_lowercase().contains(&q))
                    .cloned()
                {
                    match launch_app(&self.cfg, &app) {
                        Ok(()) => self.toast(format!("Voice: Launched {}", app.name)),
                        Err(e) => self.toast(e),
                    }
                } else {
                    self.toast(format!("Voice: App '{}' not found", name));
                }
            }
            VoiceAction::KeepAwake(on) => {
                set_keepawake_force(&self.cfg, on);
                self.health = read_system_health(&self.cfg);
                self.toast(format!("Voice: Keep-Awake {}", if on { "ON" } else { "AUTO" }));
            }
            VoiceAction::AskAi(prompt) => {
                self.tab = Tab::AiVoice;
                self.send_ai_prompt(prompt);
            }
        }
    }
}

fn load_texture_from_path(
    ctx: &egui::Context,
    name: &str,
    path: &str,
    max_dim: Option<u32>,
) -> Option<TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let mut img = image::load_from_memory(&bytes).ok()?;
    if let Some(m) = max_dim {
        if img.width() > m || img.height() > m {
            img = img.thumbnail(m, m);
        }
    }
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, color_img, TextureOptions::LINEAR))
}

impl eframe::App for NexusApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.db_sync_done.swap(false, Ordering::Relaxed) {
            self.music = load_music_catalog(&self.cfg);
            self.rebuild_music_filter();
            self.media_meta = load_media_meta(&self.cfg);
            self.media_timeline = self.media_meta.timeline.clone();
            self.media_dirty = true;
            self.research = load_research_catalog(&self.cfg);
            self.toast("Synced latest library indexes");
        }

        if self.last_health_poll.elapsed() >= Duration::from_secs(5) {
            self.health = read_system_health(&self.cfg);
            self.last_health_poll = Instant::now();
        }

        // Poll async AI response
        if let Some(rx) = &self.ai_pending {
            if let Ok(reply) = rx.try_recv() {
                self.ai_pending = None;
                match reply {
                    AiReply::Success(text) => {
                        if self.cfg.ai.speak_replies {
                            speak_text(&self.cfg, &text);
                        }
                        self.ai_history.push(ChatMessage {
                            role: "assistant".to_string(),
                            content: text,
                        });
                    }
                    AiReply::Error(err) => {
                        self.ai_history.push(ChatMessage {
                            role: "assistant".to_string(),
                            content: format!("[Error] {}", err),
                        });
                    }
                }
            }
        }

        self.handle_voice_events();

        let snap = self.audio.snapshot();
        if snap.finished_naturally {
            self.play_next();
        } else if (snap.playing && !snap.paused) || self.ai_pending.is_some() || self.voice.is_running() {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else {
            ctx.request_repaint_after(Duration::from_secs(2));
        }

        let accent = self.theme.accent();
        let secondary = self.theme.secondary();
        let card_bg = self.theme.card_bg();

        // Full-Screen Now Playing Mode (centered large album artwork + transport)
        if self.now_playing_full {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.now_playing_full = false;
            }
            if let Some(cp) = &snap.cover_path {
                let need = self.cover_tex.as_ref().map(|(p, _)| p != cp).unwrap_or(true);
                if need {
                    if let Some(t) = load_texture_from_path(ctx, &format!("cover_{}", snap.track_id), cp, Some(900)) {
                        self.cover_tex = Some((cp.to_string(), t));
                    }
                }
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("NOW PLAYING").strong().size(18.0).color(accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_window_controls(ui, ctx);
                        ui.separator();
                        if ui.button("Exit Full Screen (Esc)").clicked() {
                            self.now_playing_full = false;
                        }
                    });
                });
                ui.separator();
                let avail = ui.available_size();
                let art_side = (avail.y * 0.56).min(avail.x * 0.72).clamp(220.0, 560.0);
                ui.vertical_centered(|ui| {
                    ui.add_space((avail.y - art_side - 180.0).max(8.0) * 0.35);
                    if let Some((p, tex)) = &self.cover_tex {
                        if Some(p) == snap.cover_path.as_ref() {
                            ui.image((tex.id(), Vec2::new(art_side, art_side)));
                        } else {
                            Self::draw_art_placeholder(ui, art_side, accent, card_bg);
                        }
                    } else {
                        Self::draw_art_placeholder(ui, art_side, accent, card_bg);
                    }
                    ui.add_space(14.0);
                    let title = if snap.title.is_empty() { "No Track Playing" } else { &snap.title };
                    ui.label(RichText::new(title).strong().size(28.0).color(accent));
                    if !snap.artist.is_empty() || !snap.album.is_empty() {
                        ui.label(RichText::new(format!("{}  ·  {}", snap.artist, snap.album)).size(17.0));
                    }
                    ui.add_space(10.0);
                    let dur = snap.duration_sec.max(1.0) as f32;
                    let mut pos = self.seek_drag.unwrap_or(snap.elapsed_sec as f32).clamp(0.0, dur);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 440.0).max(0.0) * 0.5);
                        ui.label(format_duration(pos as f64));
                        let resp = ui.add_sized([340.0, 22.0], egui::Slider::new(&mut pos, 0.0..=dur).show_value(false));
                        if resp.dragged() {
                            self.seek_drag = Some(pos);
                        } else if resp.drag_stopped() {
                            self.seek_drag = None;
                            self.audio.seek(pos as f64);
                        } else if resp.clicked() {
                            self.audio.seek(pos as f64);
                        }
                        ui.label(format_duration(snap.duration_sec));
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 320.0).max(0.0) * 0.5);
                        if ui.button("Prev").clicked() {
                            self.play_prev();
                        }
                        let play_lbl = if snap.playing && !snap.paused { "Pause" } else { "Play" };
                        if ui.button(RichText::new(play_lbl).strong().size(18.0).color(accent)).clicked() {
                            if snap.track_id.is_empty() {
                                self.play_track_at_filtered(0);
                            } else {
                                self.audio.toggle_pause();
                            }
                        }
                        if ui.button("Stop").clicked() {
                            self.audio.stop();
                        }
                        if ui.button("Next").clicked() {
                            self.play_next();
                        }
                        if ui.selectable_label(self.shuffle, "Shuffle").clicked() {
                            self.shuffle = !self.shuffle;
                        }
                    });
                });
            });
            return;
        }

        // Top Bar
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{} · OFFLINE NATIVE", self.cfg.app_title.to_uppercase()))
                        .strong()
                        .size(16.0)
                        .color(accent),
                );
                ui.separator();
                let ka = &self.health.keepawake;
                let (ka_text, ka_col) = if ka.inhibited {
                    ("AWAKE", Color32::from_rgb(74, 222, 128))
                } else {
                    ("Power Saver Ready", Color32::from_rgb(148, 163, 184))
                };
                ui.label(RichText::new(ka_text).color(ka_col).strong());

                ui.separator();
                if !self.cfg.voice.enabled {
                    if ui.button(RichText::new("Mic: Disabled").weak()).clicked() {
                        self.tab = Tab::AiVoice;
                    }
                } else {
                    let mic_lbl = if self.voice.is_running() {
                        format!("Mic: {}", self.voice_status)
                    } else {
                        "Mic: Off".to_string()
                    };
                    if ui.button(mic_lbl).clicked() {
                        if self.voice.is_running() {
                            self.voice.stop();
                            self.voice_status = "Idle".to_string();
                        } else if let Err(e) = self.voice.start(&self.cfg, false) {
                            self.toast(e);
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.render_window_controls(ui, ctx);
                    ui.separator();
                    let fs_label = if self.fullscreen { "Exit Fullscreen" } else { "Fullscreen" };
                    if ui.button(fs_label).clicked() {
                        self.fullscreen = !self.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                    }
                    for mode in [ThemeMode::Dark, ThemeMode::NightMirror, ThemeMode::TngLcars] {
                        let sel = self.theme == mode;
                        if ui.selectable_label(sel, mode.label()).clicked() {
                            self.theme = mode;
                            self.theme.apply(ctx);
                            self.cfg.theme = mode.key().to_string();
                            let _ = self.cfg.save();
                        }
                    }
                });
            });
        });

        // Bottom Audio Bar
        egui::TopBottomPanel::bottom("audio_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Prev").clicked() {
                    self.play_prev();
                }
                let play_lbl = if snap.playing && !snap.paused { "Pause" } else { "Play" };
                if ui.button(RichText::new(play_lbl).strong().color(accent)).clicked() {
                    if snap.track_id.is_empty() {
                        self.play_track_at_filtered(0);
                    } else if snap.finished_naturally {
                        self.audio.seek(0.0);
                    } else {
                        self.audio.toggle_pause();
                    }
                }
                if ui.button("Stop").clicked() {
                    self.audio.stop();
                }
                if ui.button("Next").clicked() {
                    self.play_next();
                }
                if ui.selectable_label(self.shuffle, "Shuffle").clicked() {
                    self.shuffle = !self.shuffle;
                }
                if ui.button("Full Screen").clicked() {
                    self.now_playing_full = true;
                }

                ui.separator();
                if snap.title.is_empty() {
                    ui.label(RichText::new(format!("{} local tracks ready", self.music.tracks.len())).weak());
                } else {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{} — {}", snap.title, snap.artist)).strong());
                        ui.horizontal(|ui| {
                            let dur = snap.duration_sec.max(1.0) as f32;
                            let mut pos = self.seek_drag.unwrap_or(snap.elapsed_sec as f32).clamp(0.0, dur);
                            ui.label(format_duration(pos as f64));
                            let slider = egui::Slider::new(&mut pos, 0.0..=dur).show_value(false);
                            let resp = ui.add_sized([250.0, 18.0], slider);
                            if resp.dragged() {
                                self.seek_drag = Some(pos);
                            } else if resp.drag_stopped() {
                                self.seek_drag = None;
                                self.audio.seek(pos as f64);
                            } else if resp.clicked() {
                                self.audio.seek(pos as f64);
                            }
                            ui.label(format_duration(snap.duration_sec));
                        });
                    });
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut vol = (self.audio.volume() * 100.0).round() as i32;
                    if ui
                        .add(egui::Slider::new(&mut vol, 0..=120).suffix("%").text("Vol"))
                        .changed()
                    {
                        self.audio.set_volume(vol as f32 / 100.0);
                    }
                    if let Some(err) = snap.error {
                        ui.label(RichText::new(err).color(Color32::LIGHT_RED));
                    }
                });
            });
            ui.add_space(4.0);
        });

        // Left Navigation Rail
        egui::SidePanel::left("nav_rail").min_width(172.0).max_width(204.0).show(ctx, |ui| {
            ui.add_space(6.0);
            for tab in [
                Tab::Hub,
                Tab::Music,
                Tab::Media,
                Tab::Vault,
                Tab::Research,
                Tab::Wiki,
                Tab::AiVoice,
                Tab::Apps,
                Tab::System,
            ] {
                let selected = self.tab == tab;
                let btn = egui::Button::new(
                    RichText::new(tab.label())
                        .size(14.5)
                        .color(if selected { Color32::BLACK } else { Color32::WHITE }),
                )
                .fill(if selected { accent } else { card_bg })
                .min_size(Vec2::new(158.0, 34.0));
                if ui.add(btn).clicked() {
                    self.tab = tab;
                }
            }
            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new("Quick Launch").color(secondary).strong());
            for app in self.cfg.apps.iter().take(3).cloned().collect::<Vec<_>>() {
                if ui.add_sized([158.0, 30.0], egui::Button::new(&app.name)).clicked() {
                    match launch_app(&self.cfg, &app) {
                        Ok(()) => self.toast(format!("Launched {}", app.name)),
                        Err(e) => self.toast(e),
                    }
                }
            }

            if let Some((msg, ts)) = &self.status_toast {
                if ts.elapsed() < Duration::from_secs(6) {
                    ui.add_space(10.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .rounding(6.0)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).color(accent).small());
                        });
                }
            }
        });

        // Main Content
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.tab {
                Tab::Hub => self.render_hub(ui),
                Tab::Music => self.render_music(ui),
                Tab::Media => self.render_media(ui, ctx),
                Tab::Vault => self.render_vault(ui),
                Tab::Research => self.render_research(ui),
                Tab::Wiki => self.render_wiki(ui),
                Tab::AiVoice => self.render_ai_voice(ui),
                Tab::Apps => self.render_apps(ui),
                Tab::System => self.render_system(ui),
            }
        });

        // Photo Lightbox Modal with Prev / Next / Keyboard Nav
        if let Some(cur_idx) = self.lightbox_idx {
            if cur_idx < self.media_items.len() {
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.lightbox_idx = None;
                    return;
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowRight)) && cur_idx + 1 < self.media_items.len() {
                    self.lightbox_idx = Some(cur_idx + 1);
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) && cur_idx > 0 {
                    self.lightbox_idx = Some(cur_idx - 1);
                }
            }
        }
        if let Some(cur_idx) = self.lightbox_idx {
            if let Some(asset) = self.media_items.get(cur_idx).cloned() {
                let need_load = self
                    .lightbox_tex
                    .as_ref()
                    .map(|(id, _)| id != &asset.id)
                    .unwrap_or(true);
                if need_load {
                    let tex = load_texture_from_path(ctx, &format!("full_{}", asset.id), &asset.full_path, Some(1600))
                        .or_else(|| load_texture_from_path(ctx, &format!("full_t_{}", asset.id), &asset.thumb_path, None));
                    if let Some(t) = tex {
                        self.lightbox_tex = Some((asset.id.clone(), t));
                    }
                }
                let mut open = true;
                let total = self.media_items.len();
                egui::Window::new(&asset.name)
                    .open(&mut open)
                    .resizable(true)
                    .default_size([920.0, 660.0])
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            if ui.add_enabled(cur_idx > 0, egui::Button::new("< Prev")).clicked() {
                                self.lightbox_idx = Some(cur_idx - 1);
                            }
                            if ui.add_enabled(cur_idx + 1 < total, egui::Button::new("Next >")).clicked() {
                                self.lightbox_idx = Some(cur_idx + 1);
                            }
                            ui.label(format!(
                                "{} · {} · {}  ({}/{})",
                                asset.collection,
                                asset.date,
                                format_bytes(asset.size),
                                cur_idx + 1,
                                total
                            ));
                            if ui.button("Open Externally").clicked() {
                                if let Err(e) = open_with_system(&asset.full_path) {
                                    self.toast(e);
                                }
                            }
                        });
                        ui.separator();
                        if let Some((id, tex)) = &self.lightbox_tex {
                            if id == &asset.id {
                                let avail = ui.available_size();
                                let tsize = tex.size_vec2();
                                let scale = (avail.x / tsize.x).min(avail.y / tsize.y).min(1.0);
                                ui.image((tex.id(), tsize * scale));
                            }
                        } else {
                            ui.label("Loading image...");
                        }
                    });
                if !open {
                    self.lightbox_idx = None;
                }
            }
        }
    }
}

impl NexusApp {
    fn reload_all(&mut self) {
        self.music = load_music_catalog(&self.cfg);
        self.rebuild_music_filter();
        self.media_meta = load_media_meta(&self.cfg);
        self.media_timeline = self.media_meta.timeline.clone();
        self.thumb_cache.clear();
        self.thumb_order.clear();
        self.media_dirty = true;
        self.research = load_research_catalog(&self.cfg);
        sync_remote_dbs_async(&self.cfg, self.db_sync_done.clone());
        self.refresh_vault();
        if !self.cfg.wiki_url.trim().is_empty() {
            match discover_book(&self.cfg.wiki_url) {
                Ok(b) => {
                    self.wiki_book = Some(b);
                    self.wiki_error = None;
                }
                Err(e) => self.wiki_error = Some(e),
            }
        }
        self.audio_inputs = list_audio_inputs();
        self.health = read_system_health(&self.cfg);
        self.toast("Refreshed libraries, mics & status");
    }

    fn render_window_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let btn_size = Vec2::new(30.0, 26.0);
        let radius = if self.theme == ThemeMode::TngLcars { 10.0 } else { 6.0 };

        // Rightmost: Close
        let (close_rect, close_resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
        let close_bg = if close_resp.hovered() {
            Color32::from_rgb(220, 53, 69)
        } else {
            Color32::from_rgb(150, 38, 48)
        };
        ui.painter().rect_filled(close_rect, radius, close_bg);
        let cc = close_rect.center();
        let d = 5.0_f32;
        let close_stroke = egui::Stroke::new(2.0_f32, Color32::WHITE);
        ui.painter().line_segment([cc + Vec2::new(-d, -d), cc + Vec2::new(d, d)], close_stroke);
        ui.painter().line_segment([cc + Vec2::new(d, -d), cc + Vec2::new(-d, d)], close_stroke);
        if close_resp.on_hover_text("Close").clicked() {
            self.audio.stop();
            self.voice.stop();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Maximize / Restore
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(self.maximized));
        let (max_rect, max_resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
        let max_bg = if max_resp.hovered() {
            self.theme.accent()
        } else {
            self.theme.card_bg()
        };
        ui.painter().rect_filled(max_rect, radius, max_bg);
        let stroke_col = if max_resp.hovered() { Color32::BLACK } else { Color32::WHITE };
        let max_stroke = egui::Stroke::new(1.8_f32, stroke_col);
        let mc = max_rect.center();
        let box_rect = egui::Rect::from_center_size(mc, Vec2::new(10.0, 9.0));
        ui.painter().rect_stroke(box_rect, 1.0, max_stroke);
        if is_max {
            let back = box_rect.translate(Vec2::new(2.0, -2.0));
            ui.painter().line_segment([back.left_top(), back.right_top()], max_stroke);
            ui.painter().line_segment([back.right_top(), back.right_bottom()], max_stroke);
        }
        if max_resp.on_hover_text(if is_max { "Restore" } else { "Maximize" }).clicked() {
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                self.maximized = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            } else {
                self.maximized = !is_max;
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
            }
        }

        // Minimize
        let (min_rect, min_resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
        let min_bg = if min_resp.hovered() {
            self.theme.accent()
        } else {
            self.theme.card_bg()
        };
        ui.painter().rect_filled(min_rect, radius, min_bg);
        let min_col = if min_resp.hovered() { Color32::BLACK } else { Color32::WHITE };
        let min_c = min_rect.center();
        ui.painter().line_segment(
            [min_c + Vec2::new(-5.0, 3.0), min_c + Vec2::new(5.0, 3.0)],
            egui::Stroke::new(2.0_f32, min_col),
        );
        if min_resp.on_hover_text("Minimize").clicked() {
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Refresh
        if ui
            .add_sized([64.0, 26.0], egui::Button::new("Refresh"))
            .on_hover_text("Refresh libraries, photos, mics & status")
            .clicked()
        {
            self.reload_all();
        }
    }

    fn draw_art_placeholder(ui: &mut egui::Ui, side: f32, accent: Color32, card_bg: Color32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(side, side), egui::Sense::hover());
        ui.painter().rect_filled(rect, 18.0, card_bg);
        ui.painter()
            .rect_stroke(rect, 18.0, egui::Stroke::new(3.0_f32, accent));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "MUSIC",
            egui::FontId::proportional(32.0),
            accent,
        );
    }

    fn render_hub(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();
        ui.heading(RichText::new(format!("{} — Offline Hub", self.cfg.app_title)).color(accent));
        ui.label("100% native Rust · Direct SQLite, Offline Wiki, Local/API AI, and Voice Control.");
        ui.add_space(10.0);

        ui.columns(4, |cols| {
            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(&mut cols[0], |ui| {
                ui.label(RichText::new("Music").strong().size(15.0).color(accent));
                ui.label(format!("{} tracks", self.music.tracks.len()));
                ui.label(format!("{} libraries", self.music.libraries.len()));
                if ui.button("Open Music").clicked() {
                    self.tab = Tab::Music;
                }
            });
            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(&mut cols[1], |ui| {
                ui.label(RichText::new("Media & Photos").strong().size(15.0).color(accent));
                ui.label(format!("{} assets", self.media_meta.total_count));
                ui.label(format!("{} timeline months", self.media_timeline.len()));
                if ui.button("Open Timeline").clicked() {
                    self.tab = Tab::Media;
                }
            });
            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(&mut cols[2], |ui| {
                ui.label(RichText::new("Offline Wiki").strong().size(15.0).color(accent));
                ui.label(if self.wiki_book.is_some() { "Connected (Kiwix)" } else { "Not connected" });
                ui.label(format!("{} research docs", self.research.docs.len()));
                if ui.button("Open Offline Wiki").clicked() {
                    self.tab = Tab::Wiki;
                }
            });
            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(&mut cols[3], |ui| {
                ui.label(RichText::new("AI & Voice").strong().size(15.0).color(accent));
                ui.label(self.cfg.ai.provider.label());
                ui.label(format!("Wake word: '{}'", self.cfg.voice.wake_word));
                if ui.button("Open AI & Voice").clicked() {
                    self.tab = Tab::AiVoice;
                }
            });
        });

        ui.add_space(12.0);
        egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
            ui.label(RichText::new("System & Power Guard").strong().size(15.0).color(accent));
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("RAM: {:.1} / {:.1} GB", self.health.mem_used_gb, self.health.mem_total_gb));
                ui.separator();
                ui.label(format!("Disk Free: {:.1} / {:.1} GB", self.health.disk_avail_gb, self.health.disk_total_gb));
                ui.separator();
                ui.label(format!("Load: {}", self.health.load_avg));
                if !self.cfg.keepawake_status_path.is_empty() {
                    ui.separator();
                    ui.label(if self.health.keepawake.inhibited {
                        format!("Keep-Awake: ON ({})", self.health.keepawake.reasons.join(", "))
                    } else {
                        "Keep-Awake: Auto Idle Ready".to_string()
                    });
                }
            });
        });

        ui.add_space(10.0);
        ui.label(RichText::new("Configured Apps").strong().size(15.0));
        ui.horizontal_wrapped(|ui| {
            for app in self.cfg.apps.clone() {
                if ui.button(&app.name).clicked() {
                    match launch_app(&self.cfg, &app) {
                        Ok(()) => self.toast(format!("Launched {}", app.name)),
                        Err(e) => self.toast(e),
                    }
                }
            }
        });
    }

    fn render_music(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new("Offline Music Player").color(accent));
            if let Some(err) = &self.music.error {
                ui.label(RichText::new(err).color(Color32::LIGHT_RED));
                return;
            }
            ui.label(format!("({} matching tracks)", self.music_filtered.len()));
        });

        let mut filter_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Search:");
            if ui
                .add(egui::TextEdit::singleline(&mut self.music_search).desired_width(240.0))
                .changed()
            {
                filter_changed = true;
            }
            if ui
                .selectable_label(
                    self.music_lib_filter.is_none() && self.music_playlist_filter.is_none(),
                    "All Libraries",
                )
                .clicked()
            {
                self.music_lib_filter = None;
                self.music_playlist_filter = None;
                filter_changed = true;
            }
            for lib in self.music.libraries.clone() {
                let sel = self.music_lib_filter == Some(lib.id) && self.music_playlist_filter.is_none();
                if ui
                    .selectable_label(sel, format!("{} ({})", lib.name, lib.total_songs))
                    .clicked()
                {
                    self.music_lib_filter = Some(lib.id);
                    self.music_playlist_filter = None;
                    filter_changed = true;
                }
            }
            for pl in self.music.playlists.clone() {
                let sel = self.music_playlist_filter.as_deref() == Some(&pl.id);
                if ui.selectable_label(sel, format!("Playlist: {}", pl.name)).clicked() {
                    self.music_playlist_filter = Some(pl.id);
                    self.music_lib_filter = None;
                    filter_changed = true;
                }
            }
        });
        if filter_changed {
            self.rebuild_music_filter();
        }
        ui.separator();

        let snap = self.audio.snapshot();
        let row_h = 30.0;
        let total = self.music_filtered.len();
        let mut clicked_pos: Option<usize> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_h, total, |ui, range| {
                for pos in range {
                    let t_idx = self.music_filtered[pos];
                    let t = &self.music.tracks[t_idx];
                    let is_cur = !snap.track_id.is_empty() && snap.track_id == t.id;
                    let stars = if t.rating > 0 {
                        format!(" [{}★]", t.rating)
                    } else if t.starred {
                        " [★]".to_string()
                    } else {
                        String::new()
                    };
                    let label = format!(
                        "{}{}  —  {}  ·  {}  ({})",
                        t.title,
                        stars,
                        t.artist,
                        t.album,
                        format_duration(t.duration_sec)
                    );
                    let text = if is_cur {
                        RichText::new(label).strong().color(accent)
                    } else {
                        RichText::new(label)
                    };
                    if ui
                        .add_sized([ui.available_width(), row_h - 4.0], egui::SelectableLabel::new(is_cur, text))
                        .clicked()
                    {
                        clicked_pos = Some(pos);
                    }
                }
            });

        if let Some(pos) = clicked_pos {
            self.play_track_at_filtered(pos);
        }
    }

    fn render_media(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();

        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new("Media & Photos").color(accent));
            if !self.media_current_ym.is_empty() {
                egui::Frame::none()
                    .fill(card_bg)
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format_ym_heading(&self.media_current_ym))
                                .strong()
                                .color(accent),
                        );
                    });
            }
            if let Some(ym) = &self.media_ym_filter {
                if ui.button(format!("Clear Jump ({})", ym)).clicked() {
                    self.media_ym_filter = None;
                    self.media_limit = 120;
                    self.media_dirty = true;
                }
            }
            ui.label(RichText::new(format!("({} total)", self.media_meta.total_count)).weak());
        });

        if let Some(err) = &self.media_meta.error {
            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
            return;
        }

        ui.horizontal_wrapped(|ui| {
            ui.label("Search:");
            if ui
                .add(egui::TextEdit::singleline(&mut self.media_search).desired_width(180.0))
                .changed()
            {
                self.media_limit = 120;
                self.media_dirty = true;
            }
            for (k, lbl) in [("all", "All"), ("photo", "Photos"), ("video", "Videos")] {
                if ui.selectable_label(self.media_kind == k, lbl).clicked() {
                    self.media_kind = k.to_string();
                    self.media_limit = 120;
                    self.media_dirty = true;
                }
            }
            egui::ComboBox::from_label("Collection")
                .selected_text(&self.media_collection)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut self.media_collection, "All".to_string(), "All")
                        .clicked()
                    {
                        self.media_dirty = true;
                    }
                    for col in self.media_meta.collections.clone() {
                        if ui
                            .selectable_value(&mut self.media_collection, col.clone(), &col)
                            .clicked()
                        {
                            self.media_dirty = true;
                        }
                    }
                });
            ui.add(egui::Slider::new(&mut self.media_thumb_px, 140.0..=250.0).show_value(false).text("Size"));
        });
        if self.media_dirty {
            self.refresh_media_query();
        }
        ui.separator();

        // Split: Left main photo grid, Right minimalist vertical Year/Month scrubber rail
        let items = self.media_items.clone();
        let timeline = self.media_timeline.clone();
        let mut jump_ym: Option<Option<String>> = None;
        let mut decode_budget: usize = 6;
        let mut visible_ym: Option<String> = None;

        let total_avail_w = ui.available_width();
        let rail_w = 104.0;
        let grid_w = (total_avail_w - rail_w - 12.0).max(260.0);

        ui.horizontal_top(|ui| {
            // Left: Date-grouped smooth photo grid
            ui.allocate_ui_with_layout(
                Vec2::new(grid_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("media_grid_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let clip = ui.clip_rect();
                            let card_w = self.media_thumb_px;
                            let cols = (grid_w / (card_w + 10.0)).floor().max(2.0) as usize;

                            // Group contiguous items by YYYY-MM
                            let mut idx = 0usize;
                            while idx < items.len() {
                                let group_ym = items[idx].ym.clone();
                                let start = idx;
                                while idx < items.len() && items[idx].ym == group_ym {
                                    idx += 1;
                                }
                                let header_resp = ui.label(
                                    RichText::new(format!(
                                        "{}  ({})",
                                        format_ym_heading(&group_ym),
                                        idx - start
                                    ))
                                    .strong()
                                    .size(15.0)
                                    .color(accent),
                                );
                                if visible_ym.is_none()
                                    && header_resp.rect.bottom() >= clip.top()
                                    && header_resp.rect.top() <= clip.bottom()
                                {
                                    visible_ym = Some(group_ym.clone());
                                }

                                for chunk_start in (start..idx).step_by(cols) {
                                    let chunk_end = (chunk_start + cols).min(idx);
                                    let row_resp = ui.horizontal(|ui| {
                                        for pos in chunk_start..chunk_end {
                                            let asset = &items[pos];
                                            egui::Frame::none()
                                                .fill(card_bg)
                                                .rounding(8.0)
                                                .inner_margin(6.0)
                                                .show(ui, |ui| {
                                                    let img_h = (card_w * 0.68).round();
                                                    ui.set_width(card_w - 12.0);
                                                    ui.set_height(img_h + 44.0);
                                                    if let Some(tex) = self.get_or_load_thumb(ctx, asset, &mut decode_budget) {
                                                        let resp = ui.add(egui::ImageButton::new((
                                                            tex.id(),
                                                            Vec2::new(card_w - 24.0, img_h),
                                                        )));
                                                        if resp.clicked() {
                                                            if asset.kind == "video" {
                                                                if let Err(e) = open_with_system(&asset.full_path) {
                                                                    self.toast(e);
                                                                }
                                                            } else {
                                                                self.lightbox_idx = Some(pos);
                                                            }
                                                        }
                                                    } else if ui
                                                        .add_sized(
                                                            [card_w - 24.0, img_h],
                                                            egui::Button::new(format!("[{}]", asset.kind)),
                                                        )
                                                        .clicked()
                                                    {
                                                        if asset.kind == "video" {
                                                            if let Err(e) = open_with_system(&asset.full_path) {
                                                                self.toast(e);
                                                            }
                                                        } else {
                                                            self.lightbox_idx = Some(pos);
                                                        }
                                                    }
                                                    ui.label(RichText::new(&asset.name).small().strong());
                                                    ui.label(
                                                        RichText::new(format!("{} · {}", asset.date, asset.collection))
                                                            .weak()
                                                            .small(),
                                                    );
                                                });
                                        }
                                    });
                                    if visible_ym.is_none()
                                        && row_resp.response.rect.bottom() >= clip.top() + 20.0
                                        && row_resp.response.rect.top() <= clip.bottom()
                                    {
                                        visible_ym = Some(group_ym.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                                ui.add_space(8.0);
                            }

                            if items.len() >= self.media_limit {
                                if ui.button("Load More (+120)").clicked() {
                                    self.media_limit += 120;
                                    self.media_dirty = true;
                                }
                            }
                        });
                },
            );

            ui.separator();

            // Right: Minimalist Vertical Year/Month Scrubber Bar
            ui.allocate_ui_with_layout(
                Vec2::new(rail_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    let active_ym = visible_ym.as_deref().unwrap_or(&self.media_current_ym);
                    let cur_year = active_ym.split('-').next().unwrap_or("");
                    let cur_month = active_ym
                        .split('-')
                        .nth(1)
                        .map(crate::data::month_short_name)
                        .unwrap_or("");

                    egui::Frame::none()
                        .fill(card_bg)
                        .rounding(8.0)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if cur_year.is_empty() {
                                    "Timeline".to_string()
                                } else if cur_month.is_empty() {
                                    cur_year.to_string()
                                } else {
                                    format!("{} {}", cur_month, cur_year)
                                })
                                .strong()
                                .color(accent)
                                .small(),
                            );
                        });
                    ui.add_space(4.0);
                    if ui
                        .selectable_label(self.media_ym_filter.is_none(), RichText::new("All").small())
                        .clicked()
                    {
                        jump_ym = Some(None);
                    }
                    ui.separator();

                    // Group timeline by year preserving newest-first
                    let mut by_year: BTreeMap<String, Vec<TimelineMonth>> = BTreeMap::new();
                    for tm in &timeline {
                        by_year.entry(tm.year.clone()).or_default().push(tm.clone());
                    }

                    egui::ScrollArea::vertical()
                        .id_salt("media_timeline_rail")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (year, months) in by_year.iter().rev() {
                                let year_active = cur_year == year
                                    || self.media_ym_filter.as_deref() == Some(year.as_str());
                                if ui
                                    .selectable_label(
                                        year_active,
                                        RichText::new(year)
                                            .strong()
                                            .size(12.5)
                                            .color(if year_active { accent } else { Color32::WHITE }),
                                    )
                                    .clicked()
                                {
                                    if year == "Undated" {
                                        jump_ym = Some(Some("Undated".to_string()));
                                    } else {
                                        jump_ym = Some(Some(year.clone()));
                                    }
                                }
                                if year != "Undated" {
                                    for m in months {
                                        let m_active = active_ym == m.ym
                                            || self.media_ym_filter.as_deref() == Some(m.ym.as_str());
                                        let lbl = format!("{} ({})", m.month_short, m.count);
                                        if ui
                                            .selectable_label(
                                                m_active,
                                                RichText::new(lbl).size(11.0).color(if m_active {
                                                    accent
                                                } else {
                                                    Color32::from_gray(175)
                                                }),
                                            )
                                            .clicked()
                                        {
                                            jump_ym = Some(Some(m.ym.clone()));
                                        }
                                    }
                                }
                                ui.add_space(4.0);
                            }
                        });
                },
            );
        });

        if let Some(ym) = visible_ym {
            self.media_current_ym = ym;
        }
        if let Some(target_ym) = jump_ym {
            self.media_ym_filter = target_ym;
            self.media_limit = 240;
            self.media_dirty = true;
        }
    }

    fn render_vault(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        ui.heading(RichText::new("Vault File Browser").color(accent));
        let root_path = PathBuf::from(self.cfg.expand(&self.cfg.vault_root));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Vault Root").clicked() {
                self.vault_dir = root_path.clone();
                self.refresh_vault();
            }
            if self.vault_dir != root_path {
                if ui.button("Up").clicked() {
                    if let Some(p) = self.vault_dir.parent() {
                        self.vault_dir = p.to_path_buf();
                        self.refresh_vault();
                    }
                }
            }
            ui.label(RichText::new(self.vault_dir.display().to_string()).strong());
            ui.separator();
            ui.label("Filter:");
            if ui
                .add(egui::TextEdit::singleline(&mut self.vault_filter).desired_width(180.0))
                .changed()
            {
                self.refresh_vault();
            }
            if ui.button("Open in File Manager").clicked() {
                if let Err(e) = open_with_system(&self.vault_dir.display().to_string()) {
                    self.toast(e);
                }
            }
        });
        if let Some(err) = &self.vault_error {
            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
        }
        ui.separator();

        let entries = self.vault_entries.clone();
        let mut next_dir: Option<PathBuf> = None;

        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("vault_list")
                .auto_shrink([false, false])
                .show(&mut cols[0], |ui| {
                    for ent in entries {
                        let lbl = if ent.is_dir {
                            format!("[DIR]  {}", ent.name)
                        } else {
                            format!("{}  ({})", ent.name, format_bytes(ent.size))
                        };
                        if ui.selectable_label(false, lbl).clicked() {
                            if ent.is_dir {
                                next_dir = Some(ent.path);
                            } else {
                                let p = ent.path.display().to_string();
                                let lower = ent.name.to_lowercase();
                                if lower.ends_with(".md")
                                    || lower.ends_with(".txt")
                                    || lower.ends_with(".json")
                                    || lower.ends_with(".yaml")
                                    || lower.ends_with(".yml")
                                    || lower.ends_with(".csv")
                                    || lower.ends_with(".log")
                                    || lower.ends_with(".html")
                                {
                                    let content = read_text_preview(&p, 64 * 1024);
                                    self.vault_preview = Some((ent.name, content));
                                } else if let Err(e) = open_with_system(&p) {
                                    self.toast(e);
                                }
                            }
                        }
                    }
                });

            egui::ScrollArea::vertical()
                .id_salt("vault_preview")
                .auto_shrink([false, false])
                .show(&mut cols[1], |ui| {
                    if let Some((title, body)) = &self.vault_preview {
                        ui.label(RichText::new(title).strong().color(accent));
                        ui.separator();
                        ui.label(body);
                    } else {
                        ui.label(
                            RichText::new(
                                "Select a text/markdown/note file to preview inline, or click any binary/media file to open natively.",
                            )
                            .weak(),
                        );
                    }
                });
        });

        if let Some(d) = next_dir {
            self.vault_dir = d;
            self.vault_filter.clear();
            self.refresh_vault();
        }
    }

    fn render_research(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new("Research & Notes Library").color(accent));
            ui.label(format!(
                "({} docs · {} passages)",
                self.research.docs.len(),
                self.research.passage_count
            ));
        });
        if let Some(err) = &self.research.error {
            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Search docs & passages:");
            if ui
                .add(egui::TextEdit::singleline(&mut self.research_query).desired_width(300.0))
                .changed()
            {
                self.research_passages = search_research_passages(&self.cfg, &self.research_query, 40);
            }
        });
        ui.separator();

        let q = self.research_query.trim().to_lowercase();
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("res_list")
                .auto_shrink([false, false])
                .show(&mut cols[0], |ui| {
                    if !self.research_passages.is_empty() {
                        ui.label(
                            RichText::new(format!("Matching Passages ({})", self.research_passages.len()))
                                .strong()
                                .color(accent),
                        );
                        for p in &self.research_passages {
                            if ui
                                .selectable_label(false, format!("{} [{}]", p.title, p.locator))
                                .clicked()
                            {
                                self.research_preview =
                                    Some((format!("{} ({})", p.title, p.locator), p.body.clone()));
                            }
                        }
                        ui.separator();
                    }
                    ui.label(RichText::new("Documents").strong());
                    for d in &self.research.docs {
                        if !q.is_empty()
                            && !d.title.to_lowercase().contains(&q)
                            && !d.notebook.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        if ui
                            .selectable_label(false, format!("[{}] {}", d.notebook, d.title))
                            .clicked()
                        {
                            let txt = read_text_preview(&d.full_path, 96 * 1024);
                            self.research_preview = Some((d.title.clone(), txt));
                        }
                    }
                });

            egui::ScrollArea::vertical()
                .id_salt("res_preview")
                .auto_shrink([false, false])
                .show(&mut cols[1], |ui| {
                    if let Some((title, body)) = &self.research_preview {
                        ui.label(RichText::new(title).strong().color(accent));
                        ui.separator();
                        ui.label(body);
                    } else {
                        ui.label(RichText::new("Select a document or search passage to read offline.").weak());
                    }
                });
        });
    }

    fn render_wiki(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new("Offline Wiki").color(accent));
            if let Some(book) = &self.wiki_book {
                ui.label(RichText::new(format!("Book: {}", book)).weak());
            } else if ui.button("Connect Kiwix").clicked() {
                match discover_book(&self.cfg.wiki_url) {
                    Ok(b) => {
                        self.wiki_book = Some(b);
                        self.wiki_error = None;
                    }
                    Err(e) => self.wiki_error = Some(e),
                }
            }
        });
        if let Some(err) = &self.wiki_error {
            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
        }

        ui.horizontal(|ui| {
            ui.label("Search Offline Wiki:");
            let resp = ui.add(egui::TextEdit::singleline(&mut self.wiki_query).desired_width(320.0));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("Search").clicked() || enter {
                let q = self.wiki_query.clone();
                self.run_wiki_search(q);
            }
        });
        ui.separator();

        let hits = self.wiki_hits.clone();
        let mut load_hit: Option<WikiHit> = None;
        let mut ask_about: Option<String> = None;

        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("wiki_hits")
                .auto_shrink([false, false])
                .show(&mut cols[0], |ui| {
                    if hits.is_empty() {
                        ui.label(RichText::new("Search any topic (e.g. 'Synthesis', 'Rust', 'Harmony') to browse offline.").weak());
                    }
                    for h in hits {
                        if ui.selectable_label(false, &h.title).clicked() {
                            load_hit = Some(h);
                        }
                    }
                });

            egui::ScrollArea::vertical()
                .id_salt("wiki_article")
                .auto_shrink([false, false])
                .show(&mut cols[1], |ui| {
                    if let Some(art) = &self.wiki_article {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&art.title).strong().size(17.0).color(accent));
                            if ui.button("Ask AI about this").clicked() {
                                let excerpt: String = art.text.chars().take(1200).collect();
                                ask_about = Some(format!("Summarize '{}' based on this Offline Wiki excerpt:\n{}", art.title, excerpt));
                            }
                        });
                        ui.separator();
                        ui.label(&art.text);
                    } else {
                        ui.label(RichText::new("Select an article on the left to read completely offline.").weak());
                    }
                });
        });

        if let Some(hit) = load_hit {
            if let Some(book) = &self.wiki_book {
                match fetch_article(&self.cfg.wiki_url, book, &hit.path, &hit.title) {
                    Ok(art) => self.wiki_article = Some(art),
                    Err(e) => self.toast(e),
                }
            }
        }
        if let Some(prompt) = ask_about {
            self.tab = Tab::AiVoice;
            self.send_ai_prompt(prompt);
        }
    }

    fn render_ai_voice(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();

        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new("AI Assistant & Voice Control").color(accent));
            ui.label(RichText::new(format!("Provider: {}", self.cfg.ai.provider.label())).weak());
        });

        // Easy Provider / API Key / Local AI Configuration Bar
        egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(10.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Provider:");
                egui::ComboBox::from_id_salt("ai_provider_combo")
                    .selected_text(self.cfg.ai.provider.label())
                    .show_ui(ui, |ui| {
                        for prov in [
                            AiProvider::Ollama,
                            AiProvider::LocalOpenAi,
                            AiProvider::OpenAi,
                            AiProvider::Gemini,
                            AiProvider::Anthropic,
                            AiProvider::Custom,
                        ] {
                            if ui.selectable_value(&mut self.cfg.ai.provider, prov.clone(), prov.label()).clicked() {
                                self.cfg.ai.base_url = prov.default_base_url().to_string();
                                self.cfg.ai.model = prov.default_model().to_string();
                            }
                        }
                    });

                ui.label("Model:");
                ui.add(egui::TextEdit::singleline(&mut self.cfg.ai.model).desired_width(150.0));

                if ui.button("Refresh Local Models").clicked() {
                    match list_local_models(&self.cfg.ai) {
                        Ok(list) => {
                            if let Some(first) = list.first() {
                                if self.cfg.ai.model.is_empty() {
                                    self.cfg.ai.model = first.clone();
                                }
                            }
                            self.ai_models_status = format!("{} models found", list.len());
                            self.ai_models = list;
                        }
                        Err(e) => self.ai_models_status = e,
                    }
                }
                if !self.ai_models.is_empty() {
                    egui::ComboBox::from_id_salt("ai_discovered_models")
                        .selected_text("Pick")
                        .show_ui(ui, |ui| {
                            for m in &self.ai_models {
                                ui.selectable_value(&mut self.cfg.ai.model, m.clone(), m);
                            }
                        });
                }
                if !self.ai_models_status.is_empty() {
                    ui.label(RichText::new(&self.ai_models_status).small().weak());
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Base URL:");
                ui.add(egui::TextEdit::singleline(&mut self.cfg.ai.base_url).desired_width(230.0));

                if self.cfg.ai.provider.needs_api_key() || !self.cfg.ai.api_key.is_empty() {
                    ui.label("API Key:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.ai.api_key)
                            .password(!self.show_api_key)
                            .desired_width(190.0),
                    );
                    ui.checkbox(&mut self.show_api_key, "Show");
                }

                ui.checkbox(&mut self.cfg.ai.ground_with_wiki, "Ground with Offline Wiki & Research");
                ui.checkbox(&mut self.cfg.ai.speak_replies, "Speak Replies");

                if ui.button("Save AI Config").clicked() {
                    match self.cfg.save() {
                        Ok(()) => self.toast("Saved AI & API config locally (0600)"),
                        Err(e) => self.toast(e),
                    }
                }
            });
        });

        ui.add_space(6.0);

        // Voice Activation & Microphone Controls
        egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(10.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut voice_on = self.cfg.voice.enabled;
                if ui.checkbox(&mut voice_on, RichText::new("Enable Microphone & Voice Control").strong()).changed() {
                    self.cfg.voice.enabled = voice_on;
                    if !voice_on {
                        self.voice.stop();
                        self.voice_status = "Disabled".to_string();
                    } else {
                        self.voice_status = "Idle".to_string();
                    }
                    let _ = self.cfg.save();
                }

                ui.separator();
                ui.label("Input Mic:");
                let selected_label = if self.cfg.voice.input_device.trim().is_empty() {
                    "Auto (First Real Mic)".to_string()
                } else {
                    self.audio_inputs
                        .iter()
                        .find(|(id, _)| id == &self.cfg.voice.input_device)
                        .map(|(_, desc)| desc.clone())
                        .unwrap_or_else(|| self.cfg.voice.input_device.clone())
                };
                let mut mic_changed = false;
                egui::ComboBox::from_id_salt("voice_input_combo")
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut self.cfg.voice.input_device, String::new(), "Auto (First Real Mic)")
                            .clicked()
                        {
                            mic_changed = true;
                        }
                        for (id, desc) in &self.audio_inputs {
                            if ui
                                .selectable_value(&mut self.cfg.voice.input_device, id.clone(), desc)
                                .clicked()
                            {
                                mic_changed = true;
                            }
                        }
                    });
                if mic_changed {
                    let _ = self.cfg.save();
                    if self.voice.is_running() {
                        let wake = self.voice.mode_wake;
                        if let Err(e) = self.voice.start(&self.cfg, wake) {
                            self.toast(e);
                        }
                    }
                }
                if ui.button("Refresh Mics").clicked() {
                    self.audio_inputs = list_audio_inputs();
                }
            });

            if let Some((_, first_desc)) = self.audio_inputs.first() {
                ui.label(
                    RichText::new(format!(
                        "Detected {} physical mic(s) — {}",
                        self.audio_inputs.len(),
                        first_desc
                    ))
                    .small()
                    .color(Color32::from_rgb(74, 222, 128)),
                );
            } else {
                ui.label(
                    RichText::new("No physical microphone currently detected (plug in a USB/headset mic or switch Voice off).")
                        .small()
                        .color(Color32::from_rgb(251, 191, 36)),
                );
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let can_listen = self.cfg.voice.enabled;
                if ui
                    .add_enabled(
                        can_listen,
                        egui::Button::new(RichText::new("Push-to-Talk (Speak)").strong().color(accent)),
                    )
                    .clicked()
                {
                    if let Err(e) = self.voice.start(&self.cfg, false) {
                        self.toast(e);
                    }
                }
                let wake_lbl = if self.voice.is_running() && self.voice.mode_wake {
                    format!("Stop Wake Word ('{}')", self.cfg.voice.wake_word)
                } else {
                    format!("Hands-Free Wake ('{}')", self.cfg.voice.wake_word)
                };
                if ui.add_enabled(can_listen, egui::Button::new(wake_lbl)).clicked() {
                    if self.voice.is_running() && self.voice.mode_wake {
                        self.voice.stop();
                        self.voice_status = "Idle".to_string();
                    } else if let Err(e) = self.voice.start(&self.cfg, true) {
                        self.toast(e);
                    }
                }
                if self.voice.is_running() && ui.button("Stop Mic").clicked() {
                    self.voice.stop();
                    self.voice_status = "Idle".to_string();
                }
                ui.label(RichText::new(format!("Status: {}", self.voice_status)).strong());
                if !self.voice_last_heard.is_empty() {
                    ui.label(RichText::new(format!("Heard: \"{}\"", self.voice_last_heard)).weak());
                }
            });
            ui.label(
                RichText::new("Try saying: \"play music\", \"next track\", \"open media\", \"search wiki for synthesis\", or any question for AI.")
                    .small()
                    .weak(),
            );
        });

        ui.add_space(6.0);

        // Chat History
        let chat_h = (ui.available_height() - 48.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("ai_chat_scroll")
            .max_height(chat_h)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.ai_history.is_empty() {
                    ui.label(RichText::new("Ask a question below or use Voice Activation above.").weak());
                }
                for msg in &self.ai_history {
                    let is_user = msg.role == "user";
                    egui::Frame::none()
                        .fill(if is_user { Color32::from_rgb(26, 46, 72) } else { card_bg })
                        .rounding(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if is_user { "You" } else { "Assistant" })
                                    .strong()
                                    .color(if is_user { Color32::WHITE } else { accent }),
                            );
                            ui.label(&msg.content);
                        });
                    ui.add_space(4.0);
                }
                if self.ai_pending.is_some() {
                    ui.label(RichText::new("Thinking...").color(accent));
                }
            });

        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.ai_input)
                    .desired_width((ui.available_width() - 150.0).max(180.0))
                    .hint_text("Ask Local AI or Cloud API..."),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (ui.button("Send").clicked() || enter) && self.ai_pending.is_none() {
                let p = std::mem::take(&mut self.ai_input);
                self.send_ai_prompt(p);
            }
            if ui.button("Clear").clicked() {
                self.ai_history.clear();
            }
        });
    }

    fn render_apps(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();
        ui.heading(RichText::new("Native Studio, Creator & Games Launcher").color(accent));
        ui.label("Launches directly on this machine from your local config.json.");
        ui.add_space(8.0);

        if self.cfg.apps.is_empty() {
            ui.label(RichText::new("No apps configured in config.json.").weak());
            return;
        }

        let mut categories: Vec<String> = Vec::new();
        for a in &self.cfg.apps {
            if !categories.contains(&a.category) {
                categories.push(a.category.clone());
            }
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for cat in categories {
                ui.label(RichText::new(&cat).strong().size(16.0).color(accent));
                ui.horizontal_wrapped(|ui| {
                    for app in self.cfg.apps.iter().filter(|a| a.category == cat).cloned().collect::<Vec<_>>() {
                        egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                            ui.set_width(265.0);
                            ui.label(RichText::new(&app.name).strong().size(15.0));
                            ui.label(RichText::new(&app.desc).weak().small());
                            ui.add_space(6.0);
                            if ui.button(format!("Launch {}", app.name)).clicked() {
                                match launch_app(&self.cfg, &app) {
                                    Ok(()) => self.toast(format!("Launched {}", app.name)),
                                    Err(e) => self.toast(e),
                                }
                            }
                        });
                    }
                });
                ui.add_space(10.0);
            }
        });
    }

    fn render_system(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();
        ui.heading(RichText::new("System Health & Settings").color(accent));

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !self.cfg.keepawake_status_path.is_empty() {
                egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                    ui.label(RichText::new("Smart Idle / Power Saver Guard").strong().size(15.0));
                    ui.label(if self.health.keepawake.inhibited {
                        "Status: INHIBITED (Screen stays awake)"
                    } else {
                        "Status: IDLE (Power Saver active)"
                    });
                    if !self.health.keepawake.reasons.is_empty() {
                        ui.label(format!("Triggers: {}", self.health.keepawake.reasons.join(" · ")));
                    }
                    ui.horizontal(|ui| {
                        let mut forced = self.health.keepawake.manual_force;
                        if ui.checkbox(&mut forced, "Always-Awake Manual Override").changed() {
                            set_keepawake_force(&self.cfg, forced);
                            self.health = read_system_health(&self.cfg);
                        }
                        if ui.button("Refresh").clicked() {
                            self.health = read_system_health(&self.cfg);
                        }
                    });
                });
                ui.add_space(8.0);
            }

            if !self.cfg.touchscreen_device.trim().is_empty() {
                egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                    ui.label(RichText::new("Touchscreen Control").strong().size(15.0));
                    let ts_label = match self.health.touchscreen_on {
                        Some(true) => "Touchscreen: ON",
                        Some(false) => "Touchscreen: OFF",
                        None => "Touchscreen: Unknown",
                    };
                    ui.label(ts_label);
                    ui.horizontal(|ui| {
                        if ui.button("Turn ON").clicked() {
                            match toggle_touchscreen(&self.cfg, true) {
                                Ok(_) => self.toast("Touchscreen enabled"),
                                Err(e) => self.toast(e),
                            }
                            self.health = read_system_health(&self.cfg);
                        }
                        if ui.button("Turn OFF").clicked() {
                            match toggle_touchscreen(&self.cfg, false) {
                                Ok(_) => self.toast("Touchscreen disabled"),
                                Err(e) => self.toast(e),
                            }
                            self.health = read_system_health(&self.cfg);
                        }
                    });
                });
                ui.add_space(8.0);
            }

            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.label(RichText::new("Hardware & Local Services").strong().size(15.0));
                ui.label(format!(
                    "RAM: {:.2} / {:.2} GB  |  Disk Free: {:.1} / {:.1} GB  |  Load: {}",
                    self.health.mem_used_gb,
                    self.health.mem_total_gb,
                    self.health.disk_avail_gb,
                    self.health.disk_total_gb,
                    self.health.load_avg
                ));
                for (svc, state) in &self.health.services {
                    let col = if state == "active" {
                        Color32::from_rgb(74, 222, 128)
                    } else {
                        Color32::from_rgb(248, 113, 113)
                    };
                    ui.horizontal(|ui| {
                        ui.label(format!("{:24}", svc));
                        ui.label(RichText::new(state).color(col).strong());
                    });
                }
            });

            ui.add_space(8.0);
            egui::Frame::none().fill(card_bg).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.label(RichText::new("Local Configuration (~/.config/nexus-desktop/config.json)").strong().size(15.0));
                egui::Grid::new("cfg_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("App Title:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.app_title).desired_width(360.0));
                    ui.end_row();

                    ui.label("Music DB:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.music_db_path).desired_width(360.0));
                    ui.end_row();

                    ui.label("Media DB:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.media_db_path).desired_width(360.0));
                    ui.end_row();

                    ui.label("Thumbs Dir:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.media_thumbs_dir).desired_width(360.0));
                    ui.end_row();

                    ui.label("Research DB:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.research_db_path).desired_width(360.0));
                    ui.end_row();

                    ui.label("Vault Root:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.vault_root).desired_width(360.0));
                    ui.end_row();

                    ui.label("Offline Wiki URL:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.wiki_url).desired_width(360.0));
                    ui.end_row();

                    ui.label("Wake Word:");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.voice.wake_word).desired_width(180.0));
                    ui.end_row();

                    ui.label("Microphone / Voice:");
                    if ui
                        .checkbox(&mut self.cfg.voice.enabled, "Enable Microphone & Voice Control")
                        .changed()
                    {
                        if !self.cfg.voice.enabled {
                            self.voice.stop();
                            self.voice_status = "Disabled".to_string();
                        } else {
                            self.voice_status = "Idle".to_string();
                        }
                    }
                    ui.end_row();
                });

                if ui.button("Save & Reload Catalogs").clicked() {
                    match self.cfg.save() {
                        Ok(()) => {
                            self.music = load_music_catalog(&self.cfg);
                            self.rebuild_music_filter();
                            self.media_meta = load_media_meta(&self.cfg);
                            self.media_timeline = self.media_meta.timeline.clone();
                            self.media_dirty = true;
                            self.research = load_research_catalog(&self.cfg);
                            self.vault_dir = PathBuf::from(self.cfg.expand(&self.cfg.vault_root));
                            self.refresh_vault();
                            sync_remote_dbs_async(&self.cfg, self.db_sync_done.clone());
                            self.toast("Saved config and reloaded catalogs");
                        }
                        Err(e) => self.toast(e),
                    }
                }
            });
        });
    }
}
