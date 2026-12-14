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

pub const PILL_HEIGHT: f32 = 44.0;
pub const PILL_COMPACT_W: f32 = 86.0;
pub const PILL_MAX_W: f32 = 540.0;

const BG_OBSIDIAN: Color = Color::rgb(0.024, 0.024, 0.031); // #060608
const CRIMSON_HOT: Color = Color::rgb(1.0, 0.255, 0.353); // #FF415A
const CRIMSON_BRIGHT: Color = Color::rgb(0.984, 0.333, 0.431); // #FB556E
const CRIMSON_MID: Color = Color::rgb(0.957, 0.247, 0.369); // #F43F5E
const CRIMSON_DEEP: Color = Color::rgb(0.882, 0.114, 0.282); // #E11D48
const EMERALD: Color = Color::rgb(0.133, 0.773, 0.369); // #22C55E
const TEXT_SETTLED: Color = Color::rgba(0.96, 0.96, 0.98, 0.74);
const TEXT_FRESH: Color = Color::rgb(1.0, 1.0, 1.0);
const TEXT_CRISP: Color = Color::rgb(0.95, 0.95, 0.97);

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
    // Tuned character window (~6.1 pt average glyph width in Inter 14.5pt) so text fills the
    // capsule cleanly under the left fade mask while keeping the newest right-hand word unclipped.
    let max_chars = ((width - 44.0) / 6.1).max(18.0) as usize;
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

    let glow_color = match mode {
        PillMode::Listening | PillMode::Writing | PillMode::Polishing => {
            Color::rgba(0.96, 0.14, 0.28, 0.26)
        }
        PillMode::Done => Color::rgba(0.133, 0.773, 0.369, 0.22),
        PillMode::Error => Color::rgba(0.957, 0.247, 0.369, 0.32),
        PillMode::Notice | PillMode::Hidden => Color::rgba(0.0, 0.0, 0.0, 0.35),
    };

    // Deep obsidian capsule body + tight right-cap crimson interior bloom.
    let bg_mode = mode.clone();
    let bg_level = audio_level.clone();
    let bg_layer = canvas(move |c| {
        let r = Rect::new(0.0, 0.0, c.width(), c.height());
        let rad = c.height() * 0.5;
        let inset = 1.0;
        let inner = Rect::new(
            inset,
            inset,
            (c.width() - inset * 2.0).max(1.0),
            (c.height() - inset * 2.0).max(1.0),
        );
        let inner_rad = inner.h * 0.5;
        let lvl = f32::from_bits(bg_level.load(Ordering::Relaxed)).clamp(0.0, 1.0);

        // Jet-black obsidian fill
        c.fill(r, rad, BG_OBSIDIAN);

        // Tight ruby-crimson inner bloom hugging ONLY the right curved cap (zero left bleed)
        if matches!(bg_mode, PillMode::Listening | PillMode::Writing | PillMode::Polishing) {
            let pulse = 0.5 + 0.5 * (c.time * 3.6).sin();
            let edge_alpha = if has_live {
                0.30 + lvl * 0.14 + pulse * 0.04
            } else {
                0.18 + lvl * 0.12 + pulse * 0.04
            };
            let sheen_w = (inner.w * 0.28).clamp(inner.h, 112.0).min(inner.w);
            c.gradient(
                Rect::new(inner.x + inner.w - sheen_w, inner.y, sheen_w, inner.h),
                inner_rad,
                270.0,
                Color::rgba(0.95, 0.12, 0.26, edge_alpha),
                Color::TRANSPARENT,
            );
            // Secondary deeper ruby core tightly inside the right semicircle
            let core_w = (inner.h * 1.15).min(inner.w);
            c.gradient(
                Rect::new(inner.x + inner.w - core_w, inner.y, core_w, inner.h),
                inner_rad,
                270.0,
                Color::rgba(1.0, 0.22, 0.34, edge_alpha * 0.55),
                Color::TRANSPARENT,
            );
            c.request_frame();
        }
    })
    .w(w)
    .h(h);

    // Foreground content by mode
    let content: Element = match mode {
        PillMode::Listening | PillMode::Writing if !has_live => {
            // Compact 5-bar coral-crimson audio-reactive waveform (matched to reference video)
            let wf_level = audio_level.clone();
            let is_writing = mode == PillMode::Writing;
            canvas(move |c| {
                let lvl = f32::from_bits(wf_level.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                let bars = 5usize;
                let bar_w = 3.1f32;
                let gap = 3.6f32;
                let total_w = bars as f32 * bar_w + (bars - 1) as f32 * gap;
                let start_x = (c.width() - total_w) * 0.5;
                let cy = c.height() * 0.5;

                // Symmetric 5-bar bell envelope matching the video's compact listening pill
                const ENVELOPE: [f32; 5] = [0.34, 0.72, 1.0, 0.72, 0.34];
                const PHASE: [f32; 5] = [0.4, 1.7, 0.9, 2.5, 1.2];

                for i in 0..bars {
                    let wave = if is_writing {
                        0.40 + 0.40 * (c.time * 6.8 - i as f32 * 0.65).sin().abs()
                    } else {
                        let organic = 0.5 + 0.5 * (c.time * 7.8 + PHASE[i] * 2.1).sin();
                        let voice = (lvl * 0.84 + 0.16) * (0.50 + 0.50 * organic);
                        voice.clamp(0.16, 1.0)
                    };
                    let bar_h = (5.0 + wave * ENVELOPE[i] * 17.5).clamp(4.5, 22.5);
                    let x = start_x + i as f32 * (bar_w + gap);
                    let y = cy - bar_h * 0.5;
                    let col = if i == 2 {
                        CRIMSON_BRIGHT
                    } else if i == 1 || i == 3 {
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
            // Expanded live-transcription stream: rock-steady horizontal glide out of the glowing
            // crimson right rim, bright pure-white active word settling to cool silver-white, and
            // curved-glass meniscus fade on the left edge.
            let fade_mask = canvas(move |c| {
                let inset = 1.0f32;
                let inner_h = (c.height() - inset * 2.0).max(1.0);
                let inner_rad = inner_h * 0.5;
                if overflowed {
                    // Left curved-glass meniscus fade strictly inside the left capsule arc
                    let fade_w = (54.0f32.min(c.width() * 0.22)).max(inner_h);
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

            let all_words: Vec<&str> = pill.live.split_whitespace().collect();
            let tail_words: Vec<&str> = tail_text.split_whitespace().collect();
            let base_idx = all_words.len().saturating_sub(tail_words.len());
            let total_tail = tail_words.len();

            let mut words_row = row()
                .gap(4.5)
                .items_center()
                .test_id("pill-live-text");

            // Critically damped horizontal glide (zero bounce, zero vertical pop)
            let stream_spring = Spring::new(0.16, 1.0);

            for (offset_i, word) in tail_words.into_iter().enumerate() {
                let global_i = base_idx + offset_i;
                let is_newest = offset_i + 1 == total_tail && pill.mode == PillMode::Listening;
                let word_el = text(word)
                    .font_size(14.5)
                    .weight(if is_newest { 480 } else { 440 })
                    .color(if is_newest { TEXT_FRESH } else { TEXT_SETTLED })
                    .nowrap()
                    .key(format!("pill-w-{global_i}-{word}"))
                    .enter(Enter {
                        opacity: 0.0,
                        scale: 1.0,
                        offset: Point::new(6.0, 0.0),
                    })
                    .transition(stream_spring);
                words_row = words_row.child(word_el);
            }

            let text_row = row()
                .w(w)
                .h(h)
                .pl(16.0)
                .pr(22.0)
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
            // Static 5-bar idle preview capsule (shown on the Dictate stage when not active)
            let idle_bars = canvas(|c| {
                let bars = 5usize;
                let bar_w = 3.1f32;
                let gap = 3.6f32;
                let total_w = bars as f32 * bar_w + (bars - 1) as f32 * gap;
                let start_x = (c.width() - total_w) * 0.5;
                let cy = c.height() * 0.5;
                const HEIGHTS: [f32; 5] = [7.5, 13.5, 18.5, 13.5, 7.5];
                for (i, &bh) in HEIGHTS.iter().enumerate() {
                    let x = start_x + i as f32 * (bar_w + gap);
                    let col = if i == 2 {
                        CRIMSON_BRIGHT
                    } else if i == 1 || i == 3 {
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

    // Asymmetric obsidian-to-molten-crimson rim painted on top: subtle dark glass on the left,
    // burning crimson on the active right cap (matching the 4K reference video).
    let rim_mode = mode.clone();
    let rim = canvas(move |c| {
        let inset = 0.75;
        let r = Rect::new(
            inset,
            inset,
            (c.width() - inset * 2.0).max(1.0),
            (c.height() - inset * 2.0).max(1.0),
        );
        let rad = (r.h * 0.5).max(1.0);
        let stroke_w = 1.45;

        match rim_mode {
            PillMode::Listening | PillMode::Writing | PillMode::Polishing => {
                // Quiet dark-glass hairline around the left & center of the capsule
                let base_rim = if has_live {
                    Color::rgba(1.0, 1.0, 1.0, 0.085)
                } else {
                    Color::rgba(0.882, 0.114, 0.282, 0.34)
                };
                c.stroke(r, rad, stroke_w, base_rim);

                // Right-side molten crimson ramp along top & bottom straight rails
                let straight_right = (r.x + r.w - rad).max(r.x + rad);
                let ramp_w = (r.w * 0.38).min((straight_right - (r.x + rad)).max(0.0));
                if ramp_w > 1.0 {
                    let rail_x = straight_right - ramp_w;
                    c.gradient(
                        Rect::new(rail_x, r.y, ramp_w, stroke_w),
                        0.0,
                        90.0,
                        Color::TRANSPARENT,
                        CRIMSON_HOT,
                    );
                    c.gradient(
                        Rect::new(rail_x, r.y + r.h - stroke_w, ramp_w, stroke_w),
                        0.0,
                        90.0,
                        Color::TRANSPARENT,
                        CRIMSON_HOT,
                    );
                }

                // Molten crimson right semicircular cap (-90° = 12 o'clock, +180° = clockwise to 6 o'clock)
                let right_center = Point::new(r.x + r.w - rad, r.y + rad);
                c.arc(
                    right_center,
                    rad,
                    (rad - stroke_w).max(0.5),
                    -90.0,
                    180.0,
                    false,
                    CRIMSON_HOT,
                );
                // Delicate inner specular highlight hugging the right glass arc
                c.arc(
                    right_center,
                    (rad - stroke_w).max(0.5),
                    (rad - stroke_w - 0.9).max(0.5),
                    -76.0,
                    152.0,
                    false,
                    Color::rgba(1.0, 0.52, 0.60, 0.38),
                );
            }
            PillMode::Done => {
                c.stroke(r, rad, stroke_w, Color::rgba(0.133, 0.773, 0.369, 0.76));
            }
            PillMode::Error => {
                c.stroke(r, rad, stroke_w, Color::rgba(0.957, 0.247, 0.369, 0.92));
            }
            PillMode::Notice | PillMode::Hidden => {
                c.stroke(r, rad, stroke_w, Color::rgba(1.0, 1.0, 1.0, 0.14));
            }
        }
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
                offset: Point::new(10.0, 0.0),
                blur: 14.0,
                spread: 0.0,
                color: glow_color,
            },
            Shadow {
                offset: Point::new(0.0, 8.0),
                blur: 22.0,
                spread: 0.0,
                color: Color::rgba(0.0, 0.0, 0.0, 0.55),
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
