# Nexus Desktop

A fast, offline-first native Rust desktop hub built with `eframe` / `egui`. Zero browser, zero WebView, and zero required cloud dependencies.

## Features

- **Offline Music Player**: Reads local SQLite music catalogs (Navidrome-compatible schema), supports library & playlist filtering, instant search, shuffle, seeking, volume control, and **Full-Screen Now Playing** artwork mode (including Dark, Night-Mirror, and TNG LCARS themes).
- **Media & Photos Timeline**: Browse tens of thousands of local photos and videos with a **minimalist vertical Year/Month scrubber bar**, clickable month/year jump links, dynamic scroll date indicator, throttled smooth thumbnail loading, and a full-size lightbox (`Left`/`Right`/`Esc`).
- **Vault & Research Reader**: Sandboxed local file browser and full-text SQLite research passage search with inline Markdown/text/HTML preview.
- **Offline Wiki**: Connects directly to a local Kiwix server (`http://127.0.0.1:8787`), auto-discovers installed ZIM books, provides live search suggestions, clean article reading, and one-click AI grounding.
- **Local AI + Easy Cloud API Setup**:
  - **Local AI**: Works out of the box with **Ollama** or any local OpenAI-compatible server (`llama.cpp`, LM Studio, vLLM) with automatic model discovery.
  - **Cloud APIs**: Easily plug in OpenAI, Google Gemini, Anthropic Claude, or a custom OpenAI-compatible endpoint directly in **AI & Voice** settings. Keys are saved strictly to your local `~/.config/nexus-desktop/config.json` (`0600` permissions) and are never committed.
- **Voice Commands & Wake-Word Assistant**:
  - Push-to-Talk or hands-free wake-word listening (Vosk offline STT on Linux via `scripts/voice_listener.py`, Apple Speech framework on macOS via `scripts/mac_voice_listener.swift`).
  - Supports built-in voice commands (`"play music"`, `"pause"`, `"next"`, `"open media"`, `"search wiki for ..."`, `"launch ..."`), and routes general spoken questions straight to your configured Local or API AI.

## Quick Start

### Build
```bash
cargo build --release
```

### Configure
Copy `config.example.json` to `~/.config/nexus-desktop/config.json` and customize your local paths, apps, AI provider, and optional voice helper. Or edit settings directly inside the app's **System & Settings** and **AI & Voice** tabs.

```bash
mkdir -p ~/.config/nexus-desktop
cp config.example.json ~/.config/nexus-desktop/config.json
chmod 600 ~/.config/nexus-desktop/config.json
```

### Run
```bash
./target/release/nexus-desktop
# Or fullscreen touchscreen mode:
./target/release/nexus-desktop --fullscreen
# Or verify local databases & wiki connectivity:
./target/release/nexus-desktop --self-test
```

### Voice Helpers
- **Linux (offline Vosk)**:
  ```bash
  python3 -m venv ~/.local/venvs/nexus-voice
  ~/.local/venvs/nexus-voice/bin/pip install vosk
  # Point voice.helper_cmd in config.json to scripts/voice_listener.py --model <model-dir> --input pw-record
  ```
- **macOS (built-in Speech framework)**:
  ```bash
  swiftc -O scripts/mac_voice_listener.swift -o ~/.local/bin/nexus-mac-voice
  ```
