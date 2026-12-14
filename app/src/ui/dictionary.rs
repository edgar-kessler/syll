//! Dictionary page: custom vocabulary words, text replacements, and learned auto-corrections.
use crate::{
    state::{Action, AppHandle, Snapshot},
    ui::section_header,
};
use syll::data::Replacement;
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let new_word = use_state(String::new);
    let rep_from = use_state(String::new);
    let rep_to = use_state(String::new);

    let app_add_word = app.clone();
    let app_add_word_submit = app.clone();
    let app_add_rep = app.clone();

    // 1. Vocabulary chips
    let mut vocab_wrap = row().w_full().wrap().gap(8.0);
    for word in &snap.settings.vocabulary {
        let w_rm = word.clone();
        let app_rm = app.clone();
        vocab_wrap = vocab_wrap.child(chip_removable(word, move || {
            app_rm.send(Action::RemoveWord(w_rm.clone()));
        }));
    }

    let vocab_section = col()
        .w_full()
        .p(18.0)
        .gap(14.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(section_header(
            "Custom words",
            "Names, jargon, and brands Syll should spell your way.",
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    input(new_word, "Add a word (e.g. Kubernetes, Velt, PostgreSQL)…")
                        .grow(1.0)
                        .test_id("vocab-word-input")
                        .on_submit(move |val| {
                            if !val.trim().is_empty() {
                                app_add_word_submit.send(Action::AddWord(val.to_string()));
                                new_word.set(String::new());
                            }
                        }),
                )
                .child(
                    button_primary("Add")
                        .test_id("btn-add-word")
                        .on_click(move |_| {
                            let val = new_word.get();
                            if !val.trim().is_empty() {
                                app_add_word.send(Action::AddWord(val));
                                new_word.set(String::new());
                            }
                        }),
                ),
        )
        .child(if snap.settings.vocabulary.is_empty() {
            text("No custom words added yet.")
                .font_size(12.5)
                .color(t.muted_foreground)
        } else {
            vocab_wrap
        });

    // 2. Replacements
    let mut rep_list = col().w_full().gap(0.0);
    for r in &snap.settings.replacements {
        let from_rm = r.from.clone();
        let app_rm = app.clone();
        rep_list = rep_list.child(
            row()
                .w_full()
                .py(10.0)
                .gap(10.0)
                .items_center()
                .border_b(HAIRLINE, t.border)
                .child(text(r.from.clone()).font_size(13.0).weight(500))
                .child(icon(Icon::ArrowRight).icon_size(13.0).color(t.muted_foreground))
                .child(text(r.to.clone()).font_size(13.0).color(t.foreground).grow(1.0))
                .child(
                    button_ghost("Remove")
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| app_rm.send(Action::RemoveReplacement(from_rm.clone()))),
                ),
        );
    }

    let rep_section = col()
        .w_full()
        .p(18.0)
        .gap(14.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(section_header(
            "Replacements",
            "Always swap a spoken phrase for exact text before insertion.",
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    input(rep_from, "When heard (e.g. my email)")
                        .grow(1.0)
                        .test_id("replace-from-input"),
                )
                .child(
                    input(rep_to, "Write instead (e.g. hello@example.com)")
                        .grow(1.0)
                        .test_id("replace-to-input"),
                )
                .child(
                    button("Add rule")
                        .test_id("btn-add-replacement")
                        .on_click(move |_| {
                            let from = rep_from.get().trim().to_string();
                            let to = rep_to.get().trim().to_string();
                            if !from.is_empty() {
                                app_add_rep.send(Action::AddReplacement(Replacement { from, to }));
                                rep_from.set(String::new());
                                rep_to.set(String::new());
                            }
                        }),
                ),
        )
        .child(if snap.settings.replacements.is_empty() {
            text("No replacement rules yet.")
                .font_size(12.5)
                .color(t.muted_foreground)
        } else {
            rep_list
        });

    // 3. Learned corrections
    let mut learned_list = col().w_full().gap(0.0);
    for l in &snap.settings.learned {
        let from_f = l.from.clone();
        let to_f = l.to.clone();
        let app_fg = app.clone();
        learned_list = learned_list.child(
            row()
                .w_full()
                .py(10.0)
                .gap(10.0)
                .items_center()
                .border_b(HAIRLINE, t.border)
                .child(text(l.from.clone()).font_size(13.0).color(t.muted_foreground))
                .child(icon(Icon::ArrowRight).icon_size(13.0).color(t.muted_foreground))
                .child(text(l.to.clone()).font_size(13.0).weight(500).grow(1.0))
                .child(badge_secondary(&format!("{}x", l.count)))
                .child(
                    button_ghost("Forget")
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| {
                            app_fg.send(Action::ForgetLearned {
                                from: from_f.clone(),
                                to: to_f.clone(),
                            })
                        }),
                ),
        );
    }

    let learned_section = col()
        .w_full()
        .p(18.0)
        .gap(12.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(section_header(
            "Learned from corrections",
            "When you fix a misheard word in History, Syll remembers it and boosts it during recognition.",
        ))
        .child(if snap.settings.learned.is_empty() {
            text("Nothing learned yet. Fix a word in History to train Syll.")
                .font_size(12.5)
                .color(t.muted_foreground)
        } else {
            learned_list
        });

    col()
        .w_full()
        .gap(20.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Dictionary").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Teach Syll your names, technical terms, and shorthand.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(vocab_section)
        .child(rep_section)
        .child(learned_section)
}
