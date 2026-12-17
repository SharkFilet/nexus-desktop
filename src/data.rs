use crate::config::{AppConfig, LauncherApp};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct MusicLibrary {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub total_songs: i64,
}

#[derive(Debug, Clone)]
pub struct MusicPlaylist {
    pub id: String,
    pub name: String,
    pub song_count: i64,
    pub track_ids: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct MusicTrack {
    pub id: String,
    pub library_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub full_path: String,
    pub cover_path: Option<String>,
    pub duration_sec: f64,
    pub rating: i64,
    pub starred: bool,
    pub search_blob: String,
}

pub struct MusicCatalog {
    pub libraries: Vec<MusicLibrary>,
    pub playlists: Vec<MusicPlaylist>,
    pub tracks: Vec<MusicTrack>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MediaAsset {
    pub id: String,
    pub path: String,
    pub name: String,
    pub kind: String,
    pub ext: String,
    pub date: String,
    pub ym: String,
    pub collection: String,
    pub size: u64,
    pub full_path: String,
    pub thumb_path: String,
}

#[derive(Debug, Clone)]
pub struct TimelineMonth {
    pub ym: String,
    pub year: String,
    pub month_short: String,
    pub month_label: String,
    pub count: usize,
}

pub struct MediaCatalog {
    pub collections: Vec<String>,
    pub timeline: Vec<TimelineMonth>,
    pub total_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResearchDoc {
    pub id: String,
    pub scope: String,
    pub title: String,
    pub notebook: String,
    pub kind: String,
    pub path: String,
    pub full_path: String,
}

#[derive(Debug, Clone)]
pub struct ResearchPassage {
    pub title: String,
    pub locator: String,
    pub body: String,
}

pub struct ResearchCatalog {
    pub docs: Vec<ResearchDoc>,
    pub passage_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VaultEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct KeepAwakeStatus {
    #[serde(default)]
    pub inhibited: bool,
    #[serde(default)]
    pub manual_force: bool,
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct SystemHealth {
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub disk_avail_gb: f64,
    pub disk_total_gb: f64,
    pub load_avg: String,
    pub touchscreen_on: Option<bool>,
    pub services: Vec<(String, String)>,
    pub keepawake: KeepAwakeStatus,
}

pub fn month_short_name(mm: &str) -> &'static str {
    match mm {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        "12" => "Dec",
        _ => "Unk",
    }
}

pub fn month_long_name(mm: &str) -> &'static str {
    match mm {
        "01" => "January",
        "02" => "February",
        "03" => "March",
        "04" => "April",
        "05" => "May",
        "06" => "June",
        "07" => "July",
        "08" => "August",
        "09" => "September",
        "10" => "October",
        "11" => "November",
        "12" => "December",
        _ => "Undated",
    }
}

pub fn format_ym_heading(ym: &str) -> String {
    if let Some((y, m)) = ym.split_once('-') {
        format!("{} {}", month_long_name(m), y)
    } else if ym.is_empty() {
        "Undated".to_string()
    } else {
        ym.to_string()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native_backend {
    use super::*;
    use rusqlite::{Connection, OpenFlags};
    use std::collections::HashMap;
    use std::fs;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::UNIX_EPOCH;

static DB_SYNC_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct SyncInFlightGuard;
impl Drop for SyncInFlightGuard {
    fn drop(&mut self) {
        DB_SYNC_IN_FLIGHT.store(false, Ordering::Release);
    }
}

fn is_network_mount(path: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        path.starts_with("/Volumes/")
            && !path.starts_with("/Volumes/Macintosh HD/")
            && path != "/Volumes/Macintosh HD"
    }
    #[cfg(not(target_os = "macos"))]
    {
        path.starts_with("/mnt/") || path.starts_with("/media/") || path.contains("/gvfs/")
    }
}

fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn db_cache_dir() -> PathBuf {
    let base = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join(".cache").join("nexus-desktop").join("db");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cached_db_path(source_path: &str) -> PathBuf {
    let name = Path::new(source_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("index.db");
    db_cache_dir().join(format!("{:016x}_{}", fnv1a64(source_path), name))
}

fn file_stamp(p: &str) -> (u64, u64) {
    let Ok(meta) = fs::metadata(p) else {
        return (0, 0);
    };
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (len, mtime)
}

fn remote_stamp(source_path: &str) -> Option<String> {
    if fs::metadata(source_path).is_err() {
        return None;
    }
    let (l1, m1) = file_stamp(source_path);
    let (l2, m2) = file_stamp(&format!("{}-wal", source_path));
    Some(format!("{}:{}:{}:{}", l1, m1, l2, m2))
}

fn open_local_ro_sqlite(path: &Path) -> rusqlite::Result<Connection> {
    let path_str = path.to_string_lossy();
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if let Ok(conn) = Connection::open_with_flags(path, flags) {
        if conn
            .query_row("SELECT 1 FROM sqlite_master LIMIT 1", [], |_| Ok(()))
            .is_ok()
        {
            return Ok(conn);
        }
    }
    let uri = format!("file:{}?immutable=1", path_str);
    Connection::open_with_flags(uri, flags | OpenFlags::SQLITE_OPEN_URI)
}

fn copy_db_snapshot(source_path: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = PathBuf::from(format!("{}.tmp", dest.display()));
    let tmp_wal = format!("{}-wal", tmp.display());
    let tmp_shm = format!("{}-shm", tmp.display());
    let _ = fs::remove_file(&tmp);
    let _ = fs::remove_file(&tmp_wal);
    let _ = fs::remove_file(&tmp_shm);

    fs::copy(source_path, &tmp).map_err(|e| format!("copy failed: {}", e))?;

    let src_wal = format!("{}-wal", source_path);
    if fs::metadata(&src_wal).map(|m| m.len() > 0).unwrap_or(false) {
        if fs::copy(&src_wal, &tmp_wal).is_ok() {
            if let Ok(rw) = Connection::open_with_flags(
                &tmp,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                let _ = rw.execute_batch(
                    "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;",
                );
            }
        }
        let _ = fs::remove_file(&tmp_wal);
        let _ = fs::remove_file(&tmp_shm);
    }

    let valid = open_local_ro_sqlite(&tmp)
        .and_then(|c| c.query_row("SELECT 1 FROM sqlite_master LIMIT 1", [], |_| Ok(())))
        .is_ok();
    if !valid {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&tmp_wal);
        let _ = fs::remove_file(&tmp_shm);
        fs::copy(source_path, &tmp).map_err(|e| format!("fallback copy failed: {}", e))?;
        let conn = open_local_ro_sqlite(&tmp)
            .map_err(|e| format!("cached snapshot unreadable: {}", e))?;
        conn.query_row("SELECT 1 FROM sqlite_master LIMIT 1", [], |_| Ok(()))
            .map_err(|e| format!("cached snapshot validation failed: {}", e))?;
    }

    fs::rename(&tmp, dest).map_err(|e| format!("rename failed: {}", e))?;
    if let Some(stamp) = remote_stamp(source_path) {
        let _ = fs::write(format!("{}.meta", dest.display()), stamp);
    }
    Ok(())
}

fn open_ro_sqlite(path: &str) -> rusqlite::Result<Connection> {
    if is_network_mount(path) {
        let dest = cached_db_path(path);
        if !dest.exists() && Path::new(path).exists() {
            let _ = copy_db_snapshot(path, &dest);
        }
        if dest.exists() {
            return open_local_ro_sqlite(&dest);
        }
    }
    open_local_ro_sqlite(Path::new(path))
}

fn db_available(path: &str) -> bool {
    !path.is_empty()
        && (Path::new(path).exists()
            || (is_network_mount(path) && cached_db_path(path).exists()))
}

pub fn sync_remote_dbs_async(cfg: &AppConfig, done_flag: Arc<AtomicBool>) {
    let candidates: Vec<String> = [
        cfg.expand(&cfg.music_db_path),
        cfg.expand(&cfg.media_db_path),
        cfg.expand(&cfg.research_db_path),
    ]
    .into_iter()
    .filter(|p| !p.is_empty() && is_network_mount(p))
    .collect();

    if candidates.is_empty() {
        return;
    }
    if DB_SYNC_IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return;
    }

    std::thread::spawn(move || {
        let _guard = SyncInFlightGuard;
        let mut updated = false;
        for src in candidates {
            let Some(stamp) = remote_stamp(&src) else {
                continue;
            };
            let dest = cached_db_path(&src);
            let meta_path = format!("{}.meta", dest.display());
            let prev = fs::read_to_string(&meta_path).ok();
            let needs_copy = !dest.exists() || prev.as_deref().map(str::trim) != Some(stamp.as_str());
            if needs_copy && copy_db_snapshot(&src, &dest).is_ok() {
                updated = true;
            }
        }
        if updated {
            done_flag.store(true, Ordering::Relaxed);
        }
    });
}

pub fn load_music_catalog(cfg: &AppConfig) -> MusicCatalog {
    let db_path = cfg.expand(&cfg.music_db_path);
    if !db_available(&db_path) {
        return MusicCatalog {
            libraries: vec![],
            playlists: vec![],
            tracks: vec![],
            error: Some(format!("Music database not found at {}", db_path)),
        };
    }

    let conn = match open_ro_sqlite(&db_path) {
        Ok(c) => c,
        Err(e) => {
            return MusicCatalog {
                libraries: vec![],
                playlists: vec![],
                tracks: vec![],
                error: Some(format!("Cannot open {}: {}", db_path, e)),
            }
        }
    };

    let mut lib_paths: HashMap<i64, String> = HashMap::new();
    let mut libraries = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, path, total_songs FROM library ORDER BY id") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(MusicLibrary {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                total_songs: r.get(3)?,
            })
        }) {
            for mut lib in rows.flatten() {
                lib.path = cfg.expand(&lib.path);
                lib_paths.insert(lib.id, lib.path.clone());
                libraries.push(lib);
            }
        }
    }

    let mut ratings: HashMap<String, (i64, bool)> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT item_id, COALESCE(rating, 0), COALESCE(starred, 0) FROM annotation WHERE item_type = 'media_file'",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)? != 0))
        }) {
            for (id, rating, starred) in rows.flatten() {
                ratings.insert(id, (rating, starred));
            }
        }
    }

    let mut playlists = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, song_count FROM playlist ORDER BY name") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
        }) {
            for (pid, pname, sc) in rows.flatten() {
                let mut set = HashSet::new();
                if let Ok(mut ps) = conn.prepare("SELECT media_file_id FROM playlist_tracks WHERE playlist_id = ?1") {
                    if let Ok(trows) = ps.query_map([&pid], |tr| tr.get::<_, String>(0)) {
                        for tid in trows.flatten() {
                            set.insert(tid);
                        }
                    }
                }
                playlists.push(MusicPlaylist {
                    id: pid,
                    name: pname,
                    song_count: sc,
                    track_ids: set,
                });
            }
        }
    }

    let mut album_art_map: HashMap<String, String> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, COALESCE(embed_art_path, '') FROM album WHERE COALESCE(embed_art_path, '') != ''") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for (aid, art) in rows.flatten() {
                album_art_map.insert(aid, cfg.expand(&art));
            }
        }
    }

    let mut tracks = Vec::with_capacity(7500);
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, library_id, COALESCE(album_id, ''), COALESCE(title, ''), COALESCE(artist, ''), COALESCE(album, ''), path, COALESCE(duration, 0.0)
         FROM media_file
         WHERE COALESCE(missing, 0) = 0
         ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, track_number, title COLLATE NOCASE",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, f64>(7)?,
            ))
        }) {
            for (id, lib_id, album_id, title, artist, album, rel_path, dur) in rows.flatten() {
                let base = lib_paths.get(&lib_id).map(String::as_str).unwrap_or("");
                let raw_full = if rel_path.starts_with('/') {
                    rel_path
                } else if base.is_empty() {
                    rel_path
                } else {
                    format!("{}/{}", base.trim_end_matches('/'), rel_path.trim_start_matches('/'))
                };
                let full_path = cfg.expand(&raw_full);
                let cover_path = album_art_map
                    .get(&album_id)
                    .filter(|p| !p.ends_with(".mp3") && !p.ends_with(".flac") && !p.ends_with(".m4a"))
                    .cloned();
                let (rating, starred) = ratings.get(&id).copied().unwrap_or((0, false));
                let search_blob = format!("{} {} {}", title, artist, album).to_lowercase();
                tracks.push(MusicTrack {
                    id,
                    library_id: lib_id,
                    title,
                    artist,
                    album,
                    full_path,
                    cover_path,
                    duration_sec: dur,
                    rating,
                    starred,
                    search_blob,
                });
            }
        }
    }

    MusicCatalog {
        libraries,
        playlists,
        tracks,
        error: None,
    }
}

pub fn find_cover_in_track_dir(track_path: &str) -> Option<String> {
    let dir = Path::new(track_path).parent()?;
    for name in [
        "cover.jpg",
        "cover.png",
        "folder.jpg",
        "folder.png",
        "front.jpg",
        "Cover.jpg",
        "Folder.jpg",
    ] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate.display().to_string());
        }
    }
    None
}

pub fn load_media_meta(cfg: &AppConfig) -> MediaCatalog {
    let db_path = cfg.expand(&cfg.media_db_path);
    if !db_available(&db_path) {
        return MediaCatalog {
            collections: vec![],
            timeline: vec![],
            total_count: 0,
            error: Some(format!("Media database not found at {}", db_path)),
        };
    }
    let conn = match open_ro_sqlite(&db_path) {
        Ok(c) => c,
        Err(e) => {
            return MediaCatalog {
                collections: vec![],
                timeline: vec![],
                total_count: 0,
                error: Some(format!("Cannot open {}: {}", db_path, e)),
            }
        }
    };
    let total_count: usize = conn
        .query_row("SELECT count(*) FROM assets", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0) as usize;
    let mut collections = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT collection FROM assets WHERE COALESCE(collection, '') != '' ORDER BY collection COLLATE NOCASE",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for c in rows.flatten() {
                collections.push(c);
            }
        }
    }
    let timeline = query_media_timeline_with_conn(&conn);
    MediaCatalog {
        collections,
        timeline,
        total_count,
        error: None,
    }
}

fn query_media_timeline_with_conn(conn: &Connection) -> Vec<TimelineMonth> {
    let mut timeline = Vec::new();
    let sql = "
        SELECT
            CASE WHEN length(COALESCE(date, '')) >= 7 THEN substr(date, 1, 7) ELSE 'Undated' END AS ym,
            count(*) AS cnt
        FROM assets
        GROUP BY ym
        ORDER BY CASE WHEN ym = 'Undated' THEN 1 ELSE 0 END ASC, ym DESC
    ";
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for (ym, cnt) in rows.flatten() {
                let (year, month_short, month_label) = if let Some((y, m)) = ym.split_once('-') {
                    (
                        y.to_string(),
                        month_short_name(m).to_string(),
                        format!("{} {}", month_long_name(m), y),
                    )
                } else {
                    ("Undated".to_string(), "—".to_string(), "Undated".to_string())
                };
                timeline.push(TimelineMonth {
                    ym,
                    year,
                    month_short,
                    month_label,
                    count: cnt.max(0) as usize,
                });
            }
        }
    }
    timeline
}

pub fn query_media_timeline(
    cfg: &AppConfig,
    collection: Option<&str>,
    kind: Option<&str>,
) -> Vec<TimelineMonth> {
    let db_path = cfg.expand(&cfg.media_db_path);
    let Ok(conn) = open_ro_sqlite(&db_path) else {
        return vec![];
    };
    let mut clauses = Vec::new();
    let mut params_vec: Vec<String> = Vec::new();
    if let Some(col) = collection {
        if !col.is_empty() && col != "All" {
            clauses.push("collection = ?");
            params_vec.push(col.to_string());
        }
    }
    if let Some(k) = kind {
        if !k.is_empty() && k != "all" {
            clauses.push("kind = ?");
            params_vec.push(k.to_string());
        }
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let sql = format!(
        "SELECT
            CASE WHEN length(COALESCE(date, '')) >= 7 THEN substr(date, 1, 7) ELSE 'Undated' END AS ym,
            count(*) AS cnt
         FROM assets {}
         GROUP BY ym
         ORDER BY CASE WHEN ym = 'Undated' THEN 1 ELSE 0 END ASC, ym DESC",
        where_sql
    );
    let mut timeline = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        let refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        if let Ok(rows) = stmt.query_map(refs.as_slice(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (ym, cnt) in rows.flatten() {
                let (year, month_short, month_label) = if let Some((y, m)) = ym.split_once('-') {
                    (
                        y.to_string(),
                        month_short_name(m).to_string(),
                        format!("{} {}", month_long_name(m), y),
                    )
                } else {
                    ("Undated".to_string(), "—".to_string(), "Undated".to_string())
                };
                timeline.push(TimelineMonth {
                    ym,
                    year,
                    month_short,
                    month_label,
                    count: cnt.max(0) as usize,
                });
            }
        }
    }
    timeline
}

pub fn query_media_assets(
    cfg: &AppConfig,
    collection: Option<&str>,
    kind: Option<&str>,
    ym_filter: Option<&str>,
    search: &str,
    limit: usize,
) -> Vec<MediaAsset> {
    let db_path = cfg.expand(&cfg.media_db_path);
    let Ok(conn) = open_ro_sqlite(&db_path) else {
        return vec![];
    };
    let vault_root = cfg.expand(&cfg.vault_root);
    let thumbs_dir = cfg.expand(&cfg.media_thumbs_dir);

    let mut clauses = Vec::new();
    let mut params_vec: Vec<String> = Vec::new();
    if let Some(col) = collection {
        if !col.is_empty() && col != "All" {
            clauses.push("collection = ?");
            params_vec.push(col.to_string());
        }
    }
    if let Some(k) = kind {
        if !k.is_empty() && k != "all" {
            clauses.push("kind = ?");
            params_vec.push(k.to_string());
        }
    }
    if let Some(ym) = ym_filter {
        if !ym.is_empty() {
            if ym == "Undated" {
                clauses.push("length(COALESCE(date, '')) < 7");
            } else {
                clauses.push("date LIKE ?");
                params_vec.push(format!("{}%", ym));
            }
        }
    }
    let q = search.trim().to_lowercase();
    if !q.is_empty() {
        clauses.push("(lower(name) LIKE ? OR lower(path) LIKE ? OR lower(collection) LIKE ?)");
        let pat = format!("%{}%", q);
        params_vec.push(pat.clone());
        params_vec.push(pat.clone());
        params_vec.push(pat);
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let sql = format!(
        "SELECT id, path, COALESCE(name, ''), COALESCE(kind, ''), COALESCE(extension, ''), COALESCE(date, ''), COALESCE(collection, ''), COALESCE(size, 0)
         FROM assets {} ORDER BY CASE WHEN length(COALESCE(date, '')) >= 7 THEN 0 ELSE 1 END ASC, date DESC, name ASC LIMIT {}",
        where_sql, limit
    );
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        let refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        if let Ok(rows) = stmt.query_map(refs.as_slice(), |r| {
            let id: String = r.get(0)?;
            let path: String = r.get(1)?;
            let date: String = r.get(5)?;
            let ym = if date.len() >= 7 {
                date[..7].to_string()
            } else {
                "Undated".to_string()
            };
            Ok(MediaAsset {
                full_path: format!("{}/{}", vault_root.trim_end_matches('/'), path.trim_start_matches('/')),
                thumb_path: format!("{}/{}.jpg", thumbs_dir.trim_end_matches('/'), id),
                id,
                path,
                name: r.get(2)?,
                kind: r.get(3)?,
                ext: r.get(4)?,
                date,
                ym,
                collection: r.get(6)?,
                size: r.get::<_, i64>(7).unwrap_or(0).max(0) as u64,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
    }
    out
}

pub fn load_research_catalog(cfg: &AppConfig) -> ResearchCatalog {
    let db_path = cfg.expand(&cfg.research_db_path);
    if !db_available(&db_path) {
        return ResearchCatalog {
            docs: vec![],
            passage_count: 0,
            error: Some(format!("Research database not found at {}", db_path)),
        };
    }
    let conn = match open_ro_sqlite(&db_path) {
        Ok(c) => c,
        Err(e) => {
            return ResearchCatalog {
                docs: vec![],
                passage_count: 0,
                error: Some(format!("Cannot open {}: {}", db_path, e)),
            }
        }
    };
    let vault_root = cfg.expand(&cfg.vault_root);
    let passage_count: usize = conn
        .query_row("SELECT count(*) FROM passages", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0) as usize;
    let mut docs = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, COALESCE(scope, ''), COALESCE(title, ''), COALESCE(notebook, ''), COALESCE(kind, ''), COALESCE(path, '')
         FROM documents ORDER BY notebook COLLATE NOCASE, title COLLATE NOCASE",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            let rel: String = r.get(5)?;
            Ok(ResearchDoc {
                id: r.get(0)?,
                scope: r.get(1)?,
                title: r.get(2)?,
                notebook: r.get(3)?,
                kind: r.get(4)?,
                full_path: format!("{}/{}", vault_root.trim_end_matches('/'), rel.trim_start_matches('/')),
                path: rel,
            })
        }) {
            for d in rows.flatten() {
                docs.push(d);
            }
        }
    }
    ResearchCatalog {
        docs,
        passage_count,
        error: None,
    }
}

pub fn search_research_passages(cfg: &AppConfig, query: &str, limit: usize) -> Vec<ResearchPassage> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let db_path = cfg.expand(&cfg.research_db_path);
    let Ok(conn) = open_ro_sqlite(&db_path) else {
        return vec![];
    };
    let pat = format!("%{}%", q.to_lowercase());
    let sql = format!(
        "SELECT COALESCE(title, ''), COALESCE(locator, ''), COALESCE(body, '')
         FROM passages WHERE lower(title) LIKE ?1 OR lower(body) LIKE ?1 LIMIT {}",
        limit
    );
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        if let Ok(rows) = stmt.query_map([&pat], |r| {
            Ok(ResearchPassage {
                title: r.get(0)?,
                locator: r.get(1)?,
                body: r.get(2)?,
            })
        }) {
            for p in rows.flatten() {
                out.push(p);
            }
        }
    }
    out
}

pub fn list_vault_dir(cfg: &AppConfig, dir: &Path, filter: &str) -> Result<Vec<VaultEntry>, String> {
    let root = cfg.expand(&cfg.vault_root);
    let canonical_root = Path::new(&root)
        .canonicalize()
        .map_err(|e| format!("Vault unavailable at {}: {}", root, e))?;
    let canonical_dir = dir
        .canonicalize()
        .map_err(|e| format!("Cannot read {}: {}", dir.display(), e))?;
    if !canonical_dir.starts_with(&canonical_root) {
        return Err("Path outside Vault root".into());
    }
    let q = filter.trim().to_lowercase();
    let mut entries = Vec::new();
    let rd = fs::read_dir(&canonical_dir).map_err(|e| format!("read_dir failed: {}", e))?;
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if !q.is_empty() && !name.to_lowercase().contains(&q) {
            continue;
        }
        let meta = item.metadata();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        entries.push(VaultEntry {
            name,
            path: item.path(),
            is_dir,
            size,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub fn read_text_preview(path: &str, max_bytes: usize) -> String {
    match fs::read(path) {
        Ok(bytes) => {
            let slice = &bytes[..bytes.len().min(max_bytes)];
            let raw = String::from_utf8_lossy(slice).to_string();
            if path.ends_with(".html") || path.ends_with(".htm") {
                strip_html_tags(&raw)
            } else {
                raw
            }
        }
        Err(e) => format!("Unable to read file {}: {}", path, e),
    }
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn read_keepawake_status(cfg: &AppConfig) -> KeepAwakeStatus {
    let p = cfg.expand(&cfg.keepawake_status_path);
    if p.is_empty() {
        return KeepAwakeStatus::default();
    }
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<KeepAwakeStatus>(&s).ok())
        .unwrap_or_default()
}

pub fn set_keepawake_force(cfg: &AppConfig, enabled: bool) {
    let raw = cfg.expand(&cfg.keepawake_force_path);
    if raw.is_empty() {
        return;
    }
    let path = Path::new(&raw);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if enabled { "1\n" } else { "0\n" });
}

pub fn toggle_touchscreen(cfg: &AppConfig, enable: bool) -> Result<bool, String> {
    if cfg.touchscreen_device.trim().is_empty() {
        return Err("No touchscreen_device configured".to_string());
    }
    let arg = if enable { "enable" } else { "disable" };
    let mut cmd = Command::new("xinput");
    cmd.args([arg, &cfg.touchscreen_device]);
    if std::env::var_os("DISPLAY").is_none() {
        cmd.env("DISPLAY", ":0");
    }
    let status = cmd.status().map_err(|e| format!("xinput failed: {}", e))?;
    if status.success() {
        Ok(enable)
    } else {
        Err("xinput returned non-zero status".into())
    }
}

pub fn launch_app(cfg: &AppConfig, entry: &LauncherApp) -> Result<(), String> {
    if entry.cmd.is_empty() {
        return Err(format!("No command configured for {}", entry.name));
    }
    let first = cfg.expand(&entry.cmd[0]);
    let mut cmd = Command::new(&first);
    for arg in &entry.cmd[1..] {
        cmd.arg(cfg.expand(arg));
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() {
        cmd.env("DISPLAY", ":0");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch {}: {}", entry.name, e))
}

pub fn open_with_system(path: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";

    let mut cmd = Command::new(opener);
    cmd.arg(path);
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() {
        cmd.env("DISPLAY", ":0");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("{} failed: {}", opener, e))
}

pub fn read_system_health(cfg: &AppConfig) -> SystemHealth {
    let mut h = SystemHealth::default();

    #[cfg(target_os = "linux")]
    {
        if let Ok(mem) = fs::read_to_string("/proc/meminfo") {
            let mut total_kb = 0f64;
            let mut avail_kb = 0f64;
            for line in mem.lines() {
                if line.starts_with("MemTotal:") {
                    total_kb = line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                } else if line.starts_with("MemAvailable:") {
                    avail_kb = line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                }
            }
            h.mem_total_gb = total_kb / (1024.0 * 1024.0);
            h.mem_used_gb = (total_kb - avail_kb).max(0.0) / (1024.0 * 1024.0);
        }

        if let Ok(load) = fs::read_to_string("/proc/loadavg") {
            h.load_avg = load.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        }

        if !cfg.touchscreen_device.trim().is_empty() {
            let mut xcmd = Command::new("xinput");
            xcmd.args(["list-props", &cfg.touchscreen_device]);
            if std::env::var_os("DISPLAY").is_none() {
                xcmd.env("DISPLAY", ":0");
            }
            if let Ok(out) = xcmd.output() {
                let s = String::from_utf8_lossy(&out.stdout);
                for line in s.lines() {
                    if line.contains("Device Enabled") {
                        h.touchscreen_on = Some(line.trim().ends_with('1'));
                    }
                }
            }
        }

        for svc in &cfg.system_services {
            let state = Command::new("systemctl")
                .args(["--user", "is-active", svc.as_str()])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|_| "unknown".to_string());
            if !state.is_empty() {
                h.services.push((svc.clone(), state));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("sysctl").args(["-n", "hw.memsize"]).output() {
            let bytes: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0.0);
            h.mem_total_gb = bytes / 1_073_741_824.0;
        }
        if let Ok(out) = Command::new("vm_stat").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut active = 0f64;
            let mut wired = 0f64;
            for line in text.lines() {
                if line.starts_with("Pages active:") {
                    active = line.split_whitespace().last().unwrap_or("0").trim_end_matches('.').parse().unwrap_or(0.0);
                } else if line.starts_with("Pages wired down:") {
                    wired = line.split_whitespace().last().unwrap_or("0").trim_end_matches('.').parse().unwrap_or(0.0);
                }
            }
            h.mem_used_gb = (active + wired) * 16384.0 / 1_073_741_824.0;
        }
        if let Ok(out) = Command::new("sysctl").args(["-n", "vm.loadavg"]).output() {
            h.load_avg = String::from_utf8_lossy(&out.stdout)
                .trim()
                .trim_matches(|c| c == '{' || c == '}' || c == ' ')
                .to_string();
        }
    }

    #[cfg(target_os = "macos")]
    let df_args = ["-k", "/"];
    #[cfg(not(target_os = "macos"))]
    let df_args = ["-B1", "/"];

    if let Ok(out) = Command::new("df").args(df_args).output() {
        let s = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = s.lines().nth(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                #[cfg(target_os = "macos")]
                let scale = 1024.0;
                #[cfg(not(target_os = "macos"))]
                let scale = 1.0;
                let total: f64 = cols[1].parse::<f64>().unwrap_or(0.0) * scale;
                let avail: f64 = cols[3].parse::<f64>().unwrap_or(0.0) * scale;
                h.disk_total_gb = total / 1_073_741_824.0;
                h.disk_avail_gb = avail / 1_073_741_824.0;
            }
        }
    }

    h.keepawake = read_keepawake_status(cfg);
    h
}
}

#[cfg(not(target_arch = "wasm32"))]
pub use native_backend::*;

#[cfg(target_arch = "wasm32")]
mod wasm_backend {
    use super::*;

    pub fn cached_db_path(source_path: &str) -> PathBuf {
        PathBuf::from(source_path)
    }

    pub fn sync_remote_dbs_async(_cfg: &AppConfig, _done_flag: Arc<AtomicBool>) {}

    pub fn load_music_catalog(_cfg: &AppConfig) -> MusicCatalog {
        MusicCatalog {
            libraries: vec![],
            playlists: vec![],
            tracks: vec![],
            error: None,
        }
    }

    pub fn find_cover_in_track_dir(_track_path: &str) -> Option<String> {
        None
    }

    pub fn load_media_meta(_cfg: &AppConfig) -> MediaCatalog {
        MediaCatalog {
            collections: vec!["All".to_string(), "Studio".to_string(), "Field".to_string()],
            timeline: vec![],
            total_count: 0,
            error: None,
        }
    }

    pub fn query_media_timeline(
        _cfg: &AppConfig,
        _collection: Option<&str>,
        _kind: Option<&str>,
    ) -> Vec<TimelineMonth> {
        vec![
            TimelineMonth {
                ym: "2026-12".to_string(),
                year: "2026".to_string(),
                month_short: "Dec".to_string(),
                month_label: "December 2026".to_string(),
                count: 4,
            },
            TimelineMonth {
                ym: "2026-11".to_string(),
                year: "2026".to_string(),
                month_short: "Nov".to_string(),
                month_label: "November 2026".to_string(),
                count: 2,
            },
        ]
    }

    pub fn query_media_assets(
        _cfg: &AppConfig,
        collection: Option<&str>,
        kind: Option<&str>,
        ym_filter: Option<&str>,
        search: &str,
        _limit: usize,
    ) -> Vec<MediaAsset> {
        let samples = [
            ("studio_desk_01.jpg", "photo", "2026-12-14", "2026-12", "Studio", 2_450_000),
            ("modular_patch_v2.png", "photo", "2026-12-09", "2026-12", "Studio", 1_820_000),
            ("field_recording.mp4", "video", "2026-12-04", "2026-12", "Field", 18_400_000),
            ("harbor_dusk.jpg", "photo", "2026-12-01", "2026-12", "Field", 3_120_000),
            ("synth_bench.jpg", "photo", "2026-11-22", "2026-11", "Studio", 2_190_000),
            ("autumn_ridge.jpg", "photo", "2026-11-11", "2026-11", "Field", 2_870_000),
        ];
        let q = search.trim().to_lowercase();
        samples
            .iter()
            .enumerate()
            .filter(|(_, (name, k, _, ym, col, _))| {
                let col_ok = collection.map(|c| c == "All" || c.is_empty() || c == *col).unwrap_or(true);
                let kind_ok = kind.map(|kk| kk == "all" || kk.is_empty() || kk == *k).unwrap_or(true);
                let ym_ok = ym_filter.map(|y| y == *ym).unwrap_or(true);
                let q_ok = q.is_empty() || name.to_lowercase().contains(&q);
                col_ok && kind_ok && ym_ok && q_ok
            })
            .map(|(i, (name, k, date, ym, col, size))| MediaAsset {
                id: format!("demo-media-{}", i + 1),
                path: format!("Vault/{}/{}", col, name),
                name: (*name).to_string(),
                kind: (*k).to_string(),
                ext: name.rsplit('.').next().unwrap_or("jpg").to_string(),
                date: (*date).to_string(),
                ym: (*ym).to_string(),
                collection: (*col).to_string(),
                size: *size,
                full_path: String::new(),
                thumb_path: String::new(),
            })
            .collect()
    }

    pub fn load_research_catalog(_cfg: &AppConfig) -> ResearchCatalog {
        ResearchCatalog {
            docs: vec![],
            passage_count: 0,
            error: None,
        }
    }

    pub fn search_research_passages(_cfg: &AppConfig, query: &str, _limit: usize) -> Vec<ResearchPassage> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let notes = [
            (
                "Home Media Server Topology",
                "Architecture · Section 1",
                "Mount your Samba Vault share on desktop clients and keep SQLite indexes cached locally under ~/.cache/nexus-desktop/db for instant search and scrolling.",
            ),
            (
                "Offline Kiwix & Ollama Guide",
                "Operations · Section 2",
                "Run kiwix-serve on 127.0.0.1:8787 and Ollama on 127.0.0.1:11434, then forward both ports over encrypted SSH tunnels from laptops and tablets.",
            ),
        ];
        notes
            .iter()
            .filter(|(t, _, b)| t.to_lowercase().contains(&q) || b.to_lowercase().contains(&q))
            .map(|(t, loc, b)| ResearchPassage {
                title: (*t).to_string(),
                locator: (*loc).to_string(),
                body: (*b).to_string(),
            })
            .collect()
    }

    pub fn list_vault_dir(_cfg: &AppConfig, _dir: &Path, _filter: &str) -> Result<Vec<VaultEntry>, String> {
        Ok(vec![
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
        ])
    }

    pub fn read_text_preview(_path: &str, _max_bytes: usize) -> String {
        "# Nexus Vault Preview\n\nThis browser demo shows sample files and metadata.\n\nWhen you build or run the native Linux / macOS binary, your real Markdown, JSON, YAML, HTML, audio, and photo archives open directly from local disk or mounted SMB shares.".to_string()
    }

    pub fn read_keepawake_status(_cfg: &AppConfig) -> KeepAwakeStatus {
        KeepAwakeStatus::default()
    }

    pub fn set_keepawake_force(_cfg: &AppConfig, _enabled: bool) {}

    pub fn toggle_touchscreen(_cfg: &AppConfig, enable: bool) -> Result<bool, String> {
        Ok(enable)
    }

    pub fn launch_app(_cfg: &AppConfig, _entry: &LauncherApp) -> Result<(), String> {
        Ok(())
    }

    pub fn open_with_system(_path: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn read_system_health(_cfg: &AppConfig) -> SystemHealth {
        SystemHealth {
            mem_used_gb: 3.2,
            mem_total_gb: 16.0,
            disk_avail_gb: 420.5,
            disk_total_gb: 1000.0,
            load_avg: "0.42 0.38 0.31".to_string(),
            touchscreen_on: None,
            services: vec![
                ("ollama".to_string(), "active".to_string()),
                ("kiwix-serve".to_string(), "active".to_string()),
                ("smbd".to_string(), "active".to_string()),
            ],
            keepawake: KeepAwakeStatus::default(),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_backend::*;

pub fn format_duration(sec: f64) -> String {
    let total = sec.max(0.0) as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{:02}:{:02}", m, s)
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.2} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}
