//! Voice models page: verified on-device Parakeet & Whisper catalog with speed/accuracy ratings,
//! live download progress, selection, and removal.
use crate::state::{Action, AppHandle, Snapshot};
use syll::data::{self, Family, DEFAULT_MODEL, MODELS};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let filter_idx = use_state(|| 0usize); // 0 = All, 1 = Parakeet, 2 = Whisper

    let mut rows = col().w_full().gap(0.0);
    for m in MODELS {
        let keep = match filter_idx.get() {
            1 => m.family == Family::Parakeet,
            2 => m.family == Family::Whisper,
            _ => true,
        };
        if !keep {
            continue;
        }
        let st = snap.models.iter().find(|s| s.id == m.id);
        let installed = st.is_some_and(|s| s.installed);
        let active = st.is_some_and(|s| s.active);
        let downloading = st.is_some_and(|s| s.downloading);
        let recommended = m.id == DEFAULT_MODEL;

        let id_dl = m.id.to_string();
        let id_use = m.id.to_string();
        let id_rm = m.id.to_string();
        let app_dl = app.clone();
        let app_use = app.clone();
        let app_rm = app.clone();

        let family_tag = match m.family {
            Family::Parakeet => "Parakeet · ONNX",
            Family::Whisper => "Whisper · ggml",
        };

        let action_el: Element = if downloading {
            let pct = (snap.download_progress.clamp(0.0, 1.0) * 100.0).round() as u32;
            row()
                .gap(8.0)
                .items_center()
                .child(spinner(14.0))
                .child(text(format!("{pct}%")).font_size(12.5).color(t.muted_foreground))
        } else if installed {
            row()
                .gap(6.0)
                .items_center()
                .child(if active {
                    badge("Active", t.success)
                } else {
                    button("Use")
                        .px(10.0).py(4.0).font_size(12.0)
                        .test_id(format!("btn-use-{}", m.id))
                        .on_click(move |_| app_use.send(Action::SelectModel(id_use.clone())))
                })
                .child(
                    button_ghost("Remove")
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| app_rm.send(Action::DeleteModel(id_rm.clone()))),
                )
        } else {
            let label = format!("Download · {} MB", m.download_mb);
            let btn = if recommended {
                button_primary(&label)
            } else {
                button(&label)
            };
            btn.px(10.0)
                .py(4.0)
                .font_size(12.0)
                .test_id(format!("btn-download-{}", m.id))
                .on_click(move |_| app_dl.send(Action::DownloadModel(id_dl.clone())))
        };

        rows = rows.child(
            col()
                .w_full()
                .py(14.0)
                .gap(8.0)
                .border_b(HAIRLINE, t.border)
                .key(m.id)
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .items_center()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(3.0)
                                .child(
                                    row()
                                        .gap(8.0)
                                        .items_center()
                                        .child(text(m.name).font_size(14.0).weight(600))
                                        .when(recommended, |r| r.child(badge_primary("Recommended")))
                                        .child(badge_outline(family_tag)),
                                )
                                .child(
                                    text(format!(
                                        "{} · {} MB download · ~{} MB RAM · {}",
                                        m.languages, m.download_mb, m.memory_mb, m.hardware
                                    ))
                                    .font_size(12.0)
                                    .color(t.muted_foreground),
                                ),
                        )
                        .child(
                            row()
                                .gap(14.0)
                                .items_center()
                                .child(pips("Speed", m.speed))
                                .child(pips("Accuracy", m.accuracy)),
                        )
                        .child(action_el),
                )
                .when(downloading, |c| {
                    c.child(progress(snap.download_progress.max(0.0)))
                        .when(!snap.phase_detail.is_empty(), |c2| {
                            c2.child(
                                text(snap.phase_detail.clone())
                                    .font_size(11.5)
                                    .color(t.muted_foreground),
                            )
                        })
                }),
        );
    }

    let _ = data::MODELS;
    col()
        .w_full()
        .gap(20.0)
        .child(
            row()
                .w_full()
                .items_end()
                .gap(16.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(text("Voice models").font_size(26.0).weight(650).tracking(-0.025))
                        .child(
                            text("12 verified on-device models — pinned to Hugging Face commits and SHA-256 checked before use.")
                                .font_size(13.5)
                                .color(t.muted_foreground),
                        ),
                )
                .child(
                    segmented(&["All (12)", "Parakeet", "Whisper"], filter_idx)
                        .test_id("models-filter"),
                ),
        )
        .child(
            col()
                .w_full()
                .px(18.0)
                .py(6.0)
                .radius(10.0)
                .bg(t.card)
                .hairline(t.border)
                .child(rows),
        )
}

fn pips(label: &str, count: u8) -> Element {
    let t = theme();
    let mut dots = row().gap(3.0).items_center();
    for i in 1..=5u8 {
        dots = dots.child(
            div()
                .size(5.5, 5.5)
                .rounded_full()
                .bg(if i <= count { t.foreground } else { t.border }),
        );
    }
    col()
        .gap(4.0)
        .items_center()
        .child(text(label).font_size(10.5).color(t.muted_foreground))
        .child(dots)
}
