use crate::eq::EqConfig;
#[cfg(not(target_arch = "wasm32"))]
use crate::eq::{StereoEqProcessor, EQ_BANDS};
#[cfg(not(target_arch = "wasm32"))]
use std::fs::{self, OpenOptions};
#[cfg(target_os = "macos")]
use std::fs::File;
#[cfg(target_os = "macos")]
use std::io::BufReader;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Child, ChildStderr, Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
use std::time::Instant;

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
struct ProcControl {
    stopped: bool,
    pid1: u32,
    pid2: u32,
}

#[cfg(not(target_arch = "wasm32"))]
struct SharedState {
    stop_flag: AtomicBool,
    paused: AtomicBool,
    volume_bits: AtomicU32,
    sample_rate_hz: AtomicU32,
    samples_written: AtomicU64,
    seek_offset_sec: f64,
    finished_naturally: AtomicBool,
    exited: AtomicBool,
    error: Mutex<Option<String>>,
    proc_ctrl: Mutex<ProcControl>,
    eq_enabled: AtomicBool,
    eq_preamp_bits: AtomicU32,
    eq_bands_bits: [AtomicU32; EQ_BANDS],
    eq_version: AtomicU64,
}

#[cfg(not(target_arch = "wasm32"))]
struct ExitGuard(Arc<SharedState>);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for ExitGuard {
    fn drop(&mut self) {
        self.0.exited.store(true, Ordering::Relaxed);
        if let Ok(mut ctrl) = self.0.proc_ctrl.lock() {
            ctrl.pid1 = 0;
            ctrl.pid2 = 0;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn audio_log_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("nexus")
        .join("audio.log")
}

#[cfg(not(target_arch = "wasm32"))]
fn log_audio(msg: &str) {
    let path = audio_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 64 * 1024 {
            let _ = fs::write(&path, b"");
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {}", ts, msg);
    }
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
    eq: EqConfig,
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
            eq: EqConfig::default(),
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

    pub fn set_eq(&mut self, eq: &EqConfig) {
        self.eq = eq.clone();
        if let Some(s) = &self.shared {
            s.eq_enabled.store(eq.enabled, Ordering::Relaxed);
            s.eq_preamp_bits
                .store(eq.preamp_db.to_bits(), Ordering::Relaxed);
            for i in 0..EQ_BANDS {
                s.eq_bands_bits[i].store(eq.bands[i].to_bits(), Ordering::Relaxed);
            }
            s.eq_version.fetch_add(1, Ordering::Release);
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
            sample_rate_hz: AtomicU32::new(44100),
            samples_written: AtomicU64::new(0),
            seek_offset_sec: start_sec.max(0.0),
            finished_naturally: AtomicBool::new(false),
            exited: AtomicBool::new(false),
            error: Mutex::new(None),
            proc_ctrl: Mutex::new(ProcControl {
                stopped: false,
                pid1: 0,
                pid2: 0,
            }),
            eq_enabled: AtomicBool::new(self.eq.enabled),
            eq_preamp_bits: AtomicU32::new(self.eq.preamp_db.to_bits()),
            eq_bands_bits: std::array::from_fn(|i| AtomicU32::new(self.eq.bands[i].to_bits())),
            eq_version: AtomicU64::new(1),
        });
        log_audio(&format!("play start_sec={:.2} path={}", start_sec.max(0.0), path));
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
                let pid = s.proc_ctrl.lock().map(|c| c.pid1).unwrap_or(0);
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
            let (p1, p2) = match s.proc_ctrl.lock() {
                Ok(mut ctrl) => {
                    ctrl.stopped = true;
                    let pids = (ctrl.pid1, ctrl.pid2);
                    ctrl.pid1 = 0;
                    ctrl.pid2 = 0;
                    pids
                }
                Err(_) => (0, 0),
            };
            if p1 > 0 || p2 > 0 {
                log_audio(&format!("stop pid1={} pid2={}", p1, p2));
            }
            #[cfg(target_os = "macos")]
            if p1 > 0 {
                let _ = Command::new("kill")
                    .args(["-CONT", &p1.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            kill_pid(p1);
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
                let sr = s.sample_rate_hz.load(Ordering::Relaxed).max(8000) as f64;
                let elapsed = (s.seek_offset_sec + (frames as f64 / sr)).min(
                    if self.duration_sec > 0.0 {
                        self.duration_sec
                    } else {
                        f64::MAX
                    },
                );
                let finished = s.finished_naturally.load(Ordering::Relaxed);
                let exited = s.exited.load(Ordering::Relaxed);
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
                    playing: !finished && !exited && err.is_none(),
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
            .args(["-KILL", &pid.to_string()])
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

#[cfg(not(target_arch = "wasm32"))]
fn read_stderr_snippet(stderr: Option<ChildStderr>) -> String {
    let Some(mut err) = stderr else {
        return String::new();
    };
    let mut raw = String::new();
    let _ = err.read_to_string(&mut raw);
    let compact: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if compact.len() > 180 {
        format!("{}...", &compact[..177])
    } else {
        compact
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_shared_error(shared: &SharedState, msg: String) {
    log_audio(&format!("error {}", msg));
    if let Ok(mut g) = shared.error.lock() {
        if g.is_none() {
            *g = Some(msg);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn register_child_pid(shared: &SharedState, slot: u8, child: &mut Child) -> bool {
    let pid = child.id();
    let stopped = match shared.proc_ctrl.lock() {
        Ok(mut ctrl) => {
            if ctrl.stopped {
                true
            } else {
                if slot == 1 {
                    ctrl.pid1 = pid;
                } else {
                    ctrl.pid2 = pid;
                }
                false
            }
        }
        Err(_) => shared.stop_flag.load(Ordering::Relaxed),
    };
    if stopped {
        cleanup_child(child);
        return false;
    }
    true
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn clear_child_pids(shared: &SharedState) {
    if let Ok(mut ctrl) = shared.proc_ctrl.lock() {
        ctrl.pid1 = 0;
        ctrl.pid2 = 0;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_dsp_from_shared(shared: &SharedState, dsp: &mut StereoEqProcessor, last_ver: &mut u64) {
    let ver = shared.eq_version.load(Ordering::Acquire);
    if ver == *last_ver {
        return;
    }
    let enabled = shared.eq_enabled.load(Ordering::Relaxed);
    let preamp = f32::from_bits(shared.eq_preamp_bits.load(Ordering::Relaxed));
    let mut bands = [0.0_f32; EQ_BANDS];
    for i in 0..EQ_BANDS {
        bands[i] = f32::from_bits(shared.eq_bands_bits[i].load(Ordering::Relaxed));
    }
    dsp.update(enabled, preamp, &bands);
    *last_ver = ver;
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
struct EqRodioSource<S> {
    inner: S,
    channels: u16,
    sample_rate: u32,
    dsp: StereoEqProcessor,
    shared: Arc<SharedState>,
    last_ver: u64,
    frame_buf: [f32; 8],
    frame_len: usize,
    frame_pos: usize,
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
impl<S> EqRodioSource<S>
where
    S: rodio::Source<Item = f32>,
{
    fn new(inner: S, shared: Arc<SharedState>) -> Self {
        let channels = inner.channels().max(1);
        let sample_rate = inner.sample_rate().max(8000);
        shared.sample_rate_hz.store(sample_rate, Ordering::Relaxed);
        let mut dsp = StereoEqProcessor::new(sample_rate as f32);
        let mut last_ver = u64::MAX;
        sync_dsp_from_shared(&shared, &mut dsp, &mut last_ver);
        Self {
            inner,
            channels,
            sample_rate,
            dsp,
            shared,
            last_ver,
            frame_buf: [0.0; 8],
            frame_len: 0,
            frame_pos: 0,
        }
    }
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
impl<S> Iterator for EqRodioSource<S>
where
    S: rodio::Source<Item = f32>,
{
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.shared.stop_flag.load(Ordering::Relaxed) {
            return None;
        }
        if self.frame_pos < self.frame_len {
            let s = self.frame_buf[self.frame_pos];
            self.frame_pos += 1;
            return Some(s);
        }

        let ch = (self.channels as usize).min(self.frame_buf.len()).max(1);
        for i in 0..ch {
            self.frame_buf[i] = self.inner.next()?;
        }
        sync_dsp_from_shared(&self.shared, &mut self.dsp, &mut self.last_ver);
        let vol = f32::from_bits(self.shared.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5);

        if ch == 1 {
            let (l, _) = self.dsp.process_frame(self.frame_buf[0], self.frame_buf[0]);
            self.frame_buf[0] = (l * vol).clamp(-1.0, 1.0);
        } else {
            let (l, r) = self.dsp.process_frame(self.frame_buf[0], self.frame_buf[1]);
            self.frame_buf[0] = (l * vol).clamp(-1.0, 1.0);
            self.frame_buf[1] = (r * vol).clamp(-1.0, 1.0);
            for i in 2..ch {
                self.frame_buf[i] = (self.frame_buf[i] * vol).clamp(-1.0, 1.0);
            }
        }
        self.shared.samples_written.fetch_add(1, Ordering::Relaxed);
        self.frame_len = ch;
        self.frame_pos = 1;
        Some(self.frame_buf[0])
    }
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
impl<S> rodio::Source for EqRodioSource<S>
where
    S: rodio::Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn stream_audio(path: String, start_sec: f64, shared: Arc<SharedState>) {
    use rodio::Source;

    if let Ok((_stream, handle)) = rodio::OutputStream::try_default() {
        if let Ok(sink) = rodio::Sink::try_new(&handle) {
            if let Ok(file) = File::open(&path) {
                if let Ok(mut decoder) = rodio::Decoder::new(BufReader::new(file)) {
                    if start_sec > 0.25 {
                        let _ = decoder.try_seek(Duration::from_secs_f64(start_sec));
                    }
                    let eq_src = EqRodioSource::new(decoder.convert_samples::<f32>(), Arc::clone(&shared));
                    sink.append(eq_src);
                    sink.play();

                    let _exit_guard = ExitGuard(Arc::clone(&shared));
                    let mut was_paused = false;
                    loop {
                        if shared.stop_flag.load(Ordering::Relaxed) {
                            sink.stop();
                            return;
                        }
                        let want_paused = shared.paused.load(Ordering::Relaxed);
                        if want_paused != was_paused {
                            if want_paused {
                                sink.pause();
                            } else {
                                sink.play();
                            }
                            was_paused = want_paused;
                        }
                        if sink.empty() {
                            if !shared.stop_flag.load(Ordering::Relaxed) {
                                log_audio("eof rodio");
                                shared.finished_naturally.store(true, Ordering::Relaxed);
                            }
                            return;
                        }
                        thread::sleep(Duration::from_millis(60));
                    }
                }
            }
        }
    }

    stream_audio_afplay(path, shared);
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn stream_audio_afplay(path: String, shared: Arc<SharedState>) {
    let _exit_guard = ExitGuard(Arc::clone(&shared));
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
            set_shared_error(&shared, format!("afplay failed: {}", e));
            return;
        }
    };
    if !register_child_pid(&shared, 1, &mut child) {
        return;
    }
    log_audio(&format!("spawned afplay pid={}", child.id()));
    let mut last_tick = Instant::now();
    loop {
        if shared.stop_flag.load(Ordering::Relaxed) {
            cleanup_child(&mut child);
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !shared.stop_flag.load(Ordering::Relaxed) {
                    if status.success() {
                        log_audio("eof afplay");
                        shared.finished_naturally.store(true, Ordering::Relaxed);
                    } else {
                        let detail = read_stderr_snippet(child.stderr.take());
                        let msg = if detail.is_empty() {
                            format!("afplay exited ({})", status)
                        } else {
                            format!("afplay exited ({}): {}", status, detail)
                        };
                        set_shared_error(&shared, msg);
                    }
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
            Err(e) => {
                set_shared_error(&shared, format!("afplay wait failed: {}", e));
                break;
            }
        }
    }
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
pub fn self_test_backend() -> Result<String, String> {
    if Path::new("/usr/bin/afplay").is_file() {
        Ok("rodio+afplay".to_string())
    } else {
        Ok("rodio".to_string())
    }
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn resolve_bin(name: &str, fallbacks: &[&str]) -> String {
    for candidate in fallbacks {
        if Path::new(candidate).is_file() {
            return (*candidate).to_string();
        }
    }
    name.to_string()
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
const LINUX_SINKS: [(&str, &[&str], &[&str]); 3] = [
    (
        "pw-cat",
        &["/usr/bin/pw-cat", "/bin/pw-cat"],
        &[
            "--playback",
            "--rate",
            "44100",
            "--channels",
            "2",
            "--format",
            "s16",
            "-P",
            "{ application.name = \"Nexus Desktop\", media.name = \"Nexus Desktop\" }",
            "-",
        ],
    ),
    (
        "paplay",
        &["/usr/bin/paplay", "/bin/paplay"],
        &[
            "--raw",
            "--rate=44100",
            "--channels=2",
            "--format=s16le",
            "--client-name=Nexus Desktop",
            "--stream-name=Music",
        ],
    ),
    (
        "aplay",
        &["/usr/bin/aplay", "/bin/aplay"],
        &["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", "44100", "-"],
    ),
];

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn spawn_linux_sink_by_index(start_idx: usize) -> Result<(usize, &'static str, Child), String> {
    let mut errs = Vec::new();
    for (idx, (name, paths, args)) in LINUX_SINKS.iter().enumerate().skip(start_idx) {
        let bin = resolve_bin(name, paths);
        match Command::new(&bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => return Ok((idx, *name, child)),
            Err(e) => errs.push(format!("{}: {}", name, e)),
        }
    }
    Err(format!("No audio sink available ({})", errs.join("; ")))
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
fn stream_audio(path: String, start_sec: f64, shared: Arc<SharedState>) {
    let _exit_guard = ExitGuard(Arc::clone(&shared));
    let ffmpeg_bin = resolve_bin("ffmpeg", &["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"]);

    let mut next_sink_idx = 0usize;
    while next_sink_idx < LINUX_SINKS.len() {
        if shared.stop_flag.load(Ordering::Relaxed)
            || shared.proc_ctrl.lock().map(|c| c.stopped).unwrap_or(false)
        {
            return;
        }

        let mut ff_cmd = Command::new(&ffmpeg_bin);
        ff_cmd.args([
            "-v",
            "error",
            "-nostdin",
            "-probesize",
            "32768",
            "-analyzeduration",
            "100000",
        ]);
        if start_sec > 0.25 {
            ff_cmd.args(["-ss", &format!("{:.2}", start_sec)]);
        }
        ff_cmd
            .args([
                "-i",
                &path,
                "-vn",
                "-f",
                "s16le",
                "-ac",
                "2",
                "-ar",
                "44100",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut ff = match ff_cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                set_shared_error(&shared, format!("ffmpeg failed: {}", e));
                return;
            }
        };
        if !register_child_pid(&shared, 1, &mut ff) {
            return;
        }

        let (sink_idx, sink_name, mut pw) = match spawn_linux_sink_by_index(next_sink_idx) {
            Ok(s) => s,
            Err(e) => {
                cleanup_child(&mut ff);
                set_shared_error(&shared, e);
                return;
            }
        };
        if !register_child_pid(&shared, 2, &mut pw) {
            cleanup_child(&mut ff);
            return;
        }
        log_audio(&format!(
            "spawned ffmpeg pid={} sink={} pid={}",
            ff.id(),
            sink_name,
            pw.id()
        ));

        let mut ff_out = match ff.stdout.take() {
            Some(o) => o,
            None => {
                cleanup_child(&mut ff);
                cleanup_child(&mut pw);
                set_shared_error(&shared, "ffmpeg stdout unavailable".to_string());
                return;
            }
        };
        let mut pw_in = match pw.stdin.take() {
            Some(i) => i,
            None => {
                cleanup_child(&mut ff);
                cleanup_child(&mut pw);
                set_shared_error(&shared, format!("{} stdin unavailable", sink_name));
                return;
            }
        };

        let mut buf = vec![0u8; 8192];
        let mut dsp = StereoEqProcessor::new(44100.0);
        let mut eq_ver = u64::MAX;
        let mut carry = [0u8; 4];
        let mut carry_len = 0usize;
        let mut natural_eof = false;
        let mut wrote_any = false;
        let mut write_err: Option<std::io::Error> = None;
        let mut read_err: Option<std::io::Error> = None;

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

            if carry_len > 0 {
                buf[..carry_len].copy_from_slice(&carry[..carry_len]);
            }
            match ff_out.read(&mut buf[carry_len..]) {
                Ok(0) => {
                    natural_eof = true;
                    break;
                }
                Ok(n) => {
                    let total = carry_len + n;
                    let rem = total % 4;
                    let even = total - rem;
                    carry_len = rem;
                    if rem > 0 {
                        carry[..rem].copy_from_slice(&buf[even..total]);
                    }
                    if even == 0 {
                        continue;
                    }
                    sync_dsp_from_shared(&shared, &mut dsp, &mut eq_ver);
                    let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5);
                    dsp.process_i16_interleaved(&mut buf[..even], vol);
                    if let Err(e) = pw_in.write_all(&buf[..even]) {
                        write_err = Some(e);
                        break;
                    }
                    if !wrote_any {
                        wrote_any = true;
                        log_audio(&format!("first_pcm sink={} bytes={}", sink_name, even));
                    }
                    shared
                        .samples_written
                        .fetch_add((even / 4) as u64, Ordering::Relaxed);
                }
                Err(e) => {
                    read_err = Some(e);
                    break;
                }
            }
        }

        drop(pw_in);
        drop(ff_out);

        if shared.stop_flag.load(Ordering::Relaxed) {
            cleanup_child(&mut ff);
            cleanup_child(&mut pw);
            clear_child_pids(&shared);
            return;
        }

        if natural_eof {
            let ff_status = ff.wait();
            let pw_status = pw.wait();
            clear_child_pids(&shared);
            let ff_failed = match &ff_status {
                Ok(st) => !st.success(),
                Err(_) => true,
            };
            let pw_failed = match &pw_status {
                Ok(st) => !st.success(),
                Err(_) => true,
            };
            if ff_failed {
                let detail = read_stderr_snippet(ff.stderr.take());
                let msg = if detail.is_empty() {
                    format!("ffmpeg decode failed ({:?})", ff_status)
                } else {
                    format!("ffmpeg decode failed: {}", detail)
                };
                set_shared_error(&shared, msg);
                return;
            } else if pw_failed {
                let detail = read_stderr_snippet(pw.stderr.take());
                if !wrote_any && sink_idx + 1 < LINUX_SINKS.len() {
                    log_audio(&format!(
                        "fallback_sink from={} to={} reason={}",
                        sink_name,
                        LINUX_SINKS[sink_idx + 1].0,
                        detail
                    ));
                    next_sink_idx = sink_idx + 1;
                    continue;
                }
                let msg = if detail.is_empty() {
                    format!("{} failed ({:?})", sink_name, pw_status)
                } else {
                    format!("{} failed: {}", sink_name, detail)
                };
                set_shared_error(&shared, msg);
                return;
            } else {
                log_audio(&format!("eof sink={}", sink_name));
                shared.finished_naturally.store(true, Ordering::Relaxed);
                return;
            }
        } else {
            cleanup_child(&mut ff);
            let pw_status = pw.wait();
            clear_child_pids(&shared);
            let pw_detail = read_stderr_snippet(pw.stderr.take());
            let ff_detail = read_stderr_snippet(ff.stderr.take());
            let detail = if !pw_detail.is_empty() {
                pw_detail
            } else if !ff_detail.is_empty() {
                ff_detail
            } else if let Some(e) = write_err {
                format!("write error: {} ({:?})", e, pw_status)
            } else if let Some(e) = read_err {
                format!("read error: {}", e)
            } else {
                format!("stream interrupted ({:?})", pw_status)
            };
            if !wrote_any && sink_idx + 1 < LINUX_SINKS.len() {
                log_audio(&format!(
                    "fallback_sink from={} to={} reason={}",
                    sink_name,
                    LINUX_SINKS[sink_idx + 1].0,
                    detail
                ));
                next_sink_idx = sink_idx + 1;
                continue;
            }
            set_shared_error(&shared, format!("{} playback error: {}", sink_name, detail));
            return;
        }
    }
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub fn self_test_backend() -> Result<String, String> {
    let ffmpeg_bin = resolve_bin("ffmpeg", &["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"]);
    let ff_check = Command::new(&ffmpeg_bin)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("ffmpeg check failed: {}", e))?;
    if !ff_check.status.success() {
        return Err(format!(
            "ffmpeg -version exited with {}",
            ff_check.status
        ));
    }

    let silence = vec![0u8; 8820]; // 0.05s of 44.1kHz stereo s16le silence
    let mut errs = Vec::new();
    let mut next_idx = 0usize;
    while next_idx < LINUX_SINKS.len() {
        let (idx, sink_name, mut child) = match spawn_linux_sink_by_index(next_idx) {
            Ok(s) => s,
            Err(e) => {
                errs.push(e);
                break;
            }
        };
        let mut write_failed = None;
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(e) = stdin.write_all(&silence) {
                write_failed = Some(e);
            }
        }
        if let Some(e) = write_failed {
            cleanup_child(&mut child);
            let detail = read_stderr_snippet(child.stderr.take());
            errs.push(format!("{}: stdin write failed ({}) {}", sink_name, e, detail));
            next_idx = idx + 1;
            continue;
        }
        match child.wait() {
            Ok(status) if status.success() => return Ok(format!("ffmpeg+{}", sink_name)),
            Ok(status) => {
                let detail = read_stderr_snippet(child.stderr.take());
                errs.push(if detail.is_empty() {
                    format!("{}: exited {}", sink_name, status)
                } else {
                    format!("{}: {} ({})", sink_name, status, detail)
                });
            }
            Err(e) => errs.push(format!("{}: wait failed ({})", sink_name, e)),
        }
        next_idx = idx + 1;
    }
    Err(format!("No working audio sink ({})", errs.join("; ")))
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

    #[wasm_bindgen(js_namespace = nexusDemoAudio, js_name = setEq)]
    fn demo_audio_set_eq(
        enabled: bool,
        preamp_db: f32,
        b0: f32,
        b1: f32,
        b2: f32,
        b3: f32,
        b4: f32,
        b5: f32,
        b6: f32,
        b7: f32,
        b8: f32,
        b9: f32,
    );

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
    eq: EqConfig,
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
            eq: EqConfig::default(),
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

    pub fn set_eq(&mut self, eq: &EqConfig) {
        self.eq = eq.clone();
        demo_audio_set_eq(
            eq.enabled,
            eq.preamp_db,
            eq.bands[0],
            eq.bands[1],
            eq.bands[2],
            eq.bands[3],
            eq.bands[4],
            eq.bands[5],
            eq.bands[6],
            eq.bands[7],
            eq.bands[8],
            eq.bands[9],
        );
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
        let eq = self.eq.clone();
        self.set_eq(&eq);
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
