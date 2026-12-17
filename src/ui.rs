use crate::ai::{ask_ai_async, list_local_models, AiReply, ChatMessage};
use crate::audio::{AudioPlayer, AudioSnapshot};
use crate::config::{AiProvider, AppConfig, LauncherApp, PathRewrite};
use crate::data::{
    cached_db_path, find_cover_in_track_dir, format_bytes, format_duration, format_ym_heading,
    launch_app, list_vault_dir, load_media_meta, load_music_catalog, load_research_catalog,
    open_with_system, query_media_assets, query_media_timeline, read_system_health,
    read_text_preview, search_research_passages, set_keepawake_force, sync_remote_dbs_async,
    toggle_touchscreen, MediaAsset, MediaCatalog, MusicCatalog, MusicLibrary, MusicPlaylist,
    MusicTrack, ResearchCatalog, ResearchDoc, ResearchPassage, SystemHealth, TimelineMonth,
    VaultEntry,
};
use crate::eq::{
    EqConfig, StereoEqProcessor, EQ_BANDS, EQ_LABELS, EQ_MAX_DB, EQ_MIN_DB, EQ_PRESETS,
};
use crate::theme::{
    ThemeMode, LCARS_CARD, LCARS_CREAM, LCARS_GOLD, LCARS_ICE, LCARS_LAVENDER, LCARS_MINT,
    LCARS_ORANGE, LCARS_PEACH, LCARS_PERIWINKLE, LCARS_RED, LCARS_VOID,
};
use crate::voice::{
    list_audio_inputs, parse_voice_command, speak_text, VoiceAction, VoiceController, VoiceEvent,
};
use crate::wiki::{discover_book, fetch_article, search_wiki, WikiArticle, WikiHit};
use egui::{
    Align2, Color32, ColorImage, FontId, Key, Margin, Pos2, Rect, RichText, Rounding, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use crate::compat::{Instant, SystemTime, UNIX_EPOCH};
use std::time::Duration;

fn brighten_color(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
    )
}

fn lcars_stardate() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(1_700_000_000.0);
    let sd = 41000.0 + ((secs - 1_577_836_800.0) / 86400.0) * 2.7397;
    format!("SD {:.1} · LCARS 47-NEXUS", sd)
}

fn lcars_pill_btn(
    ui: &mut egui::Ui,
    label: &str,
    fill: Color32,
    text_col: Color32,
    border: Option<Color32>,
    height: f32,
    font_size: f32,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(font_size),
        text_col,
    );
    let width = (galley.size().x + 24.0).max(58.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let bg = if resp.hovered() && fill != Color32::BLACK {
        brighten_color(fill, 24)
    } else if resp.hovered() {
        Color32::from_rgb(24, 24, 38)
    } else {
        fill
    };
    let rounding = Rounding::same(height * 0.5);
    ui.painter().rect_filled(rect, rounding, bg);
    if let Some(bcol) = border {
        ui.painter()
            .rect_stroke(rect.shrink(0.75), rounding, Stroke::new(1.5_f32, bcol));
    }
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        text_col,
    );
    resp
}

fn lcars_segmented_bar(ui: &mut egui::Ui) {
    let w = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 7.0), Sense::hover());
    let segments = [
        (0.10_f32, LCARS_ORANGE),
        (0.13_f32, LCARS_PEACH),
        (0.14_f32, LCARS_LAVENDER),
        (0.17_f32, LCARS_PERIWINKLE),
        (0.38_f32, LCARS_GOLD),
        (0.08_f32, LCARS_ICE),
    ];
    let gap = 4.0_f32;
    let usable = (rect.width() - gap * (segments.len() as f32 - 1.0)).max(10.0);
    let mut x = rect.left();
    for (idx, (frac, col)) in segments.iter().enumerate() {
        let seg_w = if idx + 1 == segments.len() {
            (rect.right() - x).max(4.0)
        } else {
            (usable * *frac).max(4.0)
        };
        let seg = Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(x + seg_w, rect.bottom()));
        ui.painter().rect_filled(seg, Rounding::same(1.0), *col);
        x += seg_w + gap;
    }
}

fn lcars_section_cap(ui: &mut egui::Ui, title: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 25.0), Sense::hover());
    let rounding = Rounding {
        nw: 0.0,
        sw: 0.0,
        ne: 12.5,
        se: 0.0,
    };
    ui.painter().rect_filled(rect, rounding, LCARS_ORANGE);
    ui.painter().text(
        Pos2::new(rect.right() - 14.0, rect.center().y),
        Align2::RIGHT_CENTER,
        title,
        FontId::proportional(12.5),
        Color32::BLACK,
    );
}

fn lcars_nav_block(
    ui: &mut egui::Ui,
    code: &str,
    label: &str,
    color: Color32,
    selected: bool,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 37.0), Sense::click());
    let rounding = Rounding {
        nw: 0.0,
        sw: 0.0,
        ne: 18.5,
        se: 18.5,
    };
    let fill = if resp.hovered() {
        brighten_color(color, 26)
    } else {
        color
    };
    ui.painter().rect_filled(rect, rounding, fill);
    if selected {
        let bar = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 6.0, rect.bottom()));
        ui.painter().rect_filled(bar, Rounding::ZERO, LCARS_CREAM);
        ui.painter()
            .rect_stroke(rect.shrink(0.75), rounding, Stroke::new(1.5_f32, LCARS_CREAM));
    }
    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 5.0),
        Align2::LEFT_BOTTOM,
        code,
        FontId::proportional(10.5),
        Color32::BLACK,
    );
    ui.painter().text(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        label,
        FontId::proportional(13.0),
        Color32::BLACK,
    );
    resp
}

fn draw_orange_rule(ui: &mut egui::Ui) {
    let w = ui.available_width().max(20.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 2.0), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::ZERO, LCARS_ORANGE);
}

#[derive(Debug, Clone, Copy)]
enum TransportGlyph {
    Shuffle,
    Prev,
    Play,
    Pause,
    Next,
    Stop,
    Expand,
}

fn lcars_circle_transport(
    ui: &mut egui::Ui,
    glyph: TransportGlyph,
    filled: bool,
    active: bool,
    diameter: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let c = rect.center();
    let r = diameter * 0.5;
    let use_filled = filled || active || resp.hovered();
    let bg = if use_filled {
        if resp.hovered() {
            brighten_color(LCARS_ORANGE, 22)
        } else {
            LCARS_ORANGE
        }
    } else {
        LCARS_VOID
    };
    let rounding = if matches!(glyph, TransportGlyph::Expand) {
        Rounding::same(6.0)
    } else {
        Rounding::same(r)
    };
    ui.painter().rect_filled(rect, rounding, bg);
    if !use_filled {
        ui.painter()
            .rect_stroke(rect.shrink(0.75), rounding, Stroke::new(1.5_f32, LCARS_PEACH));
    }
    let fg = if use_filled { Color32::BLACK } else { LCARS_GOLD };
    let st = Stroke::new(1.7_f32, fg);
    match glyph {
        TransportGlyph::Play => {
            let s = r * 0.42;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-s * 0.65, -s),
                    c + Vec2::new(s * 0.95, 0.0),
                    c + Vec2::new(-s * 0.65, s),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        TransportGlyph::Pause => {
            let w = r * 0.22;
            let h = r * 0.46;
            ui.painter().rect_filled(
                Rect::from_center_size(c + Vec2::new(-w * 1.1, 0.0), Vec2::new(w, h * 2.0)),
                Rounding::same(1.0),
                fg,
            );
            ui.painter().rect_filled(
                Rect::from_center_size(c + Vec2::new(w * 1.1, 0.0), Vec2::new(w, h * 2.0)),
                Rounding::same(1.0),
                fg,
            );
        }
        TransportGlyph::Prev => {
            let s = r * 0.36;
            ui.painter().line_segment([c + Vec2::new(-s, -s), c + Vec2::new(-s, s)], st);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-s * 0.65, 0.0),
                    c + Vec2::new(s * 0.85, -s),
                    c + Vec2::new(s * 0.85, s),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        TransportGlyph::Next => {
            let s = r * 0.36;
            ui.painter().line_segment([c + Vec2::new(s, -s), c + Vec2::new(s, s)], st);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-s * 0.85, -s),
                    c + Vec2::new(s * 0.65, 0.0),
                    c + Vec2::new(-s * 0.85, s),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        TransportGlyph::Stop => {
            let s = r * 0.68;
            ui.painter()
                .rect_filled(Rect::from_center_size(c, Vec2::splat(s)), Rounding::same(1.5), fg);
        }
        TransportGlyph::Shuffle => {
            let s = r * 0.42;
            ui.painter().line_segment(
                [c + Vec2::new(-s, s * 0.55), c + Vec2::new(s, -s * 0.55)],
                st,
            );
            ui.painter().line_segment(
                [c + Vec2::new(-s, -s * 0.55), c + Vec2::new(s, s * 0.55)],
                st,
            );
        }
        TransportGlyph::Expand => {
            let s = r * 0.38;
            ui.painter()
                .rect_stroke(Rect::from_center_size(c, Vec2::splat(s * 1.9)), Rounding::same(1.5), st);
        }
    }
    resp
}

fn split_cmd_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in input.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSubTab {
    General,
    ServerPaths,
    AiVoice,
    AppsServices,
    ServerGuide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayerDockMode {
    Bottom,
    Top,
    Compact,
}

impl PlayerDockMode {
    fn from_key(key: &str) -> Self {
        match key {
            "top" => PlayerDockMode::Top,
            "compact" | "mini" => PlayerDockMode::Compact,
            _ => PlayerDockMode::Bottom,
        }
    }

    fn key(self) -> &'static str {
        match self {
            PlayerDockMode::Bottom => "bottom",
            PlayerDockMode::Top => "top",
            PlayerDockMode::Compact => "compact",
        }
    }

    fn label(self) -> &'static str {
        match self {
            PlayerDockMode::Bottom => "Bottom",
            PlayerDockMode::Top => "Top",
            PlayerDockMode::Compact => "Compact",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MusicViewMode {
    Songs,
    Artists,
    Albums,
    Playlists,
    Favorites,
}

impl MusicViewMode {
    fn label(self) -> &'static str {
        match self {
            MusicViewMode::Songs => "Songs",
            MusicViewMode::Artists => "Artists",
            MusicViewMode::Albums => "Albums",
            MusicViewMode::Playlists => "Playlists",
            MusicViewMode::Favorites => "Favorites",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MusicSortBy {
    Title,
    Artist,
    Album,
    Duration,
}

impl MusicSortBy {
    fn label(self) -> &'static str {
        match self {
            MusicSortBy::Title => "Title",
            MusicSortBy::Artist => "Artist",
            MusicSortBy::Album => "Album",
            MusicSortBy::Duration => "Time",
        }
    }
}

#[derive(Clone)]
struct ScreenshotStep {
    filename: &'static str,
    theme: ThemeMode,
    tab: Tab,
    player_mode: PlayerDockMode,
    music_view: MusicViewMode,
    settings_tab: SettingsSubTab,
}

struct ScreenshotRunner {
    out_dir: PathBuf,
    steps: Vec<ScreenshotStep>,
    index: usize,
    applied: bool,
    wait_frames: u8,
    requested: bool,
}

impl ScreenshotRunner {
    fn new(out_dir: PathBuf, demo_mode: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = std::fs::create_dir_all(&out_dir);
        let steps = if demo_mode {
            vec![
                ScreenshotStep {
                    filename: "lcars-hub.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Hub,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "lcars-music.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "lcars-artists.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Artists,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "lcars-apps.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Apps,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "lcars-settings.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::System,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::ServerGuide,
                },
                ScreenshotStep {
                    filename: "dark-music.png",
                    theme: ThemeMode::Dark,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
            ]
        } else {
            vec![
                ScreenshotStep {
                    filename: "qa_01_lcars_hub.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Hub,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_02_lcars_music_songs.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_03_lcars_music_artists.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Artists,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_04_lcars_music_albums.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Albums,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_05_lcars_apps.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Apps,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_06_lcars_settings.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::System,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::ServerGuide,
                },
                ScreenshotStep {
                    filename: "qa_07_lcars_top_player.png",
                    theme: ThemeMode::TngLcars,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Top,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
                ScreenshotStep {
                    filename: "qa_08_dark_music.png",
                    theme: ThemeMode::Dark,
                    tab: Tab::Music,
                    player_mode: PlayerDockMode::Bottom,
                    music_view: MusicViewMode::Songs,
                    settings_tab: SettingsSubTab::General,
                },
            ]
        };
        Self {
            out_dir,
            steps,
            index: 0,
            applied: false,
            wait_frames: 0,
            requested: false,
        }
    }
}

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
    player_mode: PlayerDockMode,
    fullscreen: bool,
    maximized: bool,
    now_playing_full: bool,
    show_eq: bool,
    status_toast: Option<(String, Instant)>,

    // Music
    music: MusicCatalog,
    music_view: MusicViewMode,
    music_sort: MusicSortBy,
    music_sort_asc: bool,
    music_lib_filter: Option<i64>,
    music_playlist_filter: Option<String>,
    music_selected_artist: Option<String>,
    music_selected_album: Option<String>,
    music_search: String,
    music_filtered: Vec<usize>,
    music_queue: Vec<usize>,
    music_queue_pos: Option<usize>,
    shuffle: bool,
    shuffle_seed: u64,
    audio: AudioPlayer,
    last_audio_error: Option<String>,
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

    // System & Settings
    health: SystemHealth,
    last_health_poll: Instant,
    db_sync_done: Arc<AtomicBool>,
    settings_tab: SettingsSubTab,
    new_rw_from: String,
    new_rw_to: String,
    new_app_name: String,
    new_app_cat: String,
    new_app_desc: String,
    new_app_cmd: String,
    new_svc_name: String,
    voice_helper_str: String,
    voice_tts_str: String,
    guide_host: String,
    guide_user: String,
    guide_vault: String,
    conn_test_results: Vec<(String, bool, String)>,
    screenshot_runner: Option<ScreenshotRunner>,
}

fn demo_catalog_bundle(cfg: &mut AppConfig) -> (MusicCatalog, MediaCatalog, ResearchCatalog) {
    cfg.app_title = "Nexus Desktop".to_string();
    cfg.wiki_url = "http://127.0.0.1:8787".to_string();
    cfg.apps = vec![
        LauncherApp {
            id: "terminal".to_string(),
            name: "System Terminal".to_string(),
            category: "Creator & Studio".to_string(),
            desc: "Open local shell & SSH workspace".to_string(),
            cmd: vec!["x-terminal-emulator".to_string()],
        },
        LauncherApp {
            id: "daw".to_string(),
            name: "Studio DAW".to_string(),
            category: "Creator & Studio".to_string(),
            desc: "Multi-track audio & synth workstation".to_string(),
            cmd: vec!["reaper".to_string()],
        },
        LauncherApp {
            id: "modular".to_string(),
            name: "Modular Synth".to_string(),
            category: "Creator & Studio".to_string(),
            desc: "Standalone virtual Eurorack patcher".to_string(),
            cmd: vec!["cardinal".to_string()],
        },
        LauncherApp {
            id: "vault-fm".to_string(),
            name: "Vault Folder".to_string(),
            category: "Utilities".to_string(),
            desc: "Browse encrypted LAN / Tailscale Vault share".to_string(),
            cmd: vec!["xdg-open".to_string()],
        },
    ];

    let sample_tracks = [
        ("Orbital Horizon", "Synth Ensemble", "Deep Space Suites", 214.0, 5, true),
        ("Subspace Relay 47", "LCARS Acoustics", "Telemetry Tapes", 185.0, 5, true),
        ("Midnight Observatory", "Analog Drift", "Night Watch", 242.0, 4, false),
        ("Harborline Nocturne", "City Lights", "harborline.flac", 198.0, 5, true),
        ("Quantum Lattice", "Modular Trio", "Patchbook Vol. 2", 163.0, 4, false),
        ("Velvet Tape Loop", "Lo-Fi Archive", "Cassette Sessions", 149.0, 3, false),
        ("Solar Wind Prelude", "Synth Ensemble", "Deep Space Suites", 205.0, 5, true),
        ("Cold Storage Walk", "Analog Drift", "Night Watch", 177.0, 4, false),
        ("Starlight Promenade", "City Lights", "Harbor Sketches", 231.0, 4, true),
        ("Carrier Wave Nine", "LCARS Acoustics", "Telemetry Tapes", 168.0, 5, false),
        ("Northern Timberline", "Acoustic Field", "Pine & Rain", 254.0, 5, true),
        ("Warm Bias Drive", "Modular Trio", "Patchbook Vol. 2", 192.0, 4, false),
    ];

    let mut tracks = Vec::new();
    let mut fav_ids = HashSet::new();
    for (idx, (title, artist, album, dur, rating, starred)) in sample_tracks.iter().enumerate() {
        let id = format!("demo-track-{}", idx + 1);
        if *starred {
            fav_ids.insert(id.clone());
        }
        tracks.push(MusicTrack {
            id,
            library_id: if idx % 2 == 0 { 1 } else { 2 },
            title: (*title).to_string(),
            artist: (*artist).to_string(),
            album: (*album).to_string(),
            full_path: format!("/demo/Music/{}.flac", idx + 1),
            cover_path: None,
            duration_sec: *dur,
            rating: *rating,
            starred: *starred,
            search_blob: format!("{} {} {}", title, artist, album).to_lowercase(),
        });
    }

    let music = MusicCatalog {
        libraries: vec![
            MusicLibrary {
                id: 1,
                name: "Master Library".to_string(),
                path: "/Vault/Music".to_string(),
                total_songs: 6,
            },
            MusicLibrary {
                id: 2,
                name: "Studio Stems".to_string(),
                path: "/Vault/Stems".to_string(),
                total_songs: 6,
            },
        ],
        playlists: vec![MusicPlaylist {
            id: "demo-pl-1".to_string(),
            name: "Late Night Focus".to_string(),
            song_count: fav_ids.len() as i64,
            track_ids: fav_ids,
        }],
        tracks,
        error: None,
    };

    let media = MediaCatalog {
        collections: vec!["All".to_string(), "Studio".to_string(), "Field".to_string()],
        timeline: vec![
            TimelineMonth {
                ym: "2026-12".to_string(),
                year: "2026".to_string(),
                month_short: "Dec".to_string(),
                month_label: "December 2026".to_string(),
                count: 420,
            },
            TimelineMonth {
                ym: "2026-11".to_string(),
                year: "2026".to_string(),
                month_short: "Nov".to_string(),
                month_label: "November 2026".to_string(),
                count: 315,
            },
        ],
        total_count: 1480,
        error: None,
    };

    let research = ResearchCatalog {
        docs: vec![
            ResearchDoc {
                id: "doc-1".to_string(),
                scope: "local".to_string(),
                title: "Home Media Server Topology".to_string(),
                notebook: "Architecture".to_string(),
                kind: "md".to_string(),
                path: "notes/topology.md".to_string(),
                full_path: String::new(),
            },
            ResearchDoc {
                id: "doc-2".to_string(),
                scope: "local".to_string(),
                title: "Offline Kiwix & Ollama Guide".to_string(),
                notebook: "Operations".to_string(),
                kind: "md".to_string(),
                path: "notes/offline.md".to_string(),
                full_path: String::new(),
            },
        ],
        passage_count: 128,
        error: None,
    };

    (music, media, research)
}

impl NexusApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: AppConfig, start_fullscreen: bool) -> Self {
        Self::new_with_mode(cc, cfg, start_fullscreen, None, false)
    }

    pub fn new_with_mode(
        cc: &eframe::CreationContext<'_>,
        mut cfg: AppConfig,
        start_fullscreen: bool,
        screenshot_dir: Option<PathBuf>,
        demo_mode: bool,
    ) -> Self {
        let theme = ThemeMode::from_key(&cfg.theme);
        theme.apply(&cc.egui_ctx);
        let player_mode = PlayerDockMode::from_key(&cfg.player_mode);

        let (music, media_meta, research, vault_dir, vault_entries, vault_error, wiki_book, wiki_error) =
            if demo_mode {
                let (m, med, res) = demo_catalog_bundle(&mut cfg);
                (
                    m,
                    med,
                    res,
                    PathBuf::from("~/Vault"),
                    vec![
                        VaultEntry {
                            name: "01_Music_Library".to_string(),
                            path: PathBuf::from("~/Vault/01_Music_Library"),
                            is_dir: true,
                            size: 0,
                        },
                        VaultEntry {
                            name: "02_Photos_Archive".to_string(),
                            path: PathBuf::from("~/Vault/02_Photos_Archive"),
                            is_dir: true,
                            size: 0,
                        },
                        VaultEntry {
                            name: "README.md".to_string(),
                            path: PathBuf::from("~/Vault/README.md"),
                            is_dir: false,
                            size: 4096,
                        },
                    ],
                    None,
                    Some("wikipedia_en_all_nopic".to_string()),
                    None,
                )
            } else {
                let m = load_music_catalog(&cfg);
                let med = load_media_meta(&cfg);
                let res = load_research_catalog(&cfg);
                let vault_root = cfg.expand(&cfg.vault_root);
                let vdir = PathBuf::from(&vault_root);
                let (vent, verr) = match list_vault_dir(&cfg, &vdir, "") {
                    Ok(v) => (v, None),
                    Err(e) => (vec![], Some(e)),
                };
                let (wb, we) = if cfg.wiki_url.trim().is_empty() {
                    (None, Some("No wiki_url configured".to_string()))
                } else {
                    match discover_book(&cfg.wiki_url) {
                        Ok(b) => (Some(b), None),
                        Err(e) => (None, Some(e)),
                    }
                };
                (m, med, res, vdir, vent, verr, wb, we)
            };

        let media_timeline = media_meta.timeline.clone();
        let health = read_system_health(&cfg);
        let voice_enabled = cfg.voice.enabled;
        let voice_helper_str = cfg.voice.helper_cmd.join(" ");
        let voice_tts_str = cfg.voice.tts_cmd.join(" ");
        let screenshot_runner = screenshot_dir.map(|dir| ScreenshotRunner::new(dir, demo_mode));

        let mut app = Self {
            cfg,
            tab: Tab::Hub,
            theme,
            player_mode,
            fullscreen: start_fullscreen,
            maximized: false,
            now_playing_full: false,
            show_eq: false,
            status_toast: None,
            music,
            music_view: MusicViewMode::Songs,
            music_sort: MusicSortBy::Title,
            music_sort_asc: true,
            music_lib_filter: None,
            music_playlist_filter: None,
            music_selected_artist: None,
            music_selected_album: None,
            music_search: String::new(),
            music_filtered: Vec::new(),
            music_queue: Vec::new(),
            music_queue_pos: None,
            shuffle: false,
            shuffle_seed: 1,
            audio: AudioPlayer::new(),
            last_audio_error: None,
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
            settings_tab: SettingsSubTab::General,
            new_rw_from: String::new(),
            new_rw_to: String::new(),
            new_app_name: String::new(),
            new_app_cat: "Creator & Studio".to_string(),
            new_app_desc: String::new(),
            new_app_cmd: String::new(),
            new_svc_name: String::new(),
            voice_helper_str,
            voice_tts_str,
            guide_host: "my-server".to_string(),
            guide_user: "myuser".to_string(),
            guide_vault: "/home/myuser/Vault".to_string(),
            conn_test_results: Vec::new(),
            screenshot_runner,
        };
        app.rebuild_music_filter();
        app.audio.set_eq(&app.cfg.eq);
        if app.screenshot_runner.is_none() {
            app.refresh_media_query();
            sync_remote_dbs_async(&app.cfg, app.db_sync_done.clone());
        }
        app
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    fn apply_eq(&mut self, persist: bool) {
        self.audio.set_eq(&self.cfg.eq);
        if persist {
            let _ = self.cfg.save();
        }
    }

    fn render_eq_window(&mut self, ctx: &egui::Context) {
        if !self.show_eq {
            return;
        }
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();

        let mut open = self.show_eq;
        let frame = if is_lcars {
            egui::Frame::window(&ctx.style())
                .fill(LCARS_VOID)
                .stroke(Stroke::new(2.0_f32, LCARS_ORANGE))
                .rounding(Rounding::same(16.0))
                .inner_margin(Margin::same(14.0))
        } else {
            egui::Frame::window(&ctx.style())
                .fill(card_bg)
                .stroke(Stroke::new(1.0_f32, accent))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(14.0))
        };

        egui::Window::new(if is_lcars {
            "10-BAND EQUALIZER · LCARS DSP"
        } else {
            "10-Band Equalizer"
        })
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .default_width(720.0)
        .frame(frame)
        .show(ctx, |ui| {
            // Header controls: status + bypass + reset
            ui.horizontal_wrapped(|ui| {
                let status_txt = if self.cfg.eq.enabled {
                    format!("ACTIVE · {}", self.cfg.eq.preset)
                } else {
                    format!("BYPASSED · {}", self.cfg.eq.preset)
                };
                ui.label(
                    RichText::new(status_txt)
                        .strong()
                        .color(if is_lcars { LCARS_ICE } else { accent }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let reset_clicked = if is_lcars {
                        lcars_pill_btn(
                            ui,
                            "RESET FLAT",
                            LCARS_LAVENDER,
                            Color32::BLACK,
                            None,
                            24.0,
                            10.5,
                        )
                        .clicked()
                    } else {
                        ui.button("Reset Flat").clicked()
                    };
                    if reset_clicked {
                        self.cfg.eq.reset_flat();
                        self.apply_eq(true);
                    }

                    let power_lbl = if self.cfg.eq.enabled {
                        if is_lcars { "EQ: ON" } else { "EQ On" }
                    } else if is_lcars {
                        "BYPASS"
                    } else {
                        "Bypass"
                    };
                    let power_clicked = if is_lcars {
                        lcars_pill_btn(
                            ui,
                            power_lbl,
                            if self.cfg.eq.enabled { LCARS_ORANGE } else { LCARS_CARD },
                            if self.cfg.eq.enabled { Color32::BLACK } else { LCARS_GOLD },
                            Some(LCARS_ORANGE),
                            24.0,
                            10.5,
                        )
                        .clicked()
                    } else {
                        ui.selectable_label(self.cfg.eq.enabled, power_lbl).clicked()
                    };
                    if power_clicked {
                        self.cfg.eq.enabled = !self.cfg.eq.enabled;
                        self.apply_eq(true);
                    }
                });
            });

            ui.add_space(6.0);

            // Preset selector row
            ui.horizontal_wrapped(|ui| {
                for (idx, preset) in EQ_PRESETS.iter().enumerate() {
                    let active = self.cfg.eq.preset == preset.name;
                    let lcars_col = if idx % 2 == 0 { LCARS_PEACH } else { LCARS_LAVENDER };
                    let clicked = if is_lcars {
                        lcars_pill_btn(
                            ui,
                            &preset.name.to_uppercase(),
                            if active { LCARS_GOLD } else { lcars_col },
                            Color32::BLACK,
                            if active { Some(LCARS_CREAM) } else { None },
                            23.0,
                            10.0,
                        )
                        .clicked()
                    } else {
                        ui.selectable_label(active, preset.name).clicked()
                    };
                    if clicked {
                        self.cfg.eq.apply_preset(preset.name);
                        self.apply_eq(true);
                    }
                }
            });

            ui.add_space(8.0);

            // Frequency response curve display
            let plot_w = ui.available_width().max(320.0);
            let (plot_rect, _) = ui.allocate_exact_size(Vec2::new(plot_w, 102.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(
                plot_rect,
                Rounding::same(8.0),
                if is_lcars { LCARS_VOID } else { Color32::from_rgb(9, 17, 27) },
            );
            painter.rect_stroke(
                plot_rect,
                Rounding::same(8.0),
                Stroke::new(
                    1.2_f32,
                    if is_lcars { LCARS_PEACH } else { Color32::from_rgb(35, 58, 82) },
                ),
            );

            let pad_x = 12.0_f32;
            let pad_y = 10.0_f32;
            let inner = plot_rect.shrink2(Vec2::new(pad_x, pad_y));
            let y_for_db = |db: f32| -> f32 {
                inner.top() + ((15.0 - db.clamp(-15.0, 15.0)) / 30.0) * inner.height()
            };

            for db in [12.0_f32, 6.0, 0.0, -6.0, -12.0] {
                let y = y_for_db(db);
                let col = if db.abs() < 0.01 {
                    if is_lcars {
                        Color32::from_rgba_unmultiplied(255, 204, 102, 110)
                    } else {
                        Color32::from_rgba_unmultiplied(142, 169, 196, 110)
                    }
                } else {
                    Color32::from_rgba_unmultiplied(142, 169, 196, 36)
                };
                painter.line_segment([Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)], Stroke::new(1.0_f32, col));
            }

            let min_log = 20.0_f32.log10();
            let max_log = 20000.0_f32.log10();
            let steps = 64usize;
            let mut pts = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let freq = 10.0_f32.powf(min_log + (max_log - min_log) * t);
                let db = StereoEqProcessor::curve_db(
                    self.cfg.eq.enabled,
                    self.cfg.eq.preamp_db,
                    &self.cfg.eq.bands,
                    freq,
                    44100.0,
                );
                let x = inner.left() + t * inner.width();
                let y = y_for_db(db);
                pts.push(Pos2::new(x, y));
            }
            let curve_col = if !self.cfg.eq.enabled {
                Color32::from_rgb(120, 130, 145)
            } else if is_lcars {
                LCARS_GOLD
            } else {
                accent
            };
            painter.add(egui::Shape::line(pts, Stroke::new(2.2_f32, curve_col)));

            ui.add_space(8.0);

            // 11 vertical sliders: Preamp + 10 ISO bands
            let mut live_changed = false;
            let mut persist_now = false;
            ui.columns(EQ_BANDS + 1, |cols| {
                // Preamp column
                cols[0].vertical_centered(|ui| {
                    let pre_txt = if self.cfg.eq.preamp_db > 0.05 {
                        format!("{:+.1}", self.cfg.eq.preamp_db)
                    } else {
                        format!("{:.1}", self.cfg.eq.preamp_db)
                    };
                    ui.label(
                        RichText::new(pre_txt)
                            .small()
                            .color(if is_lcars { LCARS_GOLD } else { accent }),
                    );
                    ui.scope(|ui| {
                        ui.style_mut().spacing.slider_width = 140.0;
                        let resp = ui.add(
                            egui::Slider::new(&mut self.cfg.eq.preamp_db, EQ_MIN_DB..=EQ_MAX_DB)
                                .vertical()
                                .step_by(0.5)
                                .show_value(false),
                        );
                        if resp.double_clicked() {
                            self.cfg.eq.preamp_db = 0.0;
                            self.cfg.eq.preset = "Custom".to_string();
                            live_changed = true;
                            persist_now = true;
                        } else if resp.changed() {
                            self.cfg.eq.preamp_db = EqConfig::clamp_db(self.cfg.eq.preamp_db);
                            self.cfg.eq.preset = "Custom".to_string();
                            self.cfg.eq.enabled = true;
                            live_changed = true;
                        }
                        if resp.drag_stopped() {
                            persist_now = true;
                        }
                    });
                    ui.label(
                        RichText::new("PRE")
                            .strong()
                            .small()
                            .color(if is_lcars { LCARS_ORANGE } else { Color32::LIGHT_GRAY }),
                    );
                });

                for i in 0..EQ_BANDS {
                    cols[i + 1].vertical_centered(|ui| {
                        let val = self.cfg.eq.bands[i];
                        let val_txt = if val > 0.05 {
                            format!("{:+.1}", val)
                        } else {
                            format!("{:.1}", val)
                        };
                        ui.label(
                            RichText::new(val_txt)
                                .small()
                                .color(if is_lcars { LCARS_GOLD } else { accent }),
                        );
                        ui.scope(|ui| {
                            ui.style_mut().spacing.slider_width = 140.0;
                            let resp = ui.add(
                                egui::Slider::new(
                                    &mut self.cfg.eq.bands[i],
                                    EQ_MIN_DB..=EQ_MAX_DB,
                                )
                                .vertical()
                                .step_by(0.5)
                                .show_value(false),
                            );
                            if resp.double_clicked() {
                                self.cfg.eq.bands[i] = 0.0;
                                self.cfg.eq.preset = "Custom".to_string();
                                live_changed = true;
                                persist_now = true;
                            } else if resp.changed() {
                                self.cfg.eq.bands[i] = EqConfig::clamp_db(self.cfg.eq.bands[i]);
                                self.cfg.eq.preset = "Custom".to_string();
                                self.cfg.eq.enabled = true;
                                live_changed = true;
                            }
                            if resp.drag_stopped() {
                                persist_now = true;
                            }
                        });
                        ui.label(
                            RichText::new(EQ_LABELS[i])
                                .strong()
                                .small()
                                .color(if is_lcars { LCARS_ICE } else { Color32::GRAY }),
                        );
                    });
                }
            });

            if live_changed || persist_now {
                self.apply_eq(persist_now);
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new("ISO 10-band octave EQ (±12 dB) with soft peak limiter · Double-click any fader to reset")
                    .small()
                    .color(if is_lcars { LCARS_PEACH } else { Color32::GRAY }),
            );
        });

        self.show_eq = open;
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
        let tracks = &self.music.tracks;
        let sort_by = self.music_sort;
        let asc = self.music_sort_asc;
        self.music_filtered.sort_by(|&a, &b| {
            let ta = &tracks[a];
            let tb = &tracks[b];
            let ord = match sort_by {
                MusicSortBy::Title => ta.title.to_lowercase().cmp(&tb.title.to_lowercase()),
                MusicSortBy::Artist => ta
                    .artist
                    .to_lowercase()
                    .cmp(&tb.artist.to_lowercase())
                    .then_with(|| ta.album.to_lowercase().cmp(&tb.album.to_lowercase()))
                    .then_with(|| ta.title.to_lowercase().cmp(&tb.title.to_lowercase())),
                MusicSortBy::Album => ta
                    .album
                    .to_lowercase()
                    .cmp(&tb.album.to_lowercase())
                    .then_with(|| ta.title.to_lowercase().cmp(&tb.title.to_lowercase())),
                MusicSortBy::Duration => ta
                    .duration_sec
                    .partial_cmp(&tb.duration_sec)
                    .unwrap_or(std::cmp::Ordering::Equal),
            };
            if asc {
                ord
            } else {
                ord.reverse()
            }
        });
    }

    fn play_track_indices(&mut self, queue: Vec<usize>, pos: usize) {
        if pos >= queue.len() {
            return;
        }
        self.music_queue = queue;
        self.music_queue_pos = Some(pos);
        self.play_queue_pos(pos);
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
                #[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
fn load_texture_from_path(
    _ctx: &egui::Context,
    _name: &str,
    _path: &str,
    _max_dim: Option<u32>,
) -> Option<TextureHandle> {
    None
}

impl NexusApp {
    fn apply_player_mode(&mut self, mode: PlayerDockMode) {
        self.player_mode = mode;
        self.cfg.player_mode = mode.key().to_string();
        let _ = self.cfg.save();
    }

    fn render_lcars_footer(&mut self, ui: &mut egui::Ui) {
        egui::Frame::none()
            .fill(LCARS_VOID)
            .inner_margin(Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (lbl, target_tab) in [
                        ("HUB", Tab::Hub),
                        ("MUSIC", Tab::Music),
                        ("PHOTOS", Tab::Media),
                        ("VAULT", Tab::Vault),
                        ("OFFLINE WIKI", Tab::Wiki),
                        ("AI & VOICE", Tab::AiVoice),
                    ] {
                        let fill = if self.tab == target_tab {
                            LCARS_GOLD
                        } else {
                            LCARS_PEACH
                        };
                        if lcars_pill_btn(ui, lbl, fill, Color32::BLACK, None, 24.0, 10.5).clicked() {
                            self.tab = target_tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if lcars_pill_btn(
                            ui,
                            "QUICK SETTINGS",
                            LCARS_PERIWINKLE,
                            Color32::BLACK,
                            None,
                            24.0,
                            10.5,
                        )
                        .clicked()
                        {
                            self.tab = Tab::System;
                        }
                        let ka_lbl = if cfg!(target_arch = "wasm32") {
                            "BROWSER DEMO".to_string()
                        } else if self.health.keepawake.inhibited {
                            "AWAKE".to_string()
                        } else {
                            "READY".to_string()
                        };
                        ui.label(
                            RichText::new(format!(
                                "Dock: {} · Theme: {} · {}",
                                self.player_mode.label(),
                                self.theme.key(),
                                ka_lbl
                            ))
                            .small()
                            .color(LCARS_MINT),
                        );
                    });
                });
            });
    }

    fn render_player_dock_panel(
        &mut self,
        ctx: &egui::Context,
        snap: &AudioSnapshot,
        as_top: bool,
    ) {
        let accent = self.theme.accent();
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let compact = self.player_mode == PlayerDockMode::Compact;

        let panel_frame = if is_lcars {
            egui::Frame::none().fill(LCARS_VOID).inner_margin(Margin::ZERO)
        } else {
            egui::Frame::side_top_panel(&ctx.style())
        };

        let render_body = |app: &mut Self, ui: &mut egui::Ui| {
            if is_lcars {
                ui.spacing_mut().item_spacing.y = 0.0;
                draw_orange_rule(ui);
                if compact {
                    egui::Frame::none()
                        .fill(LCARS_VOID)
                        .inner_margin(Margin::symmetric(12.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.set_height(32.0);
                                let pg = if snap.playing && !snap.paused {
                                    TransportGlyph::Pause
                                } else {
                                    TransportGlyph::Play
                                };
                                if lcars_circle_transport(ui, TransportGlyph::Prev, false, false, 26.0)
                                    .on_hover_text("Previous")
                                    .clicked()
                                {
                                    app.play_prev();
                                }
                                if lcars_circle_transport(ui, pg, true, false, 30.0)
                                    .on_hover_text("Play / Pause")
                                    .clicked()
                                {
                                    if snap.track_id.is_empty() {
                                        app.play_track_at_filtered(0);
                                    } else if snap.finished_naturally || !snap.playing {
                                        app.audio.seek(0.0);
                                    } else {
                                        app.audio.toggle_pause();
                                    }
                                }
                                if lcars_circle_transport(ui, TransportGlyph::Next, false, false, 26.0)
                                    .on_hover_text("Next")
                                    .clicked()
                                {
                                    app.play_next();
                                }
                                ui.add_space(6.0);
                                let title_txt = if snap.title.is_empty() {
                                    format!("Nothing playing · {} tracks", app.music.tracks.len())
                                } else {
                                    format!("{} — {}", snap.title, snap.artist)
                                };
                                ui.label(RichText::new(title_txt).strong().color(LCARS_CREAM));
                                if let Some(err) = &snap.error {
                                    ui.label(RichText::new(err).color(LCARS_RED).small());
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if lcars_circle_transport(ui, TransportGlyph::Expand, false, false, 26.0)
                                        .on_hover_text("Full-Screen Now Playing")
                                        .clicked()
                                    {
                                        app.now_playing_full = true;
                                    }
                                    if lcars_pill_btn(
                                        ui,
                                        if app.cfg.eq.enabled { "EQ ON" } else { "EQ" },
                                        if app.cfg.eq.enabled { LCARS_GOLD } else { LCARS_PERIWINKLE },
                                        Color32::BLACK,
                                        if app.show_eq { Some(LCARS_CREAM) } else { None },
                                        22.0,
                                        9.5,
                                    )
                                    .on_hover_text("10-Band Audio Equalizer")
                                    .clicked()
                                    {
                                        app.show_eq = !app.show_eq;
                                    }
                                    if lcars_pill_btn(ui, "BTM", LCARS_PEACH, Color32::BLACK, None, 22.0, 9.5)
                                        .on_hover_text("Dock full bar at Bottom")
                                        .clicked()
                                    {
                                        app.apply_player_mode(PlayerDockMode::Bottom);
                                    }
                                    if lcars_pill_btn(ui, "TOP", LCARS_LAVENDER, Color32::BLACK, None, 22.0, 9.5)
                                        .on_hover_text("Dock full bar at Top")
                                        .clicked()
                                    {
                                        app.apply_player_mode(PlayerDockMode::Top);
                                    }
                                    ui.scope(|ui| {
                                        ui.style_mut().spacing.slider_width = 90.0;
                                        let mut vol = (app.audio.volume() * 100.0).round() as i32;
                                        if ui.add(egui::Slider::new(&mut vol, 0..=120).show_value(false)).changed() {
                                            app.audio.set_volume(vol as f32 / 100.0);
                                        }
                                    });
                                    ui.label(RichText::new("VOL").small().color(LCARS_ORANGE));
                                    let dur = snap.duration_sec.max(1.0) as f32;
                                    let mut pos = app.seek_drag.unwrap_or(snap.elapsed_sec as f32).clamp(0.0, dur);
                                    ui.label(RichText::new(format_duration(snap.duration_sec)).small().color(LCARS_GOLD));
                                    ui.scope(|ui| {
                                        ui.style_mut().spacing.slider_width = 180.0;
                                        let resp = ui.add(egui::Slider::new(&mut pos, 0.0..=dur).show_value(false));
                                        if resp.dragged() {
                                            app.seek_drag = Some(pos);
                                        } else if resp.drag_stopped() {
                                            app.seek_drag = None;
                                            app.audio.seek(pos as f64);
                                        } else if resp.clicked() {
                                            app.audio.seek(pos as f64);
                                        }
                                    });
                                    ui.label(RichText::new(format_duration(pos as f64)).small().color(LCARS_GOLD));
                                });
                            });
                        });
                } else {
                    egui::Frame::none()
                        .fill(LCARS_VOID)
                        .inner_margin(Margin::symmetric(12.0, 4.0))
                        .show(ui, |ui| {
                            let total_w = ui.available_width().max(640.0);
                            let left_w = (total_w * 0.23).clamp(170.0, 260.0);
                            let right_w = (total_w * 0.31).clamp(255.0, 360.0);
                            let center_w = (total_w - left_w - right_w - 16.0).max(240.0);

                            ui.horizontal(|ui| {
                                // Left: mini art badge + track title
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 58.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        let (icon_rect, icon_resp) =
                                            ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                                        ui.painter().rect_filled(
                                            icon_rect,
                                            Rounding::same(8.0),
                                            Color32::from_rgb(20, 26, 38),
                                        );
                                        ui.painter().text(
                                            icon_rect.center(),
                                            Align2::CENTER_CENTER,
                                            "♪",
                                            FontId::proportional(18.0),
                                            LCARS_ICE,
                                        );
                                        if icon_resp.on_hover_text("Now Playing").clicked() {
                                            app.now_playing_full = true;
                                        }
                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            if snap.title.is_empty() {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new("Nothing playing")
                                                            .strong()
                                                            .size(14.0)
                                                            .color(LCARS_CREAM),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!("{} tracks ready", app.music.tracks.len()))
                                                            .small()
                                                            .color(LCARS_GOLD),
                                                    )
                                                    .truncate(),
                                                );
                                            } else {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&snap.title)
                                                            .strong()
                                                            .size(14.0)
                                                            .color(LCARS_CREAM),
                                                    )
                                                    .truncate(),
                                                );
                                                if let Some(err) = &snap.error {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(err)
                                                                .small()
                                                                .color(LCARS_RED),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(err);
                                                } else {
                                                    let sub = if snap.playing && !snap.paused && snap.elapsed_sec < 0.05 {
                                                        if snap.artist.is_empty() {
                                                            "Starting audio...".to_string()
                                                        } else {
                                                            format!("{} · Starting audio...", snap.artist)
                                                        }
                                                    } else {
                                                        snap.artist.clone()
                                                    };
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(sub)
                                                                .small()
                                                                .color(LCARS_GOLD),
                                                        )
                                                        .truncate(),
                                                    );
                                                }
                                            }
                                        });
                                    },
                                );

                                // Center: circular transport controls + wide seek slider
                                ui.allocate_ui_with_layout(
                                    Vec2::new(center_w, 58.0),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        let row_w = 180.0_f32;
                                        ui.horizontal(|ui| {
                                            ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                                            if lcars_circle_transport(
                                                ui,
                                                TransportGlyph::Shuffle,
                                                false,
                                                app.shuffle,
                                                27.0,
                                            )
                                            .on_hover_text("Shuffle")
                                            .clicked()
                                            {
                                                app.shuffle = !app.shuffle;
                                            }
                                            if lcars_circle_transport(
                                                ui,
                                                TransportGlyph::Prev,
                                                false,
                                                false,
                                                27.0,
                                            )
                                            .on_hover_text("Previous")
                                            .clicked()
                                            {
                                                app.play_prev();
                                            }
                                            let pg = if snap.playing && !snap.paused {
                                                TransportGlyph::Pause
                                            } else {
                                                TransportGlyph::Play
                                            };
                                            if lcars_circle_transport(ui, pg, true, false, 34.0)
                                                .on_hover_text("Play / Pause")
                                                .clicked()
                                            {
                                                if snap.track_id.is_empty() {
                                                    app.play_track_at_filtered(0);
                                                } else if snap.finished_naturally || !snap.playing {
                                                    app.audio.seek(0.0);
                                                } else {
                                                    app.audio.toggle_pause();
                                                }
                                            }
                                            if lcars_circle_transport(
                                                ui,
                                                TransportGlyph::Next,
                                                false,
                                                false,
                                                27.0,
                                            )
                                            .on_hover_text("Next")
                                            .clicked()
                                            {
                                                app.play_next();
                                            }
                                            if lcars_circle_transport(
                                                ui,
                                                TransportGlyph::Stop,
                                                false,
                                                false,
                                                27.0,
                                            )
                                            .on_hover_text("Stop")
                                            .clicked()
                                            {
                                                app.audio.stop();
                                            }
                                        });
                                        ui.add_space(3.0);
                                        let slider_w = (center_w - 104.0).clamp(180.0, 520.0);
                                        let total_seek_w = slider_w + 88.0;
                                        ui.horizontal(|ui| {
                                            ui.add_space(((ui.available_width() - total_seek_w) * 0.5).max(0.0));
                                            let dur = snap.duration_sec.max(1.0) as f32;
                                            let mut pos = app
                                                .seek_drag
                                                .unwrap_or(snap.elapsed_sec as f32)
                                                .clamp(0.0, dur);
                                            ui.label(
                                                RichText::new(format_duration(pos as f64))
                                                    .small()
                                                    .color(LCARS_GOLD),
                                            );
                                            ui.scope(|ui| {
                                                ui.style_mut().spacing.slider_width = slider_w;
                                                let resp = ui.add(
                                                    egui::Slider::new(&mut pos, 0.0..=dur).show_value(false),
                                                );
                                                if resp.dragged() {
                                                    app.seek_drag = Some(pos);
                                                } else if resp.drag_stopped() {
                                                    app.seek_drag = None;
                                                    app.audio.seek(pos as f64);
                                                } else if resp.clicked() {
                                                    app.audio.seek(pos as f64);
                                                }
                                            });
                                            ui.label(
                                                RichText::new(format_duration(snap.duration_sec))
                                                    .small()
                                                    .color(LCARS_GOLD),
                                            );
                                        });
                                    },
                                );

                                // Right: dock toggles + volume + expand
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 58.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if lcars_circle_transport(
                                            ui,
                                            TransportGlyph::Expand,
                                            false,
                                            false,
                                            26.0,
                                        )
                                        .on_hover_text("Full-Screen Now Playing")
                                        .clicked()
                                        {
                                            app.now_playing_full = true;
                                        }
                                        let dock_lbl = if as_top { "BTM" } else { "TOP" };
                                        let dock_target = if as_top {
                                            PlayerDockMode::Bottom
                                        } else {
                                            PlayerDockMode::Top
                                        };
                                        if lcars_pill_btn(ui, dock_lbl, LCARS_LAVENDER, Color32::BLACK, None, 22.0, 9.5)
                                            .on_hover_text("Move player bar between Top and Bottom")
                                            .clicked()
                                        {
                                            app.apply_player_mode(dock_target);
                                        }
                                        if lcars_pill_btn(ui, "MINI", LCARS_ICE, Color32::BLACK, None, 22.0, 9.5)
                                            .on_hover_text("Switch to Compact player ribbon")
                                            .clicked()
                                        {
                                            app.apply_player_mode(PlayerDockMode::Compact);
                                        }
                                        if lcars_pill_btn(
                                            ui,
                                            if app.cfg.eq.enabled { "EQ ON" } else { "EQ" },
                                            if app.cfg.eq.enabled { LCARS_GOLD } else { LCARS_PERIWINKLE },
                                            Color32::BLACK,
                                            if app.show_eq { Some(LCARS_CREAM) } else { None },
                                            22.0,
                                            9.5,
                                        )
                                        .on_hover_text("10-Band Audio Equalizer")
                                        .clicked()
                                        {
                                            app.show_eq = !app.show_eq;
                                        }
                                        ui.scope(|ui| {
                                            ui.style_mut().spacing.slider_width = 90.0;
                                            let mut vol = (app.audio.volume() * 100.0).round() as i32;
                                            if ui
                                                .add(egui::Slider::new(&mut vol, 0..=120).show_value(false))
                                                .changed()
                                            {
                                                app.audio.set_volume(vol as f32 / 100.0);
                                            }
                                        });
                                        ui.label(RichText::new("VOL").small().color(LCARS_ORANGE));
                                    },
                                );
                            });
                        });
                }

                if !as_top {
                    draw_orange_rule(ui);
                    app.render_lcars_footer(ui);
                } else {
                    draw_orange_rule(ui);
                }
            } else {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Prev").clicked() {
                        app.play_prev();
                    }
                    let play_lbl = if snap.playing && !snap.paused { "Pause" } else { "Play" };
                    if ui.button(RichText::new(play_lbl).strong().color(accent)).clicked() {
                        if snap.track_id.is_empty() {
                            app.play_track_at_filtered(0);
                        } else if snap.finished_naturally || !snap.playing {
                            app.audio.seek(0.0);
                        } else {
                            app.audio.toggle_pause();
                        }
                    }
                    if ui.button("Stop").clicked() {
                        app.audio.stop();
                    }
                    if ui.button("Next").clicked() {
                        app.play_next();
                    }
                    if ui.selectable_label(app.shuffle, "Shuffle").clicked() {
                        app.shuffle = !app.shuffle;
                    }
                    if ui.button("Full Screen").clicked() {
                        app.now_playing_full = true;
                    }

                    ui.separator();
                    if snap.title.is_empty() {
                        ui.label(RichText::new(format!("{} local tracks ready", app.music.tracks.len())).weak());
                    } else if compact {
                        ui.label(RichText::new(format!("{} — {}", snap.title, snap.artist)).strong());
                    } else {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("{} — {}", snap.title, snap.artist)).strong());
                            ui.horizontal(|ui| {
                                let dur = snap.duration_sec.max(1.0) as f32;
                                let mut pos = app.seek_drag.unwrap_or(snap.elapsed_sec as f32).clamp(0.0, dur);
                                ui.label(format_duration(pos as f64));
                                ui.scope(|ui| {
                                    ui.style_mut().spacing.slider_width = 240.0;
                                    let resp = ui.add(egui::Slider::new(&mut pos, 0.0..=dur).show_value(false));
                                    if resp.dragged() {
                                        app.seek_drag = Some(pos);
                                    } else if resp.drag_stopped() {
                                        app.seek_drag = None;
                                        app.audio.seek(pos as f64);
                                    } else if resp.clicked() {
                                        app.audio.seek(pos as f64);
                                    }
                                });
                                ui.label(format_duration(snap.duration_sec));
                            });
                        });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dock_lbl = if as_top { "Bottom" } else { "Top" };
                        let dock_target = if as_top {
                            PlayerDockMode::Bottom
                        } else {
                            PlayerDockMode::Top
                        };
                        if ui.button(dock_lbl).clicked() {
                            app.apply_player_mode(dock_target);
                        }
                        if ui
                            .selectable_label(app.player_mode == PlayerDockMode::Compact, "Compact")
                            .clicked()
                        {
                            let next = if app.player_mode == PlayerDockMode::Compact {
                                PlayerDockMode::Bottom
                            } else {
                                PlayerDockMode::Compact
                            };
                            app.apply_player_mode(next);
                        }
                        if ui
                            .selectable_label(
                                app.show_eq || app.cfg.eq.enabled,
                                if app.cfg.eq.enabled { "EQ On" } else { "EQ" },
                            )
                            .on_hover_text("10-Band Audio Equalizer")
                            .clicked()
                        {
                            app.show_eq = !app.show_eq;
                        }
                        let mut vol = (app.audio.volume() * 100.0).round() as i32;
                        ui.scope(|ui| {
                            ui.style_mut().spacing.slider_width = 100.0;
                            if ui
                                .add(egui::Slider::new(&mut vol, 0..=120).suffix("%").text("Vol"))
                                .changed()
                            {
                                app.audio.set_volume(vol as f32 / 100.0);
                            }
                        });
                        if let Some(err) = &snap.error {
                            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
                        }
                    });
                });
                ui.add_space(4.0);
            }
        };

        if as_top {
            let mut panel = egui::TopBottomPanel::top("audio_bar_top").frame(panel_frame);
            if is_lcars {
                panel = panel.exact_height(72.0).resizable(false);
            }
            panel.show(ctx, |ui| render_body(self, ui));
        } else {
            let mut panel = egui::TopBottomPanel::bottom("audio_bar").frame(panel_frame);
            if is_lcars {
                let h = if compact { 78.0 } else { 108.0 };
                panel = panel.exact_height(h).resizable(false);
            }
            panel.show(ctx, |ui| render_body(self, ui));
        }
    }
}

impl eframe::App for NexusApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(mut runner) = self.screenshot_runner.take() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if runner.requested {
                if let Some(img) = captured {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(step) = runner.steps.get(runner.index) {
                        let out_path = runner.out_dir.join(step.filename);
                        let _ = image::save_buffer(
                            &out_path,
                            img.as_raw(),
                            img.width() as u32,
                            img.height() as u32,
                            image::ColorType::Rgba8,
                        );
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = img;
                    runner.index += 1;
                    runner.applied = false;
                    runner.wait_frames = 0;
                    runner.requested = false;
                }
            }
            if runner.index >= runner.steps.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !runner.applied {
                let step = runner.steps[runner.index].clone();
                if self.theme != step.theme {
                    self.theme = step.theme;
                    self.theme.apply(ctx);
                }
                self.tab = step.tab;
                self.player_mode = step.player_mode;
                self.music_view = step.music_view;
                self.settings_tab = step.settings_tab;
                self.music_selected_album = None;
                self.music_selected_artist = if step.music_view == MusicViewMode::Artists {
                    self.music_filtered
                        .first()
                        .and_then(|&idx| self.music.tracks.get(idx))
                        .map(|t| t.artist.clone())
                } else {
                    None
                };
                runner.applied = true;
                runner.wait_frames = 5;
            } else if runner.wait_frames > 0 {
                runner.wait_frames -= 1;
            } else if !runner.requested {
                runner.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            ctx.request_repaint();
            self.screenshot_runner = Some(runner);
        }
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
        if snap.error != self.last_audio_error {
            self.last_audio_error = snap.error.clone();
            if let Some(err) = &snap.error {
                self.toast(format!("Audio error: {}", err));
            }
        }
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
        let is_lcars = self.theme == ThemeMode::TngLcars;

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
            let fs_frame = egui::Frame::central_panel(&ctx.style())
                .fill(if is_lcars { LCARS_VOID } else { ctx.style().visuals.panel_fill });
            egui::CentralPanel::default().frame(fs_frame).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if is_lcars {
                        let _ = lcars_pill_btn(
                            ui,
                            "NOW PLAYING · BIG PICTURE",
                            LCARS_ORANGE,
                            Color32::BLACK,
                            None,
                            28.0,
                            13.0,
                        );
                    } else {
                        ui.label(RichText::new("NOW PLAYING").strong().size(18.0).color(accent));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_window_controls(ui, ctx);
                        if is_lcars {
                            if lcars_pill_btn(
                                ui,
                                "EXIT FULL SCREEN",
                                LCARS_PEACH,
                                Color32::BLACK,
                                None,
                                26.0,
                                11.5,
                            )
                            .clicked()
                            {
                                self.now_playing_full = false;
                            }
                        } else {
                            ui.separator();
                            if ui.button("Exit Full Screen (Esc)").clicked() {
                                self.now_playing_full = false;
                            }
                        }
                    });
                });
                if is_lcars {
                    ui.add_space(4.0);
                    lcars_segmented_bar(ui);
                } else {
                    ui.separator();
                }
                let avail = ui.available_size();
                let art_side = if is_lcars {
                    (avail.y * 0.60).min(avail.x * 0.78).clamp(240.0, 640.0)
                } else {
                    (avail.y * 0.56).min(avail.x * 0.72).clamp(220.0, 560.0)
                };
                ui.vertical_centered(|ui| {
                    ui.add_space((avail.y - art_side - 180.0).max(8.0) * 0.35);
                    if let Some((p, tex)) = &self.cover_tex {
                        if Some(p) == snap.cover_path.as_ref() {
                            if is_lcars {
                                egui::Frame::none()
                                    .fill(LCARS_VOID)
                                    .stroke(Stroke::new(2.0_f32, LCARS_ORANGE))
                                    .rounding(Rounding::same(14.0))
                                    .inner_margin(4.0)
                                    .show(ui, |ui| {
                                        ui.image((tex.id(), Vec2::new(art_side, art_side)));
                                    });
                            } else {
                                ui.image((tex.id(), Vec2::new(art_side, art_side)));
                            }
                        } else {
                            Self::draw_art_placeholder(ui, art_side, accent, card_bg);
                        }
                    } else {
                        Self::draw_art_placeholder(ui, art_side, accent, card_bg);
                    }
                    ui.add_space(14.0);
                    let title = if snap.title.is_empty() { "No Track Playing" } else { &snap.title };
                    ui.label(
                        RichText::new(title)
                            .strong()
                            .size(28.0)
                            .color(if is_lcars { LCARS_GOLD } else { accent }),
                    );
                    if !snap.artist.is_empty() || !snap.album.is_empty() {
                        ui.label(
                            RichText::new(format!("{}  ·  {}", snap.artist, snap.album))
                                .size(17.0)
                                .color(if is_lcars { LCARS_LAVENDER } else { LCARS_CREAM }),
                        );
                    }
                    if let Some(err) = &snap.error {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(err)
                                .size(14.0)
                                .color(if is_lcars { LCARS_RED } else { Color32::LIGHT_RED }),
                        );
                    }
                    ui.add_space(10.0);
                    let dur = snap.duration_sec.max(1.0) as f32;
                    let mut pos = self.seek_drag.unwrap_or(snap.elapsed_sec as f32).clamp(0.0, dur);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 460.0).max(0.0) * 0.5);
                        ui.label(RichText::new(format_duration(pos as f64)).color(secondary));
                        let resp = ui.add_sized([340.0, 22.0], egui::Slider::new(&mut pos, 0.0..=dur).show_value(false));
                        if resp.dragged() {
                            self.seek_drag = Some(pos);
                        } else if resp.drag_stopped() {
                            self.seek_drag = None;
                            self.audio.seek(pos as f64);
                        } else if resp.clicked() {
                            self.audio.seek(pos as f64);
                        }
                        ui.label(RichText::new(format_duration(snap.duration_sec)).color(secondary));
                    });
                    ui.add_space(10.0);
                    if is_lcars {
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 250.0).max(0.0) * 0.5);
                            if lcars_circle_transport(ui, TransportGlyph::Shuffle, false, self.shuffle, 34.0).clicked() {
                                self.shuffle = !self.shuffle;
                            }
                            if lcars_circle_transport(ui, TransportGlyph::Prev, false, false, 34.0).clicked() {
                                self.play_prev();
                            }
                            let pg = if snap.playing && !snap.paused {
                                TransportGlyph::Pause
                            } else {
                                TransportGlyph::Play
                            };
                            if lcars_circle_transport(ui, pg, true, false, 44.0).clicked() {
                                if snap.track_id.is_empty() {
                                    self.play_track_at_filtered(0);
                                } else if snap.finished_naturally || !snap.playing {
                                    self.audio.seek(0.0);
                                } else {
                                    self.audio.toggle_pause();
                                }
                            }
                            if lcars_circle_transport(ui, TransportGlyph::Next, false, false, 34.0).clicked() {
                                self.play_next();
                            }
                            if lcars_circle_transport(ui, TransportGlyph::Stop, false, false, 34.0).clicked() {
                                self.audio.stop();
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 320.0).max(0.0) * 0.5);
                            if ui.button("Prev").clicked() {
                                self.play_prev();
                            }
                            let play_lbl = if snap.playing && !snap.paused { "Pause" } else { "Play" };
                            if ui.button(RichText::new(play_lbl).strong().size(18.0).color(accent)).clicked() {
                                if snap.track_id.is_empty() {
                                    self.play_track_at_filtered(0);
                                } else if snap.finished_naturally || !snap.playing {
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
                        });
                    }
                });
            });
            self.render_eq_window(ctx);
            return;
        }

        // Top Bar
        let top_frame = if is_lcars {
            egui::Frame::none()
                .fill(LCARS_VOID)
                .inner_margin(Margin { left: 8.0, right: 8.0, top: 6.0, bottom: 4.0 })
        } else {
            egui::Frame::side_top_panel(&ctx.style())
        };
        egui::TopBottomPanel::top("top_bar").frame(top_frame).show(ctx, |ui| {
            if is_lcars {
                ui.horizontal(|ui| {
                    // LCARS Brand Pill Capsule
                    let (brand_rect, brand_resp) =
                        ui.allocate_exact_size(Vec2::new(252.0, 40.0), Sense::click());
                    let brand_rounding = Rounding {
                        nw: 20.0,
                        sw: 20.0,
                        ne: 6.0,
                        se: 6.0,
                    };
                    let brand_col = if brand_resp.hovered() {
                        brighten_color(LCARS_ORANGE, 18)
                    } else {
                        LCARS_ORANGE
                    };
                    ui.painter().rect_filled(brand_rect, brand_rounding, brand_col);
                    // 3-node network glyph inside brand capsule
                    let nc = Pos2::new(brand_rect.left() + 24.0, brand_rect.center().y);
                    let n1 = nc + Vec2::new(-7.0, 0.0);
                    let n2 = nc + Vec2::new(6.0, -7.0);
                    let n3 = nc + Vec2::new(6.0, 7.0);
                    let nst = Stroke::new(2.0_f32, Color32::BLACK);
                    ui.painter().line_segment([n1, n2], nst);
                    ui.painter().line_segment([n1, n3], nst);
                    ui.painter().circle_stroke(n1, 3.5, nst);
                    ui.painter().circle_stroke(n2, 3.5, nst);
                    ui.painter().circle_stroke(n3, 3.5, nst);
                    ui.painter().text(
                        Pos2::new(brand_rect.left() + 44.0, brand_rect.top() + 8.0),
                        Align2::LEFT_TOP,
                        self.cfg.app_title.to_uppercase(),
                        FontId::proportional(14.5),
                        Color32::BLACK,
                    );
                    ui.painter().text(
                        Pos2::new(brand_rect.left() + 44.0, brand_rect.bottom() - 7.0),
                        Align2::LEFT_BOTTOM,
                        "OFFLINE NATIVE DESKTOP · v0.2",
                        FontId::proportional(9.5),
                        Color32::BLACK,
                    );
                    if brand_resp.clicked() {
                        self.tab = Tab::Hub;
                    }

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(self.tab.label().to_uppercase())
                            .strong()
                            .size(16.0)
                            .color(LCARS_GOLD),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_window_controls(ui, ctx);

                        if lcars_pill_btn(
                            ui,
                            "LCARS ON",
                            LCARS_ORANGE,
                            Color32::BLACK,
                            Some(LCARS_GOLD),
                            28.0,
                            11.5,
                        )
                        .on_hover_text("Switch back to standard Dark theme")
                        .clicked()
                        {
                            self.theme = ThemeMode::Dark;
                            self.theme.apply(ctx);
                            self.cfg.theme = ThemeMode::Dark.key().to_string();
                            let _ = self.cfg.save();
                        }

                        let fs_lbl = if self.fullscreen { "EXIT BIG PIC" } else { "BIG PICTURE" };
                        if lcars_pill_btn(
                            ui,
                            fs_lbl,
                            LCARS_LAVENDER,
                            Color32::BLACK,
                            None,
                            28.0,
                            11.5,
                        )
                        .clicked()
                        {
                            self.fullscreen = !self.fullscreen;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                        }

                        if lcars_pill_btn(
                            ui,
                            "NIGHT MODE",
                            LCARS_PEACH,
                            Color32::BLACK,
                            None,
                            28.0,
                            11.5,
                        )
                        .on_hover_text("Switch to Night-Mirror palette")
                        .clicked()
                        {
                            self.theme = ThemeMode::NightMirror;
                            self.theme.apply(ctx);
                            self.cfg.theme = ThemeMode::NightMirror.key().to_string();
                            let _ = self.cfg.save();
                        }

                        let (mic_lbl, mic_fill, mic_txt, mic_border) = if !self.cfg.voice.enabled {
                            ("MIC OFF", LCARS_VOID, LCARS_GOLD, Some(LCARS_GOLD))
                        } else if self.voice.is_running() {
                            ("MIC ON", LCARS_GOLD, Color32::BLACK, None)
                        } else {
                            ("MIC STANDBY", LCARS_GOLD, Color32::BLACK, None)
                        };
                        if lcars_pill_btn(ui, mic_lbl, mic_fill, mic_txt, mic_border, 28.0, 11.5)
                            .clicked()
                        {
                            if !self.cfg.voice.enabled {
                                self.tab = Tab::AiVoice;
                            } else if self.voice.is_running() {
                                self.voice.stop();
                                self.voice_status = "Idle".to_string();
                            } else if let Err(e) = self.voice.start(&self.cfg, false) {
                                self.toast(e);
                            }
                        }

                        let sd_text = lcars_stardate();
                        let _ = lcars_pill_btn(
                            ui,
                            &sd_text,
                            LCARS_VOID,
                            LCARS_ICE,
                            Some(LCARS_PERIWINKLE),
                            28.0,
                            11.5,
                        );
                    });
                });
                ui.add_space(5.0);
                lcars_segmented_bar(ui);
            } else {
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
            }
        });

        // Top Audio Bar OR Bottom Audio Bar (configurable dock ribbon)
        if self.player_mode == PlayerDockMode::Top {
            self.render_player_dock_panel(ctx, &snap, true);
            if is_lcars {
                egui::TopBottomPanel::bottom("lcars_footer")
                    .frame(egui::Frame::none().fill(LCARS_VOID).inner_margin(Margin::ZERO))
                    .exact_height(36.0)
                    .resizable(false)
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        draw_orange_rule(ui);
                        self.render_lcars_footer(ui);
                    });
            }
        } else {
            self.render_player_dock_panel(ctx, &snap, false);
        }

        // Left Navigation Rail
        let nav_frame = if is_lcars {
            egui::Frame::none()
                .fill(LCARS_VOID)
                .inner_margin(Margin { left: 0.0, right: 10.0, top: 6.0, bottom: 6.0 })
        } else {
            egui::Frame::side_top_panel(&ctx.style())
        };
        egui::SidePanel::left("nav_rail")
            .frame(nav_frame)
            .min_width(if is_lcars { 190.0 } else { 172.0 })
            .max_width(204.0)
            .show(ctx, |ui| {
                if is_lcars {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let rail_w = 180.0_f32;
                        lcars_section_cap(ui, "LIBRARY", rail_w);
                        ui.add_space(4.0);
                        for (code, lbl, tab, col) in [
                            ("01", "HUB", Tab::Hub, LCARS_ORANGE),
                            ("02", "MUSIC", Tab::Music, LCARS_LAVENDER),
                            ("03", "PHOTOS", Tab::Media, LCARS_PERIWINKLE),
                            ("04", "VAULT", Tab::Vault, LCARS_GOLD),
                            ("05", "RESEARCH", Tab::Research, LCARS_ICE),
                            ("06", "OFFLINE WIKI", Tab::Wiki, LCARS_ORANGE),
                            ("07", "AI & VOICE", Tab::AiVoice, LCARS_LAVENDER),
                        ] {
                            if lcars_nav_block(ui, code, lbl, col, self.tab == tab, rail_w).clicked() {
                                self.tab = tab;
                            }
                            ui.add_space(3.0);
                        }

                        ui.add_space(6.0);
                        lcars_section_cap(ui, "SYSTEM", rail_w);
                        ui.add_space(4.0);
                        for (code, lbl, tab, col) in [
                            ("08", "STUDIO APPS", Tab::Apps, LCARS_PERIWINKLE),
                            ("09", "SETTINGS", Tab::System, LCARS_PEACH),
                        ] {
                            if lcars_nav_block(ui, code, lbl, col, self.tab == tab, rail_w).clicked() {
                                self.tab = tab;
                            }
                            ui.add_space(3.0);
                        }

                        if let Some((msg, ts)) = &self.status_toast {
                            if ts.elapsed() < Duration::from_secs(6) {
                                ui.add_space(8.0);
                                egui::Frame::none()
                                    .fill(LCARS_CARD)
                                    .stroke(Stroke::new(1.5_f32, LCARS_ORANGE))
                                    .rounding(8.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(msg).color(LCARS_GOLD).small());
                                    });
                            }
                        }
                    });
                } else {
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
                }
            });

        // Main Content
        let central_frame = egui::Frame::central_panel(&ctx.style())
            .fill(if is_lcars { LCARS_VOID } else { ctx.style().visuals.panel_fill });
        egui::CentralPanel::default().frame(central_frame).show(ctx, |ui| {
            match self.tab {
                Tab::Hub => self.render_hub(ui),
                Tab::Music => self.render_music(ui),
                Tab::Media => self.render_media(ui, ctx),
                Tab::Vault => self.render_vault(ui),
                Tab::Research => self.render_research(ui),
                Tab::Wiki => self.render_wiki(ui),
                Tab::AiVoice => self.render_ai_voice(ui),
                Tab::Apps => self.render_apps(ui),
                Tab::System => self.render_system(ui, ctx),
            }
        });

        self.render_eq_window(ctx);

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
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let btn_size = Vec2::new(28.0, 26.0);
        let radius = if is_lcars { 13.0 } else { 6.0 };

        // Rightmost: Close
        let (close_rect, close_resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
        let close_bg = if close_resp.hovered() {
            Color32::from_rgb(235, 90, 90)
        } else if is_lcars {
            LCARS_RED
        } else {
            Color32::from_rgb(150, 38, 48)
        };
        ui.painter().rect_filled(close_rect, radius, close_bg);
        let cc = close_rect.center();
        let d = 4.5_f32;
        let close_stroke = egui::Stroke::new(2.0_f32, if is_lcars { Color32::BLACK } else { Color32::WHITE });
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
        let max_bg = if is_lcars {
            if max_resp.hovered() { brighten_color(LCARS_ICE, 24) } else { LCARS_ICE }
        } else if max_resp.hovered() {
            self.theme.accent()
        } else {
            self.theme.card_bg()
        };
        ui.painter().rect_filled(max_rect, radius, max_bg);
        let stroke_col = if is_lcars || max_resp.hovered() { Color32::BLACK } else { Color32::WHITE };
        let max_stroke = egui::Stroke::new(1.8_f32, stroke_col);
        let mc = max_rect.center();
        let box_rect = egui::Rect::from_center_size(mc, Vec2::new(9.5, 8.5));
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
        let min_bg = if is_lcars {
            if min_resp.hovered() { brighten_color(LCARS_PERIWINKLE, 24) } else { LCARS_PERIWINKLE }
        } else if min_resp.hovered() {
            self.theme.accent()
        } else {
            self.theme.card_bg()
        };
        ui.painter().rect_filled(min_rect, radius, min_bg);
        let min_col = if is_lcars || min_resp.hovered() { Color32::BLACK } else { Color32::WHITE };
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
        if is_lcars {
            if lcars_pill_btn(
                ui,
                "REFRESH",
                LCARS_ICE,
                Color32::BLACK,
                None,
                26.0,
                10.5,
            )
            .on_hover_text("Refresh libraries, photos, mics & status")
            .clicked()
            {
                self.reload_all();
            }
        } else if ui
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
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let card_stroke = |col: Color32| {
            if is_lcars {
                Stroke::new(1.5_f32, col)
            } else {
                Stroke::NONE
            }
        };
        ui.heading(
            RichText::new(if is_lcars {
                format!("{} — COMMAND HUB", self.cfg.app_title.to_uppercase())
            } else {
                format!("{} — Offline Hub", self.cfg.app_title)
            })
            .color(if is_lcars { LCARS_GOLD } else { accent }),
        );
        ui.label(
            RichText::new("100% native Rust · Direct SQLite, Offline Wiki, Local/API AI, and Voice Control.")
                .color(if is_lcars { LCARS_ICE } else { LCARS_CREAM }),
        );
        ui.add_space(10.0);

        ui.columns(4, |cols| {
            egui::Frame::none()
                .fill(card_bg)
                .stroke(card_stroke(LCARS_ORANGE))
                .rounding(10.0)
                .inner_margin(12.0)
                .show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.label(RichText::new(if is_lcars { "MUSIC" } else { "Music" }).strong().size(15.0).color(LCARS_ORANGE));
                    ui.label(format!("{} tracks", self.music.tracks.len()));
                    ui.label(format!("{} libraries", self.music.libraries.len()));
                    if ui.button("Open Music").clicked() {
                        self.tab = Tab::Music;
                    }
                });
            egui::Frame::none()
                .fill(card_bg)
                .stroke(card_stroke(LCARS_LAVENDER))
                .rounding(10.0)
                .inner_margin(12.0)
                .show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.label(RichText::new(if is_lcars { "MEDIA & PHOTOS" } else { "Media & Photos" }).strong().size(15.0).color(if is_lcars { LCARS_LAVENDER } else { accent }));
                    ui.label(format!("{} assets", self.media_meta.total_count));
                    ui.label(format!("{} timeline months", self.media_timeline.len()));
                    if ui.button("Open Timeline").clicked() {
                        self.tab = Tab::Media;
                    }
                });
            egui::Frame::none()
                .fill(card_bg)
                .stroke(card_stroke(LCARS_GOLD))
                .rounding(10.0)
                .inner_margin(12.0)
                .show(&mut cols[2], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.label(RichText::new(if is_lcars { "OFFLINE WIKI" } else { "Offline Wiki" }).strong().size(15.0).color(if is_lcars { LCARS_GOLD } else { accent }));
                    ui.label(if self.wiki_book.is_some() { "Connected (Kiwix)" } else { "Not connected" });
                    ui.label(format!("{} research docs", self.research.docs.len()));
                    if ui.button("Open Offline Wiki").clicked() {
                        self.tab = Tab::Wiki;
                    }
                });
            egui::Frame::none()
                .fill(card_bg)
                .stroke(card_stroke(LCARS_PERIWINKLE))
                .rounding(10.0)
                .inner_margin(12.0)
                .show(&mut cols[3], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.label(RichText::new(if is_lcars { "AI & VOICE" } else { "AI & Voice" }).strong().size(15.0).color(if is_lcars { LCARS_PERIWINKLE } else { accent }));
                    ui.label(self.cfg.ai.provider.label());
                    ui.label(format!("Wake word: '{}'", self.cfg.voice.wake_word));
                    if ui.button("Open AI & Voice").clicked() {
                        self.tab = Tab::AiVoice;
                    }
                });
        });

        ui.add_space(12.0);
        egui::Frame::none()
            .fill(card_bg)
            .stroke(card_stroke(LCARS_ICE))
            .rounding(10.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(if is_lcars { "SYSTEM & POWER GUARD" } else { "System & Power Guard" }).strong().size(15.0).color(if is_lcars { LCARS_ICE } else { accent }));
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

    fn render_track_table(
        &mut self,
        ui: &mut egui::Ui,
        row_indices: &[usize],
        snap: &AudioSnapshot,
    ) {
        let accent = self.theme.accent();
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let card_bg = self.theme.card_bg();

        // Sortable Header Bar (left-aligned #, TITLE, ARTIST, ALBUM, right-aligned TIME)
        let avail_w = ui.available_width().max(420.0);
        let num_w = 42.0_f32;
        let time_w = 64.0_f32;
        let mid_w = (avail_w - num_w - time_w - 16.0).max(200.0);
        let title_w = (mid_w * 0.42).floor();
        let artist_w = (mid_w * 0.29).floor();
        let album_w = (mid_w - title_w - artist_w).max(60.0);

        let (hdr_rect, hdr_resp) = ui.allocate_exact_size(Vec2::new(avail_w, 26.0), Sense::click());
        ui.painter().rect_filled(
            hdr_rect,
            Rounding::same(4.0),
            if is_lcars {
                Color32::from_rgb(16, 14, 24)
            } else {
                card_bg
            },
        );
        let hcol = if is_lcars { LCARS_GOLD } else { accent };
        let x0 = hdr_rect.left() + 8.0;
        let x_title = x0 + num_w;
        let x_artist = x_title + title_w;
        let x_album = x_artist + artist_w;
        let x_time_end = hdr_rect.right() - 10.0;

        let arrow = |col: MusicSortBy| -> &'static str {
            if self.music_sort == col {
                if self.music_sort_asc { " ^" } else { " v" }
            } else {
                ""
            }
        };
        ui.painter().text(
            Pos2::new(x0, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            "#",
            FontId::proportional(11.5),
            hcol,
        );
        ui.painter().text(
            Pos2::new(x_title, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            format!("TITLE{}", arrow(MusicSortBy::Title)),
            FontId::proportional(11.5),
            hcol,
        );
        ui.painter().text(
            Pos2::new(x_artist, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            format!("ARTIST{}", arrow(MusicSortBy::Artist)),
            FontId::proportional(11.5),
            hcol,
        );
        ui.painter().text(
            Pos2::new(x_album, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            format!("ALBUM{}", arrow(MusicSortBy::Album)),
            FontId::proportional(11.5),
            hcol,
        );
        ui.painter().text(
            Pos2::new(x_time_end, hdr_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("TIME{}", arrow(MusicSortBy::Duration)),
            FontId::proportional(11.5),
            hcol,
        );

        if hdr_resp.clicked() {
            if let Some(pos) = hdr_resp.interact_pointer_pos() {
                let clicked_sort = if pos.x >= x_album && pos.x < x_album + album_w {
                    Some(MusicSortBy::Album)
                } else if pos.x >= x_artist && pos.x < x_album {
                    Some(MusicSortBy::Artist)
                } else if pos.x >= x_title && pos.x < x_artist {
                    Some(MusicSortBy::Title)
                } else if pos.x >= x_album + album_w {
                    Some(MusicSortBy::Duration)
                } else {
                    None
                };
                if let Some(s) = clicked_sort {
                    if self.music_sort == s {
                        self.music_sort_asc = !self.music_sort_asc;
                    } else {
                        self.music_sort = s;
                        self.music_sort_asc = true;
                    }
                    self.rebuild_music_filter();
                }
            }
        }

        ui.add_space(2.0);
        let row_h = 30.0;
        let total = row_indices.len();
        let mut clicked_pos: Option<usize> = None;

        egui::ScrollArea::vertical()
            .id_salt("music_table_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, total, |ui, range| {
                let rw = ui.available_width().max(420.0);
                for pos in range {
                    let t_idx = row_indices[pos];
                    let t = &self.music.tracks[t_idx];
                    let is_cur = !snap.track_id.is_empty() && snap.track_id == t.id;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(rw, row_h - 2.0), Sense::click());
                    let bg = if is_cur {
                        if is_lcars {
                            Color32::from_rgb(56, 36, 10)
                        } else {
                            Color32::from_rgb(24, 52, 78)
                        }
                    } else if resp.hovered() {
                        if is_lcars {
                            Color32::from_rgb(28, 22, 42)
                        } else {
                            Color32::from_rgb(32, 42, 60)
                        }
                    } else if pos % 2 == 1 {
                        if is_lcars {
                            Color32::from_rgb(9, 9, 15)
                        } else {
                            Color32::from_rgb(16, 20, 30)
                        }
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
                    }
                    if is_cur {
                        let ind = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 4.0, rect.bottom()));
                        ui.painter().rect_filled(ind, Rounding::same(2.0), accent);
                    }

                    let col_primary = if is_cur {
                        accent
                    } else if is_lcars {
                        LCARS_CREAM
                    } else {
                        Color32::WHITE
                    };
                    let col_meta = if is_lcars {
                        LCARS_LAVENDER
                    } else {
                        Color32::from_rgb(160, 175, 198)
                    };

                    let rx0 = rect.left() + 8.0;
                    let rx_title = rx0 + num_w;
                    let rx_artist = rx_title + title_w;
                    let rx_album = rx_artist + artist_w;
                    let rx_time_end = rect.right() - 10.0;

                    let star = if t.starred || t.rating >= 4 { " *" } else { "" };
                    ui.painter().text(
                        Pos2::new(rx0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{:02}", pos + 1),
                        FontId::proportional(11.5),
                        col_meta,
                    );
                    let p_title = ui.painter().with_clip_rect(Rect::from_min_max(
                        Pos2::new(rx_title, rect.top()),
                        Pos2::new(rx_artist - 8.0, rect.bottom()),
                    ));
                    p_title.text(
                        Pos2::new(rx_title, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{}{}", t.title, star),
                        FontId::proportional(13.0),
                        col_primary,
                    );
                    let p_artist = ui.painter().with_clip_rect(Rect::from_min_max(
                        Pos2::new(rx_artist, rect.top()),
                        Pos2::new(rx_album - 8.0, rect.bottom()),
                    ));
                    p_artist.text(
                        Pos2::new(rx_artist, rect.center().y),
                        Align2::LEFT_CENTER,
                        &t.artist,
                        FontId::proportional(12.5),
                        col_meta,
                    );
                    let p_album = ui.painter().with_clip_rect(Rect::from_min_max(
                        Pos2::new(rx_album, rect.top()),
                        Pos2::new(rx_time_end - 56.0, rect.bottom()),
                    ));
                    p_album.text(
                        Pos2::new(rx_album, rect.center().y),
                        Align2::LEFT_CENTER,
                        &t.album,
                        FontId::proportional(12.5),
                        col_meta,
                    );
                    ui.painter().text(
                        Pos2::new(rx_time_end, rect.center().y),
                        Align2::RIGHT_CENTER,
                        format_duration(t.duration_sec),
                        FontId::proportional(12.0),
                        if is_lcars { LCARS_GOLD } else { col_meta },
                    );

                    if resp.clicked() {
                        clicked_pos = Some(pos);
                    }
                }
            });

        if let Some(pos) = clicked_pos {
            self.play_track_indices(row_indices.to_vec(), pos);
        }
    }

    fn render_music(&mut self, ui: &mut egui::Ui) {
        let accent = self.theme.accent();
        let card_bg = self.theme.card_bg();
        let is_lcars = self.theme == ThemeMode::TngLcars;

        if let Some(err) = &self.music.error {
            ui.heading(RichText::new("Offline Music Library").color(accent));
            ui.label(RichText::new(err).color(Color32::LIGHT_RED));
            return;
        }

        // Toolbar Row 1: View Switcher (Songs/Artists/Albums/Playlists/Favorites) + Player Dock Mode Switcher
        ui.horizontal_wrapped(|ui| {
            ui.heading(
                RichText::new(if is_lcars { "MUSIC LIBRARY" } else { "Offline Music Library" })
                    .color(if is_lcars { LCARS_GOLD } else { accent }),
            );
            ui.label(
                RichText::new(format!("({} tracks)", self.music_filtered.len()))
                    .color(if is_lcars { LCARS_ICE } else { Color32::GRAY }),
            );
            ui.separator();

            for (vm, col) in [
                (MusicViewMode::Songs, LCARS_ORANGE),
                (MusicViewMode::Artists, LCARS_LAVENDER),
                (MusicViewMode::Albums, LCARS_GOLD),
                (MusicViewMode::Playlists, LCARS_ICE),
                (MusicViewMode::Favorites, LCARS_PEACH),
            ] {
                let active = self.music_view == vm;
                let clicked = if is_lcars {
                    lcars_pill_btn(
                        ui,
                        &vm.label().to_uppercase(),
                        if active { col } else { LCARS_CARD },
                        if active { Color32::BLACK } else { col },
                        Some(col),
                        24.0,
                        10.5,
                    )
                    .clicked()
                } else {
                    ui.selectable_label(active, vm.label()).clicked()
                };
                if clicked {
                    self.music_view = vm;
                    if vm != MusicViewMode::Playlists {
                        self.music_playlist_filter = None;
                        self.rebuild_music_filter();
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_lcars {
                    if lcars_pill_btn(
                        ui,
                        if self.cfg.eq.enabled { "EQ ON" } else { "EQ" },
                        if self.cfg.eq.enabled { LCARS_GOLD } else { LCARS_PERIWINKLE },
                        Color32::BLACK,
                        if self.show_eq { Some(LCARS_CREAM) } else { None },
                        24.0,
                        10.0,
                    )
                    .clicked()
                    {
                        self.show_eq = !self.show_eq;
                    }
                } else if ui
                    .selectable_label(
                        self.show_eq || self.cfg.eq.enabled,
                        if self.cfg.eq.enabled { "EQ On" } else { "EQ" },
                    )
                    .clicked()
                {
                    self.show_eq = !self.show_eq;
                }
                if ui.button("Full Screen").clicked() {
                    self.now_playing_full = true;
                }
                for dm in [PlayerDockMode::Compact, PlayerDockMode::Top, PlayerDockMode::Bottom] {
                    let sel = self.player_mode == dm;
                    if ui.selectable_label(sel, dm.label()).clicked() {
                        self.apply_player_mode(dm);
                    }
                }
                ui.label(RichText::new("Player Bar:").small().weak());
            });
        });

        ui.add_space(4.0);

        // Toolbar Row 2: Search + Library Filter + Sort
        let mut filter_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Search:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.music_search)
                        .hint_text("Title, artist, album...")
                        .desired_width(220.0),
                )
                .changed()
            {
                filter_changed = true;
            }
            if !self.music_search.is_empty() && ui.button("Clear").clicked() {
                self.music_search.clear();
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

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dir_lbl = if self.music_sort_asc { "Asc" } else { "Desc" };
                if ui.button(dir_lbl).clicked() {
                    self.music_sort_asc = !self.music_sort_asc;
                    filter_changed = true;
                }
                egui::ComboBox::from_id_salt("music_sort_combo")
                    .selected_text(format!("Sort: {}", self.music_sort.label()))
                    .show_ui(ui, |ui| {
                        for sb in [
                            MusicSortBy::Title,
                            MusicSortBy::Artist,
                            MusicSortBy::Album,
                            MusicSortBy::Duration,
                        ] {
                            if ui
                                .selectable_value(&mut self.music_sort, sb, sb.label())
                                .changed()
                            {
                                filter_changed = true;
                            }
                        }
                    });
            });
        });
        if filter_changed {
            self.rebuild_music_filter();
        }
        ui.separator();

        let snap = self.audio.snapshot();
        match self.music_view {
            MusicViewMode::Songs => {
                let list = self.music_filtered.clone();
                self.render_track_table(ui, &list, &snap);
            }
            MusicViewMode::Favorites => {
                let favs: Vec<usize> = self
                    .music_filtered
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let t = &self.music.tracks[i];
                        t.starred || t.rating >= 4
                    })
                    .collect();
                if favs.is_empty() {
                    ui.label(RichText::new("No starred or 4-5 star tracks match this filter.").weak());
                } else {
                    self.render_track_table(ui, &favs, &snap);
                }
            }
            MusicViewMode::Artists => {
                let mut map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for &idx in &self.music_filtered {
                    let a = self.music.tracks[idx].artist.clone();
                    map.entry(a).or_default().push(idx);
                }
                if map.is_empty() {
                    ui.label(RichText::new("No artists match this filter.").weak());
                    return;
                }
                let artists: Vec<(String, usize)> = map.iter().map(|(k, v)| (k.clone(), v.len())).collect();
                if self
                    .music_selected_artist
                    .as_ref()
                    .map(|s| !map.contains_key(s))
                    .unwrap_or(true)
                {
                    self.music_selected_artist = artists.first().map(|(k, _)| k.clone());
                }

                let avail_w = ui.available_width().max(480.0);
                let left_w = 240.0_f32;
                let right_w = (avail_w - left_w - 16.0).max(240.0);
                let avail_h = ui.available_height().max(220.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("artists_list_scroll")
                                .auto_shrink([false, false])
                                .show_rows(ui, 28.0, artists.len(), |ui, range| {
                                    for pos in range {
                                        let (name, cnt) = &artists[pos];
                                        let sel = self.music_selected_artist.as_deref() == Some(name.as_str());
                                        let (rect, resp) =
                                            ui.allocate_exact_size(Vec2::new(left_w - 10.0, 26.0), Sense::click());
                                        let bg = if sel {
                                            accent
                                        } else if resp.hovered() {
                                            if is_lcars { Color32::from_rgb(32, 24, 46) } else { card_bg }
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        if bg != Color32::TRANSPARENT {
                                            ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
                                        }
                                        let fg = if sel {
                                            Color32::BLACK
                                        } else if is_lcars {
                                            LCARS_CREAM
                                        } else {
                                            Color32::WHITE
                                        };
                                        let clip = ui.painter().with_clip_rect(rect.shrink2(Vec2::new(6.0, 0.0)));
                                        clip.text(
                                            Pos2::new(rect.left() + 8.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            format!("{} ({})", name, cnt),
                                            FontId::proportional(12.5),
                                            fg,
                                        );
                                        if resp.clicked() {
                                            self.music_selected_artist = Some(name.clone());
                                        }
                                    }
                                });
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            if let Some(sel_name) = self.music_selected_artist.clone() {
                                if let Some(indices) = map.get(&sel_name).cloned() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&sel_name)
                                                .strong()
                                                .size(16.0)
                                                .color(if is_lcars { LCARS_GOLD } else { accent }),
                                        );
                                        ui.label(format!("({} tracks)", indices.len()));
                                        if ui.button("Play Artist").clicked() {
                                            self.play_track_indices(indices.clone(), 0);
                                        }
                                    });
                                    ui.add_space(4.0);
                                    self.render_track_table(ui, &indices, &snap);
                                }
                            }
                        },
                    );
                });
            }
            MusicViewMode::Albums => {
                let mut map: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
                for &idx in &self.music_filtered {
                    let t = &self.music.tracks[idx];
                    let entry = map
                        .entry(t.album.clone())
                        .or_insert_with(|| (t.artist.clone(), Vec::new()));
                    entry.1.push(idx);
                }
                if map.is_empty() {
                    ui.label(RichText::new("No albums match this filter.").weak());
                    return;
                }
                if let Some(alb) = self.music_selected_album.clone() {
                    if let Some((artist, indices)) = map.get(&alb).cloned() {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("<- All Albums").clicked() {
                                self.music_selected_album = None;
                            }
                            ui.label(
                                RichText::new(format!("{}  —  {}", alb, artist))
                                    .strong()
                                    .size(16.0)
                                    .color(if is_lcars { LCARS_GOLD } else { accent }),
                            );
                            if ui.button("Play Album").clicked() {
                                self.play_track_indices(indices.clone(), 0);
                            }
                        });
                        ui.add_space(6.0);
                        self.render_track_table(ui, &indices, &snap);
                        return;
                    }
                    self.music_selected_album = None;
                }

                let albums: Vec<(String, String, Vec<usize>)> =
                    map.into_iter().map(|(alb, (art, idxs))| (alb, art, idxs)).collect();
                let avail_w = ui.available_width().max(260.0);
                let gap = 12.0_f32;
                let cols = ((avail_w + gap) / 248.0).floor().clamp(1.0, 5.0) as usize;
                let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
                    .floor()
                    .max(180.0);
                let okuda_cycle = [LCARS_ORANGE, LCARS_LAVENDER, LCARS_GOLD, LCARS_ICE, LCARS_PERIWINKLE];

                egui::ScrollArea::vertical()
                    .id_salt("albums_grid_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (row_idx, chunk) in albums.chunks(cols).enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for (col_idx, (alb, art, indices)) in chunk.iter().enumerate() {
                                    let bcol = okuda_cycle[(row_idx * cols + col_idx) % okuda_cycle.len()];
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(card_w, 114.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            egui::Frame::none()
                                                .fill(card_bg)
                                                .stroke(if is_lcars {
                                                    Stroke::new(1.5_f32, bcol)
                                                } else {
                                                    Stroke::new(1.0_f32, Color32::from_rgb(38, 48, 66))
                                                })
                                                .rounding(10.0)
                                                .inner_margin(10.0)
                                                .show(ui, |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.set_width(card_w - 22.0);
                                                        ui.set_min_height(92.0);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(alb)
                                                                    .strong()
                                                                    .size(14.0)
                                                                    .color(if is_lcars { bcol } else { Color32::WHITE }),
                                                            )
                                                            .truncate(),
                                                        );
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!("{} · {} tracks", art, indices.len()))
                                                                    .small()
                                                                    .weak(),
                                                            )
                                                            .truncate(),
                                                        );
                                                        ui.add_space(8.0);
                                                        ui.horizontal(|ui| {
                                                            if ui.button("Open").clicked() {
                                                                self.music_selected_album = Some(alb.clone());
                                                            }
                                                            if ui.button("Play").clicked() {
                                                                self.play_track_indices(indices.clone(), 0);
                                                            }
                                                        });
                                                    });
                                                });
                                        },
                                    );
                                }
                            });
                            ui.add_space(10.0);
                        }
                    });
            }
            MusicViewMode::Playlists => {
                if self.music.playlists.is_empty() {
                    ui.label(RichText::new("No playlists found in music database.").weak());
                    return;
                }
                if self
                    .music_playlist_filter
                    .as_ref()
                    .map(|pid| !self.music.playlists.iter().any(|p| &p.id == pid))
                    .unwrap_or(true)
                {
                    self.music_playlist_filter = self.music.playlists.first().map(|p| p.id.clone());
                }

                let avail_w = ui.available_width().max(480.0);
                let left_w = 250.0_f32;
                let right_w = (avail_w - left_w - 16.0).max(240.0);
                let avail_h = ui.available_height().max(220.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            for pl in self.music.playlists.clone() {
                                let sel = self.music_playlist_filter.as_deref() == Some(&pl.id);
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(left_w - 10.0, 28.0), Sense::click());
                                let bg = if sel {
                                    accent
                                } else if resp.hovered() {
                                    if is_lcars { Color32::from_rgb(32, 24, 46) } else { card_bg }
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if bg != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
                                }
                                let fg = if sel { Color32::BLACK } else { LCARS_CREAM };
                                ui.painter().text(
                                    Pos2::new(rect.left() + 8.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("{} ({})", pl.name, pl.track_ids.len()),
                                    FontId::proportional(12.5),
                                    fg,
                                );
                                if resp.clicked() {
                                    self.music_playlist_filter = Some(pl.id);
                                }
                            }
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            if let Some(pid) = self.music_playlist_filter.clone() {
                                if let Some(pl) = self.music.playlists.iter().find(|p| p.id == pid) {
                                    let pl_name = pl.name.clone();
                                    let q = self.music_search.trim().to_lowercase();
                                    let indices: Vec<usize> = self
                                        .music
                                        .tracks
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, t)| {
                                            pl.track_ids.contains(&t.id)
                                                && (q.is_empty() || t.search_blob.contains(&q))
                                        })
                                        .map(|(i, _)| i)
                                        .collect();
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&pl_name)
                                                .strong()
                                                .size(16.0)
                                                .color(if is_lcars { LCARS_ICE } else { accent }),
                                        );
                                        ui.label(format!("({} tracks)", indices.len()));
                                        if ui.button("Play Playlist").clicked() {
                                            self.play_track_indices(indices.clone(), 0);
                                        }
                                    });
                                    ui.add_space(4.0);
                                    self.render_track_table(ui, &indices, &snap);
                                }
                            }
                        },
                    );
                });
            }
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
                                    let row_resp = ui.horizontal_top(|ui| {
                                        for pos in chunk_start..chunk_end {
                                            let asset = &items[pos];
                                            let img_h = (card_w * 0.68).round();
                                            let is_lcars = self.theme == ThemeMode::TngLcars;
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(card_w, img_h + 58.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    egui::Frame::none()
                                                        .fill(card_bg)
                                                        .stroke(if is_lcars {
                                                            Stroke::new(1.0_f32, Color32::from_rgb(70, 50, 95))
                                                        } else {
                                                            Stroke::NONE
                                                        })
                                                        .rounding(8.0)
                                                        .inner_margin(6.0)
                                                        .show(ui, |ui| {
                                                            ui.vertical(|ui| {
                                                                ui.set_width(card_w - 14.0);
                                                                if let Some(tex) = self.get_or_load_thumb(ctx, asset, &mut decode_budget) {
                                                                    let resp = ui.add(egui::ImageButton::new((
                                                                        tex.id(),
                                                                        Vec2::new(card_w - 26.0, img_h),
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
                                                                        [card_w - 26.0, img_h],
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
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(&asset.name).small().strong(),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(format!("{} · {}", asset.date, asset.collection))
                                                                            .weak()
                                                                            .small(),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                            });
                                                        });
                                                },
                                            );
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
        let is_lcars = self.theme == ThemeMode::TngLcars;
        ui.heading(
            RichText::new(if is_lcars {
                "STUDIO, CREATOR & UTILITIES LAUNCHER"
            } else {
                "Native Studio, Creator & Games Launcher"
            })
            .color(if is_lcars { LCARS_GOLD } else { accent }),
        );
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
            let avail_w = ui.available_width().max(260.0);
            let gap = 12.0_f32;
            let cols = ((avail_w + gap) / 276.0).floor().clamp(1.0, 4.0) as usize;
            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
                .floor()
                .max(200.0);
            let okuda_cycle = [
                LCARS_ORANGE,
                LCARS_LAVENDER,
                LCARS_GOLD,
                LCARS_ICE,
                LCARS_PERIWINKLE,
                LCARS_PEACH,
            ];

            for cat in categories {
                ui.label(
                    RichText::new(if is_lcars {
                        cat.to_uppercase()
                    } else {
                        cat.clone()
                    })
                    .strong()
                    .size(16.0)
                    .color(if is_lcars { LCARS_GOLD } else { accent }),
                );
                ui.add_space(4.0);
                let cat_apps: Vec<LauncherApp> = self
                    .cfg
                    .apps
                    .iter()
                    .filter(|a| a.category == cat)
                    .cloned()
                    .collect();

                for (row_idx, chunk) in cat_apps.chunks(cols).enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (col_idx, app) in chunk.iter().enumerate() {
                            let border_col = okuda_cycle[(row_idx * cols + col_idx) % okuda_cycle.len()];
                            ui.allocate_ui_with_layout(
                                Vec2::new(card_w, 126.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    egui::Frame::none()
                                        .fill(card_bg)
                                        .stroke(if is_lcars {
                                            Stroke::new(1.5_f32, border_col)
                                        } else {
                                            Stroke::new(1.0_f32, Color32::from_rgb(38, 48, 66))
                                        })
                                        .rounding(10.0)
                                        .inner_margin(12.0)
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(card_w - 24.0);
                                                ui.set_min_height(102.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&app.name)
                                                            .strong()
                                                            .size(15.0)
                                                            .color(if is_lcars {
                                                                border_col
                                                            } else {
                                                                Color32::WHITE
                                                            }),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add_space(2.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&app.desc).weak().small(),
                                                    )
                                                    .wrap(),
                                                );
                                                ui.add_space(8.0);
                                                let clicked = if is_lcars {
                                                    lcars_pill_btn(
                                                        ui,
                                                        &format!("LAUNCH {}", app.name.to_uppercase()),
                                                        border_col,
                                                        Color32::BLACK,
                                                        None,
                                                        28.0,
                                                        11.0,
                                                    )
                                                    .clicked()
                                                } else {
                                                    ui.button(format!("Launch {}", app.name)).clicked()
                                                };
                                                if clicked {
                                                    match launch_app(&self.cfg, app) {
                                                        Ok(()) => self.toast(format!("Launched {}", app.name)),
                                                        Err(e) => self.toast(e),
                                                    }
                                                }
                                            });
                                        });
                                },
                            );
                        }
                    });
                    ui.add_space(10.0);
                }
            }
        });
    }

    fn save_and_reload_from_settings(&mut self, ctx: &egui::Context) {
        self.cfg.voice.helper_cmd = split_cmd_args(&self.voice_helper_str);
        self.cfg.voice.tts_cmd = split_cmd_args(&self.voice_tts_str);
        self.theme.apply(ctx);
        match self.cfg.save() {
            Ok(()) => {
                self.vault_dir = PathBuf::from(self.cfg.expand(&self.cfg.vault_root));
                self.reload_all();
                self.toast("Saved config and reloaded all libraries");
            }
            Err(e) => self.toast(e),
        }
    }

    fn run_connection_tests(&mut self) {
        let mut results = Vec::new();
        for (label, raw) in [
            ("Music DB", self.cfg.music_db_path.clone()),
            ("Media DB", self.cfg.media_db_path.clone()),
            ("Research DB", self.cfg.research_db_path.clone()),
        ] {
            let exp = self.cfg.expand(&raw);
            if exp.is_empty() {
                results.push((label.to_string(), false, "Not configured".to_string()));
            } else if Path::new(&exp).exists() {
                results.push((label.to_string(), true, format!("Reachable ({})", exp)));
            } else if cached_db_path(&exp).exists() {
                results.push((label.to_string(), true, "Using local cached DB snapshot".to_string()));
            } else {
                results.push((label.to_string(), false, format!("Missing: {}", exp)));
            }
        }
        for (label, raw) in [
            ("Thumbnails Dir", self.cfg.media_thumbs_dir.clone()),
            ("Vault Root", self.cfg.vault_root.clone()),
        ] {
            let exp = self.cfg.expand(&raw);
            if !exp.is_empty() && Path::new(&exp).exists() {
                results.push((label.to_string(), true, format!("Mounted ({})", exp)));
            } else {
                results.push((label.to_string(), false, format!("Missing: {}", exp)));
            }
        }
        if self.cfg.wiki_url.trim().is_empty() {
            results.push(("Offline Wiki (Kiwix)".to_string(), false, "No wiki_url set".to_string()));
        } else {
            match discover_book(&self.cfg.wiki_url) {
                Ok(b) => {
                    self.wiki_book = Some(b.clone());
                    self.wiki_error = None;
                    results.push(("Offline Wiki (Kiwix)".to_string(), true, format!("Book: {}", b)));
                }
                Err(e) => results.push(("Offline Wiki (Kiwix)".to_string(), false, e)),
            }
        }
        if self.cfg.ai.provider.needs_api_key() {
            let ok = !self.cfg.ai.api_key.trim().is_empty();
            results.push((
                format!("AI ({})", self.cfg.ai.provider.label()),
                ok,
                if ok {
                    format!("API key set · model {}", self.cfg.ai.model)
                } else {
                    "API key is empty".to_string()
                },
            ));
        } else {
            match list_local_models(&self.cfg.ai) {
                Ok(models) => results.push((
                    format!("AI ({})", self.cfg.ai.provider.label()),
                    true,
                    format!("{} local model(s) ready", models.len()),
                )),
                Err(e) => results.push((format!("AI ({})", self.cfg.ai.provider.label()), false, e)),
            }
        }
        self.conn_test_results = results;
        self.toast("Connection test complete");
    }

    fn settings_code_block(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        title: &str,
        snippet: &str,
    ) {
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let card_bg = self.theme.card_bg();
        egui::Frame::none()
            .fill(if is_lcars { Color32::from_rgb(8, 8, 14) } else { card_bg })
            .stroke(Stroke::new(1.0_f32, if is_lcars { LCARS_PERIWINKLE } else { Color32::from_rgb(55, 65, 85) }))
            .rounding(8.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong().color(if is_lcars { LCARS_GOLD } else { self.theme.accent() }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Copy").clicked() {
                            ctx.copy_text(snippet.to_string());
                            self.toast(format!("Copied: {}", title));
                        }
                    });
                });
                ui.add_space(3.0);
                ui.label(RichText::new(snippet).monospace().size(12.0).color(LCARS_CREAM));
            });
        ui.add_space(6.0);
    }

    fn render_system(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let accent = self.theme.accent();
        let secondary = self.theme.secondary();
        let card_bg = self.theme.card_bg();
        let is_lcars = self.theme == ThemeMode::TngLcars;
        let frame_stroke = |col: Color32| {
            if is_lcars {
                Stroke::new(1.5_f32, col)
            } else {
                Stroke::NONE
            }
        };

        ui.horizontal_wrapped(|ui| {
            ui.heading(
                RichText::new(if is_lcars {
                    "SETTINGS & MULTI-DEVICE SERVER SETUP"
                } else {
                    "Settings, Hardware & Home Server Setup"
                })
                .color(if is_lcars { LCARS_GOLD } else { accent }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let raw_cfg_path = AppConfig::config_path().display().to_string();
                let display_cfg_path = if let Ok(home) = std::env::var("HOME") {
                    if let Some(rest) = raw_cfg_path.strip_prefix(home.trim_end_matches('/')) {
                        format!("~{}", rest)
                    } else {
                        raw_cfg_path
                    }
                } else {
                    raw_cfg_path
                };
                ui.label(
                    RichText::new(format!("Config: {}", display_cfg_path))
                        .small()
                        .weak(),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (sub, lbl, lcars_col) in [
                (SettingsSubTab::General, "General & Hardware", LCARS_ORANGE),
                (SettingsSubTab::ServerPaths, "Server & Libraries", LCARS_GOLD),
                (SettingsSubTab::AiVoice, "AI, API & Voice", LCARS_LAVENDER),
                (SettingsSubTab::AppsServices, "Apps & Services", LCARS_ICE),
                (SettingsSubTab::ServerGuide, "Server Setup Guide", LCARS_PEACH),
            ] {
                let active = self.settings_tab == sub;
                if is_lcars {
                    if lcars_pill_btn(
                        ui,
                        &lbl.to_uppercase(),
                        if active { lcars_col } else { LCARS_CARD },
                        if active { Color32::BLACK } else { lcars_col },
                        Some(lcars_col),
                        28.0,
                        11.5,
                    )
                    .clicked()
                    {
                        self.settings_tab = sub;
                    }
                } else if ui.selectable_label(active, lbl).clicked() {
                    self.settings_tab = sub;
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(RichText::new("Save & Reload All").strong().color(accent))
                .clicked()
            {
                self.save_and_reload_from_settings(ctx);
            }
            if ui.button("Test All Connections").clicked() {
                self.run_connection_tests();
            }
        });
        ui.separator();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            match self.settings_tab {
                SettingsSubTab::General => {
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_ORANGE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Appearance & Branding").strong().size(15.0).color(accent));
                            egui::Grid::new("gen_brand_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                                ui.label("Application Title:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.app_title).desired_width(320.0));
                                ui.end_row();

                                ui.label("Visual Skin / Theme:");
                                ui.horizontal_wrapped(|ui| {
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
                                ui.end_row();

                                ui.label("Display Mode:");
                                let fs_lbl = if self.fullscreen {
                                    "Exit Big Picture Fullscreen"
                                } else {
                                    "Enter Big Picture Fullscreen"
                                };
                                if ui.button(fs_lbl).clicked() {
                                    self.fullscreen = !self.fullscreen;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                                }
                                ui.end_row();
                            });
                        });

                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_ICE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Hardware, Power Guard & Touchscreen").strong().size(15.0).color(secondary));
                            ui.label(format!(
                                "RAM: {:.2} / {:.2} GB  |  Disk Free: {:.1} / {:.1} GB  |  Load: {}",
                                self.health.mem_used_gb,
                                self.health.mem_total_gb,
                                self.health.disk_avail_gb,
                                self.health.disk_total_gb,
                                self.health.load_avg
                            ));
                            ui.add_space(6.0);
                            egui::Grid::new("gen_hw_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                                ui.label("Keep-Awake Status JSON:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.keepawake_status_path).desired_width(360.0));
                                ui.end_row();

                                ui.label("Keep-Awake Force File:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.keepawake_force_path).desired_width(360.0));
                                ui.end_row();

                                ui.label("Touchscreen Device (xinput):");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.touchscreen_device).desired_width(360.0));
                                ui.end_row();
                            });

                            if !self.cfg.keepawake_status_path.trim().is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    let mut forced = self.health.keepawake.manual_force;
                                    if ui.checkbox(&mut forced, "Always-Awake Manual Override").changed() {
                                        set_keepawake_force(&self.cfg, forced);
                                        self.health = read_system_health(&self.cfg);
                                    }
                                    ui.label(if self.health.keepawake.inhibited {
                                        format!("Status: AWAKE ({})", self.health.keepawake.reasons.join(", "))
                                    } else {
                                        "Status: Power Saver Ready".to_string()
                                    });
                                });
                            }

                            if !self.cfg.touchscreen_device.trim().is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let ts_label = match self.health.touchscreen_on {
                                        Some(true) => "Touchscreen: ON",
                                        Some(false) => "Touchscreen: OFF",
                                        None => "Touchscreen: Unknown",
                                    };
                                    ui.label(ts_label);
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
                            }
                        });

                    if !self.conn_test_results.is_empty() {
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(frame_stroke(LCARS_GOLD))
                            .rounding(10.0)
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Connection Check Results").strong().size(15.0).color(LCARS_GOLD));
                                for (name, ok, detail) in &self.conn_test_results {
                                    let col = if *ok {
                                        Color32::from_rgb(74, 222, 128)
                                    } else {
                                        Color32::from_rgb(251, 191, 36)
                                    };
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(if *ok { "[PASS]" } else { "[FAIL]" }).color(col).strong());
                                        ui.label(RichText::new(format!("{}:", name)).strong());
                                        ui.label(detail);
                                    });
                                }
                            });
                    }

                    ui.add_space(8.0);
                    if ui.button("Reset Form to Clean Defaults (Click Save to Apply)").clicked() {
                        self.cfg = AppConfig::default();
                        self.voice_helper_str = self.cfg.voice.helper_cmd.join(" ");
                        self.voice_tts_str = self.cfg.voice.tts_cmd.join(" ");
                        self.toast("Loaded default config values (click Save & Reload All to persist)");
                    }
                }

                SettingsSubTab::ServerPaths => {
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_GOLD))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Quick Deployment Presets").strong().size(15.0).color(LCARS_GOLD));
                            ui.label(RichText::new("Pick how this device connects to your libraries, then adjust paths below and Save.").small().weak());
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Standalone (This Machine)").clicked() {
                                    self.cfg.music_db_path = "~/Music/navidrome.db".to_string();
                                    self.cfg.media_db_path = "~/.local/share/nexus-media/media.sqlite3".to_string();
                                    self.cfg.media_thumbs_dir = "~/.local/share/nexus-media/thumbnails".to_string();
                                    self.cfg.research_db_path = "~/.local/share/nexus-research/research.sqlite3".to_string();
                                    self.cfg.vault_root = "~/Vault".to_string();
                                    self.cfg.wiki_url = "http://127.0.0.1:8787".to_string();
                                    self.cfg.path_rewrites.clear();
                                    self.toast("Applied Standalone preset");
                                }
                                if ui.button("Mac Client -> Home Server (SMB + SSH Tunnel)").clicked() {
                                    self.cfg.music_db_path = "/Volumes/Home/nexus/navidrome_data/navidrome.db".to_string();
                                    self.cfg.media_db_path = "/Volumes/Home/.local/share/nexus-media/media.sqlite3".to_string();
                                    self.cfg.media_thumbs_dir = "/Volumes/Home/.local/share/nexus-media/thumbnails".to_string();
                                    self.cfg.research_db_path = "/Volumes/Home/.local/share/nexus-research/research.sqlite3".to_string();
                                    self.cfg.vault_root = "/Volumes/Vault".to_string();
                                    self.cfg.wiki_url = "http://127.0.0.1:8787".to_string();
                                    self.cfg.path_rewrites = vec![PathRewrite {
                                        from: format!("/home/{}/Vault", self.guide_user),
                                        to: "/Volumes/Vault".to_string(),
                                    }];
                                    self.toast("Applied Mac Client preset (adjust share subpath if needed)");
                                }
                                if ui.button("Linux Client -> Home Server (SMB/CIFS)").clicked() {
                                    self.cfg.music_db_path = "/mnt/server/nexus/navidrome_data/navidrome.db".to_string();
                                    self.cfg.media_db_path = "/mnt/server/.local/share/nexus-media/media.sqlite3".to_string();
                                    self.cfg.media_thumbs_dir = "/mnt/server/.local/share/nexus-media/thumbnails".to_string();
                                    self.cfg.research_db_path = "/mnt/server/.local/share/nexus-research/research.sqlite3".to_string();
                                    self.cfg.vault_root = "/mnt/vault".to_string();
                                    self.cfg.wiki_url = "http://127.0.0.1:8787".to_string();
                                    self.cfg.path_rewrites = vec![PathRewrite {
                                        from: format!("/home/{}/Vault", self.guide_user),
                                        to: "/mnt/vault".to_string(),
                                    }];
                                    self.toast("Applied Linux Client preset");
                                }
                            });
                        });

                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_ORANGE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Library Paths & Local/Server Endpoints").strong().size(15.0).color(accent));
                            let status_badge = |ui: &mut egui::Ui, cfg: &AppConfig, raw: &str, is_db: bool| {
                                let exp = cfg.expand(raw);
                                let (txt, col) = if exp.is_empty() {
                                    ("UNSET", Color32::GRAY)
                                } else if Path::new(&exp).exists() {
                                    ("OK", Color32::from_rgb(74, 222, 128))
                                } else if is_db && cached_db_path(&exp).exists() {
                                    ("CACHED", LCARS_ICE)
                                } else {
                                    ("MISSING", Color32::from_rgb(248, 113, 113))
                                };
                                ui.label(RichText::new(txt).small().strong().color(col));
                            };
                            let cfg_ro = self.cfg.clone();
                            egui::Grid::new("paths_grid").num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
                                ui.label("Music DB (Navidrome):");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.music_db_path).desired_width(370.0));
                                status_badge(ui, &cfg_ro, &self.cfg.music_db_path, true);
                                ui.end_row();

                                ui.label("Media Timeline DB:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.media_db_path).desired_width(370.0));
                                status_badge(ui, &cfg_ro, &self.cfg.media_db_path, true);
                                ui.end_row();

                                ui.label("Media Thumbnails Dir:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.media_thumbs_dir).desired_width(370.0));
                                status_badge(ui, &cfg_ro, &self.cfg.media_thumbs_dir, false);
                                ui.end_row();

                                ui.label("Research Notes DB:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.research_db_path).desired_width(370.0));
                                status_badge(ui, &cfg_ro, &self.cfg.research_db_path, true);
                                ui.end_row();

                                ui.label("Vault Root Folder:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.vault_root).desired_width(370.0));
                                status_badge(ui, &cfg_ro, &self.cfg.vault_root, false);
                                ui.end_row();

                                ui.label("Offline Wiki (Kiwix URL):");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.wiki_url).desired_width(370.0));
                                let wiki_col = if self.wiki_book.is_some() {
                                    Color32::from_rgb(74, 222, 128)
                                } else {
                                    Color32::from_rgb(251, 191, 36)
                                };
                                ui.label(RichText::new(if self.wiki_book.is_some() { "ONLINE" } else { "OFFLINE" }).small().strong().color(wiki_col));
                                ui.end_row();
                            });

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Network-mount SQLite indexes are cached locally in ~/.cache/nexus-desktop/db for instant startup.").small().weak());
                                if ui.button("Sync Remote DBs Now").clicked() {
                                    sync_remote_dbs_async(&self.cfg, self.db_sync_done.clone());
                                    self.toast("Background DB sync triggered");
                                }
                            });
                        });

                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_PERIWINKLE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Server-to-Client Path Rewrites").strong().size(15.0).color(LCARS_PERIWINKLE));
                            ui.label(RichText::new("Maps paths recorded inside your server's SQLite DBs to where those folders are mounted on this computer.").small().weak());
                            ui.add_space(4.0);
                            let mut rm_idx: Option<usize> = None;
                            for (idx, rw) in self.cfg.path_rewrites.iter().enumerate() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("{}  ->  {}", rw.from, rw.to)).monospace().small());
                                    if ui.button("Remove").clicked() {
                                        rm_idx = Some(idx);
                                    }
                                });
                            }
                            if let Some(idx) = rm_idx {
                                self.cfg.path_rewrites.remove(idx);
                            }
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label("From:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_rw_from).hint_text("/home/myuser/Vault").desired_width(190.0));
                                ui.label("To:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_rw_to).hint_text("/Volumes/Vault").desired_width(170.0));
                                if ui.button("Add Rewrite").clicked()
                                    && !self.new_rw_from.trim().is_empty()
                                    && !self.new_rw_to.trim().is_empty()
                                {
                                    self.cfg.path_rewrites.push(PathRewrite {
                                        from: self.new_rw_from.trim().to_string(),
                                        to: self.new_rw_to.trim().to_string(),
                                    });
                                    self.new_rw_from.clear();
                                    self.new_rw_to.clear();
                                }
                            });
                        });
                }

                SettingsSubTab::AiVoice => {
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_LAVENDER))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("AI Backend & API Configuration").strong().size(15.0).color(LCARS_LAVENDER));
                            egui::Grid::new("set_ai_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                                ui.label("Provider:");
                                egui::ComboBox::from_id_salt("set_ai_provider")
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
                                ui.end_row();

                                ui.label("Base URL:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.ai.base_url).desired_width(340.0));
                                ui.end_row();

                                ui.label("Model:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut self.cfg.ai.model).desired_width(210.0));
                                    if ui.button("Discover Models").clicked() {
                                        match list_local_models(&self.cfg.ai) {
                                            Ok(list) => {
                                                self.ai_models_status = format!("{} found", list.len());
                                                self.ai_models = list;
                                            }
                                            Err(e) => self.ai_models_status = e,
                                        }
                                    }
                                    if !self.ai_models.is_empty() {
                                        egui::ComboBox::from_id_salt("set_ai_models")
                                            .selected_text("Pick Model")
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
                                ui.end_row();

                                ui.label("API Key (Stored 0600 locally):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.cfg.ai.api_key)
                                            .password(!self.show_api_key)
                                            .desired_width(260.0),
                                    );
                                    ui.checkbox(&mut self.show_api_key, "Show");
                                });
                                ui.end_row();

                                ui.label("System Prompt:");
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.cfg.ai.system_prompt)
                                        .desired_rows(2)
                                        .desired_width(360.0),
                                );
                                ui.end_row();
                            });

                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(&mut self.cfg.ai.ground_with_wiki, "Ground answers with Offline Wiki & Research DB");
                                ui.checkbox(&mut self.cfg.ai.speak_replies, "Speak AI replies aloud via TTS");
                            });
                        });

                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_GOLD))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Microphone, Wake Word & Offline Speech").strong().size(15.0).color(LCARS_GOLD));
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
                            egui::Grid::new("set_voice_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                                ui.label("Wake Word:");
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.voice.wake_word).desired_width(180.0));
                                ui.end_row();

                                ui.label("Input Microphone:");
                                ui.horizontal_wrapped(|ui| {
                                    let selected_label = if self.cfg.voice.input_device.trim().is_empty() {
                                        "Auto (First Physical Mic)".to_string()
                                    } else {
                                        self.cfg.voice.input_device.clone()
                                    };
                                    egui::ComboBox::from_id_salt("set_voice_mic")
                                        .selected_text(selected_label)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.cfg.voice.input_device, String::new(), "Auto (First Physical Mic)");
                                            for (id, desc) in &self.audio_inputs {
                                                ui.selectable_value(&mut self.cfg.voice.input_device, id.clone(), desc);
                                            }
                                        });
                                    if ui.button("Refresh Mics").clicked() {
                                        self.audio_inputs = list_audio_inputs();
                                    }
                                });
                                ui.end_row();

                                ui.label("Voice STT Helper Command:");
                                ui.add(egui::TextEdit::singleline(&mut self.voice_helper_str).hint_text("~/.local/bin/nexus-voice-helper").desired_width(360.0));
                                ui.end_row();

                                ui.label("TTS Command:");
                                ui.add(egui::TextEdit::singleline(&mut self.voice_tts_str).hint_text("/usr/bin/say or /usr/bin/spd-say").desired_width(360.0));
                                ui.end_row();
                            });
                            ui.label(
                                RichText::new("On Linux, use a local Vosk STT helper + pipewire/spd-say; on macOS, use Apple Speech helper + /usr/bin/say.")
                                    .small()
                                    .weak(),
                            );
                        });
                }

                SettingsSubTab::AppsServices => {
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_ICE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Configured App Launchers").strong().size(15.0).color(LCARS_ICE));
                            let mut rm_app: Option<usize> = None;
                            for (idx, app) in self.cfg.apps.clone().into_iter().enumerate() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("[{}] {}", app.category, app.name)).strong());
                                    ui.label(RichText::new(app.cmd.join(" ")).monospace().small().weak());
                                    if ui.button("Launch").clicked() {
                                        match launch_app(&self.cfg, &app) {
                                            Ok(()) => self.toast(format!("Launched {}", app.name)),
                                            Err(e) => self.toast(e),
                                        }
                                    }
                                    if ui.button("Remove").clicked() {
                                        rm_app = Some(idx);
                                    }
                                });
                            }
                            if let Some(idx) = rm_app {
                                self.cfg.apps.remove(idx);
                            }

                            ui.separator();
                            ui.label(RichText::new("Add New Launcher Shortcut").strong());
                            egui::Grid::new("add_app_grid").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                                ui.label("Name:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_app_name).hint_text("REAPER DAW").desired_width(220.0));
                                ui.end_row();
                                ui.label("Category:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_app_cat).desired_width(220.0));
                                ui.end_row();
                                ui.label("Description:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_app_desc).hint_text("Digital Audio Workstation").desired_width(300.0));
                                ui.end_row();
                                ui.label("Command:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_app_cmd).hint_text("open -a REAPER  (or /usr/local/bin/reaper)").desired_width(340.0));
                                ui.end_row();
                            });
                            if ui.button("Add App Launcher").clicked() {
                                let cmd = split_cmd_args(&self.new_app_cmd);
                                if !self.new_app_name.trim().is_empty() && !cmd.is_empty() {
                                    let id = self.new_app_name.trim().to_lowercase().replace(' ', "-");
                                    self.cfg.apps.push(LauncherApp {
                                        id,
                                        name: self.new_app_name.trim().to_string(),
                                        category: if self.new_app_cat.trim().is_empty() {
                                            "Utilities".to_string()
                                        } else {
                                            self.new_app_cat.trim().to_string()
                                        },
                                        desc: self.new_app_desc.trim().to_string(),
                                        cmd,
                                    });
                                    self.new_app_name.clear();
                                    self.new_app_desc.clear();
                                    self.new_app_cmd.clear();
                                    self.toast("Added app launcher (click Save & Reload All to keep)");
                                } else {
                                    self.toast("Enter both an App Name and Command");
                                }
                            }
                        });

                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_PERIWINKLE))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Monitored System Services (systemd)").strong().size(15.0).color(LCARS_PERIWINKLE));
                            let mut rm_svc: Option<usize> = None;
                            for (idx, svc_name) in self.cfg.system_services.iter().enumerate() {
                                let state = self
                                    .health
                                    .services
                                    .iter()
                                    .find(|(s, _)| s == svc_name)
                                    .map(|(_, st)| st.as_str())
                                    .unwrap_or("unknown");
                                let col = if state == "active" {
                                    Color32::from_rgb(74, 222, 128)
                                } else {
                                    Color32::from_rgb(248, 113, 113)
                                };
                                ui.horizontal(|ui| {
                                    ui.label(format!("{:24}", svc_name));
                                    ui.label(RichText::new(state).color(col).strong());
                                    if ui.button("Remove").clicked() {
                                        rm_svc = Some(idx);
                                    }
                                });
                            }
                            if let Some(idx) = rm_svc {
                                self.cfg.system_services.remove(idx);
                            }
                            ui.horizontal(|ui| {
                                ui.label("Service name:");
                                ui.add(egui::TextEdit::singleline(&mut self.new_svc_name).hint_text("ollama, navidrome, smbd").desired_width(220.0));
                                if ui.button("Add Service").clicked() && !self.new_svc_name.trim().is_empty() {
                                    self.cfg.system_services.push(self.new_svc_name.trim().to_string());
                                    self.new_svc_name.clear();
                                }
                            });
                        });
                }

                SettingsSubTab::ServerGuide => {
                    let host = if self.guide_host.trim().is_empty() {
                        "my-server".to_string()
                    } else {
                        self.guide_host.trim().to_string()
                    };
                    let user = if self.guide_user.trim().is_empty() {
                        "myuser".to_string()
                    } else {
                        self.guide_user.trim().to_string()
                    };
                    let vault = if self.guide_vault.trim().is_empty() {
                        format!("/home/{}/Vault", user)
                    } else {
                        self.guide_vault.trim().to_string()
                    };

                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_PEACH))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Customize Snippets for Your Server").strong().size(15.0).color(LCARS_PEACH));
                            ui.label(RichText::new("Fill in your server alias, Linux username, and Vault directory below — all setup commands update live with 1-click Copy.").small().weak());
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Server Host/Alias:");
                                ui.add(egui::TextEdit::singleline(&mut self.guide_host).desired_width(140.0));
                                ui.label("Server User:");
                                ui.add(egui::TextEdit::singleline(&mut self.guide_user).desired_width(120.0));
                                ui.label("Server Vault Path:");
                                ui.add(egui::TextEdit::singleline(&mut self.guide_vault).desired_width(220.0));
                            });
                        });

                    ui.add_space(8.0);
                    ui.label(RichText::new("1. Home Server Core Stack (Ubuntu / Debian / Linux Mint)").strong().size(16.0).color(accent));
                    ui.label("Run your always-on Linux box (old laptop, mini PC, or workstation) as a private encrypted hub for files, music, offline Wikipedia, and local AI.");

                    let core_install = "\
# 1) Install private mesh VPN (zero open router ports)\n\
curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up\n\
# 2) Install SMB file server & Kiwix offline wiki\n\
sudo apt update && sudo apt install -y samba kiwix-tools\n\
# 3) Install Local AI (Ollama) and pull a fast offline model\n\
curl -fsSL https://ollama.com/install.sh | sh\n\
ollama pull qwen2.5:0.5b";
                    self.settings_code_block(ui, ctx, "Install Tailscale, Samba, Kiwix & Ollama on Linux Server", core_install);

                    let smb_conf = format!(
                        "[Home]\n   path = /home/{user}\n   valid users = {user}\n   read only = no\n   browsable = yes\n   create mask = 0644\n   directory mask = 0755\n\n[Vault]\n   path = {vault}\n   valid users = {user}\n   read only = no\n   browsable = yes\n   create mask = 0644\n   directory mask = 0755\n\n# Then set SMB password and restart Samba:\n# sudo smbpasswd -a {user} && sudo systemctl restart smbd",
                        user = user,
                        vault = vault
                    );
                    self.settings_code_block(ui, ctx, "Samba Shares (/etc/samba/smb.conf)", &smb_conf);

                    let wiki_srv = format!(
                        "# Download any .zim file from download.kiwix.org/zim/wikipedia/ then run on localhost:\nkiwix-serve --address=127.0.0.1 --port=8787 /home/{user}/wiki/wikipedia_en_all_nopic.zim\n\n# Navidrome (Music DB + Subsonic streaming on port 4533):\n# Point Navidrome's MusicFolder at {vault}/Music; point this app's Music DB to navidrome.db.",
                        user = user,
                        vault = vault
                    );
                    self.settings_code_block(ui, ctx, "Offline Wiki (Kiwix) & Music Index (Navidrome)", &wiki_srv);

                    ui.add_space(6.0);
                    ui.label(RichText::new("2. Connect a macOS Laptop / Desktop").strong().size(16.0).color(LCARS_GOLD));
                    let mac_setup = format!(
                        "# 1) In Finder press Cmd+K and connect to:\n#    smb://{host}/Home   and   smb://{host}/Vault\n#    (They appear at /Volumes/Home and /Volumes/Vault)\n#\n# 2) Enable passwordless SSH keys to your server:\nssh-copy-id {user}@{host}\n#\n# 3) Tunnel Offline Wiki (8787) and Local AI Ollama (11434) locally:\nssh -fNT -o ServerAliveInterval=30 -L 127.0.0.1:8787:127.0.0.1:8787 -L 127.0.0.1:11434:127.0.0.1:11434 {user}@{host}\n#\n# 4) Open 'Server & Libraries' tab above -> click 'Mac Client -> Home Server' -> Save & Reload All.",
                        host = host,
                        user = user
                    );
                    self.settings_code_block(ui, ctx, "macOS Finder Mount + Encrypted SSH Tunnel", &mac_setup);

                    ui.add_space(6.0);
                    ui.label(RichText::new("3. Connect Linux / Windows / Mobile & Tablet Devices").strong().size(16.0).color(LCARS_LAVENDER));
                    let multi_dev = format!(
                        "# Linux Client (mount SMB share + open tunnel):\nsudo mkdir -p /mnt/server /mnt/vault\nsudo mount -t cifs //{host}/Home /mnt/server -o username={user},uid=$(id -u),gid=$(id -g)\nsudo mount -t cifs //{host}/Vault /mnt/vault -o username={user},uid=$(id -u),gid=$(id -g)\nssh -fNT -L 127.0.0.1:8787:127.0.0.1:8787 -L 127.0.0.1:11434:127.0.0.1:11434 {user}@{host}\n\n# Windows Client:\n# Map Network Drive -> \\\\{host}\\Vault  (or over Tailscale IP)\n# PowerShell tunnel: ssh -NT -L 127.0.0.1:8787:127.0.0.1:8787 -L 127.0.0.1:11434:127.0.0.1:11434 {user}@{host}\n\n# iOS / Android Phones & Tablets:\n# - Install Tailscale on your phone and sign into the same tailnet.\n# - Browse SMB Vault via iOS Files ('Connect to Server') or Android Material Files.\n# - Stream Navidrome Music with Amperfy / Tempo / Symfonium -> http://<server-tailscale-ip>:4533.",
                        host = host,
                        user = user
                    );
                    self.settings_code_block(ui, ctx, "Linux, Windows, iOS & Android Client Setup", &multi_dev);

                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(frame_stroke(LCARS_MINT))
                        .rounding(10.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("4. Security Checklist").strong().size(15.0).color(LCARS_MINT));
                            ui.label("• Bind Ollama (11434) and Kiwix (8787) to 127.0.0.1 only — access remotely over SSH tunnels or Tailscale.");
                            ui.label("• Never forward ports on your home router; Tailscale gives encrypted WireGuard peer-to-peer access anywhere.");
                            ui.label("• Disable SSH password logins once ssh-copy-id works (`PasswordAuthentication no`).");
                            ui.label("• Keep `~/.config/nexus-desktop/config.json` at `0600` (enforced automatically on Save) and never commit API keys.");
                        });
                }
            }
        });
    }
}
