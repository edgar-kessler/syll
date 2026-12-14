# Changelog

## 2.0.0 — Syll (Velt Rewrite)

- **Rebranded from Vorto to Syll** (`de.edgarkessler.syll`).
- **Complete GPU-native UI rewrite on Velt 0.2.1** — removed Tauri 2, WebView2, Svelte, and Node.js. 100% pure Rust, 120 FPS GPU rendering, zero web runtime.
- **Cross-platform support** across macOS, Windows, and Linux (core library, voice engine, desktop app, tray, global shortcuts, OS keychain secrets via `velt::secrets`).
- **New live-transcription dictation pill** — compact dark obsidian capsule with glowing crimson audio-reactive waveform bars that expands horizontally as live words stream in, with left-edge fade-out and subtle crimson incoming sheen.
- **Full 7-page desktop experience** (`Dictate`, `History`, `Stats` with native GPU charts, `Dictionary` with Kölner Phonetik correction learning, `AI` editing with local/remote providers and 6 presets, `Models` with SHA-256 verified downloads, and `Settings`) plus 3-step onboarding.
- **Headless UI testing** via `velt::testing::TestApp` and scripted smoke flows (`tests/smoke.txt`).
