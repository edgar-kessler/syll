# Syll architecture

Syll is a pure-Rust, GPU-native, cross-platform local dictation app powered by [Velt](https://velt.edgarkessler.de/).

## Two-process design

Syll runs as two isolated Rust processes:

1. **`syll` (`app/`, crate `syll-app`)** — The Velt GPU-native desktop UI, floating dictation pill overlay window, microphone recorder (`cpal` + `rubato`), controller thread, system tray, global shortcuts, text insertion, and optional AI post-editing.
2. **`syll-engine` (`engine/`, crate `syll-engine`)** — Isolated speech recognition subprocess communicating over JSON lines on `stdin`/`stdout`. Runs NVIDIA Parakeet TDT 0.6B (`ort` / ONNX Runtime) and Whisper (`whisper-rs` / `whisper.cpp`), plus SHA-256 verified Hugging Face model downloads.

Keeping speech recognition in its own process means a driver or model crash never takes down the app, and engine memory can be reclaimed cleanly when idle.

```mermaid
flowchart LR
  subgraph app["syll · Velt (Pure Rust, GPU 120 FPS)"]
    shortcut["Global shortcut & tray"]
    controller["Controller thread"]
    audio["Recorder (cpal + rubato)"]
    pill["Floating Dictation Pill window"]
    mainwin["Main window (7 views)"]
    insert["Clipboard + paste insertion"]
    ai["Optional AI editor"]
  end
  subgraph engine["syll-engine"]
    parakeet["Parakeet TDT 0.6B (ONNX)"]
    whisper["Whisper (whisper.cpp)"]
    download["SHA-256 verified downloads"]
  end
  shortcut --> controller
  audio --> controller
  controller --> pill
  controller <--> mainwin
  controller --> ai
  controller --> insert
  controller <-->|"JSON lines (stdin/stdout)"| engine
  download -->|HTTPS| hf[("Hugging Face")]
```

## Workspace layout

| Path | Crate | Purpose |
|---|---|---|
| `src/` | `syll` | Shared core: `audio`, `data`, `protocol`, `provider`, `supervisor`, `vocab`, plus `syll-cli` |
| `engine/` | `syll-engine` | Isolated speech recognition & verified model downloader |
| `app/` | `syll-app` | Velt 0.2.1 GPU-native desktop app + floating live dictation pill |
| `tests/` | | Headless Velt smoke scripts (`tests/smoke.txt`) |
| `site/` | | Static landing page |

## Live dictation pill (`app/src/pill.rs`)

- Rendered identically in the Dictate page stage and in a dedicated borderless, always-on-top, non-activating OS overlay window (`open_window` + native `CALayer` capsule clipping on macOS and `WS_EX_NOACTIVATE` + rounded region on Windows).
- Starts compact (`90 × 42 pt`) showing 7 audio-reactive crimson waveform bars driven at 120 FPS directly on Velt's GPU canvas.
- Expands smoothly horizontally (up to `520 × 42 pt`) as live words stream in from `syll-engine`, anchoring the newest words on the right with a crimson edge sheen and a smooth horizontal obsidian fade mask on the left.

## Privacy & storage

- Audio never leaves the machine.
- Settings, history, stats (numbers only), and verified models live in the platform data folder (`~/Library/Application Support/de.edgarkessler.syll` on macOS, `%LOCALAPPDATA%\de.edgarkessler.syll` on Windows, `~/.local/share/de.edgarkessler.syll` on Linux).
- Optional AI provider API keys are stored exclusively in the OS keychain via `velt::secrets` (macOS Keychain, Windows Credential Manager, Linux Secret Service).
