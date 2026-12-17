#[cfg(not(target_arch = "wasm32"))]
use std::process::{Child, Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};

#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use std::io::{Read, Write};
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use std::time::Duration;

#[cfg(target_arch = "wasm32")]
use crate::compat::Instant;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[derive(Debug, Clone)]
pub struct AudioSnapshot {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_path: Option<String>,
    pub duration_sec: f64,
    pub elapsed_sec: f64,
    pub playing: bool,
    pub paused: bool,
    pub finished_naturally: bool,
    pub error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
struct SharedState {
    stop_flag: AtomicBool,
    paused: AtomicBool,
    volume_bits: AtomicU32,
    samples_written: AtomicU64,
    seek_offset_sec: f64,
    finished_naturally: AtomicBool,
    error: Mutex<Option<String>>,
    pid1: AtomicU32,
    pid2: AtomicU32,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct AudioPlayer {
    current_id: String,
    current_path: String,
    title: String,
    artist: String,
    album: String,
    cover_path: Option<String>,
    duration_sec: f64,
    volume: f32,
    shared: Option<Arc<SharedState>>,
    worker: Option<JoinHandle<()>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl AudioPlayer {
    pub fn new() -> Self {
        Self {
            current_id: String::new(),
            current_path: String::new(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            cover_path: None,
            duration_sec: 0.0,
            volume: 0.85,
            shared: None,
            worker: None,
        }
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.5);
        if let Some(s) = &self.shared {
            s.volume_bits.store(self.volume.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn play(
        &mut self,
        track_id: String,
        path: String,
        title: String,
        artist: String,
        album: String,
        cover_path: Option<String>,
        duration_sec: f64,
        start_sec: f64,
    ) {
        self.stop();
        self.current_id = track_id;
        self.current_path = path.clone();
        self.title = title;
        self.artist = artist;
        self.album = album;
        self.cover_path = cover_path;
        self.duration_sec = duration_sec;

        let shared = Arc::new(SharedState {
            stop_flag: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            volume_bits: AtomicU32::new(self.volume.to_bits()),
            samples_written: AtomicU64::new(0),
            seek_offset_sec: start_sec.max(0.0),
            finished_naturally: AtomicBool::new(false),
            error: Mutex::new(None),
            pid1: AtomicU32::new(0),
            pid2: AtomicU32::new(0),
        });
        let s_clone = Arc::clone(&shared);
        let handle = thread::spawn(move || {
            stream_audio(path, start_sec.max(0.0), s_clone);
        });
        self.shared = Some(shared);
        self.worker = Some(handle);
    }

    pub fn toggle_pause(&mut self) {
        if let Some(s) = &self.shared {
            let next = !s.paused.load(Ordering::Relaxed);
            s.paused.store(next, Ordering::Relaxed);
            #[cfg(target_os = "macos")]
            {
                let pid = s.pid1.load(Ordering::Relaxed);
                if pid > 0 {
                    let sig = if next { "-STOP" } else { "-CONT" };
                    let _ = Command::new("kill")
                        .args([sig, &pid.to_string()])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }
        }
    }

    pub fn set_paused(&mut self, pause: bool) {
        if let Some(s) = &self.shared {
            if s.paused.load(Ordering::Relaxed) != pause {
                self.toggle_pause();
            }
        }
    }

    pub fn seek(&mut self, target_sec: f64) {
        if self.current_path.is_empty() {
            return;
        }
        let id = self.current_id.clone();
        let path = self.current_path.clone();
        let title = self.title.clone();
        let artist = self.artist.clone();
        let album = self.album.clone();
        let cover = self.cover_path.clone();
        let dur = self.duration_sec;
        self.play(id, path, title, artist, album, cover, dur, target_sec);
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.shared.take() {
            s.stop_flag.store(true, Ordering::Relaxed);
            let p1 = s.pid1.load(Ordering::Relaxed);
            let p2 = s.pid2.load(Ordering::Relaxed);
            if p1 > 0 {
                let _ = Command::new("kill")
                    .args(["-CONT", &p1.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                kill_pid(p1);
            }
            kill_pid(p2);
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        match &self.shared {
            Some(s) => {
                let frames = s.samples_written.load(Ordering::Relaxed);
                let elapsed = (s.seek_offset_sec + (frames as f64 / 44100.0)).min(
                    if self.duration_sec > 0.0 {
                        self.duration_sec
                    } else {
                        f64::MAX
                    },
                );
                let finished = s.finished_naturally.load(Ordering::Relaxed);
                let paused = s.paused.load(Ordering::Relaxed);
                let err = s.error.lock().ok().and_then(|g| g.clone());
                AudioSnapshot {
                    track_id: self.current_id.clone(),
                    title: self.title.clone(),
                    artist: self.artist.clone(),
                    album: self.album.clone(),
                    cover_path: self.cover_path.clone(),
                    duration_sec: self.duration_sec,
                    elapsed_sec: elapsed,
                    playing: !finished && err.is_none(),
                    paused,
                    finished_naturally: finished,
                    error: err,
                }
            }
            None => AudioSnapshot {
                track_id: String::new(),
                title: String::new(),
                artist: String::new(),
                album: String::new(),
                cover_path: None,
                duration_sec: 0.0,
                elapsed_sec: 0.0,
                playing: false,
                paused: false,
                finished_naturally: false,
                error: None,
            },
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn kill_pid(pid: u32) {
    if pid > 0 {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn cleanup_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn stream_audio(path: String, _start_sec: f64, shared: Arc<SharedState>) {
    let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5);
    let mut child = match Command::new("/usr/bin/afplay")
        .args(["-v", &format!("{:.2}", vol), &path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut g) = shared.error.lock() {
                *g = Some(format!("afplay failed: {}", e));
            }
            return;
        }
    };
    shared.pid1.store(child.id(), Ordering::Relaxed);
    let mut last_tick = Instant::now();
    loop {
        if shared.stop_flag.load(Ordering::Relaxed) {
            cleanup_child(&mut child);
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                if !shared.stop_flag.load(Ordering::Relaxed) {
                    shared.finished_naturally.store(true, Ordering::Relaxed);
                }
                break;
            }
            Ok(None) => {
                let dt = last_tick.elapsed().as_secs_f64();
                last_tick = Instant::now();
                if !shared.paused.load(Ordering::Relaxed) {
                    let frames = (dt * 44100.0) as u64;
                    shared.samples_written.fetch_add(frames, Ordering::Relaxed);
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(_) => break,
        }
    }
    shared.pid1.store(0, Ordering::Relaxed);
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn stream_audio(path: String, start_sec: f64, shared: Arc<SharedState>) {
    let mut ff_cmd = Command::new("ffmpeg");
    ff_cmd.args(["-v", "error", "-nostdin"]);
    if start_sec > 0.25 {
        ff_cmd.args(["-ss", &format!("{:.2}", start_sec)]);
    }
    ff_cmd
        .args(["-i", &path, "-f", "s16le", "-ac", "2", "-ar", "44100", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut ff = match ff_cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut g) = shared.error.lock() {
                *g = Some(format!("ffmpeg failed: {}", e));
            }
            return;
        }
    };
    shared.pid1.store(ff.id(), Ordering::Relaxed);

    let mut pw = match Command::new("pw-cat")
        .args([
            "--playback",
            "--raw",
            "--rate",
            "44100",
            "--channels",
            "2",
            "--format",
            "s16",
            "--media-name",
            "Nexus Desktop",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            cleanup_child(&mut ff);
            if let Ok(mut g) = shared.error.lock() {
                *g = Some(format!("pw-cat failed: {}", e));
            }
            return;
        }
    };
    shared.pid2.store(pw.id(), Ordering::Relaxed);

    let mut ff_out = match ff.stdout.take() {
        Some(o) => o,
        None => {
            cleanup_child(&mut ff);
            cleanup_child(&mut pw);
            return;
        }
    };
    let mut pw_in = match pw.stdin.take() {
        Some(i) => i,
        None => {
            cleanup_child(&mut ff);
            cleanup_child(&mut pw);
            return;
        }
    };

    let mut buf = vec![0u8; 8192];
    let mut natural_eof = false;

    loop {
        if shared.stop_flag.load(Ordering::Relaxed) {
            break;
        }
        while shared.paused.load(Ordering::Relaxed) {
            if shared.stop_flag.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        if shared.stop_flag.load(Ordering::Relaxed) {
            break;
        }

        match ff_out.read(&mut buf) {
            Ok(0) => {
                natural_eof = true;
                break;
            }
            Ok(n) => {
                let even = n - (n % 4);
                if even == 0 {
                    continue;
                }
                let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
                if (vol - 1.0).abs() > 0.01 {
                    for chunk in buf[..even].chunks_exact_mut(2) {
                        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32;
                        let scaled = (s * vol).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                        let bytes = scaled.to_le_bytes();
                        chunk[0] = bytes[0];
                        chunk[1] = bytes[1];
                    }
                }
                if pw_in.write_all(&buf[..even]).is_err() {
                    break;
                }
                shared
                    .samples_written
                    .fetch_add((even / 4) as u64, Ordering::Relaxed);
            }
            Err(_) => break,
        }
    }

    drop(pw_in);
    drop(ff_out);

    if natural_eof && !shared.stop_flag.load(Ordering::Relaxed) {
        let _ = ff.wait();
        let _ = pw.wait();
        shared.finished_naturally.store(true, Ordering::Relaxed);
    } else {
        cleanup_child(&mut ff);
        cleanup_child(&mut pw);
    }
    shared.pid1.store(0, Ordering::Relaxed);
    shared.pid2.store(0, Ordering::Relaxed);
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = nexusDemoAudio, js_name = play)]
    fn demo_audio_play(track_idx: u32, volume: f32);

    #[wasm_bindgen(js_namespace = nexusDemoAudio, js_name = setPaused)]
    fn demo_audio_set_paused(paused: bool);

    #[wasm_bindgen(js_namespace = nexusDemoAudio, js_name = setVolume)]
    fn demo_audio_set_volume(volume: f32);

    #[wasm_bindgen(js_namespace = nexusDemoAudio, js_name = stop)]
    fn demo_audio_stop();
}

#[cfg(target_arch = "wasm32")]
pub struct AudioPlayer {
    current_id: String,
    title: String,
    artist: String,
    album: String,
    cover_path: Option<String>,
    duration_sec: f64,
    volume: f32,
    playing: bool,
    paused: bool,
    base_elapsed: f64,
    started_at: Option<Instant>,
}

#[cfg(target_arch = "wasm32")]
impl AudioPlayer {
    pub fn new() -> Self {
        Self {
            current_id: String::new(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            cover_path: None,
            duration_sec: 0.0,
            volume: 0.85,
            playing: false,
            paused: false,
            base_elapsed: 0.0,
            started_at: None,
        }
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.5);
        demo_audio_set_volume(self.volume);
    }

    pub fn play(
        &mut self,
        track_id: String,
        _path: String,
        title: String,
        artist: String,
        album: String,
        cover_path: Option<String>,
        duration_sec: f64,
        start_sec: f64,
    ) {
        let track_idx = track_id
            .strip_prefix("demo-track-")
            .and_then(|s| s.parse::<u32>().ok())
            .map(|n| n.saturating_sub(1))
            .unwrap_or(0);
        self.current_id = track_id;
        self.title = title;
        self.artist = artist;
        self.album = album;
        self.cover_path = cover_path;
        self.duration_sec = duration_sec;
        self.playing = true;
        self.paused = false;
        self.base_elapsed = start_sec.max(0.0);
        self.started_at = Some(Instant::now());
        demo_audio_play(track_idx, self.volume);
    }

    fn current_elapsed(&self) -> f64 {
        if !self.playing {
            return 0.0;
        }
        let live = if !self.paused {
            self.started_at
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
        } else {
            0.0
        };
        (self.base_elapsed + live).min(self.duration_sec.max(1.0))
    }

    pub fn set_paused(&mut self, paused: bool) {
        if !self.playing || self.paused == paused {
            return;
        }
        if paused {
            self.base_elapsed = self.current_elapsed();
            self.paused = true;
            self.started_at = None;
        } else {
            self.paused = false;
            self.started_at = Some(Instant::now());
        }
        demo_audio_set_paused(paused);
    }

    pub fn toggle_pause(&mut self) {
        self.set_paused(!self.paused);
    }

    pub fn seek(&mut self, sec: f64) {
        if !self.playing {
            return;
        }
        self.base_elapsed = sec.clamp(0.0, self.duration_sec.max(1.0));
        self.started_at = if self.paused {
            None
        } else {
            Some(Instant::now())
        };
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
        self.base_elapsed = 0.0;
        self.started_at = None;
        self.current_id.clear();
        self.title.clear();
        self.artist.clear();
        self.album.clear();
        self.cover_path = None;
        self.duration_sec = 0.0;
        demo_audio_stop();
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        let elapsed_sec = self.current_elapsed();
        let finished_naturally =
            self.playing && !self.paused && self.duration_sec > 0.0 && elapsed_sec >= self.duration_sec;
        AudioSnapshot {
            track_id: self.current_id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            cover_path: self.cover_path.clone(),
            duration_sec: self.duration_sec,
            elapsed_sec,
            playing: self.playing,
            paused: self.paused,
            finished_naturally,
            error: None,
        }
    }
}
