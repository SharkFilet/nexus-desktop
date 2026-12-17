mod ai;
mod audio;
mod compat;
mod config;
mod data;
mod eq;
mod theme;
mod ui;
mod voice;
mod wiki;

use crate::config::AppConfig;
use crate::ui::NexusApp;
#[cfg(not(target_arch = "wasm32"))]
use crate::data::{
    list_vault_dir, load_media_meta, load_music_catalog, load_research_catalog,
    query_media_assets, read_keepawake_status,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::wiki::discover_book;
#[cfg(not(target_arch = "wasm32"))]
use crate::audio::AudioPlayer;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(not(target_arch = "wasm32"))]
fn run_self_test(cfg: &AppConfig) -> Result<(), String> {
    let audio_backend = crate::audio::self_test_backend()?;
    let music = load_music_catalog(cfg);
    if let Some(e) = &music.error {
        return Err(format!("Music check failed: {}", e));
    }
    if let Some(sample) = music.tracks.first() {
        if !Path::new(&sample.full_path).exists() {
            return Err(format!("Sample audio file missing: {}", sample.full_path));
        }
    }

    let media = load_media_meta(cfg);
    if let Some(e) = &media.error {
        return Err(format!("Media check failed: {}", e));
    }
    let assets = query_media_assets(cfg, Some("All"), Some("photo"), None, "", 10);
    if let Some(sample) = assets.iter().find(|a| Path::new(&a.thumb_path).exists()) {
        if !Path::new(&sample.full_path).exists() && !Path::new(&sample.thumb_path).exists() {
            return Err(format!("Sample media missing: {}", sample.full_path));
        }
    } else if !assets.is_empty() {
        return Err(format!(
            "No thumbnails found under {}",
            cfg.expand(&cfg.media_thumbs_dir)
        ));
    }

    let research = load_research_catalog(cfg);
    if let Some(e) = &research.error {
        return Err(format!("Research check failed: {}", e));
    }

    let vault_root = cfg.expand(&cfg.vault_root);
    let vault = list_vault_dir(cfg, Path::new(&vault_root), "")?;
    let ka = read_keepawake_status(cfg);
    let wiki_book = discover_book(&cfg.wiki_url).unwrap_or_else(|_| "unavailable".to_string());

    println!(
        "SELF_TEST_OK: title={} audio={} music_tracks={} libraries={} playlists={} media_assets={} timeline_months={} research_docs={} passages={} vault_entries={} wiki_book={} keepawake_inhibited={}",
        cfg.app_title,
        audio_backend,
        music.tracks.len(),
        music.libraries.len(),
        music.playlists.len(),
        media.total_count,
        media.timeline.len(),
        research.docs.len(),
        research.passage_count,
        vault.len(),
        wiki_book,
        ka.inhibited
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn run_test_play(cfg: &AppConfig) -> Result<(), String> {
    let music = load_music_catalog(cfg);
    if let Some(e) = &music.error {
        return Err(format!("Music catalog error: {}", e));
    }
    let existing: Vec<_> = music
        .tracks
        .iter()
        .filter(|t| Path::new(&t.full_path).exists())
        .take(2)
        .collect();
    let Some(t1) = existing.first().copied() else {
        return Err("No existing tracks found in music catalog".to_string());
    };
    let t2 = existing.get(1).copied().unwrap_or(t1);

    let mut player = AudioPlayer::new();
    player.set_volume(0.08);
    player.play(
        t1.id.clone(),
        t1.full_path.clone(),
        t1.title.clone(),
        t1.artist.clone(),
        t1.album.clone(),
        t1.cover_path.clone(),
        t1.duration_sec,
        0.0,
    );

    let mut elapsed1 = 0.0;
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(200));
        let snap = player.snapshot();
        if let Some(err) = snap.error {
            return Err(format!("Track 1 playback failed: {}", err));
        }
        elapsed1 = snap.elapsed_sec;
        if elapsed1 >= 0.6 {
            break;
        }
    }
    if elapsed1 <= 0.3 {
        return Err(format!(
            "Track 1 ({}) elapsed stayed at {:.2}s",
            t1.title, elapsed1
        ));
    }

    let t_sw = Instant::now();
    player.play(
        t2.id.clone(),
        t2.full_path.clone(),
        t2.title.clone(),
        t2.artist.clone(),
        t2.album.clone(),
        t2.cover_path.clone(),
        t2.duration_sec,
        0.0,
    );
    let switch_ms = t_sw.elapsed().as_millis();

    let mut elapsed2 = 0.0;
    for _ in 0..8 {
        thread::sleep(Duration::from_millis(200));
        let snap = player.snapshot();
        if let Some(err) = snap.error {
            return Err(format!("Track 2 playback failed: {}", err));
        }
        elapsed2 = snap.elapsed_sec;
        if elapsed2 >= 0.4 {
            break;
        }
    }
    if elapsed2 <= 0.2 {
        return Err(format!(
            "Track 2 ({}) elapsed stayed at {:.2}s",
            t2.title, elapsed2
        ));
    }

    let t_stop = Instant::now();
    player.stop();
    let stop_ms = t_stop.elapsed().as_millis();

    println!(
        "TEST_PLAY_OK: track1={:?} elapsed1={:.2}s track2={:?} elapsed2={:.2}s switch_ms={} stop_ms={}",
        t1.title, elapsed1, t2.title, elapsed2, switch_ms, stop_ms
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let cfg = AppConfig::load_or_default();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        if let Err(e) = run_self_test(&cfg) {
            eprintln!("SELF_TEST_FAILED: {}", e);
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--test-play") {
        if let Err(e) = run_test_play(&cfg) {
            eprintln!("TEST_PLAY_FAILED: {}", e);
            std::process::exit(1);
        }
        return Ok(());
    }

    let qa_dir = args
        .windows(2)
        .find(|w| w[0] == "--qa-screenshots")
        .map(|w| PathBuf::from(&w[1]));
    let demo_dir = args
        .windows(2)
        .find(|w| w[0] == "--demo-screenshots")
        .map(|w| PathBuf::from(&w[1]));
    let (screenshot_dir, demo_mode) = if let Some(d) = demo_dir {
        (Some(d), true)
    } else {
        (qa_dir, false)
    };

    let fullscreen = args.iter().any(|a| a == "--fullscreen") && screenshot_dir.is_none();
    let title = if demo_mode {
        "Nexus Desktop".to_string()
    } else {
        cfg.app_title.clone()
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([1320.0, 820.0])
            .with_fullscreen(fullscreen),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            Ok(Box::new(NexusApp::new_with_mode(
                cc,
                cfg,
                fullscreen,
                screenshot_dir,
                demo_mode,
            )))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    console_error_panic_hook::set_once();

    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(elem) = document.get_element_by_id("nexus_canvas") else {
            return;
        };
        let Ok(canvas) = elem.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };

        let _ = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    let mut cfg = AppConfig::load_or_default();
                    cfg.theme = "lcars".to_string();
                    Ok(Box::new(NexusApp::new_with_mode(
                        cc, cfg, false, None, true,
                    )))
                }),
            )
            .await;
    });
}