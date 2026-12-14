//! Clean 3-step first-run onboarding flow.
use crate::{
    pill,
    state::{Action, AppHandle, PillMode, PillState, Snapshot},
    ui::brand_tile,
};
use syll::data::{DEFAULT_MODEL, MODELS};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let step = use_state(|| 0usize);
    let selected_model = use_state(|| String::from(DEFAULT_MODEL));

    let cur = step.get();
    let app_skip = app.clone();
    let app_finish = app.clone();
    let app_dl = app.clone();

    let preview_pill = PillState {
        mode: PillMode::Listening,
        label: "Syll".into(),
        detail: String::new(),
        live: "Speak anywhere. Your voice never leaves this device.".into(),
        demo: true,
        elapsed_secs: 3,
    };

    let body: Element = match cur {
        0 => col()
            .w_full()
            .gap(18.0)
            .items_center()
            .child(brand_tile(64.0))
            .child(
                col()
                    .gap(6.0)
                    .items_center()
                    .child(text("Welcome to Syll").font_size(26.0).weight(650).tracking(-0.025))
                    .child(
                        text("Instant, private voice dictation — rendered natively on your GPU with Velt.")
                            .font_size(14.0)
                            .color(t.muted_foreground),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .py(26.0)
                    .radius(12.0)
                    .bg(Color::rgb(0.068, 0.068, 0.082))
                    .items_center()
                    .justify(Justify::Center)
                    .child(pill::pill_capsule(&preview_pill, app.audio_level.clone(), false)),
            )
            .child(
                grid(3)
                    .w_full()
                    .gap(10.0)
                    .child(feature_chip("100% local", "Speech recognition runs on your device."))
                    .child(feature_chip("Live pill", "Words stream in real time as you speak."))
                    .child(feature_chip("Learns", "Fix a word once and Syll remembers it.")),
            ),
        1 => {
            let mut choices = col().w_full().gap(8.0);
            for m in MODELS.iter().take(4) {
                let is_sel = selected_model.get() == m.id;
                let id_click = m.id.to_string();
                choices = choices.child(
                    row()
                        .w_full()
                        .p(12.0)
                        .gap(12.0)
                        .radius(8.0)
                        .bg(if is_sel { t.secondary } else { t.card })
                        .hairline(if is_sel { t.primary } else { t.border })
                        .items_center()
                        .cursor(Cursor::Pointer)
                        .on_click(move |_| selected_model.set(id_click.clone()))
                        .child(
                            col()
                                .grow(1.0)
                                .gap(2.0)
                                .child(
                                    row()
                                        .gap(8.0)
                                        .items_center()
                                        .child(text(m.name).font_size(13.5).weight(600))
                                        .when(m.id == DEFAULT_MODEL, |r| {
                                            r.child(badge_primary("Recommended"))
                                        }),
                                )
                                .child(
                                    text(format!("{} · {} MB", m.languages, m.download_mb))
                                        .font_size(12.0)
                                        .color(t.muted_foreground),
                                ),
                        )
                        .child(if is_sel {
                            icon(Icon::Check).icon_size(16.0).color(t.primary)
                        } else {
                            div().size(16.0, 16.0)
                        }),
                );
            }
            col()
                .w_full()
                .gap(14.0)
                .child(text("Pick a voice model").font_size(22.0).weight(650).tracking(-0.018))
                .child(
                    text("Downloads once with SHA-256 verification. You can switch models any time.")
                        .font_size(13.0)
                        .color(t.muted_foreground),
                )
                .child(choices)
        }
        _ => col()
            .w_full()
            .gap(16.0)
            .items_center()
            .child(icon(Icon::CheckCircle).icon_size(40.0).color(t.success))
            .child(text("Ready to speak").font_size(24.0).weight(650).tracking(-0.02))
            .child(
                text("Press your shortcut from any app to start dictating. Press it again to insert your words.")
                    .font_size(13.5)
                    .color(t.muted_foreground),
            )
            .child(
                row()
                    .gap(8.0)
                    .py(10.0)
                    .px(16.0)
                    .radius(8.0)
                    .bg(t.secondary)
                    .items_center()
                    .child(text("Your shortcut").font_size(12.5).color(t.muted_foreground))
                    .child(kbd(&snap.settings.shortcut)),
            ),
    };

    let footer = row()
        .w_full()
        .items_center()
        .child(
            button_ghost("Skip setup")
                .test_id("btn-onboarding-skip")
                .on_click(move |_| app_skip.send(Action::FinishOnboarding)),
        )
        .child(spacer())
        .when(cur > 0, |r| {
            r.child(button("Back").on_click(move |_| step.set(cur.saturating_sub(1))))
        })
        .child(match cur {
            0 => button_primary("Continue")
                .test_id("btn-onboarding-next")
                .on_click(move |_| step.set(1)),
            1 => button_primary("Download & continue")
                .test_id("btn-onboarding-next")
                .on_click(move |_| {
                    let chosen = selected_model.get();
                    app_dl.send(Action::DownloadModel(chosen));
                    step.set(2);
                }),
            _ => button_primary("Open Syll")
                .test_id("btn-onboarding-finish")
                .on_click(move |_| app_finish.send(Action::FinishOnboarding)),
        });

    col()
        .full()
        .bg(t.background)
        .items_center()
        .justify(Justify::Center)
        .p(28.0)
        .child(
            col()
                .w_full()
                .max_w(600.0)
                .p(28.0)
                .gap(22.0)
                .radius(14.0)
                .bg(t.card)
                .hairline(t.border)
                .child(steps(&["Welcome", "Voice model", "Shortcut"], cur))
                .child(body)
                .child(divider())
                .child(footer),
        )
}

fn feature_chip(title_str: &str, desc: &str) -> Element {
    let t = theme();
    col()
        .p(12.0)
        .gap(3.0)
        .radius(8.0)
        .bg(t.secondary)
        .child(text(title_str).font_size(12.5).weight(600))
        .child(text(desc).font_size(11.5).color(t.muted_foreground))
}
