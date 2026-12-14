# Syll design guide

Syll is built natively on **Velt** (GPU-rendered Rust UI at 120 FPS, zero WebView).

## Visual language

- **Neutral zinc canvas + single crimson accent.** The main application uses Velt's `Theme::zinc(dark).with_primary("rose").with_radius(8.0)` recipe so both Light and Dark modes stay calm, crisp, and legible.
- **No unnecessary chrome.** One top bar with brand mark, horizontal navigation, engine readiness chip, and theme toggle. Content sits inside a clean `880 pt` centered column with hairline dividers.
- **The floating dictation pill is always obsidian.** Whether the desktop is in light or dark mode, the dictation pill stays `#0B0B0E` with a thin glowing crimson border (`#E11D48`), soft ambient crimson glow, and crisp `#F4F4F5` typography:
  - **Compact listening state (`90 × 42 pt`):** 7 symmetric audio-reactive crimson waveform bars rendered directly on the GPU canvas at 120 FPS.
  - **Live streaming state (expands smoothly up to `520 × 42 pt`):** Real-time single-line transcript anchored to the newest words on the right, with a subtle warm crimson sheen on the incoming edge and a smooth `#0B0B0E → transparent` fade mask on the left edge whenever text overflows.
  - **Completion states:** Compact status badges — emerald check (`#22C55E`) for inserted/copied, muted info icon for notices, crimson warning for errors.

## Motion

- Spring-driven layout expansion (`Spring::SMOOTH`) as the pill grows from compact waveform to live transcript.
- Continuous GPU-clock waveform animation inside `canvas()` without triggering view rebuilds.
- Respects system reduced-motion settings automatically via Velt.
