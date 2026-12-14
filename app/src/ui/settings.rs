//! Settings page: interactive shortcut recorder, Hold/Toggle recording style,
//! live microphone test meter, GPU & idle controls, pill behavior, and privacy defaults.
use crate::{
    state::{Action, AppHandle, Snapshot},
    ui::{setting_row, shortcut_keycaps},
    updater::{CURRENT_VERSION, UpdateStatus},
};
use std::sync::atomic::Ordering;
use velt::prelude::*;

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

const IDLE_CHOICES: &[(u64, &str)] = &[
    (0, "Always"),
    (5, "5 min"),
    (15, "15 min"),
    (30, "30 min"),
];

/// Begins live keyboard shortcut capture (both hardware-level single-modifier polling for
/// Right Option, Left Option, Right Cmd, Fn, Caps Lock, AND Velt KeyEvent fallback).
pub fn start_shortcut_capture(app: &AppHandle) {
    app.shortcut_error.set(None);
    app.capturing_shortcut.set(true);
    app.send(Action::StartShortcutCapture);
}

/// Cancels live keyboard shortcut capture and restores the saved global shortcut.
pub fn cancel_shortcut_capture(app: &AppHandle) {
    app.capturing_shortcut.set(false);
    app.send(Action::StopShortcutCapture);
}

/// Consumes key presses while capturing so normal window actions / typing don't fire; actual
/// physical key recording (including Right Option / Left Option / Fn / combos) is handled at
/// hardware level in the controller, with KeyEvent acting as an instant fallback on Linux/tests.
pub fn handle_shortcut_capture_key(app: &AppHandle, ev: &KeyEvent) -> bool {
    let capturing = app.capturing_shortcut.get() || app.snapshot.with(|s| s.capturing_shortcut);
    if !capturing {
        return false;
    }
    if ev.repeat {
        return true;
    }

    let no_mods = !ev.modifiers.ctrl && !ev.modifiers.alt && !ev.modifiers.shift && !ev.modifiers.cmd;
    if ev.key == Key::Escape && no_mods {
        app.shortcut_error.set(None);
        cancel_shortcut_capture(app);
        return true;
    }

    // On Linux where hardware polling isn't active, commit immediately from KeyEvent.
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(accel) = key_event_to_accelerator(ev) {
            app.shortcut_error.set(None);
            app.capturing_shortcut.set(false);
            app.send(Action::StopShortcutCapture);
            app.send(Action::SetShortcut(accel));
        }
    }
    true
}

/// Converts a Velt `KeyEvent` into a canonical global-hotkey accelerator string
/// (e.g. `"Alt+Space"`, `"Cmd+Shift+D"`, `"F9"`). Bare non-function keys without modifiers
/// return `None` so users cannot accidentally hijack normal typing system-wide.
pub fn key_event_to_accelerator(ev: &KeyEvent) -> Option<String> {
    let key_token = match &ev.key {
        Key::Space => "Space".to_string(),
        Key::Enter => "Enter".to_string(),
        Key::Tab => "Tab".to_string(),
        Key::Backspace => "Backspace".to_string(),
        Key::Delete => "Delete".to_string(),
        Key::Up => "Up".to_string(),
        Key::Down => "Down".to_string(),
        Key::Left => "Left".to_string(),
        Key::Right => "Right".to_string(),
        Key::Home => "Home".to_string(),
        Key::End => "End".to_string(),
        Key::PageUp => "PageUp".to_string(),
        Key::PageDown => "PageDown".to_string(),
        Key::F(n) if (1..=24).contains(n) => format!("F{n}"),
        Key::Char(s) => normalize_char_key(s)?,
        Key::Escape | Key::Other | Key::F(_) => return None,
    };

    let is_function_key = matches!(ev.key, Key::F(_));
    let has_modifier =
        ev.modifiers.ctrl || ev.modifiers.alt || ev.modifiers.shift || ev.modifiers.cmd;
    if !is_function_key && !has_modifier {
        return None;
    }

    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if ev.modifiers.ctrl {
        parts.push("Ctrl");
    }
    if ev.modifiers.alt {
        parts.push("Alt");
    }
    if ev.modifiers.shift {
        parts.push("Shift");
    }
    if ev.modifiers.cmd {
        parts.push("Cmd");
    }
    parts.push(&key_token);
    Some(parts.join("+"))
}

/// Maps `Key::Char` to a canonical uppercase ASCII key (`A`–`Z`, `0`–`9`), including common macOS
/// Option-key dead/composed characters (e.g. `Option+D` producing `∂` → `"D"`).
fn normalize_char_key(raw: &str) -> Option<String> {
    let mut chars = raw.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if ch == ' ' {
        return Some("Space".into());
    }
    if ch.is_ascii_alphanumeric() {
        return Some(ch.to_ascii_uppercase().to_string());
    }
    // Common macOS US/DE Option+Letter outputs when Alt/Option is held.
    let mapped = match ch {
        'å' | 'Å' => 'A',
        '∫' | 'ı' => 'B',
        'ç' | 'Ç' => 'C',
        '∂' | 'Î' => 'D',
        '´' | '€' => 'E',
        'ƒ' | 'Ï' => 'F',
        '©' | '˝' => 'G',
        '˙' | 'Ó' => 'H',
        'ˆ' | '⁄' => 'I',
        '∆' | 'Ô' => 'J',
        '˚' | '' => 'K',
        '¬' | 'Ò' => 'L',
        'µ' | 'Â' => 'M',
        '˜' => 'N',
        'ø' | 'Ø' => 'O',
        'π' | '∏' => 'P',
        'œ' | 'Œ' | '«' => 'Q',
        '®' | '‰' => 'R',
        'ß' | 'Í' | '‚' => 'S',
        '†' | 'ˇ' => 'T',
        '¨' => 'U',
        '√' | '◊' => 'V',
        '∑' | '„' => 'W',
        '≈' | '˛' => 'X',
        '¥' | 'Á' => 'Y',
        'Ω' | '¸' => 'Z',
        _ => return None,
    };
    Some(mapped.to_string())
}

pub fn view(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let s = &snap.settings;
    let capturing = snap.capturing_shortcut || app.capturing_shortcut.get();
    let sc_error = app.shortcut_error.get();

    // Recording style segmented: 0 = Hold, 1 = Toggle
    let style_idx = if s.toggle { 1 } else { 0 };
    let style_sig = use_state(|| style_idx);
    if style_sig.get() != style_idx {
        style_sig.set(style_idx);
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

    // Keep model loaded segmented
    let idle_idx = IDLE_CHOICES
        .iter()
        .position(|(mins, _)| *mins == s.idle_minutes)
        .unwrap_or(1);
    let idle_sig = use_state(|| idle_idx);
    if idle_sig.get() != idle_idx {
        idle_sig.set(idle_idx);
    }
    let idle_labels: Vec<&str> = IDLE_CHOICES.iter().map(|(_, lbl)| *lbl).collect();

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
    let gpu_sig = synced_bool(s.gpu);
    let live_sig = synced_bool(s.live_preview);
    let overlay_sig = synced_bool(s.overlay);
    let paste_sig = synced_bool(s.paste);
    let clip_sig = synced_bool(s.restore_clipboard);
    let sounds_sig = synced_bool(s.sounds);
    let history_sig = synced_bool(s.history);
    let learn_sig = synced_bool(s.learn);
    let auto_update_sig = synced_bool(s.auto_update);
    let autostart_sig = synced_bool(os::autostart_enabled());

    let app_sc_start = app.clone();
    let app_sc_cancel = app.clone();
    let app_style = app.clone();
    let app_lang = app.clone();
    let app_mic = app.clone();
    let app_mic_test = app.clone();
    let app_mic_refresh = app.clone();
    let mic_options_cb = mic_options.clone();
    let app_gpu = app.clone();
    let app_idle = app.clone();
    let app_pos = app.clone();
    let app_live = app.clone();
    let app_overlay = app.clone();
    let app_paste = app.clone();
    let app_clip = app.clone();
    let app_sounds = app.clone();
    let app_hist = app.clone();
    let app_learn = app.clone();
    let app_auto_upd = app.clone();
    let app_upd_btn = app.clone();
    let app_auto = app.clone();
    let data_dir = snap.data_root.clone();

    // Vorto-style interactive shortcut recorder control
    let shortcut_control: Element = if capturing {
        let preview_label = if snap.capture_preview.is_empty() {
            row()
                .gap(8.0)
                .items_center()
                .child(
                    div()
                        .size(7.0, 7.0)
                        .rounded_full()
                        .bg(Color::rgb(0.957, 0.247, 0.369))
                        .pulse(),
                )
                .child(
                    text("Press any key (e.g. Right Option)…")
                        .font_size(12.5)
                        .weight(500)
                        .color(t.foreground),
                )
        } else {
            shortcut_keycaps(&snap.capture_preview.join("+"))
        };
        row()
            .gap(8.0)
            .items_center()
            .child(
                row()
                    .px(12.0)
                    .py(6.0)
                    .gap(8.0)
                    .rounded_full()
                    .bg(Color::rgba(0.882, 0.114, 0.282, 0.14))
                    .border(1.2, Color::rgba(0.957, 0.247, 0.369, 0.78))
                    .items_center()
                    .test_id("shortcut-capture-pill")
                    .child(preview_label),
            )
            .child(
                button_ghost("Cancel")
                    .px(10.0)
                    .py(4.0)
                    .font_size(12.0)
                    .test_id("btn-shortcut-cancel")
                    .on_click(move |_| cancel_shortcut_capture(&app_sc_cancel)),
            )
    } else {
        row()
            .gap(10.0)
            .items_center()
            .child(shortcut_keycaps(&s.shortcut))
            .child(
                button("Change")
                    .px(11.0)
                    .py(4.0)
                    .font_size(12.0)
                    .test_id("btn-shortcut-change")
                    .on_click(move |_| start_shortcut_capture(&app_sc_start)),
            )
    };

    let shortcut_desc = if let Some(err) = sc_error {
        err
    } else if capturing {
        "Press Right Option, Left Option, Right Cmd, Fn, F1–F20, or any combo — release to save.".into()
    } else {
        "Trigger dictation from any app. Supports Right Option, Fn, F-keys, or any combo.".into()
    };

    // Live microphone test meter bar (animated at 60 FPS while Testing)
    let mic_testing = snap.mic_testing;
    let mic_level_arc = app.audio_level.clone();
    let mic_meter: Option<Element> = mic_testing.then(|| {
        let lvl = mic_level_arc.clone();
        let track_bg = t.secondary;
        row()
            .gap(8.0)
            .items_center()
            .pt(4.0)
            .child(
                canvas(move |c| {
                    let level = f32::from_bits(lvl.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                    let r = Rect::new(0.0, 0.0, c.width(), c.height());
                    let rad = c.height() * 0.5;
                    c.fill(r, rad, track_bg);
                    let fill_w = (c.width() * level).max(if level > 0.01 { c.height() } else { 0.0 });
                    if fill_w > 0.5 {
                        c.fill(
                            Rect::new(0.0, 0.0, fill_w, c.height()),
                            rad,
                            Color::rgb(0.133, 0.773, 0.369),
                        );
                    }
                    c.request_frame();
                })
                .w(190.0)
                .h(6.0),
            )
            .child(
                text("Speak now…")
                    .font_size(11.5)
                    .color(t.muted_foreground),
            )
    });

    let mic_row = row()
        .w_full()
        .py(12.0)
        .gap(16.0)
        .items_center()
        .border_b(HAIRLINE, t.border)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text("Microphone").font_size(13.5).weight(500))
                .child(
                    text("Audio is resampled to 16 kHz mono locally and never uploaded.")
                        .font_size(12.0)
                        .color(t.muted_foreground),
                )
                .child_opt(mic_meter),
        )
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    if mic_testing {
                        button_primary("Stop")
                    } else {
                        button("Test")
                    }
                    .px(10.0)
                    .py(4.0)
                    .font_size(12.0)
                    .test_id("btn-mic-test")
                    .on_click(move |_| app_mic_test.send(Action::TestMicrophone(!mic_testing))),
                )
                .child(
                    select(&mic_refs, mic_sig)
                        .w(210.0)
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
                        .px(8.0)
                        .py(4.0)
                        .font_size(12.0)
                        .on_click(move |_| app_mic_refresh.send(Action::RefreshMicrophones)),
                ),
        );

    let style_desc = if s.toggle {
        "Press once to start listening, press again to stop and insert."
    } else {
        "Hold your shortcut while you speak; release to stop and insert."
    };

    let dictation_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            "Dictation shortcut",
            &shortcut_desc,
            shortcut_control,
        ))
        .child(setting_row(
            "Recording style",
            style_desc,
            segmented(&["Hold", "Toggle"], style_sig)
                .test_id("segmented-recording-style")
                .on_change(move |_| {
                    let is_toggle = style_sig.get() == 1;
                    app_style.update_settings(|cfg| cfg.toggle = is_toggle);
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
        .child(mic_row)
        .child(setting_row(
            if cfg!(target_os = "macos") {
                "Use Apple Silicon Metal GPU"
            } else {
                "Use graphics card"
            },
            "Accelerates Whisper models on GPU. Parakeet runs fast on CPU/ONNX.",
            switch(gpu_sig)
                .test_id("switch-gpu")
                .on_change(move |_| {
                    let v = gpu_sig.get();
                    app_gpu.update_settings(|cfg| cfg.gpu = v);
                }),
        ))
        .child(setting_row(
            "Keep model loaded",
            "Unload the local voice model after inactivity to save memory.",
            segmented(&idle_labels, idle_sig)
                .test_id("segmented-idle-minutes")
                .on_change(move |_| {
                    let mins = IDLE_CHOICES[idle_sig.get()].0;
                    app_idle.update_settings(|cfg| cfg.idle_minutes = mins);
                }),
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

    let update_status_text = match snap.update.status {
        UpdateStatus::Idle => "Open source · Zero telemetry · Automatic GitHub Releases updater.".into(),
        UpdateStatus::Checking => "Checking GitHub Releases for updates…".into(),
        UpdateStatus::UpToDate => format!("You have the latest version (v{CURRENT_VERSION})."),
        UpdateStatus::Available => format!("Version v{} is available.", snap.update.version),
        UpdateStatus::Downloading => {
            if snap.update.progress >= 0.0 {
                format!(
                    "Downloading v{} · {}%",
                    snap.update.version,
                    (snap.update.progress * 100.0).round() as u32
                )
            } else {
                format!("Downloading v{}…", snap.update.version)
            }
        }
        UpdateStatus::Ready => format!("Version v{} is downloaded and ready to install.", snap.update.version),
        UpdateStatus::Installing => "Installing update and restarting Syll…".into(),
        UpdateStatus::Error => {
            if snap.update.error.is_empty() {
                "Could not check for updates. Try again shortly.".into()
            } else {
                snap.update.error.clone()
            }
        }
    };

    let update_btn: Element = match snap.update.status {
        UpdateStatus::Ready => button_primary("Restart to update")
            .px(11.0)
            .py(4.0)
            .font_size(12.0)
            .test_id("btn-install-update")
            .on_click(move |_| app_upd_btn.send(Action::InstallUpdate)),
        UpdateStatus::Available => button_primary("Download update")
            .px(11.0)
            .py(4.0)
            .font_size(12.0)
            .test_id("btn-download-update")
            .on_click(move |_| app_upd_btn.send(Action::DownloadUpdate)),
        UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Installing => {
            button("Working…")
                .px(11.0)
                .py(4.0)
                .font_size(12.0)
                .disabled(true)
        }
        UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Error => {
            button("Check for updates")
                .px(11.0)
                .py(4.0)
                .font_size(12.0)
                .test_id("btn-check-updates")
                .on_click(move |_| app_upd_btn.send(Action::CheckForUpdates))
        }
    };

    let app_card = col()
        .w_full()
        .px(18.0)
        .py(4.0)
        .radius(10.0)
        .bg(t.card)
        .hairline(t.border)
        .child(setting_row(
            &format!("Syll v{CURRENT_VERSION}"),
            &update_status_text,
            update_btn,
        ))
        .child(setting_row(
            "Update automatically",
            "Download new GitHub Releases in the background; you choose when to restart.",
            switch(auto_update_sig)
                .test_id("switch-auto-update")
                .on_change(move |_| {
                    let v = auto_update_sig.get();
                    app_auto_upd.update_settings(|cfg| cfg.auto_update = v);
                }),
        ))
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
                .px(10.0)
                .py(4.0)
                .font_size(12.0)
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
                    text("Record your own shortcut, tune recording style, microphone, pill behavior, and privacy defaults.")
                        .font_size(13.5)
                        .color(t.muted_foreground),
                ),
        )
        .child(section("Dictation & Audio", dictation_card))
        .child(section("Live Dictation Pill", pill_card))
        .child(section("Delivery & Privacy", behavior_card))
        .child(section("Application", app_card))
}

fn section(title: &str, card: Element) -> Element {
    col()
        .w_full()
        .gap(8.0)
        .child(
            text(title)
                .font_size(12.0)
                .weight(600)
                .color(theme().muted_foreground),
        )
        .child(card)
}

fn synced_bool(value: bool) -> Signal<bool> {
    let sig = use_state(|| value);
    if sig.get() != value {
        sig.set(value);
    }
    sig
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_ev(key: Key, modifiers: Modifiers) -> KeyEvent {
        KeyEvent {
            key,
            text: None,
            modifiers,
            repeat: false,
        }
    }

    #[test]
    fn converts_modifier_and_function_key_shortcuts() {
        let alt_space = key_ev(
            Key::Space,
            Modifiers {
                alt: true,
                ..Default::default()
            },
        );
        assert_eq!(key_event_to_accelerator(&alt_space).as_deref(), Some("Alt+Space"));

        let cmd_shift_d = key_ev(
            Key::Char("d".into()),
            Modifiers {
                cmd: true,
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(
            key_event_to_accelerator(&cmd_shift_d).as_deref(),
            Some("Shift+Cmd+D")
        );

        let mac_opt_d = key_ev(
            Key::Char("∂".into()),
            Modifiers {
                alt: true,
                ..Default::default()
            },
        );
        assert_eq!(key_event_to_accelerator(&mac_opt_d).as_deref(), Some("Alt+D"));

        let f9 = key_ev(Key::F(9), Modifiers::default());
        assert_eq!(key_event_to_accelerator(&f9).as_deref(), Some("F9"));

        let bare_letter = key_ev(Key::Char("a".into()), Modifiers::default());
        assert_eq!(key_event_to_accelerator(&bare_letter), None);
    }
}
