//! History page: searchable dictation log with inline correction (teaches Syll's vocabulary
//! learner), raw vs AI-edited comparison, copy, and clear.
use crate::state::{Action, AppHandle, Snapshot};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let query = use_state(String::new);
    let editing_idx = use_state(|| None::<usize>);
    let edit_draft = use_state(String::new);

    let q = query.get().trim().to_lowercase();
    let filtered: Vec<(usize, &syll::data::Entry)> = snap
        .history
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            q.is_empty()
                || e.text.to_lowercase().contains(&q)
                || e.app.to_lowercase().contains(&q)
                || e.raw.to_lowercase().contains(&q)
        })
        .collect();

    let app_clear = app.clone();
    let top_row = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            search_input(query, "Search dictations or apps…")
                .grow(1.0)
                .test_id("history-search"),
        )
        .when(!snap.history.is_empty(), |r| {
            r.child(
                button_ghost("Clear all")
                    .test_id("btn-clear-history")
                    .on_click(move |_| app_clear.send(Action::ClearHistory)),
            )
        });

    let list_body: Element = if filtered.is_empty() {
        empty_state(
            Icon::List,
            if snap.history.is_empty() {
                "No dictations yet"
            } else {
                "No matching dictations"
            },
            if snap.history.is_empty() {
                "Everything you dictate shows up here unless History is turned off in Settings."
            } else {
                "Try a different search term."
            },
        )
    } else {
        let mut list = col().w_full().gap(0.0);
        for (idx, entry) in filtered {
            let is_editing = editing_idx.get() == Some(idx);
            let copy_val = entry.text.clone();
            let app_del = app.clone();
            let app_save = app.clone();
            let entry_at = entry.at.clone();
            let entry_old = entry.text.clone();
            let entry_init = entry.text.clone();
            let app_name = if entry.app.is_empty() {
                "Syll".to_string()
            } else {
                entry.app.clone()
            };
            let duration = format!("{:.1}s", entry.seconds);

            let row_item = col()
                .w_full()
                .py(14.0)
                .gap(8.0)
                .border_b(HAIRLINE, t.border)
                .key(format!("hist-{idx}-{}", entry.at))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(badge_secondary(&app_name))
                        .child(text(entry.at.clone()).font_size(11.5).color(t.muted_foreground))
                        .child(text(duration).font_size(11.5).color(t.muted_foreground))
                        .child(spacer())
                        .child(
                            button_ghost("Copy")
                                .px(10.0).py(4.0).font_size(12.0)
                                .on_click(move |_| clipboard::set(&copy_val)),
                        )
                        .child(
                            button_ghost(if is_editing { "Cancel" } else { "Correct" })
                                .px(10.0).py(4.0).font_size(12.0)
                                .on_click(move |_| {
                                    if is_editing {
                                        editing_idx.set(None);
                                    } else {
                                        edit_draft.set(entry_init.clone());
                                        editing_idx.set(Some(idx));
                                    }
                                }),
                        )
                        .child(
                            button_ghost("Delete")
                                .px(10.0).py(4.0).font_size(12.0)
                                .on_click(move |_| app_del.send(Action::DeleteHistory(idx))),
                        ),
                )
                .child(if is_editing {
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(
                            input(edit_draft, "Fix a misheard word to teach Syll…")
                                .grow(1.0)
                                .test_id("history-correct-input"),
                        )
                        .child(
                            button_primary("Save & learn")
                                .px(10.0).py(4.0).font_size(12.0)
                                .on_click(move |_| {
                                    let updated = edit_draft.get();
                                    app_save.send(Action::CorrectHistory {
                                        at: entry_at.clone(),
                                        old: entry_old.clone(),
                                        updated,
                                    });
                                    editing_idx.set(None);
                                }),
                        )
                } else {
                    col()
                        .gap(4.0)
                        .child(
                            text(entry.text.clone())
                                .font_size(13.5)
                                .line_height(1.5)
                                .color(t.foreground),
                        )
                        .when(!entry.raw.is_empty(), |c| {
                            c.child(
                                text(format!("As spoken: {}", entry.raw))
                                    .font_size(12.0)
                                    .color(t.muted_foreground),
                            )
                        })
                });
            list = list.child(row_item);
        }
        list
    };

    col()
        .w_full()
        .gap(20.0)
        .child(
            col()
                .gap(4.0)
                .child(text("History").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Correct a misheard word once and Syll learns it for next time.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(top_row)
        .child(list_body)
}
