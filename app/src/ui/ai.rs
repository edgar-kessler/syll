//! AI Editing page: optional LLM post-processing with local (Ollama / LM Studio) or remote
//! providers, OS keychain API key storage, and 6 built-in presets.
use crate::{
    state::{Action, AppHandle, Snapshot},
    ui::{section_header, setting_row},
};
use syll::data::{self, AiProvider};
use velt::prelude::*;

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let ai_enabled = use_state(|| snap.settings.ai.enabled);
    if ai_enabled.get() != snap.settings.ai.enabled {
        ai_enabled.set(snap.settings.ai.enabled);
    }

    let prov_name = use_state(|| String::from("Ollama"));
    let prov_url = use_state(|| String::from("http://localhost:11434/v1"));
    let prov_model = use_state(|| String::from("llama3.2"));
    let prov_key = use_state(String::new);
    let prov_kind_idx = use_state(|| 0usize); // 0 = openai, 1 = anthropic

    let app_toggle = app.clone();
    let app_scan = app.clone();
    let app_save_prov = app.clone();

    let master_card = col()
        .w_full()
        .px(18.0)
        .py(6.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Enable AI editing",
            "Polish dictated text into clean emails, notes, or prompts before inserting. Audio never leaves your device.",
            switch(ai_enabled)
                .test_id("switch-ai-enabled")
                .on_change(move |_| {
                    let on = ai_enabled.get();
                    app_toggle.update_settings(|s| s.ai.enabled = on);
                }),
        ));

    // Providers section
    let mut providers_list = col().w_full().gap(0.0);
    for p in &snap.settings.ai.providers {
        let has_key = snap
            .provider_has_key
            .iter()
            .find(|(id, _)| id == &p.id)
            .is_some_and(|(_, has)| *has);
        let id_del = p.id.clone();
        let id_remote = p.id.clone();
        let app_del = app.clone();
        let app_remote = app.clone();
        let is_local = p.local();
        let allow_remote = p.allow_remote;

        providers_list = providers_list.child(
            row()
                .w_full()
                .py(12.0)
                .gap(10.0)
                .items_center()
                .border_b(HAIRLINE, t.border)
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(8.0)
                                .items_center()
                                .child(text(p.name.clone()).font_size(13.5).weight(600))
                                .child(if is_local {
                                    badge("Local", t.success)
                                } else if allow_remote {
                                    badge_secondary("Remote · allowed")
                                } else {
                                    badge_outline("Remote · blocked")
                                })
                                .when(has_key, |r| r.child(badge_secondary("Key in keychain"))),
                        )
                        .child(
                            text(format!("{} · model: {}", p.base_url, if p.model.is_empty() { "default" } else { &p.model }))
                                .font_size(12.0)
                                .color(t.muted_foreground),
                        ),
                )
                .when(!is_local && !allow_remote, |r| {
                    r.child(
                        button("Allow remote")
                            .px(10.0).py(4.0).font_size(12.0)
                            .on_click(move |_| {
                                app_remote.update_settings(|s| {
                                    if let Some(pr) = s.ai.providers.iter_mut().find(|x| x.id == id_remote) {
                                        pr.allow_remote = true;
                                    }
                                });
                            }),
                    )
                })
                .child(
                    button_ghost("Remove")
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| app_del.send(Action::DeleteProvider(id_del.clone()))),
                ),
        );
    }

    let mut detected_row = row().gap(8.0).wrap();
    for (name, url) in &snap.detected_local_providers {
        let n = name.clone();
        let u = url.clone();
        let app_quick = app.clone();
        detected_row = detected_row.child(
            button(&format!("Add detected {n}"))
                .px(10.0).py(4.0).font_size(12.0)
                .on_click(move |_| {
                    app_quick.send(Action::SaveProvider {
                        provider: AiProvider {
                            id: n.to_lowercase().replace(' ', "-"),
                            name: n.clone(),
                            kind: "openai".into(),
                            base_url: u.clone(),
                            model: String::new(),
                            allow_remote: false,
                        },
                        api_key: None,
                    });
                }),
        );
    }

    let providers_card = col()
        .w_full()
        .p(18.0)
        .gap(14.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(
            row()
                .w_full()
                .items_center()
                .child(section_header(
                    "Providers",
                    "Use a local server (Ollama, LM Studio) or any OpenAI / Anthropic API. Keys stay in your OS keychain.",
                ))
                .child(spacer())
                .child(
                    button("Detect local")
                        .px(10.0).py(4.0).font_size(12.0)
                        .test_id("btn-scan-local-ai")
                        .on_click(move |_| app_scan.send(Action::ScanLocalProviders)),
                ),
        )
        .when(!snap.detected_local_providers.is_empty(), |c| c.child(detected_row))
        .when(!snap.settings.ai.providers.is_empty(), |c| c.child(providers_list))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .pt(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(input(prov_name, "Provider name").grow(1.0).test_id("ai-prov-name"))
                        .child(
                            segmented(&["OpenAI API", "Anthropic"], prov_kind_idx)
                                .test_id("ai-prov-kind"),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(input(prov_url, "Base URL (e.g. http://localhost:11434/v1)").grow(1.0).test_id("ai-prov-url"))
                        .child(input(prov_model, "Model (e.g. llama3.2, gpt-4o-mini)").w(220.0).test_id("ai-prov-model")),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(
                            input(prov_key, "API key (optional for local servers; stored in keychain)")
                                .secure()
                                .grow(1.0)
                                .test_id("ai-prov-key"),
                        )
                        .child(
                            button_primary("Save provider")
                                .test_id("btn-save-provider")
                                .on_click(move |_| {
                                    let name = prov_name.get().trim().to_string();
                                    let base_url = prov_url.get().trim().to_string();
                                    let model = prov_model.get().trim().to_string();
                                    if name.is_empty() || base_url.is_empty() {
                                        return;
                                    }
                                    let id = name
                                        .to_lowercase()
                                        .chars()
                                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                        .collect::<String>();
                                    let kind = if prov_kind_idx.get() == 1 {
                                        "anthropic"
                                    } else {
                                        "openai"
                                    };
                                    let key = prov_key.get().trim().to_string();
                                    let p = AiProvider {
                                        id,
                                        name,
                                        kind: kind.into(),
                                        base_url,
                                        model,
                                        allow_remote: false,
                                    };
                                    let is_local = p.local();
                                    let mut p = p;
                                    if !is_local {
                                        p.allow_remote = true;
                                    }
                                    app_save_prov.send(Action::SaveProvider {
                                        provider: p,
                                        api_key: (!key.is_empty()).then_some(key),
                                    });
                                    prov_key.set(String::new());
                                }),
                        ),
                ),
        );

    // Presets list
    let mut presets_list = col().w_full().gap(0.0);
    for profile in &snap.settings.ai.profiles {
        let preset_meta = data::preset(&profile.id);
        let about = preset_meta.map_or("", |p| p.about);
        let pid_en = profile.id.clone();
        let pid_ev = profile.id.clone();
        let is_enabled = profile.enabled;
        let is_everywhere = profile.everywhere;
        let app_en = app.clone();
        let app_ev = app.clone();

        presets_list = presets_list.child(
            row()
                .w_full()
                .py(12.0)
                .gap(12.0)
                .items_center()
                .border_b(HAIRLINE, t.border)
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(8.0)
                                .items_center()
                                .child(text(profile.name.clone()).font_size(13.5).weight(500))
                                .when(is_everywhere, |r| r.child(badge_primary("Default everywhere"))),
                        )
                        .child(text(about).font_size(12.0).color(t.muted_foreground)),
                )
                .child(
                    button(if is_everywhere { "Everywhere ✓" } else { "Use everywhere" })
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| {
                            app_ev.update_settings(|s| {
                                for p in &mut s.ai.profiles {
                                    if p.id == pid_ev {
                                        p.everywhere = !p.everywhere;
                                        if p.everywhere {
                                            p.enabled = true;
                                        }
                                    } else if !is_everywhere {
                                        p.everywhere = false;
                                    }
                                }
                            });
                        }),
                )
                .child(
                    button(if is_enabled { "On" } else { "Off" })
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| {
                            app_en.update_settings(|s| {
                                if let Some(p) = s.ai.profiles.iter_mut().find(|x| x.id == pid_en) {
                                    p.enabled = !p.enabled;
                                }
                            });
                        }),
                ),
        );
    }

    let presets_card = col()
        .w_full()
        .p(18.0)
        .gap(12.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(section_header(
            "Writing presets",
            "Choose how Syll polishes your spoken words.",
        ))
        .child(presets_list);

    col()
        .w_full()
        .gap(20.0)
        .child(
            col()
                .gap(4.0)
                .child(text("AI editing").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Optional post-processing to turn spoken thoughts into clean prose.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(master_card)
        .child(providers_card)
        .child(presets_card)
}
