<p align="center">
  <img src="assets/logo.svg" alt="Syll" width="84" height="84">
</p>

<h1 align="center">Syll</h1>

<p align="center">
  <strong>Speak anywhere. Local, open-source dictation — GPU-native in pure Rust with <a href="https://velt.edgarkessler.de/">Velt</a>.</strong><br>
  macOS · Windows · Linux · No WebView · No telemetry · Your voice never leaves your device.
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/dictate-light.png">
    <img src="docs/images/dictate-dark.png" alt="Syll main window and live crimson dictation pill" width="900">
  </picture>
</p>

## Why Syll

- **100% pure Rust & GPU-native.** Built on [Velt](https://velt.edgarkessler.de/) (`velt 0.2`) — no Electron, no Tauri, no WebView2, no JavaScript. Renders at 120 FPS with sub-millisecond frame times.
- **Live-streaming dictation pill.** Appears centred on the screen you are working on as a compact obsidian capsule with glowing crimson audio-reactive bars, expands smoothly as your words stream in, and confirms with a glowing check once the text has landed — without ever taking focus from your app.
- **Private by architecture.** Speech recognition runs locally inside an isolated subprocess (`syll-engine`). Audio never leaves your machine. Optional AI API keys live exclusively in your OS keychain.
- **12 verified local voice models.** Every model is pinned to an exact Hugging Face commit and verified by SHA-256 before use — including Parakeet Ultra, Parakeet v3 Compact (INT4), Parakeet Deutsch, Whisper Large v3 Turbo (Q8 / Q5 / Deutsch), Distil-Whisper Large v3.5, and Apple Silicon Metal GPU acceleration.
- **Learns your vocabulary.** Fix a misheard word once in History and Syll remembers it using phonetic alignment (Kölner Phonetik) to boost future recognition.
- **Updates itself.** New versions arrive from GitHub Releases in the background, are verified, and install with one click (*Restart to update*).
- **Optional AI editing.** Turn rough speech into clean emails, chat messages, AI prompts, or structured notes using local models (Ollama, LM Studio) or any OpenAI / Anthropic API.

## Voice models

Every model downloads once with SHA-256 verification and runs completely offline afterwards.

| Model | Engine | Languages | Download | Best for |
|---|---|---|---:|---|
| **Parakeet Ultra** *(recommended)* | ONNX (CPU) | 25 European | 670 MB | Best all-around speed & accuracy |
| **Parakeet v3 Compact** | ONNX INT4 (CPU) | 25 European | 409 MB | Lower RAM & smaller download |
| **Parakeet English** | ONNX (CPU) | English | 661 MB | Fast English dictation |
| **Parakeet Deutsch** | ONNX (CPU) | German | 672 MB | Fast German fine-tune |
| **Parakeet v3** | ONNX (CPU) | 25 European | 670 MB | Baseline NVIDIA Parakeet v3 |
| **Whisper Turbo Q8** | ggml (Metal / GPU) | 99 languages | 874 MB | High-precision multilingual on GPU |
| **Whisper Turbo Deutsch** | ggml (Metal / GPU) | German | 574 MB | primeLine German Whisper Turbo |
| **Distil-Whisper Large v3.5** | ggml (Metal / GPU) | English | 1520 MB | Flagship English distilled Whisper |
| **Whisper Large v3** | ggml (Metal / GPU) | 99 languages | 1081 MB | Maximum multilingual accuracy |
| **Whisper Turbo Q5** | ggml (Metal / GPU) | 99 languages | 574 MB | Balanced multilingual GPU model |
| **Whisper Small Q5** | ggml (CPU / GPU) | 99 languages | 190 MB | Compact 99-language fallback |
| **Whisper Base** | ggml (CPU) | 99 languages | 148 MB | Lightest footprint |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/models-light.png">
    <img src="docs/images/models-dark.png" alt="Syll Voice Models catalog" width="900">
  </picture>
</p>

## Download

Prebuilt binaries for **Windows (x64)** and **macOS (Apple Silicon)** are published on [GitHub Releases](https://github.com/edgar-kessler/syll/releases/latest):

- **Windows:** Download `Syll-Windows-x64.zip`, extract, and run `syll.exe`
- **macOS (Apple Silicon):** Download `Syll-macOS-arm64.dmg` and drag **Syll** to Applications. On first launch, right-click **Syll → Open** (the app is not notarized), then allow Microphone and Accessibility (for pasting).

After that, Syll keeps itself up to date: it checks for new releases every few hours and offers *Restart to update* at the top of the window (Settings → Updates to check by hand or turn automatic updates off).

## Run from source

```sh
git clone https://github.com/edgar-kessler/syll.git
cd syll

# Build the voice engine and desktop app
cargo build --release --workspace

# Run Syll (or use `velt dev` for hot-reload development)
cargo run --release -p syll-app
```

Preview the live dictation pill immediately with sample data:

```sh
SYLL_DEMO=1 cargo run -p syll-app
```

## Command line

`syll-cli` controls settings, models, vocabulary, and history from the terminal:

```sh
syll-cli status
syll-cli models
syll-cli models download parakeet-ultra
syll-cli words add Kubernetes
syll-cli history 10
```

## Testing

```sh
# Unit tests, protocol tests, and headless Velt UI tests
cargo test --workspace

# Headless 16-step end-to-end UI smoke test
SYLL_DEMO=1 ./target/debug/syll --script "$(cat tests/smoke.txt)"
```

## Architecture & Docs

- [Architecture](docs/architecture.md)
- [Design guide](docs/design.md)
- [Brand](docs/brand.md)
- [Changelog](CHANGELOG.md)

## License

MIT — see [LICENSE](LICENSE).
