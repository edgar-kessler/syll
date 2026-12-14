//! Settings page: global shortcut, microphone, language, pill position & overlay,
//! audio cues, clipboard restoration, theme, and launch at login.
use crate::{
    state::{Action, AppHandle, Snapshot},
    ui::setting_row,
};
use velt::prelude::*;

const SHORTCUT_CHOICES: &[&str] = &[
    "Alt+Space",
    "CmdOrCtrl+Shift+Space",
    "CmdOrCtrl+Alt+Space",
    "Alt+D",
    "F9",
];

const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Auto-detect"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pt", "Português"),
];

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let s = &snap.settings;

    // Shortcut select
    let sc_idx = SHORTCUT_CHOICES
        .iter()
        .position(|&x| x.eq_ignore_ascii_case(&s.shortcut))
        .unwrap_or(0);
    let sc_sig = use_state(|| sc_idx);
    if sc_sig.get() != sc_idx {
        sc_sig.set(sc_idx);
    }

    // Language select
    let lang_idx = LANGUAGES
        .iter()
        .position(|(code, _)| *code == s.language)
        .unwrap_or(0);
    let lang_sig = use_state(|| lang_idx);
    if lang_sig.get() != lang_idx {
        lang_sig.set(lang_idx);
    }
    let lang_labels: Vec<&str> = LANGUAGES.iter().map(|(_, name)| *name).collect();

    // Microphone select
    let mut mic_options: Vec<String> = vec!["System default".into()];
    mic_options.extend(snap.microphones.iter().cloned());
    let mic_idx = if s.microphone.is_empty() {
        0
    } else {
        mic_options
            .iter()
            .position(|m| m == &s.microphone)
            .unwrap_or(0)
    };
    let mic_sig = use_state(|| mic_idx);
    if mic_sig.get() != mic_idx {
        mic_sig.set(mic_idx);
    }
    let mic_refs: Vec<&str> = mic_options.iter().map(String::as_str).collect();

    // Pill position segmented
    let pos_idx = if s.hud_position == "top" { 1 } else { 0 };
    let pos_sig = use_state(|| pos_idx);
    if pos_sig.get() != pos_idx {
        pos_sig.set(pos_idx);
    }

    // Booleans
    let live_sig = synced_bool(s.live_preview);
    let overlay_sig = synced_bool(s.overlay);
    let paste_sig = synced_bool(s.paste);
    let clip_sig = synced_bool(s.restore_clipboard);
    let sounds_sig = synced_bool(s.sounds);
    let history_sig = synced_bool(s.history);
    let learn_sig = synced_bool(s.learn);
    let autostart_sig = synced_bool(os::autostart_enabled());

    let app_sc = app.clone();
    let app_lang = app.clone();
    let app_mic = app.clone();
    let app_mic_refresh = app.clone();
    let mic_options_cb = mic_options.clone();
    let app_pos = app.clone();
    let app_live = app.clone();
    let app_overlay = app.clone();
    let app_paste = app.clone();
    let app_clip = app.clone();
    let app_sounds = app.clone();
    let app_hist = app.clone();
    let app_learn = app.clone();
    let app_auto = app.clone();
    let data_dir = snap.data_root.clone();

    let dictation_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Global shortcut",
            "Trigger dictation from any application.",
            select(SHORTCUT_CHOICES, sc_sig)
                .w(210.0)
                .test_id("select-shortcut")
                .on_change(move |_| {
                    let chosen = SHORTCUT_CHOICES[sc_sig.get()];
                    let _ = os::global_shortcut(chosen, {
                        let a = app_sc.clone();
                        move || a.send(Action::ToggleDictation)
                    });
                    app_sc.send(Action::SetShortcut(chosen.into()));
                }),
        ))
        .child(setting_row(
            "Language",
            "Parakeet Ultra and Whisper detect the language automatically.",
            select(&lang_labels, lang_sig)
                .w(180.0)
                .test_id("select-language")
                .on_change(move |_| {
                    let code = LANGUAGES[lang_sig.get()].0.to_string();
                    app_lang.update_settings(|cfg| cfg.language = code);
                }),
        ))
        .child(setting_row(
            "Microphone",
            "Audio is resampled to 16 kHz mono locally and never uploaded.",
            row()
                .gap(8.0)
                .items_center()
                .child(
                    select(&mic_refs, mic_sig)
                        .w(220.0)
                        .test_id("select-microphone")
                        .on_change(move |_| {
                            let idx = mic_sig.get();
                            let name = if idx == 0 {
                                String::new()
                            } else {
                                mic_options_cb.get(idx).cloned().unwrap_or_default()
                            };
                            app_mic.update_settings(|cfg| cfg.microphone = name);
                        }),
                )
                .child(
                    button_ghost("Refresh")
                        .px(10.0).py(4.0).font_size(12.0)
                        .on_click(move |_| app_mic_refresh.send(Action::RefreshMicrophones)),
                ),
        ));

    let pill_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Floating dictation pill",
            "Show the always-on-top live capsule while speaking into other apps.",
            switch(overlay_sig)
                .test_id("switch-overlay")
                .on_change(move |_| {
                    let v = overlay_sig.get();
                    app_overlay.update_settings(|cfg| cfg.overlay = v);
                }),
        ))
        .child(setting_row(
            "Live transcription in pill",
            "Stream recognized words into the expanding capsule as you speak.",
            switch(live_sig)
                .test_id("switch-live-preview")
                .on_change(move |_| {
                    let v = live_sig.get();
                    app_live.update_settings(|cfg| cfg.live_preview = v);
                }),
        ))
        .child(setting_row(
            "Pill position",
            "Pin the floating pill above the Dock / taskbar or near the top edge.",
            segmented(&["Bottom", "Top"], pos_sig)
                .test_id("segmented-pill-pos")
                .on_change(move |_| {
                    let pos = if pos_sig.get() == 1 { "top" } else { "bottom" };
                    app_pos.update_settings(|cfg| cfg.hud_position = pos.into());
                }),
        ))
        .child(setting_row(
            "Sound cues",
            "Play subtle start, stop, and completion chimes.",
            switch(sounds_sig)
                .test_id("switch-sounds")
                .on_change(move |_| {
                    let v = sounds_sig.get();
                    app_sounds.update_settings(|cfg| cfg.sounds = v);
                }),
        ));

    let behavior_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Insert into active app",
            "Automatically paste recognized text where your cursor was when dictation began.",
            switch(paste_sig)
                .test_id("switch-paste")
                .on_change(move |_| {
                    let v = paste_sig.get();
                    app_paste.update_settings(|cfg| cfg.paste = v);
                }),
        ))
        .child(setting_row(
            "Restore clipboard after paste",
            "Put your previous plain-text clipboard back once the dictation lands.",
            switch(clip_sig)
                .test_id("switch-restore-clipboard")
                .on_change(move |_| {
                    let v = clip_sig.get();
                    app_clip.update_settings(|cfg| cfg.restore_clipboard = v);
                }),
        ))
        .child(setting_row(
            "Save dictation history",
            "Keep the last 100 dictations locally on disk so you can copy or correct them.",
            switch(history_sig)
                .test_id("switch-history")
                .on_change(move |_| {
                    let v = history_sig.get();
                    app_hist.update_settings(|cfg| cfg.history = v);
                }),
        ))
        .child(setting_row(
            "Learn from corrections",
            "Remember words you fix in History and bias local recognition toward them.",
            switch(learn_sig)
                .test_id("switch-learn")
                .on_change(move |_| {
                    let v = learn_sig.get();
                    app_learn.update_settings(|cfg| cfg.learn = v);
                }),
        ));

    let app_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Appearance",
            "Follow your system appearance or pin Light / Dark mode.",
            theme_switcher().test_id("settings-theme-switcher"),
        ))
        .child(setting_row(
            "Launch at login",
            "Start Syll quietly in the menu bar / tray when you sign in.",
            switch(autostart_sig)
                .test_id("switch-autostart")
                .on_change(move |_| {
                    let v = autostart_sig.get();
                    let _ = os::set_autostart(v);
                    app_auto.update_settings(|cfg| cfg.autostart = v);
                }),
        ))
        .child(setting_row(
            "Data folder",
            &snap.data_root,
            button("Open folder")
                .px(10.0).py(4.0).font_size(12.0)
                .on_click(move |_| os::open_path(&data_dir)),
        ));

    col()
        .w_full()
        .gap(20.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Settings").font_size(26.0).weight(650).tracking(-0.025))
                .child(
                    text("Tune shortcuts, microphone, pill behavior, and privacy defaults.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(dictation_card)
        .child(pill_card)
        .child(behavior_card)
        .child(app_card)
}

fn synced_bool(current: bool) -> Signal<bool> {
    let sig = use_state(|| current);
    if sig.get() != current {
        sig.set(current);
    }
    sig
}
