# Changelog

## 2.1.1 — New Settings

- **Smooth scrolling, almost no CPU.** The window no longer rebuilds itself every frame while it is open – scrolling stays smooth and an idle Syll window now uses about 0 % CPU instead of a full core. Pages fade out softly under the top strip as you scroll.
- **A sidebar like T3 Code.** Your pages sit on the left with icons – Dictate, History, Stats, then Dictionary, AI editing and Voice models – and Settings at the bottom (⌘, on macOS, Ctrl+, on Windows). The strip along the top lines up with the macOS window buttons.
- **Settings, redone.** Settings has its own sidebar with search and seven sections – General, Microphone, Dictation pill, Typing & privacy, Appearance, Updates and About – each a page of clearly grouped options. *Back to app* or Esc returns to where you were.
- **See the pill before you dictate.** The Dictation pill section shows the pill where it will appear (bottom or top), with or without live words, and can preview it on screen.
- **New options:** add a space after each dictation, and set your typing speed for the *time saved* in Stats.
- **Your theme is remembered.** Light, Dark or System now stays after a restart; choose it from preview cards in Appearance or with the sun/moon button.
- **Stats:** words per day in one colour with today highlighted; hover a bar to see its word count.

## 2.1.0 — Twin Pills

- **New logo – "Twin Pills".** Two slanted capsules, like two lines of text sliding in. New app icon, Dock icon, menu bar / tray icon (adapts to light and dark), header mark, favicon and website.
- **The pill is always centred.** It appears in the middle of the screen you are working on (the one under the mouse pointer), just above the Dock / taskbar or below the menu bar, and stays centred while it grows with your words. The off-centre position Syll 2.0 remembered is cleared automatically.
- **Redesigned pill states.** A glowing check that draws itself for *Inserted · App*, *Copied · Clipboard*, a spinner for *Polishing · Style*, clear symbols for notices and errors, a status light in the right cap (crimson while listening, emerald when done), a soft shimmer while text is being finished, and long messages are shortened neatly.
- **Smoother on macOS.** The pill grows and fades in and out with native animation and never takes focus from the app you are dictating into. Before pasting, Syll makes sure that app is in front again.
- **Windows:** the pill now has the right size and rounded corners on high-DPI displays.
- **Syll updates itself.** It checks GitHub Releases shortly after start and every 6 hours, downloads new versions in the background, verifies them (size, package, code signature), and swaps them in with a backup that is restored if anything fails. *Restart to update* appears in the header; the tray menu has *Check for Updates…*.
- **Permissions survive updates (macOS).** Releases are signed with a stable Syll identity, so Microphone and Accessibility permissions stay granted after updating.
- **Clear help when pasting is blocked.** The pill says *Copied · Press ⌘V to paste*, and the banner has a button that opens the Accessibility settings.
- **Faster start.** The window no longer waits for the macOS microphone prompt.
- **CLI:** `syll-cli start` starts Syll in the background again (`--hidden`).

## 2.0.0 — Syll (Velt Rewrite)

- **Rebranded from Vorto to Syll** (`de.edgarkessler.syll`).
- **Complete GPU-native UI rewrite on Velt 0.2.1** — removed Tauri 2, WebView2, Svelte, and Node.js. 100% pure Rust, 120 FPS GPU rendering, zero web runtime.
- **Cross-platform support** across macOS, Windows, and Linux (core library, voice engine, desktop app, tray, global shortcuts, OS keychain secrets via `velt::secrets`).
- **New live-transcription dictation pill** — compact dark obsidian capsule with glowing crimson audio-reactive waveform bars that expands horizontally as live words stream in, with left-edge fade-out and subtle crimson incoming sheen.
- **Full 7-page desktop experience** (`Dictate`, `History`, `Stats` with native GPU charts, `Dictionary` with Kölner Phonetik correction learning, `AI` editing with local/remote providers and 6 presets, `Models` with SHA-256 verified downloads, and `Settings`) plus 3-step onboarding.
- **Headless UI testing** via `velt::testing::TestApp` and scripted smoke flows (`tests/smoke.txt`).
