# Syll brand

- **Name:** Syll (derived from *syllable* — the atomic unit of spoken language)
- **Tagline:** Speak anywhere. Private local dictation, GPU-native in Rust.
- **Mark – "Twin Pills":** two slanted, offset capsules, like two lines of text sliding in from the right. One colour: `#FAFAFA` on dark, `#0B0B0E` on light; the app tile is a dark squircle (`#18181D → #09090B`) with the white mark.
- **Files:** `assets/brand/` – `mark.svg` / `mark-square.svg` (mark only), `icon.svg` (app tile), `logo-dark.svg` / `logo-light.svg` (mark + wordmark), `tray.svg` (menu bar template). `scripts/brand-icons.sh` regenerates every app icon (`.icns`, `.ico`, PNGs) and the website favicons from them.
- **Signature surface:** The floating obsidian dictation pill (`#060608`) with a status light in its right cap – molten crimson (`#FF415A`) while listening and writing, emerald (`#34D399`) with a self-drawing check once text is inserted, neutral glass for notices – audio-reactive crimson bars, and smooth horizontal expansion as live words stream in.
- **Source:** `assets/brand/*`, `app/src/ui/mod.rs` (`brand_mark`, `brand_tile`) and `app/src/pill.rs`.
