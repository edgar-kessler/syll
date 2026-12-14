//! Stats page: GPU-native charts of words dictated per day, speaking speed, time saved,
//! and top target apps.
use crate::state::{Action, AppHandle, Snapshot};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let stats = &snap.stats;

    let total_dictations: u32 = stats.days.values().map(|d| d.dictations).sum();
    let total_words: u32 = stats.days.values().map(|d| d.words).sum();
    let total_secs: f32 = stats.days.values().map(|d| d.seconds).sum();

    let avg_wpm = if total_secs > 1.0 {
        ((total_words as f32 / total_secs) * 60.0).round() as u32
    } else {
        0
    };

    let typing_wpm = snap.settings.typing_wpm.max(10) as f32;
    let typing_secs = (total_words as f32 / typing_wpm) * 60.0;
    let saved_mins = ((typing_secs - total_secs).max(0.0) / 60.0).round() as u32;

    let kpis = grid(4)
        .w_full()
        .gap(12.0)
        .child(kpi_card("Words", &format_int(total_words), "transcribed locally"))
        .child(kpi_card("Dictations", &format_int(total_dictations), "completed sessions"))
        .child(kpi_card(
            "Speaking pace",
            &format!("{avg_wpm} wpm"),
            &format!("vs {} wpm typing", snap.settings.typing_wpm),
        ))
        .child(kpi_card(
            "Time saved",
            &format!("{saved_mins} min"),
            if stats.since.is_empty() {
                "since start"
            } else {
                &stats.since
            },
        ));

    // Recent daily bar chart (up to last 14 days)
    let recent_days: Vec<(String, f32)> = stats
        .days
        .iter()
        .rev()
        .take(14)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|(day, tally)| {
            let short = day.get(5..).unwrap_or(day).to_string();
            (short, tally.words as f32)
        })
        .collect();

    let chart_card = if recent_days.is_empty() {
        col()
            .w_full()
            .p(24.0)
            .radius(10.0)
            .bg(t.card)
            .hairline(t.border)
            .child(empty_state(
                Icon::LayoutDashboard,
                "No activity yet",
                "Your daily word counts and app breakdown appear here after your first dictation.",
            ))
    } else {
        let bars: Vec<(&str, f32)> = recent_days
            .iter()
            .map(|(label, val)| (label.as_str(), *val))
            .collect();
        col()
            .w_full()
            .p(20.0)
            .gap(14.0)
            .radius(10.0)
            .bg(t.card)
            .hairline(t.border)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(text("Words per day").font_size(14.5).weight(600))
                    .child(spacer())
                    .child(text("Numbers only · no text stored").font_size(11.5).color(t.muted_foreground)),
            )
            .child(bar_chart(&bars, 175.0))
    };

    // Top apps list
    let mut apps_sorted: Vec<(&String, &syll::data::Tally)> = stats.apps.iter().collect();
    apps_sorted.sort_by_key(|a| std::cmp::Reverse(a.1.words));
    let max_app_words = apps_sorted.first().map_or(1, |(_, t)| t.words.max(1)) as f32;

    let mut apps_list = col().w_full().gap(10.0);
    for (name, tally) in apps_sorted.into_iter().take(8) {
        let frac = (tally.words as f32 / max_app_words).clamp(0.05, 1.0);
        apps_list = apps_list.child(
            col()
                .w_full()
                .gap(5.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(text(name.clone()).font_size(13.0).weight(500))
                        .child(spacer())
                        .child(
                            text(format!("{} words · {}x", tally.words, tally.dictations))
                                .font_size(12.0)
                                .color(t.muted_foreground),
                        ),
                )
                .child(progress(frac)),
        );
    }

    let app_reset = app.clone();
    let apps_section = col()
        .w_full()
        .p(20.0)
        .gap(14.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("Apps dictated into").font_size(14.5).weight(600))
                .child(spacer())
                .when(total_dictations > 0, |r| {
                    r.child(
                        button_ghost("Reset stats")
                            .px(10.0).py(4.0).font_size(12.0)
                            .test_id("btn-reset-stats")
                            .on_click(move |_| app_reset.send(Action::ResetStats)),
                    )
                }),
        )
        .child(if stats.apps.is_empty() {
            text("No apps recorded yet.").font_size(12.5).color(t.muted_foreground)
        } else {
            apps_list
        });

    col()
        .w_full()
        .gap(20.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Stats").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Your dictation totals, kept privately on disk.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(kpis)
        .child(chart_card)
        .child(apps_section)
}

fn kpi_card(label: &str, value: &str, sub: &str) -> Element {
    let t = theme();
    col()
        .p(16.0)
        .gap(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(text(label).font_size(12.0).weight(500).color(t.muted_foreground))
        .child(text(value).font_size(22.0).weight(650).tracking(-0.02))
        .child(text(sub).font_size(11.5).color(t.muted_foreground))
}

fn format_int(n: u32) -> String {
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
