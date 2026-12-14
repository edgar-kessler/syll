//! The signature Syll dictation pill — GPU-native at 120 FPS.
//!
//! Inspired by compact live-streaming dictation capsules:
//! - Starts as a dark obsidian capsule with glowing crimson audio-reactive waveform bars
//! - Smoothly expands horizontally as live words stream in, keeping the newest words crisp on
//!   the right while fading older words cleanly off the left edge
//! - Renders identically both in the floating always-on-top OS overlay window and inside the
//!   main window's interactive preview stage
use crate::{
    platform,
    state::{AppHandle, PillMode, PillState, Snapshot},
};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};
use velt::prelude::*;

pub const PILL_HEIGHT: f32 = 42.0;
pub const PILL_COMPACT_W: f32 = 90.0;
pub const PILL_MAX_W: f32 = 520.0;

const BG_OBSIDIAN: Color = Color::rgb(0.043, 0.043, 0.055); // #0B0B0E
const CRIMSON_BRIGHT: Color = Color::rgb(0.984, 0.443, 0.522); // #FB7185
const CRIMSON_MID: Color = Color::rgb(0.957, 0.247, 0.369); // #F43F5E
const CRIMSON_DEEP: Color = Color::rgb(0.882, 0.114, 0.282); // #E11D48
const EMERALD: Color = Color::rgb(0.133, 0.773, 0.369); // #22C55E
const TEXT_CRISP: Color = Color::rgb(0.96, 0.96, 0.97);

/// Computes the target pill width in pt based on current mode & live transcript length.
pub fn pill_width(pill: &PillState) -> f32 {
    match pill.mode {
        PillMode::Hidden => PILL_COMPACT_W,
        PillMode::Listening | PillMode::Writing => {
            let live = pill.live.trim();
            if live.is_empty() {
                PILL_COMPACT_W
            } else {
                // ~7.6 pt per character + horizontal padding, clamped cleanly to PILL_MAX_W.
                let estimated = live.chars().count() as f32 * 7.6 + 52.0;
                estimated.clamp(170.0, PILL_MAX_W)
            }
        }
        PillMode::Polishing => {
            let extra = pill.label.chars().count() as f32 * 7.5;
            (215.0 + extra).clamp(215.0, 380.0)
        }
        PillMode::Done | PillMode::Notice | PillMode::Error => {
            let extra = pill.label.chars().count() as f32 * 7.4;
            (72.0 + extra).clamp(140.0, 440.0)
        }
    }
}

/// Returns the tail slice of `text` that fills the pill's horizontal track edge-to-edge,
/// along with whether the left edge overflowed (and therefore needs the fade-out mask).
pub fn visible_live_tail(text: &str, width: f32) -> (String, bool) {
    let trimmed = text.trim();
    // Tuned character window (~5.65 pt average glyph width in Inter 14pt) so text fills the
    // capsule cleanly under the left fade mask while keeping the newest right-hand words unclipped.
    let max_chars = ((width - 36.0) / 5.65).max(20.0) as usize;
    let total = trimmed.chars().count();
    if total <= max_chars {
        return (trimmed.to_string(), false);
    }
    let skip = total.saturating_sub(max_chars);
    let tail: String = trimmed.chars().skip(skip).collect();
    (tail, true)
}

/// Renders the live dictation pill capsule as a Velt `Element`.
/// Set `floating_frame` to `true` when rendering inside the dedicated native capsule overlay
/// window (fills the window edge-to-edge), or `false` when embedded inside the Dictate page stage
/// (adds ambient crimson outer glow and shadow).
pub fn pill_capsule(
    pill: &PillState,
    audio_level: Arc<AtomicU32>,
    floating_frame: bool,
) -> Element {
    let w = pill_width(pill);
    let h = PILL_HEIGHT;
    let radius = h * 0.5;
    let mode = pill.mode.clone();
    let has_live = !pill.live.trim().is_empty()
        && matches!(mode, PillMode::Listening | PillMode::Writing);
    let (tail_text, overflowed) = if has_live {
        visible_live_tail(&pill.live, w)
    } else {
        (String::new(), false)
    };

    let border_color = match mode {
        PillMode::Listening | PillMode::Writing => Color::rgba(0.882, 0.114, 0.282, 0.82),
        PillMode::Polishing => Color::rgba(0.957, 0.247, 0.369, 0.78),
        PillMode::Done => Color::rgba(0.133, 0.773, 0.369, 0.72),
        PillMode::Error => Color::rgba(0.957, 0.247, 0.369, 0.90),
        PillMode::Notice | PillMode::Hidden => Color::rgba(1.0, 1.0, 1.0, 0.16),
    };

    let glow_color = match mode {
        PillMode::Listening | PillMode::Writing | PillMode::Polishing => {
            Color::rgba(0.882, 0.114, 0.282, 0.34)
        }
        PillMode::Done => Color::rgba(0.133, 0.773, 0.369, 0.24),
        PillMode::Error => Color::rgba(0.957, 0.247, 0.369, 0.36),
        PillMode::Notice | PillMode::Hidden => Color::rgba(0.0, 0.0, 0.0, 0.35),
    };

    // Background + subtle crimson right-edge sheen + crisp capsule rim.
    let bg_mode = mode.clone();
    let bg_level = audio_level.clone();
    let bg_layer = canvas(move |c| {
        let r = Rect::new(0.0, 0.0, c.width(), c.height());
        let rad = c.height() * 0.5;
        let inset = 0.75;
        let inner = Rect::new(
            inset,
            inset,
            (c.width() - inset * 2.0).max(1.0),
            (c.height() - inset * 2.0).max(1.0),
        );
        let inner_rad = inner.h * 0.5;
        let lvl = f32::from_bits(bg_level.load(Ordering::Relaxed)).clamp(0.0, 1.0);

        // Obsidian fill
        c.fill(r, rad, BG_OBSIDIAN);

        // Subtle inner crimson ambient tint strictly clipped to the capsule arc
        if matches!(bg_mode, PillMode::Listening | PillMode::Writing | PillMode::Polishing) {
            let pulse = 0.5 + 0.5 * (c.time * 3.4).sin();
            let edge_alpha = if has_live {
                0.22 + lvl * 0.16 + pulse * 0.05
            } else {
                0.14 + lvl * 0.14
            };
            // Right-edge warm crimson glow (uses exact inner capsule radius so corners never bleed)
            let sheen_w = (inner.w * 0.36).clamp(inner.h, 150.0).min(inner.w);
            c.gradient(
                Rect::new(inner.x + inner.w - sheen_w, inner.y, sheen_w, inner.h),
                inner_rad,
                270.0,
                Color::rgba(0.882, 0.114, 0.282, edge_alpha),
                Color::TRANSPARENT,
            );
            // Very soft crimson vertical floor wash strictly inside the capsule
            c.gradient(
                inner,
                inner_rad,
                180.0,
                Color::rgba(0.882, 0.114, 0.282, 0.05),
                Color::rgba(0.882, 0.114, 0.282, 0.10 + lvl * 0.06),
            );
            c.request_frame();
        }
    })
    .w(w)
    .h(h);

    // Foreground content by mode
    let content: Element = match mode {
        PillMode::Listening | PillMode::Writing if !has_live => {
            // Compact animated crimson waveform bars (00:01 / 00:13 in the reference video)
            let wf_level = audio_level.clone();
            let is_writing = mode == PillMode::Writing;
            canvas(move |c| {
                let lvl = f32::from_bits(wf_level.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                let bars = 7usize;
                let bar_w = 3.0f32;
                let gap = 3.5f32;
                let total_w = bars as f32 * bar_w + (bars - 1) as f32 * gap;
                let start_x = (c.width() - total_w) * 0.5;
                let cy = c.height() * 0.5;

                // Symmetric bell envelope so center bars rise tallest
                const ENVELOPE: [f32; 7] = [0.34, 0.62, 0.88, 1.0, 0.88, 0.62, 0.34];
                const PHASE: [f32; 7] = [0.2, 1.3, 2.5, 0.7, 3.1, 1.9, 0.5];

                for i in 0..bars {
                    let wave = if is_writing {
                        0.42 + 0.38 * (c.time * 6.5 - i as f32 * 0.55).sin().abs()
                    } else {
                        let organic = 0.5 + 0.5 * (c.time * 8.2 + PHASE[i] * 2.1).sin();
                        let voice = (lvl * 0.85 + 0.15) * (0.55 + 0.45 * organic);
                        voice.clamp(0.14, 1.0)
                    };
                    let bar_h = (4.5 + wave * ENVELOPE[i] * 17.5).clamp(4.0, 22.0);
                    let x = start_x + i as f32 * (bar_w + gap);
                    let y = cy - bar_h * 0.5;
                    let col = if i == 3 {
                        CRIMSON_BRIGHT
                    } else if i == 2 || i == 4 {
                        CRIMSON_MID
                    } else {
                        CRIMSON_DEEP
                    };
                    c.fill(Rect::new(x, y, bar_w, bar_h), bar_w * 0.5, col);
                }
                c.request_frame();
            })
            .w(w)
            .h(h)
        }
        PillMode::Listening | PillMode::Writing => {
            // Expanded live-transcription streaming ticker with per-word Warp-Bubble entrance
            let fade_mask = canvas(move |c| {
                if overflowed {
                    // Left fade-out mask rounded to the exact inner capsule arc so it never bleeds
                    // outside the rounded top-left / bottom-left corners.
                    let inset = 1.0f32;
                    let inner_h = (c.height() - inset * 2.0).max(1.0);
                    let inner_rad = inner_h * 0.5;
                    let fade_w = (58.0f32.min(c.width() * 0.24)).max(inner_h);
                    c.gradient(
                        Rect::new(inset, inset, fade_w, inner_h),
                        inner_rad,
                        90.0,
                        BG_OBSIDIAN,
                        Color::TRANSPARENT,
                    );
                }
            })
            .w(w)
            .h(h);

            // Render each word with its own stable key + elastic warp-bubble Enter animation
            // (pops in from scale 0.48 with slight upward elastic bounce & crimson bubble aura).
            let all_words: Vec<&str> = pill.live.split_whitespace().collect();
            let tail_words: Vec<&str> = tail_text.split_whitespace().collect();
            let base_idx = all_words.len().saturating_sub(tail_words.len());
            let total_tail = tail_words.len();

            let mut words_row = row()
                .gap(5.0)
                .items_center()
                .test_id("pill-live-text");

            for (offset_i, word) in tail_words.into_iter().enumerate() {
                let global_i = base_idx + offset_i;
                let is_newest = offset_i + 1 == total_tail && pill.mode == PillMode::Listening;
                let word_el = text(word)
                    .font_size(14.0)
                    .weight(if is_newest { 560 } else { 500 })
                    .color(if is_newest {
                        Color::rgb(1.0, 0.90, 0.92)
                    } else {
                        TEXT_CRISP
                    })
                    .nowrap()
                    .key(format!("pill-w-{global_i}-{word}"))
                    .enter(Enter {
                        opacity: 0.0,
                        scale: 0.48,
                        offset: Point::new(8.0, 4.5),
                    })
                    .transition(Spring::BOUNCY);
                words_row = words_row.child(word_el);
            }

            let text_row = row()
                .w(w)
                .h(h)
                .pl(12.0)
                .pr(20.0)
                .items_center()
                .justify(if overflowed {
                    Justify::End
                } else {
                    Justify::Center
                })
                .clip()
                .child(words_row);

            stack()
                .w(w)
                .h(h)
                .clip()
                .child(text_row)
                .child(fade_mask)
        }
        PillMode::Polishing => row()
            .w(w)
            .h(h)
            .px(16.0)
            .gap(8.0)
            .items_center()
            .justify(Justify::Center)
            .child(icon(Icon::Sparkles).icon_size(14.0).color(CRIMSON_BRIGHT).pulse())
            .child(
                text(if pill.label.is_empty() {
                    "Polishing…".to_string()
                } else {
                    format!("Polishing · {}", pill.label)
                })
                .font_size(13.0)
                .weight(500)
                .color(TEXT_CRISP)
                .nowrap(),
            )
            .child(
                text("Esc skips")
                    .font_size(11.5)
                    .color(Color::rgba(1.0, 1.0, 1.0, 0.45))
                    .nowrap(),
            ),
        PillMode::Done => row()
            .w(w)
            .h(h)
            .px(16.0)
            .gap(8.0)
            .items_center()
            .justify(Justify::Center)
            .child(
                row()
                    .size(18.0, 18.0)
                    .rounded_full()
                    .bg(Color::rgba(0.133, 0.773, 0.369, 0.18))
                    .items_center()
                    .justify(Justify::Center)
                    .child(icon(Icon::Check).icon_size(11.0).color(EMERALD)),
            )
            .child(
                text(if pill.label.is_empty() {
                    "Inserted".to_string()
                } else {
                    pill.label.clone()
                })
                .font_size(13.0)
                .weight(500)
                .color(TEXT_CRISP)
                .nowrap()
                .test_id("pill-status-text"),
            ),
        PillMode::Notice => row()
            .w(w)
            .h(h)
            .px(16.0)
            .gap(8.0)
            .items_center()
            .justify(Justify::Center)
            .child(icon(Icon::Info).icon_size(14.0).color(Color::rgba(1.0, 1.0, 1.0, 0.65)))
            .child(
                text(pill.label.clone())
                    .font_size(13.0)
                    .weight(500)
                    .color(TEXT_CRISP)
                    .nowrap()
                    .test_id("pill-status-text"),
            ),
        PillMode::Error => row()
            .w(w)
            .h(h)
            .px(16.0)
            .gap(8.0)
            .items_center()
            .justify(Justify::Center)
            .child(icon(Icon::AlertTriangle).icon_size(14.0).color(CRIMSON_BRIGHT))
            .child(
                text(pill.label.clone())
                    .font_size(12.5)
                    .weight(500)
                    .color(TEXT_CRISP)
                    .nowrap()
                    .test_id("pill-status-text"),
            ),
        PillMode::Hidden => {
            // Static idle preview capsule (shown only on the Dictate stage when not active)
            let idle_bars = canvas(|c| {
                let bars = 7usize;
                let bar_w = 3.0f32;
                let gap = 3.5f32;
                let total_w = bars as f32 * bar_w + (bars - 1) as f32 * gap;
                let start_x = (c.width() - total_w) * 0.5;
                let cy = c.height() * 0.5;
                const HEIGHTS: [f32; 7] = [6.0, 10.0, 14.0, 18.0, 14.0, 10.0, 6.0];
                for (i, &bh) in HEIGHTS.iter().enumerate() {
                    let x = start_x + i as f32 * (bar_w + gap);
                    let col = if i == 3 {
                        CRIMSON_BRIGHT
                    } else if i == 2 || i == 4 {
                        CRIMSON_MID
                    } else {
                        CRIMSON_DEEP
                    };
                    c.fill(Rect::new(x, cy - bh * 0.5, bar_w, bh), bar_w * 0.5, col);
                }
            })
            .w(w)
            .h(h);
            idle_bars
        }
    };

    // Border rim painted on top so gradients never dull the crisp crimson edge.
    let rim = canvas(move |c| {
        let inset = 0.75;
        let r = Rect::new(
            inset,
            inset,
            (c.width() - inset * 2.0).max(1.0),
            (c.height() - inset * 2.0).max(1.0),
        );
        c.stroke(r, (r.h * 0.5).max(1.0), 1.35, border_color);
    })
    .w(w)
    .h(h);

    let capsule = stack()
        .w(w)
        .h(h)
        .radius(radius)
        .clip()
        .animate_layout(Spring::SMOOTH)
        .child(bg_layer)
        .child(content)
        .child(rim)
        .test_id("dictation-pill");

    if floating_frame {
        capsule
    } else {
        capsule.shadows([
            Shadow {
                offset: Point::new(0.0, 0.0),
                blur: 18.0,
                spread: 1.0,
                color: glow_color,
            },
            Shadow {
                offset: Point::new(0.0, 10.0),
                blur: 24.0,
                spread: 0.0,
                color: Color::rgba(0.0, 0.0, 0.0, 0.45),
            },
        ])
    }
}

/// Keeps the floating always-on-top OS overlay pill window synchronized with `snap.pill`.
/// Opens it when dictation starts (if `settings.overlay` is enabled and not in headless mode),
/// smoothly resizes it as live text streams in, and closes it when hidden.
pub fn sync_overlay_window(app: &AppHandle, snap: &Snapshot, allow_overlay_window: bool) {
    if !allow_overlay_window || !snap.settings.overlay {
        if let Some(win) = app.pill_window.get() {
            if win.is_open() {
                win.close();
            }
            app.pill_window.set(None);
        }
        return;
    }

    let visible = snap.pill.mode != PillMode::Hidden;
    let w = pill_width(&snap.pill);
    let h = PILL_HEIGHT;
    let bottom = snap.settings.hud_position != "top";

    if visible {
        if let Some(win) = app.pill_window.get().filter(|h| h.is_open()) {
            platform::resize_pill_window(win, w, h, bottom);
        } else {
            let (x, y) = overlay_position(w, h, bottom);
            let snapshot_sig = app.snapshot;
            let level = app.audio_level.clone();
            let spec = Window::new("Syll Pill")
                .id("syll-pill")
                .size(w, h)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .position(x, y)
                .on_open(move |handle| {
                    platform::style_pill_window(handle, w, h);
                });

            let handle = open_window(spec, move |_cx| {
                let pill = snapshot_sig.with(|s| s.pill.clone());
                col()
                    .full()
                    .bg(BG_OBSIDIAN)
                    .items_center()
                    .justify(Justify::Center)
                    .child(pill_capsule(&pill, level.clone(), true))
            });
            app.pill_window.set(Some(handle));
        }
    } else if let Some(win) = app.pill_window.get() {
        if win.is_open() {
            win.close();
        }
        app.pill_window.set(None);
    }
}

fn overlay_position(w: f32, h: f32, bottom: bool) -> (f32, f32) {
    let monitors = os::monitors();
    if let Some(m) = monitors.first() {
        let work = m.work_area;
        let x = work.x + (work.w - w) * 0.5;
        let y = if bottom {
            work.y + work.h - h - 22.0
        } else {
            work.y + 18.0
        };
        (x.round(), y.round())
    } else {
        (420.0, if bottom { 780.0 } else { 24.0 })
    }
}
