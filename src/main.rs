mod ai;
mod audio;
mod config;
mod data;
mod theme;
mod ui;
mod voice;
mod wiki;

use crate::config::AppConfig;
use crate::data::{
    list_vault_dir, load_media_meta, load_music_catalog, load_research_catalog,
    query_media_assets, read_keepawake_status,
};
use crate::ui::NexusApp;
use crate::wiki::discover_book;
use std::path::{Path, PathBuf};

fn run_self_test(cfg: &AppConfig) -> Result<(), String> {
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
        "SELF_TEST_OK: title={} music_tracks={} libraries={} playlists={} media_assets={} timeline_months={} research_docs={} passages={} vault_entries={} wiki_book={} keepawake_inhibited={}",
        cfg.app_title,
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