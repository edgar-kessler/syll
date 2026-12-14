//! The signature Syll dictation pill — GPU-native at 120 FPS.
//!
//! - Appears as a compact obsidian capsule with five audio-reactive crimson bars, centred on the
//!   screen you are working on
//! - Glides wider as live words stream in: the newest word crisp white on the right, older words
//!   settling to silver and fading out under the left glass edge
//! - The right cap is the status light: molten crimson while listening and writing, emerald once
//!   the text has landed, neutral glass for notices
//! - Renders identically in the floating always-on-top overlay and in the in-app preview stage
use crate::{
    platform,
    state::{AppHandle, PillMode, PillState, Snapshot},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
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
const EMERALD_HOT: Color = Color::rgb(0.204, 0.827, 0.6); // #34D399
const TEXT_SETTLED: Color = Color::rgba(0.96, 0.96, 0.98, 0.74);
const TEXT_FRESH: Color = Color::rgb(1.0, 1.0, 1.0);
const TEXT_MUTED: Color = Color::rgba(0.92, 0.92, 0.95, 0.56);

/// Colour of the status light on the right cap.
#[derive(Clone, Copy)]
struct Accent {
    /// Rim arc and rails.
    rim: Color,
    /// Interior bloom hugging the right cap.
    glow: Color,
    /// Faint specular line just inside the rim.
    spec: Color,
}

const ACCENT_CRIMSON: Accent = Accent {
    rim: CRIMSON_HOT,
    glow: Color::rgb(0.95, 0.12, 0.26),
    spec: Color::rgba(1.0, 0.52, 0.60, 0.38),
};
const ACCENT_EMERALD: Accent = Accent {
    rim: EMERALD_HOT,
    glow: Color::rgb(0.13, 0.77, 0.45),
    spec: Color::rgba(0.62, 1.0, 0.82, 0.36),
};
const ACCENT_GLASS: Accent = Accent {
    rim: Color::rgba(1.0, 1.0, 1.0, 0.42),
    glow: Color::rgb(0.75, 0.78, 0.86),
    spec: Color::rgba(1.0, 1.0, 1.0, 0.22),
};

fn accent_of(mode: &PillMode) -> Accent {
    match mode {
        PillMode::Done => ACCENT_EMERALD,
        PillMode::Notice => ACCENT_GLASS,
        _ => ACCENT_CRIMSON,
    }
}

/// Longest status label / detail the capsule shows before ending them with "…".
const LABEL_MAX_CHARS: usize = 54;
const DETAIL_MAX_CHARS: usize = 26;

/// Shortens `s` to at most `max` characters, ending with "…" when cut.
fn clip_text(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    // Prefer ending on a whole word when one finishes close to the cut.
    if let Some(space) = out.rfind(' ') {
        if out[space..].chars().count() <= 14 {
            out.truncate(space);
        }
    }
    out = out
        .trim_end()
        .trim_end_matches([',', ';', ':', '.', '–', '-'])
        .to_string();
    out.push('…');
    out
}

/// Estimated width of a status row: 20 pt symbol, label, optional muted detail.
fn status_width(label: &str, detail: &str) -> f32 {
    let label = clip_text(label, LABEL_MAX_CHARS);
    let detail = clip_text(detail, DETAIL_MAX_CHARS);
    let label_w = label.chars().count() as f32 * 7.4;
    let detail_w = if detail.is_empty() {
        0.0
    } else {
        15.0 + detail.chars().count() as f32 * 7.0
    };
    // 14 left + badge 20 + gap 9 + text + 22 right (room for the glowing cap)
    (65.0 + label_w + detail_w).ceil()
}

/// Computes the target pill width in pt based on current mode & live transcript length.
pub fn pill_width(pill: &PillState) -> f32 {
    match pill.mode {
        PillMode::Hidden => PILL_COMPACT_W,
        PillMode::Listening | PillMode::Writing => {
            let live = pill.live.trim();
            if live.is_empty() {
                PILL_COMPACT_W
            } else {
                // ~7.6 pt per character + padding, in 12 pt steps so the capsule grows in calm
                // beats instead of twitching with every letter.
                let estimated = live.chars().count() as f32 * 7.6 + 52.0;
                ((estimated / 12.0).ceil() * 12.0).clamp(170.0, PILL_MAX_W)
            }
        }
        PillMode::Polishing => status_width(&pill.label, &pill.detail).clamp(176.0, 380.0),
        PillMode::Done => status_width(&pill.label, &pill.detail).clamp(150.0, 380.0),
        PillMode::Notice => status_width(&pill.label, &pill.detail).clamp(150.0, 440.0),
        PillMode::Error => status_width(&pill.label, &pill.detail).clamp(170.0, 480.0),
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

/// When a surface entered its current mode (`None` until its first frame is drawn).
type Birth = Rc<Cell<Option<f32>>>;

thread_local! {
    /// When each surface ("float" overlay, "stage" preview) entered its current pill mode, for
    /// one-shot entrance animations that survive unrelated rebuilds.
    static BIRTHS: RefCell<Vec<(&'static str, PillMode, Birth)>> = const { RefCell::new(Vec::new()) };
}

fn birth_of(surface: &'static str, mode: &PillMode) -> Birth {
    BIRTHS.with(|b| {
        let mut b = b.borrow_mut();
        if let Some((_, m, cell)) = b.iter().find(|(s, _, _)| *s == surface) {
            if m == mode {
                return cell.clone();
            }
        }
        let cell = Rc::new(Cell::new(None));
        b.retain(|(s, _, _)| *s != surface);
        b.push((surface, mode.clone(), cell.clone()));
        cell
    })
}

/// Seconds since `born` was first drawn (0 on the first frame).
fn age(born: &Cell<Option<f32>>, now: f32) -> f32 {
    match born.get() {
        Some(t) => (now - t).max(0.0),
        None => {
            born.set(Some(now));
            0.0
        }
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Renders the live dictation pill capsule as a Velt `Element`.
/// `floating_frame = true`: inside the native overlay window – the capsule fills the window
/// (the window itself glides to new widths). `false`: embedded in the in-app stage with its own
/// width spring and ambient shadow.
pub fn pill_capsule(
    pill: &PillState,
    audio_level: Arc<AtomicU32>,
    floating_frame: bool,
) -> Element {
    let w = pill_width(pill);
    let h = PILL_HEIGHT;
    let mode = pill.mode.clone();
    let surface: &'static str = if floating_frame { "float" } else { "stage" };
    let born = birth_of(surface, &mode);
    let has_live =
        !pill.live.trim().is_empty() && matches!(mode, PillMode::Listening | PillMode::Writing);
    let (tail_text, overflowed) = if has_live {
        visible_live_tail(&pill.live, w)
    } else {
        (String::new(), false)
    };
    let accent = accent_of(&mode);
    let shimmer = matches!(mode, PillMode::Polishing) || (mode == PillMode::Writing && has_live);

    // ── Body: obsidian glass, status bloom in the right cap, processing shimmer ──
    let body_mode = mode.clone();
    let body_level = audio_level.clone();
    let body = canvas(move |c| {
        let (cw, ch) = (c.width(), c.height());
        let rad = ch * 0.5;
        c.fill(Rect::new(0.0, 0.0, cw, ch), rad, BG_OBSIDIAN);
        // Soft glass depth: a whisper of light along the top half.
        c.gradient(
            Rect::new(0.0, 0.0, cw, ch),
            rad,
            180.0,
            Color::rgba(1.0, 1.0, 1.0, 0.05),
            Color::rgba(1.0, 1.0, 1.0, 0.0),
        );

        let lvl = f32::from_bits(body_level.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let live_mode = matches!(
            body_mode,
            PillMode::Listening | PillMode::Writing | PillMode::Polishing
        );
        let pulse = if live_mode {
            0.5 + 0.5 * (c.time * 3.6).sin()
        } else {
            0.0
        };
        let strength = match body_mode {
            PillMode::Listening | PillMode::Writing if has_live => 0.30 + lvl * 0.14 + pulse * 0.04,
            PillMode::Listening | PillMode::Writing => 0.18 + lvl * 0.12 + pulse * 0.04,
            PillMode::Polishing => 0.24 + pulse * 0.05,
            PillMode::Done => 0.30,
            PillMode::Error => 0.30,
            PillMode::Notice => 0.10,
            PillMode::Hidden => 0.16,
        };
        let inset = 1.0;
        let inner = Rect::new(
            inset,
            inset,
            (cw - inset * 2.0).max(1.0),
            (ch - inset * 2.0).max(1.0),
        );
        let inner_rad = inner.h * 0.5;
        let sheen_w = (inner.w * 0.30).clamp(inner.h, 120.0).min(inner.w);
        c.gradient(
            Rect::new(inner.x + inner.w - sheen_w, inner.y, sheen_w, inner.h),
            inner_rad,
            270.0,
            accent.glow.with_alpha(strength),
            accent.glow.with_alpha(0.0),
        );
        let core_w = (inner.h * 1.15).min(inner.w);
        c.gradient(
            Rect::new(inner.x + inner.w - core_w, inner.y, core_w, inner.h),
            inner_rad,
            270.0,
            accent.rim.with_alpha(strength * 0.55),
            accent.rim.with_alpha(0.0),
        );

        if shimmer {
            // A slow band of light sweeping left → right while the text is being finished.
            let period = 1.7;
            let t = (c.time % period) / period;
            let band = (cw * 0.24).clamp(42.0, 120.0);
            let x = -band + t * (cw + band * 2.0);
            let peak = Color::rgba(1.0, 1.0, 1.0, 0.07);
            c.gradient(
                Rect::new(x - band, 0.0, band, ch),
                0.0,
                90.0,
                peak.with_alpha(0.0),
                peak,
            );
            c.gradient(
                Rect::new(x, 0.0, band, ch),
                0.0,
                90.0,
                peak,
                peak.with_alpha(0.0),
            );
        }
        if live_mode {
            c.request_frame();
        }
    })
    .full();

    // ── Foreground content by mode ──
    let content: Element = match mode {
        PillMode::Listening | PillMode::Writing if !has_live => {
            bars(audio_level.clone(), mode == PillMode::Writing, born.clone())
        }
        PillMode::Listening | PillMode::Writing => live_stream(pill, &tail_text, overflowed),
        PillMode::Polishing => status_row(spinner(), &pill.label, &pill.detail, "polish"),
        PillMode::Done => status_row(check_mark(born.clone()), &pill.label, &pill.detail, "done"),
        PillMode::Notice => status_row(
            glyph(
                icon(Icon::Info)
                    .icon_size(15.0)
                    .color(Color::rgba(1.0, 1.0, 1.0, 0.72)),
            ),
            &pill.label,
            &pill.detail,
            "notice",
        ),
        PillMode::Error => status_row(
            glyph(
                icon(Icon::AlertTriangle)
                    .icon_size(14.5)
                    .color(CRIMSON_BRIGHT),
            ),
            &pill.label,
            &pill.detail,
            "error",
        ),
        PillMode::Hidden => idle_bars(),
    };

    // ── Rim: quiet glass on the left, the status light burning in the right cap ──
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
        let compact = !has_live
            && matches!(
                rim_mode,
                PillMode::Listening | PillMode::Writing | PillMode::Hidden
            );
        let base = match rim_mode {
            _ if compact => CRIMSON_DEEP.with_alpha(0.34),
            PillMode::Error => CRIMSON_DEEP.with_alpha(0.42),
            PillMode::Done => Color::rgba(1.0, 1.0, 1.0, 0.09),
            _ => Color::rgba(1.0, 1.0, 1.0, 0.085),
        };
        c.stroke(r, rad, stroke_w, base);

        // Molten ramp along the top & bottom rails into the right cap.
        let straight_right = (r.x + r.w - rad).max(r.x + rad);
        let ramp_w = (r.w * 0.38).min((straight_right - (r.x + rad)).max(0.0));
        if ramp_w > 1.0 {
            let rail_x = straight_right - ramp_w;
            for y in [r.y, r.y + r.h - stroke_w] {
                c.gradient(
                    Rect::new(rail_x, y, ramp_w, stroke_w),
                    0.0,
                    90.0,
                    accent.rim.with_alpha(0.0),
                    accent.rim,
                );
            }
        }
        // Right semicircular cap (-90° = 12 o'clock, sweeping clockwise to 6 o'clock).
        let right_center = Point::new(r.x + r.w - rad, r.y + rad);
        c.arc(
            right_center,
            rad,
            (rad - stroke_w).max(0.5),
            -90.0,
            180.0,
            false,
            accent.rim,
        );
        // Delicate inner specular highlight hugging the right glass arc.
        c.arc(
            right_center,
            (rad - stroke_w).max(0.5),
            (rad - stroke_w - 0.9).max(0.5),
            -76.0,
            152.0,
            false,
            accent.spec,
        );
    })
    .full();

    let capsule = stack()
        .radius(h * 0.5)
        .clip()
        .child(body)
        .child(content)
        .child(rim)
        .test_id("dictation-pill");

    if floating_frame {
        // The native window is the capsule: fill it exactly, the window does the gliding.
        capsule.full()
    } else {
        let glow = match pill.mode {
            PillMode::Done => EMERALD.with_alpha(0.22),
            PillMode::Notice | PillMode::Hidden => Color::rgba(0.96, 0.14, 0.28, 0.12),
            _ => Color::rgba(0.96, 0.14, 0.28, 0.26),
        };
        capsule.w(w).h(h).animate_layout(Spring::SMOOTH).shadows([
            Shadow {
                offset: Point::new(10.0, 0.0),
                blur: 14.0,
                spread: 0.0,
                color: glow,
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

/// Five audio-reactive crimson bars (listening) or a calm travelling wave (writing). They rise
/// out of the centre line when the pill appears.
fn bars(level: Arc<AtomicU32>, writing: bool, born: Birth) -> Element {
    canvas(move |c| {
        let lvl = f32::from_bits(level.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let rise = ease_out_cubic(age(&born, c.time) / 0.32);
        let count = 5usize;
        let bar_w = 3.1f32;
        let gap = 3.6f32;
        let total_w = count as f32 * bar_w + (count - 1) as f32 * gap;
        let start_x = (c.width() - total_w) * 0.5;
        let cy = c.height() * 0.5;
        const ENVELOPE: [f32; 5] = [0.34, 0.72, 1.0, 0.72, 0.34];
        const PHASE: [f32; 5] = [0.4, 1.7, 0.9, 2.5, 1.2];
        for i in 0..count {
            let wave = if writing {
                0.40 + 0.40 * (c.time * 6.8 - i as f32 * 0.65).sin().abs()
            } else {
                let organic = 0.5 + 0.5 * (c.time * 7.8 + PHASE[i] * 2.1).sin();
                ((lvl * 0.84 + 0.16) * (0.50 + 0.50 * organic)).clamp(0.16, 1.0)
            };
            let full_h = (5.0 + wave * ENVELOPE[i] * 17.5).clamp(4.5, 22.5);
            let bar_h = (bar_w + (full_h - bar_w) * rise).max(bar_w);
            let x = start_x + i as f32 * (bar_w + gap);
            let col = match i {
                2 => CRIMSON_BRIGHT,
                1 | 3 => CRIMSON_MID,
                _ => CRIMSON_DEEP,
            };
            let col = if writing { col.with_alpha(0.86) } else { col };
            c.fill(
                Rect::new(x, cy - bar_h * 0.5, bar_w, bar_h),
                bar_w * 0.5,
                col,
            );
        }
        c.request_frame();
    })
    .full()
}

/// Static five-bar capsule shown on the Dictate stage while nothing is running.
fn idle_bars() -> Element {
    canvas(|c| {
        let bar_w = 3.1f32;
        let gap = 3.6f32;
        let total_w = 5.0 * bar_w + 4.0 * gap;
        let start_x = (c.width() - total_w) * 0.5;
        let cy = c.height() * 0.5;
        const HEIGHTS: [f32; 5] = [7.5, 13.5, 18.5, 13.5, 7.5];
        for (i, &bh) in HEIGHTS.iter().enumerate() {
            let x = start_x + i as f32 * (bar_w + gap);
            let col = match i {
                2 => CRIMSON_BRIGHT,
                1 | 3 => CRIMSON_MID,
                _ => CRIMSON_DEEP,
            };
            c.fill(Rect::new(x, cy - bh * 0.5, bar_w, bh), bar_w * 0.5, col);
        }
    })
    .full()
}

/// Expanded live-transcription stream: steady horizontal glide out of the glowing right rim,
/// the newest word pure white, settled words silver, older words fading under the left glass.
fn live_stream(pill: &PillState, tail_text: &str, overflowed: bool) -> Element {
    let fade_mask = canvas(move |c| {
        if !overflowed {
            return;
        }
        let inset = 1.0f32;
        let inner_h = (c.height() - inset * 2.0).max(1.0);
        let fade_w = (58.0f32.min(c.width() * 0.24)).max(inner_h);
        c.gradient(
            Rect::new(inset, inset, fade_w, inner_h),
            inner_h * 0.5,
            90.0,
            BG_OBSIDIAN,
            BG_OBSIDIAN.with_alpha(0.0),
        );
    })
    .full();

    let all_words: Vec<&str> = pill.live.split_whitespace().collect();
    let tail_words: Vec<&str> = tail_text.split_whitespace().collect();
    let base_idx = all_words.len().saturating_sub(tail_words.len());
    let total_tail = tail_words.len();
    let stream_spring = Spring::new(0.16, 1.0);

    let mut words_row = row().gap(4.5).items_center().test_id("pill-live-text");
    for (offset_i, word) in tail_words.into_iter().enumerate() {
        let global_i = base_idx + offset_i;
        let is_newest = offset_i + 1 == total_tail && pill.mode == PillMode::Listening;
        words_row = words_row.child(
            text(word)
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
                .transition(stream_spring),
        );
    }

    let text_row = row()
        .full()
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

    stack().full().clip().child(text_row).child(fade_mask)
}

/// A bare status symbol in a 20 pt slot – no disc, so it sits in the glass like the bars do.
fn glyph(symbol: Element) -> Element {
    row()
        .size(20.0, 20.0)
        .items_center()
        .justify(Justify::Center)
        .child(symbol)
        .enter(Enter {
            opacity: 0.0,
            scale: 0.6,
            offset: Point::ZERO,
        })
        .transition(Spring::BOUNCY)
}

/// Crimson arc chasing round a faint track while the text is being polished.
fn spinner() -> Element {
    canvas(|c| {
        let center = Point::new(c.width() * 0.5, c.height() * 0.5);
        let (outer, inner) = (7.0, 5.2);
        c.arc(
            center,
            outer,
            inner,
            0.0,
            360.0,
            false,
            Color::rgba(1.0, 1.0, 1.0, 0.10),
        );
        let start = (c.time * 380.0) % 360.0;
        let sweep = 105.0 + 55.0 * (c.time * 2.2).sin();
        c.arc(
            center,
            outer,
            inner,
            start - 90.0,
            sweep,
            true,
            CRIMSON_BRIGHT,
        );
        c.request_frame();
    })
    .size(20.0, 20.0)
}

/// A neon check that draws itself in two strokes – short leg, then the long one – glowing in
/// the same emerald as the right cap.
fn check_mark(born: Birth) -> Element {
    canvas(move |c| {
        let t = age(&born, c.time);
        let (cx, cy) = (c.width() * 0.5, c.height() * 0.5);
        let a = Point::new(cx - 5.6, cy + 0.4);
        let b = Point::new(cx - 1.7, cy + 4.3);
        let d = Point::new(cx + 6.0, cy - 4.6);
        let p = ease_out_cubic((t / 0.34).clamp(0.0, 1.0));
        let split = 0.36;
        let mut segments: Vec<(Point, Point)> = Vec::with_capacity(2);
        if p > 0.0 {
            let first = (p / split).min(1.0);
            segments.push((
                a,
                Point::new(a.x + (b.x - a.x) * first, a.y + (b.y - a.y) * first),
            ));
        }
        if p > split {
            let second = ((p - split) / (1.0 - split)).min(1.0);
            segments.push((
                b,
                Point::new(b.x + (d.x - b.x) * second, b.y + (d.y - b.y) * second),
            ));
        }
        // Soft halo first, then the crisp stroke on top.
        let halo = (t / 0.5).clamp(0.0, 1.0);
        for &(from, to) in &segments {
            c.line(from, to, 6.5, EMERALD_HOT.with_alpha(0.16 * halo));
        }
        for &(from, to) in &segments {
            c.line(from, to, 2.3, EMERALD_HOT);
        }
        if t < 0.6 {
            c.request_frame();
        }
    })
    .size(20.0, 20.0)
}

/// Centred status line: symbol · label · muted detail.
fn status_row(badge_el: Element, label: &str, detail: &str, key: &str) -> Element {
    let label = clip_text(label, LABEL_MAX_CHARS);
    let detail = clip_text(detail, DETAIL_MAX_CHARS);
    let mut r = row()
        .full()
        .pl(14.0)
        .pr(20.0)
        .gap(9.0)
        .items_center()
        .justify(Justify::Center)
        .child(badge_el)
        .child(
            text(label)
                .font_size(13.0)
                .weight(560)
                .color(TEXT_FRESH)
                .truncate()
                .test_id("pill-status-text"),
        );
    if !detail.is_empty() {
        r = r.child(
            row()
                .gap(7.0)
                .items_center()
                .child(
                    div()
                        .size(3.0, 3.0)
                        .rounded_full()
                        .bg(Color::rgba(1.0, 1.0, 1.0, 0.3)),
                )
                .child(
                    text(detail)
                        .font_size(13.0)
                        .weight(450)
                        .color(TEXT_MUTED)
                        .nowrap()
                        .test_id("pill-status-detail"),
                ),
        );
    }
    r.key(format!("pill-status-{key}"))
        .enter(Enter {
            opacity: 0.0,
            scale: 0.98,
            offset: Point::new(0.0, 3.0),
        })
        .transition(Spring::SNAPPY)
}

// ───────────────────────────── Floating overlay window ─────────────────────────────

thread_local! {
    static OVERLAY: RefCell<Overlay> = RefCell::new(Overlay::default());
}

#[derive(Default)]
struct Overlay {
    /// The pill is on screen (fading in or shown).
    presented: bool,
    /// Width the native window was last placed at.
    width: f32,
    /// Anchored above the Dock / taskbar (`true`) or below the menu bar.
    bottom: bool,
    /// What the floating window shows – kept while it fades out, so "Inserted" doesn't flip back
    /// to idle bars mid-fade.
    shown: Option<PillState>,
}

/// Keeps the floating always-on-top pill in sync with `snap.pill`.
///
/// macOS: one overlay window lives for the whole session. It is created on first use,
/// presented centred on the screen under the mouse pointer (growing + fading in), glides to new
/// widths as words stream in, and fades out when done – so later dictations appear instantly and
/// nothing ever steals focus. Other systems open the window per dictation and close it after.
pub fn sync_overlay_window(app: &AppHandle, snap: &Snapshot, allow_overlay_window: bool) {
    if !allow_overlay_window || !snap.settings.overlay {
        if let Some(win) = app.pill_window.get() {
            if win.is_open() {
                win.close();
            }
            app.pill_window.set(None);
        }
        OVERLAY.with(|o| *o.borrow_mut() = Overlay::default());
        return;
    }

    let visible = snap.pill.mode != PillMode::Hidden;
    let w = pill_width(&snap.pill);
    let h = PILL_HEIGHT;
    let bottom = snap.settings.hud_position != "top";
    if visible {
        OVERLAY.with(|o| o.borrow_mut().shown = Some(snap.pill.clone()));
    }

    let open = app.pill_window.get().filter(|win| win.is_open());
    let Some(win) = open else {
        if app.pill_window.get().is_some() {
            app.pill_window.set(None);
        }
        OVERLAY.with(|o| {
            let mut o = o.borrow_mut();
            o.presented = false;
        });
        if visible {
            open_overlay(app, w, h, bottom);
        }
        return;
    };

    let (presented, width, was_bottom) = OVERLAY.with(|o| {
        let o = o.borrow();
        (o.presented, o.width, o.bottom)
    });
    if visible {
        if !presented {
            platform::pill_present(win, w, h, bottom);
        } else if (width - w).abs() > 0.5 || was_bottom != bottom {
            platform::pill_resize(win, w, h, bottom);
        }
        OVERLAY.with(|o| {
            let mut o = o.borrow_mut();
            o.presented = true;
            o.width = w;
            o.bottom = bottom;
        });
    } else if presented {
        OVERLAY.with(|o| o.borrow_mut().presented = false);
        if !platform::pill_dismiss(win) {
            win.close();
            app.pill_window.set(None);
        }
    }
}

fn open_overlay(app: &AppHandle, w: f32, h: f32, bottom: bool) {
    let snapshot_sig = app.snapshot;
    let level = app.audio_level.clone();
    let focus = platform::foreground_token();
    // macOS: open off-screen and fully transparent; `on_open` moves it into place and fades it
    // in, so the first frame never flashes at the wrong spot.
    let (x, y, monitor) = if cfg!(target_os = "macos") {
        (-30_000.0, -30_000.0, None)
    } else {
        overlay_position(w, h, bottom)
    };
    let mut spec = Window::new("Syll Pill")
        .size(w, h)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .position(x, y)
        .on_open(move |handle| {
            platform::restore_foreground(&focus);
            platform::pill_style(handle, w, h);
            let (visible, pw, pb) = snapshot_sig.with(|s| {
                (
                    s.pill.mode != PillMode::Hidden,
                    pill_width(&s.pill),
                    s.settings.hud_position != "top",
                )
            });
            if visible {
                platform::pill_present(handle, pw, h, pb);
                OVERLAY.with(|o| {
                    let mut o = o.borrow_mut();
                    o.presented = true;
                    o.width = pw;
                    o.bottom = pb;
                });
            }
        });
    if let Some(index) = monitor {
        spec = spec.monitor(index);
    }

    let handle = open_window(spec, move |_cx| {
        let live = snapshot_sig.with(|s| s.pill.clone());
        // While fading out, keep showing the last visible state.
        let pill = if live.mode == PillMode::Hidden {
            OVERLAY.with(|o| o.borrow().shown.clone()).unwrap_or(live)
        } else {
            live
        };
        col()
            .full()
            .bg(BG_OBSIDIAN)
            .child(pill_capsule(&pill, level.clone(), true))
    });
    app.pill_window.set(Some(handle));
}

/// Initial overlay position (non-macOS): bottom/top centre of the monitor under the pointer,
/// relative to that monitor, plus its index for `Window::monitor`.
fn overlay_position(w: f32, h: f32, bottom: bool) -> (f32, f32, Option<usize>) {
    let monitors = os::monitors();
    let index = platform::pointer_monitor(&monitors).unwrap_or(0);
    if let Some(m) = monitors.get(index) {
        let work = m.work_area;
        let x = (work.x - m.bounds.x) + (work.w - w) * 0.5;
        let y = if bottom {
            (work.y - m.bounds.y) + work.h - h - platform::PILL_BOTTOM_MARGIN as f32
        } else {
            (work.y - m.bounds.y) + platform::PILL_TOP_MARGIN as f32
        };
        (x.round(), y.round(), Some(index))
    } else {
        (420.0, if bottom { 780.0 } else { 24.0 }, None)
    }
}
