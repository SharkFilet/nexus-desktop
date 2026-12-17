# Nexus Desktop

**A fast, offline-first native Rust desktop hub for your music, photo archives, files, research notes, offline Wikipedia, local AI, and studio tools — with zero browser bloat and zero cloud lock-in.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built_with-Rust_%2B_egui-orange.svg)](#quick-start)
[![Offline First](https://img.shields.io/badge/Mode-Offline_First-green.svg)](#why-nexus-desktop)
[![Platforms](https://img.shields.io/badge/Platforms-Linux_%7C_macOS-lightgrey.svg)](#quick-start)

---

## Visual Tour

### TNG LCARS Cockpit Mode (Michael Okuda Inspired)
![Nexus Desktop LCARS Hub](./docs/screenshots/lcars-hub.png)

### Multi-View Music Library (Songs, Artists, Albums, Playlists, Favorites)
| Track Table View (`Songs`) | Artist Split View (`Artists`) |
| :---: | :---: |
| ![Music Songs Table](./docs/screenshots/lcars-music.png) | ![Music Artists Split](./docs/screenshots/lcars-artists.png) |

### Studio Launcher, Server Setup Guide & Dark Theme
| App & Studio Launcher | Interactive Multi-Device Server Guide | Standard Dark Theme |
| :---: | :---: | :---: |
| ![Studio Apps Grid](./docs/screenshots/lcars-apps.png) | ![Settings & Server Guide](./docs/screenshots/lcars-settings.png) | ![Dark Theme Music](./docs/screenshots/dark-music.png) |

---

## Why Nexus Desktop?

### What Problems Does It Solve?
1. **Tired of paying monthly cloud subscriptions for your own music, photos, and notes?**  
   Keep your files on a spare Linux machine, mini PC, workstation, or your daily laptop — and browse them natively from one unified cockpit without uploading your life to third-party servers.
2. **Slow network-mounted SQLite libraries over Wi-Fi / SMB?**  
   Opening multi-megabyte SQLite music and photo databases directly over SMB/CIFS shares normally stalls desktop apps. Nexus Desktop automatically detects network mounts (`/Volumes/...`, `/mnt/...`, `/media/...`), snapshots index databases into a fast local cache (`~/.cache/nexus-desktop/db/`), and syncs diffs asynchronously in the background while still streaming media straight from your server.
3. **Too many heavy Electron apps and browser tabs eating RAM?**  
   Nexus Desktop is a single compiled native Rust (`eframe` / `egui`) binary — roughly **8 MB** with zero WebView, zero Node.js runtime, and zero background telemetry.
4. **Disconnected offline tools that feel stitched together?**  
   Listen to FLAC/MP3 catalogs, scrub decades of photos by year and month, read Markdown research notes, look up full offline Wikipedia articles via Kiwix, and ask a local LLM (or optional cloud API) grounded in your own docs and encyclopedia — all inside one keyboard- and touchscreen-friendly window.

### Who Is It Good For?
- **Self-Hosters & Home Lab Enthusiasts** pairing an always-on Linux home server (Samba + Navidrome + Kiwix + Ollama over Tailscale/LAN) with sleek desktop clients on macOS or Linux.
- **Music & Archive Collectors** who want a fast local player with multi-column sorting, artist/album/playlist views, and flexible dock modes (`Bottom`, `Top`, `Compact`, or `Full-Screen Now Playing`) without opening a browser.
- **Offline / Field Researchers, Creators & Studio Setups** needing air-gapped encyclopedia access, local AI chat, push-to-talk / wake-word voice control, and one-click launching for DAWs, terminals, and utilities.
- **Anyone Who Wants a Retro Sci-Fi Touchscreen Console** — switch between `TNG LCARS`, `Dark`, and `Night-Mirror` skins in one click.

---

## Key Features

- **Multi-View Offline Music Player**
  - Reads Navidrome-compatible SQLite catalogs (`navidrome.db`) directly from local disk or cached network shares.
  - Switch between **Songs** (sortable left-aligned `# / Title / Artist / Album / Time` table), **Artists**, **Albums** grid, **Playlists**, and **Favorites**.
  - Flexible player bar layouts: **Bottom**, **Top**, **Compact** (`MINI`), or **Full-Screen Now Playing** artwork view — saved automatically in your local config.
- **Media & Photos Timeline**
  - Handles tens of thousands of indexed photos and videos with a **minimalist clickable Year/Month scrubber rail**, collection/type filters, throttled thumbnail decoding, and a keyboard-navigable lightbox (`Left` / `Right` / `Esc`).
- **Vault & Research Reader**
  - Sandboxed local file browser and full-text SQLite research passage search with instant Markdown/text/HTML inline previews.
- **Offline Wiki (Kiwix)**
  - Connects to any local or SSH-tunneled `kiwix-serve` endpoint (`http://127.0.0.1:8787`), auto-discovers installed ZIM archives, searches articles offline, and passes excerpts directly to your AI assistant with one click.
- **Local AI + Optional Cloud APIs**
  - Works out of the box with local **Ollama** (`http://127.0.0.1:11434`) or local OpenAI-compatible servers (`llama.cpp`, LM Studio, vLLM) with automatic model discovery.
  - Easily add **OpenAI**, **Google Gemini**, **Anthropic Claude**, or custom endpoints in **Settings → AI, API & Voice**. All API keys stay strictly on your machine in `~/.config/nexus-desktop/config.json` (`0600` permissions).
- **Hands-Free Voice Commands & Microphone Controls**
  - Hardware microphone master toggle and physical input device selector.
  - Built-in voice commands (`"play music"`, `"pause"`, `"next track"`, `"open media"`, `"search wiki for ..."`, `"launch ..."`) plus spoken AI questions via Apple Speech (`scripts/mac_voice_listener.swift`) on macOS or offline Vosk (`scripts/voice_listener.py`) on Linux.
- **Built-In Settings & Multi-Device Server Setup Guide**
  - Open **Settings (`09 SETTINGS`)** inside the app for one-click presets (`Standalone`, `Mac Client -> Home Server`, `Linux Client -> Home Server`), path-rewrite mapping, live connection diagnostics, and copy-ready setup commands tailored to your own hostname, username, and Vault path.

---

## Home Server Architecture (Optional)

Nexus Desktop works great standalone on a single computer **or** paired with an always-on Linux home server over your LAN / WireGuard / Tailscale mesh:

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

See the **Server Setup Guide** tab inside **Settings** for copy-paste commands for Linux, macOS, Windows, and iOS/Android clients.

---

## Quick Start

### 1. Build from Source
Ensure you have the Rust toolchain (`cargo`) installed ([rustup.rs](https://rustup.rs)):

```bash
cargo build --release
```

On Debian / Ubuntu / Linux Mint, make sure standard desktop GUI build dependencies are present (`pkg-config`, `libx11-dev`, `libgl1-mesa-dev`, `libgtk-3-dev` / X11/OpenGL headers required by `eframe`/`glow`).

### 2. Configure
Copy [`config.example.json`](./config.example.json) to `~/.config/nexus-desktop/config.json`, or launch the app and configure everything visually inside **Settings (`09 SETTINGS`)**:

```bash
mkdir -p ~/.config/nexus-desktop
cp config.example.json ~/.config/nexus-desktop/config.json
chmod 600 ~/.config/nexus-desktop/config.json
```

### 3. Run
```bash
# Standard desktop window
./target/release/nexus-desktop

# Touchscreen / TV kiosk fullscreen mode
./target/release/nexus-desktop --fullscreen

# Headless verification of configured DBs, Vault & Kiwix connectivity
./target/release/nexus-desktop --self-test
```

### 4. Optional Voice Helpers
- **Linux (100% Offline Vosk STT + PipeWire):**
  ```bash
  python3 -m venv ~/.local/venvs/nexus-voice
  ~/.local/venvs/nexus-voice/bin/pip install vosk
  # Set voice.helper_cmd in config.json to:
  # ["~/.local/venvs/nexus-voice/bin/python", "scripts/voice_listener.py", "--model", "/path/to/vosk-model", "--input", "pw-record"]
  ```
- **macOS (Built-In Apple Speech Framework):**
  ```bash
  swiftc -O scripts/mac_voice_listener.swift -o ~/.local/bin/nexus-mac-voice
  # Set voice.helper_cmd in config.json to ["~/.local/bin/nexus-mac-voice"]
  ```

---

## Security & Privacy Model

- **Local-First by Design:** No analytics, no crash reporting, no automatic outbound connections.
- **Least-Exposure Config:** Your runtime paths, hostnames, and API keys live exclusively in `~/.config/nexus-desktop/config.json` (written with `0600` file permissions) and are never tracked in Git.
- **Safe Remote Access:** Keep `kiwix-serve` (`127.0.0.1:8787`) and Ollama (`127.0.0.1:11434`) bound to loopback on your server and reach them over SSH tunnels or Tailscale rather than opening router ports.

---

## License & Attributions

### Project License
Nexus Desktop is open-source software licensed under the **MIT License** — see [`LICENSE`](./LICENSE) for the full text.

### Rust Crate Dependencies
Built with open-source Rust crates from [crates.io](https://crates.io) (each governed by its respective MIT / Apache-2.0 license):
- [`eframe`](https://crates.io/crates/eframe) & [`egui`](https://crates.io/crates/egui) — Immediate-mode native GUI & OpenGL (`glow`) framework
- [`rusqlite`](https://crates.io/crates/rusqlite) — Ergonomic Rust bindings with bundled SQLite
- [`image`](https://crates.io/crates/image) — Pure-Rust image decoding/encoding (JPEG, PNG, WebP)
- [`serde`](https://crates.io/crates/serde) & [`serde_json`](https://crates.io/crates/serde_json) — Local JSON configuration serialization
- [`ureq`](https://crates.io/crates/ureq) — Lightweight HTTP client for local Kiwix, Ollama, and optional APIs

### Optional Interoperable Tools (Not Bundled)
Nexus Desktop integrates with user-installed tools and servers you already own:
- [Navidrome](https://www.navidrome.org/) (GPL-3.0) — Music server schema compatibility
- [Kiwix](https://kiwix.org/) (GPL-3.0) — Offline ZIM reader HTTP server
- [Ollama](https://ollama.com/) (MIT) — Local LLM runtime
- [Vosk](https://alphacephei.com/vosk/) (Apache-2.0) — Offline speech recognition
- [Samba](https://www.samba.org/) (GPL-3.0) & [Tailscale](https://tailscale.com/) — Private LAN/mesh file sharing

### Visual Theme Notice
The optional **TNG LCARS** visual skin is an original open-source, clean-room geometric homage inspired by classic 1990s science-fiction computer consoles. *LCARS* and *Star Trek* are trademarks of Paramount Global / CBS Studios Inc.; this independent project is not affiliated with, sponsored by, or endorsed by Paramount Global.
