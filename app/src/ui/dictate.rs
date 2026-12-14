//! Dictate (Home) page: live dictation pill stage, instant voice trigger, model readiness,
//! and latest transcription output.
use crate::{
    pill,
    state::{Action, AppHandle, Page, PillMode, PillState, Snapshot},
};
use syll::{data, supervisor::Phase};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let active_model = data::model(&snap.settings.model);
    let model_name = active_model.map_or(snap.settings.model.as_str(), |m| m.name);
    let model_installed = snap
        .models
        .iter()
        .find(|m| m.id == snap.settings.model)
        .is_some_and(|m| m.installed);

    let app_rec = app.clone();
    let app_demo = app.clone();
    let app_models = app.clone();
    let app_copy = app.clone();
    let app_shortcut_nav = app.clone();

    let is_recording = snap.recording;
    let is_demo = snap.pill.demo;

    // Preview pill state shown in the hero stage:
    // If real dictation or demo is running, show the live pill; otherwise show the crisp
    // idle crimson waveform pill ready to expand.
    let stage_pill = if snap.pill.mode != PillMode::Hidden {
        snap.pill.clone()
    } else {
        PillState {
            mode: PillMode::Hidden,
            ..Default::default()
        }
    };

    let stage_caption = match stage_pill.mode {
        PillMode::Listening if !stage_pill.live.is_empty() => {
            if stage_pill.demo {
                "Live streaming preview · words glide left as you speak"
            } else {
                "Listening · live transcription streaming locally"
            }
        }
        PillMode::Listening => "Listening · speak naturally",
        PillMode::Writing => "Finishing local transcription…",
        PillMode::Polishing => "Polishing with your AI preset…",
        PillMode::Done => "Delivered cleanly to your cursor",
        PillMode::Error => "Something interrupted dictation",
        PillMode::Notice => "Dictation notice",
        PillMode::Hidden => "Press your shortcut anywhere to summon the live dictation pill",
    };

    // Dark obsidian showcase stage where the crimson dictation pill shines in both light & dark mode.
    let pill_stage = col()
        .w_full()
        .py(34.0)
        .px(24.0)
        .gap(18.0)
        .radius(12.0)
        .bg(if t.dark {
            Color::rgb(0.068, 0.068, 0.082)
        } else {
            Color::rgb(0.085, 0.086, 0.102)
        })
        .hairline(if t.dark {
            t.border
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.16)
        })
        .items_center()
        .justify(Justify::Center)
        .child(
            row()
                .w_full()
                .h(62.0)
                .items_center()
                .justify(Justify::Center)
                .child(pill::pill_capsule(&stage_pill, app.audio_level.clone(), false)),
        )
        .child(
            text(stage_caption)
                .font_size(12.0)
                .color(Color::rgba(1.0, 1.0, 1.0, 0.56))
                .test_id("pill-stage-caption"),
        );

    // Primary action row
    let primary_btn = if is_recording {
        button_destructive("Stop listening")
            .test_id("btn-dictate-toggle")
            .on_click(move |_| app_rec.send(Action::StopDictation))
    } else {
        button_primary("Start dictation")
            .test_id("btn-dictate-toggle")
            .on_click(move |_| app_rec.send(Action::StartDictation))
    };

    let demo_btn = if is_demo {
        button("Stop preview")
            .test_id("btn-demo-pill")
            .on_click(move |_| app_demo.send(Action::StopDemoPill))
    } else {
        button("Preview live pill")
            .test_id("btn-demo-pill")
            .on_click(move |_| app_demo.send(Action::StartDemoPill))
    };

    let actions_row = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(primary_btn)
        .child(demo_btn)
        .child(spacer())
        .child(
            row()
                .gap(8.0)
                .items_center()
                .px(8.0)
                .py(4.0)
                .radius(8.0)
                .cursor(Cursor::Pointer)
                .hover(move |v| v.bg(t.secondary))
                .test_id("active-shortcut-kbd")
                .on_click(move |_| app_shortcut_nav.page.set(Page::Settings))
                .child(text("Shortcut").font_size(12.0).color(t.muted_foreground))
                .child(crate::ui::shortcut_keycaps(&snap.settings.shortcut)),
        );

    // Model readiness or download progress callout
    let readiness_card: Option<Element> = if snap.phase == Phase::Downloading {
        let pct = (snap.download_progress.clamp(0.0, 1.0) * 100.0).round() as u32;
        Some(
            col()
                .w_full()
                .p(16.0)
                .gap(10.0)
                .radius(10.0)
                .bg(t.card)
                .hairline(t.border)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(text("Downloading voice model").font_size(13.5).weight(600))
                        .child(spacer())
                        .child(text(format!("{pct}%")).font_size(12.5).color(t.muted_foreground)),
                )
                .child(progress(snap.download_progress.max(0.0)))
                .when(!snap.phase_detail.is_empty(), |c| {
                    c.child(text(snap.phase_detail.clone()).font_size(12.0).color(t.muted_foreground))
                }),
        )
    } else if !model_installed {
        let app_dl = app.clone();
        let dl_id = snap.settings.model.clone();
        Some(
            row()
                .w_full()
                .p(16.0)
                .gap(16.0)
                .radius(10.0)
                .bg(t.card)
                .hairline(t.border)
                .items_center()
                .child(
                    col()
                        .grow(1.0)
                        .gap(3.0)
                        .child(
                            text(format!("{model_name} isn't downloaded yet"))
                                .font_size(13.5)
                                .weight(600),
                        )
                        .child(
                            text("Downloads once from Hugging Face with SHA-256 verification. After that, dictation works 100% offline.")
                                .font_size(12.5)
                                .color(t.muted_foreground),
                        ),
                )
                .child(
                    button_primary(&format!(
                        "Download ({} MB)",
                        active_model.map_or(670, |m| m.download_mb)
                    ))
                    .test_id("btn-download-default-model")
                    .on_click(move |_| app_dl.send(Action::DownloadModel(dl_id.clone()))),
                )
                .child(
                    button("All models")
                        .on_click(move |_| app_models.page.set(Page::Models)),
                ),
        )
    } else if snap.phase == Phase::Error && !snap.phase_detail.is_empty() {
        Some(alert_destructive("Voice engine error", &snap.phase_detail))
    } else {
        None
    };

    // Quick telemetry strip
    let total_words: u32 = snap.stats.days.values().map(|d| d.words).sum();
    let total_dictations: u32 = snap.stats.days.values().map(|d| d.dictations).sum();
    let ai_label = if snap.settings.ai_ready() {
        "Active"
    } else {
        "Off"
    };

    let info_grid = grid(3)
        .w_full()
        .gap(12.0)
        .child(mini_metric(
            "Voice model",
            model_name,
            if model_installed {
                "Installed · on-device"
            } else {
                "Ready to download"
            },
        ))
        .child(mini_metric(
            "Dictated",
            &format!("{} words", format_thousands(total_words)),
            &format!("{total_dictations} sessions · local only"),
        ))
        .child(mini_metric(
            "AI editing",
            ai_label,
            if snap.settings.ai_ready() {
                "Rewrites before paste"
            } else {
                "Pure verbatim speech"
            },
        ));

    // Latest dictation card
    let transcript_section = if snap.last_transcript.is_empty() {
        col()
            .w_full()
            .p(20.0)
            .gap(6.0)
            .radius(10.0)
            .bg(t.card)
            .hairline(t.border)
            .child(text("Your latest dictation appears here").font_size(13.5).weight(600))
            .child(
                text("Hold or tap your shortcut from any app. Your voice never leaves this device.")
                    .font_size(12.5)
                    .color(t.muted_foreground),
            )
    } else {
        let copy_text = snap.last_transcript.clone();
        let meta = if snap.last_app.is_empty() {
            "Kept in Syll".to_string()
        } else {
            format!("Sent to {}", snap.last_app)
        };
        col()
            .w_full()
            .p(18.0)
            .gap(10.0)
            .radius(10.0)
            .bg(t.card)
            .hairline(t.border)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(text("Latest dictation").font_size(12.5).weight(600).color(t.muted_foreground))
                    .child(spacer())
                    .child(badge_secondary(&meta))
                    .child(
                        button_ghost("Copy")
                            .px(10.0).py(4.0).font_size(12.0)
                            .test_id("btn-copy-latest")
                            .on_click(move |_| {
                                clipboard::set(&copy_text);
                                let _ = &app_copy;
                            }),
                    ),
            )
            .child(
                text(snap.last_transcript.clone())
                    .font_size(14.0)
                    .line_height(1.55)
                    .color(t.foreground)
                    .test_id("latest-transcript-text"),
            )
            .when(!snap.last_raw.is_empty() && snap.last_raw != snap.last_transcript, |c| {
                c.child(divider()).child(
                    text(format!("As spoken: {}", snap.last_raw))
                        .font_size(12.0)
                        .color(t.muted_foreground),
                )
            })
    };

    col()
        .w_full()
        .gap(22.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Dictate").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Speak into any app. Instant, private voice recognition running on your machine.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(pill_stage)
        .child(actions_row)
        .child_opt(readiness_card)
        .child(info_grid)
        .child(transcript_section)
}

fn mini_metric(label: &str, value: &str, sub: &str) -> Element {
    let t = theme();
    col()
        .p(14.0)
        .gap(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(text(label).font_size(11.5).weight(500).color(t.muted_foreground))
        .child(text(value).font_size(15.0).weight(600).color(t.foreground))
        .child(text(sub).font_size(11.5).color(t.muted_foreground))
}

fn format_thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
