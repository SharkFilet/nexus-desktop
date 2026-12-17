# Nexus Desktop — Offline-First Home Media, Wiki & AI Console

**A fast, native Rust cockpit for your self-hosted music, photo timelines, files, offline Wikipedia, and local AI — featuring an unofficial *Starship Console (90s LCARS-Inspired)* retro theme, Dark mode, and Night-Mirror mode.**

[![Live Browser Preview](https://img.shields.io/badge/Live_Demo-GitHub_Pages_(WASM)-ff9900?style=flat-square)](https://sharkfilet.github.io/nexus-desktop/)
[![Container Package](https://img.shields.io/badge/GitHub_Packages-ghcr.io%2Fsharkfilet%2Fnexus--desktop-24292e?style=flat-square&logo=docker)](https://github.com/SharkFilet/nexus-desktop/pkgs/container/nexus-desktop)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](./LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built_with-Rust_%2B_egui-orange.svg?style=flat-square)](#quick-start)
[![Platforms](https://img.shields.io/badge/Native_Desktop-Linux_%7C_macOS-lightgrey.svg?style=flat-square)](#quick-start)

---

## Try the Live Interactive Preview (No Download Required)

> **[Launch Nexus Desktop Browser Preview (WASM)](https://sharkfilet.github.io/nexus-desktop/)**  
> Test-drive the actual Rust `egui` interface directly in your browser compiled to WebAssembly — including live switching between **TNG LCARS (Starship Console)**, **Dark**, and **Night-Mirror** skins, **Songs / Artists / Albums / Playlists / Favorites** views, **Bottom / Top / Compact** player dock modes, and the interactive **Server Setup Guide**.  
> *(The browser preview runs 100% locally in WebAssembly on synthetic demo data with zero backend or personal files. Real SQLite indexing, audio file playback, local Ollama/API calls, and microphone voice commands run in the native Linux/macOS binary below. Maintainers: enable **Settings → Pages → Source: GitHub Actions** once public.)*

---

## Visual Tour

### Starship Console Mode (*90s LCARS-Inspired* Theme)
![Nexus Desktop Starship Console Hub](./docs/screenshots/lcars-hub.png)

### Multi-View Music Library (Songs, Artists, Albums, Playlists, Favorites)
| Left-Aligned Sortable Track Table (`Songs`) | Two-Pane Artist Browser (`Artists`) |
| :---: | :---: |
| ![Music Songs Table](./docs/screenshots/lcars-music.png) | ![Music Artists Split](./docs/screenshots/lcars-artists.png) |

### App Launcher, Multi-Device Server Guide & Standard Dark Mode
| App & Studio Launcher | Built-In Server Setup Guide | Standard Dark Theme |
| :---: | :---: | :---: |
| ![Studio Apps Grid](./docs/screenshots/lcars-apps.png) | ![Settings & Server Guide](./docs/screenshots/lcars-settings.png) | ![Dark Theme Music](./docs/screenshots/dark-music.png) |

---

## Why Nexus Desktop?

### What Problems Does It Solve?
1. **Escape monthly cloud subscriptions for your own media:** Keep your music, photos, and research archives on hardware you own (a spare Linux box, mini PC, workstation, or laptop) and browse everything in one native app.
2. **Instant browsing even over Wi-Fi / SMB network mounts:** Opening large SQLite catalogs straight over SMB/CIFS usually hangs. Nexus Desktop detects network mounts (`/Volumes/...`, `/mnt/...`, `/media/...`), snapshots indexes locally into `~/.cache/nexus-desktop/db/`, and syncs changes cleanly in the background while streaming media straight from your server.
3. **Zero Electron / browser runtime bloat:** Compiled into a single **~8 MB** native Rust binary (`eframe` / `egui`) with hardware OpenGL rendering, minimal RAM footprint, and zero background telemetry.
4. **Unified offline toolkit:** Play local audio, scrub decades of photos by year/month, preview Markdown notes, search full offline Wikipedia archives via Kiwix, and ask a local LLM (or optional cloud API) grounded in your own docs.

### Who Is It Good For?
- **Self-Hosters & Home Media Enthusiasts** pairing a Linux home server (`Samba` + `Navidrome` + `Kiwix` + `Ollama` over `Tailscale` or LAN) with fast desktop clients on macOS or Linux.
- **Music & Archive Collectors** who want multi-view browsing (`Songs`, `Artists`, `Albums`, `Playlists`, `Favorites`) and flexible player docks (`Bottom`, `Top`, `Compact`, `Full-Screen Now Playing`).
- **Offline / Air-Gapped Setups & Creators** wanting local encyclopedia lookup, local AI with voice commands, and one-click launchers for DAWs, terminals, and studio utilities.

---

## Key Features

- **Retro Starship Console (`TNG LCARS`) + Dark + Night-Mirror Skins:** Switch skins on the fly — pure `#000000` high-contrast backdrop, bold Okuda-inspired color-coded pill blocks, horizontal segmented telemetry bars, circular transport controls, and touch-friendly targets.
- **Multi-View Offline Music Player:** Virtualized multi-column table (`# / Title / Artist / Album / Time`), sort by any column, `Songs` / `Artists` / `Albums` / `Playlists` / `Favorites` views, and persistent `Bottom` / `Top` / `Compact` / `Full Screen` dock modes.
- **10-Band Graphic Equalizer (Native + WASM):** Real-time ISO octave EQ (`32 Hz – 16 kHz`, ±12 dB), preamp, soft peak limiter, live frequency response curve, and 9 built-in presets (including `Dell Speakers`, `Studio Reference`, `Bass Boost`, and `Late Night`) persisted in `config.json`.
- **Media & Photos Timeline:** Clickable vertical **Year/Month scrubber rail**, collection & media-type filters, throttled smooth thumbnail decoding, and full-size lightbox (`Left` / `Right` / `Esc`).
- **Vault & Research Reader:** Sandboxed file explorer + full-text SQLite research search with inline Markdown/text/HTML preview.
- **Offline Wiki (`Kiwix`):** Connects to local or SSH-tunneled `kiwix-serve`, auto-discovers installed `.zim` books, searches articles offline, and sends excerpts straight to AI with one click.
- **Local AI + Easy Cloud API Setup:** Works out of the box with **Ollama** (`127.0.0.1:11434`) or local OpenAI-compatible servers (`llama.cpp`, LM Studio, vLLM), or add **OpenAI**, **Google Gemini**, **Anthropic Claude**, or custom API keys saved locally at `0600` permissions.
- **Voice Commands & Mic Controls:** Master mic toggle, physical microphone picker, push-to-talk & wake-word mode (`scripts/mac_voice_listener.swift` on macOS, offline Vosk via `scripts/voice_listener.py` on Linux).
- **Interactive Server Setup Center:** In-app `Settings → Server Setup Guide` generates copy-ready commands customized to your own server hostname, username, and Vault directory.

---

## Home Server Architecture (Optional)

Run Nexus Desktop standalone on one machine, **or** connect laptops/workstations cleanly to a home Linux server over your LAN or encrypted Tailscale/WireGuard tunnel:

```text
  macOS / Linux Desktop Client                        Linux Home Server (Always-On)
 ┌──────────────────────────────┐                    ┌──────────────────────────────────┐
 │  nexus-desktop (Native Rust) │                    │  Vault + Media + Navidrome DB    │
 │   • Local SQLite DB cache    │◄─── SMB / CIFS ───►│   • Samba [Home] & [Vault]       │
 │   • Direct media playback    │                    │   • ~/Vault (music/photos/files) │
 │   • SSH Tunnel :8787         │◄── Encrypted SSH ─►│  kiwix-serve  (127.0.0.1:8787)   │
 │   • SSH Tunnel :11434        │◄── Encrypted SSH ─►│  Ollama LLM   (127.0.0.1:11434)  │
 └──────────────────────────────┘                    └──────────────────────────────────┘
```

---

## Quick Start

### 1. Build Native Desktop App
Requires the Rust toolchain ([rustup.rs](https://rustup.rs)):

```bash
cargo build --release
```

On Debian / Ubuntu / Linux Mint, ensure standard OpenGL/X11 desktop headers are installed (`pkg-config libx11-dev libgl1-mesa-dev libgtk-3-dev`).

### 2. Build Browser Preview Locally (Optional)
```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
trunk serve --open
```

### 2b. Run via Docker / GitHub Packages
```bash
docker run --rm -p 8080:80 ghcr.io/sharkfilet/nexus-desktop:latest
```
Then open `http://localhost:8080` in your browser (`linux/amd64` and `linux/arm64` images published automatically to [GitHub Packages](https://github.com/SharkFilet/nexus-desktop/pkgs/container/nexus-desktop)).

### 3. Configure & Run Native Binary
```bash
mkdir -p ~/.config/nexus-desktop
cp config.example.json ~/.config/nexus-desktop/config.json
chmod 600 ~/.config/nexus-desktop/config.json

# Standard window
./target/release/nexus-desktop

# Fullscreen touchscreen console mode
./target/release/nexus-desktop --fullscreen

# Verify local DBs, Vault & Kiwix connectivity
./target/release/nexus-desktop --self-test
```

### 4. Optional Voice Helpers
- **Linux (Offline Vosk STT + PipeWire):**
  ```bash
  python3 -m venv ~/.local/venvs/nexus-voice
  ~/.local/venvs/nexus-voice/bin/pip install vosk
  # Set voice.helper_cmd in config.json to:
  # ["~/.local/venvs/nexus-voice/bin/python", "scripts/voice_listener.py", "--model", "/path/to/vosk-model", "--input", "pw-record"]
  ```
- **macOS (Apple Speech Framework):**
  ```bash
  swiftc -O scripts/mac_voice_listener.swift -o ~/.local/bin/nexus-mac-voice
  # Set voice.helper_cmd in config.json to ["~/.local/bin/nexus-mac-voice"]
  ```

---

## Security & Privacy

- **Zero Telemetry:** No analytics, crash uploads, or background cloud pings.
- **Local-Only Secrets:** Config paths, hostnames, and API keys are stored strictly in `~/.config/nexus-desktop/config.json` (`0600`) and excluded from Git.
- **Loopback Server Security:** Bind Kiwix (`127.0.0.1:8787`) and Ollama (`127.0.0.1:11434`) to loopback only and reach them via SSH tunnels or Tailscale rather than exposing router ports.

---

## License & Attributions

### License
Nexus Desktop is open-source software licensed under the **MIT License** — see [`LICENSE`](./LICENSE).

### Open-Source Rust Dependencies
Built with [crates.io](https://crates.io) packages (MIT / Apache-2.0):
- [`eframe`](https://crates.io/crates/eframe) & [`egui`](https://crates.io/crates/egui) — Native & WebAssembly immediate-mode GUI
- [`rusqlite`](https://crates.io/crates/rusqlite) — SQLite bindings (native target)
- [`image`](https://crates.io/crates/image) — Pure-Rust image decoding/encoding
- [`serde`](https://crates.io/crates/serde) & [`serde_json`](https://crates.io/crates/serde_json) — Local JSON config parsing
- [`ureq`](https://crates.io/crates/ureq) — Lightweight HTTP client (native target)
- [`wasm-bindgen`](https://crates.io/crates/wasm-bindgen), [`web-sys`](https://crates.io/crates/web-sys), [`web-time`](https://crates.io/crates/web-time) — WebAssembly browser preview bindings (`wasm32` target only)

### Optional Interoperable Ecosystem Tools (Not Bundled)
Integrates with user-installed tools you run yourself:
[Navidrome](https://www.navidrome.org/) (GPL-3.0) · [Kiwix](https://kiwix.org/) (GPL-3.0) · [Ollama](https://ollama.com/) (MIT) · [Vosk](https://alphacephei.com/vosk/) (Apache-2.0) · [Samba](https://www.samba.org/) (GPL-3.0) · [Tailscale](https://tailscale.com/).

### Visual Theme Trademark Disclaimer
The optional **TNG LCARS** skin is an original clean-room, fan-inspired geometric homage to 1990s science-fiction computer consoles (relying solely on geometric blocks, pure `#000000` canvas, and open-source palette styling — containing no copyrighted artwork, logos, sound effects, or proprietary fonts). *Star Trek* and *LCARS* are registered trademarks of Paramount Global / CBS Studios Inc.; Nexus Desktop is an independent open-source project and is not affiliated with, sponsored by, or endorsed by Paramount Global.
