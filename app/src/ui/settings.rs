//! Settings, laid out like T3 Code's: a sidebar of grouped sections with search, and one page
//! per section made of titled groups of rows (title and description left, control right).
use crate::{
    pill,
    state::{Action, AppHandle, PillMode, PillState, SettingsTab, Snapshot},
    ui::{
        apply_theme, brand_tile, leave_settings, shortcut_keycaps, sidebar_frame, sidebar_heading,
        sidebar_item, CRIMSON,
    },
    updater::{UpdateStatus, CURRENT_VERSION, RELEASES_PAGE},
};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use velt::prelude::*;

const WEBSITE: &str = "https://syll.edgarkessler.de";
const SOURCE: &str = "https://github.com/edgar-kessler/syll";

/// Words per minute offered for "Typing speed" (Stats uses it for time saved).
const TYPING_SPEEDS: &[u32] = &[30, 40, 60, 80];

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

const IDLE_CHOICES: &[(u64, &str)] = &[(0, "Always"), (5, "5 min"), (15, "15 min"), (30, "30 min")];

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

    let no_mods =
        !ev.modifiers.ctrl && !ev.modifiers.alt && !ev.modifiers.shift && !ev.modifiers.cmd;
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

// ───────────────────────────── Sidebar ─────────────────────────────

thread_local! {
    /// What is typed into the settings search (kept while Settings is open).
    static QUERY: RefCell<Option<Signal<String>>> = const { RefCell::new(None) };
}

fn search_query() -> Signal<String> {
    QUERY.with(|q| {
        *q.borrow_mut()
            .get_or_insert_with(|| Signal::new(String::new()))
    })
}

/// Clears the settings search; `true` if there was something to clear.
pub fn clear_search() -> bool {
    let q = search_query();
    let had = !q.with(|v| v.is_empty());
    if had {
        q.set(String::new());
    }
    had
}

/// Leaving Settings (or a section): stop a running shortcut capture or microphone test.
pub fn on_leave(app: &AppHandle) {
    leave_section(app);
    clear_search();
}

fn leave_section(app: &AppHandle) {
    if app.capturing_shortcut.get() || app.snapshot.with(|s| s.capturing_shortcut) {
        cancel_shortcut_capture(app);
    }
    if app.snapshot.with(|s| s.mic_testing) {
        app.send(Action::TestMicrophone(false));
    }
}

fn open_section(app: &AppHandle, tab: SettingsTab) {
    if app.settings_tab.get() != tab {
        leave_section(app);
    }
    app.settings_tab.set(tab);
}

fn tab_icon(tab: SettingsTab) -> Icon {
    match tab {
        SettingsTab::General => lucide::settings_2(),
        SettingsTab::Microphone => lucide::mic(),
        SettingsTab::Pill => lucide::pill(),
        SettingsTab::Typing => lucide::text_cursor_input(),
        SettingsTab::Appearance => lucide::palette(),
        SettingsTab::Updates => lucide::download(),
        SettingsTab::About => lucide::info(),
    }
}

/// Everything the search can find: row title, extra words people might type, and its page.
const SEARCH_INDEX: &[(&str, &str, SettingsTab)] = &[
    (
        "Dictation shortcut",
        "hotkey key keyboard trigger option fn",
        SettingsTab::General,
    ),
    (
        "Recording style",
        "hold toggle push to talk press",
        SettingsTab::General,
    ),
    (
        "Language",
        "english deutsch german auto detect",
        SettingsTab::General,
    ),
    (
        "GPU acceleration",
        "metal graphics card speed performance",
        SettingsTab::General,
    ),
    (
        "Keep model loaded",
        "memory idle unload ram",
        SettingsTab::General,
    ),
    (
        "Launch at login",
        "startup autostart boot menu bar tray",
        SettingsTab::General,
    ),
    (
        "Input device",
        "microphone mic headset audio",
        SettingsTab::Microphone,
    ),
    (
        "Test microphone",
        "level meter check hear",
        SettingsTab::Microphone,
    ),
    (
        "Sound cues",
        "sounds chime click audio feedback",
        SettingsTab::Microphone,
    ),
    (
        "Show the pill",
        "overlay hud indicator capsule floating",
        SettingsTab::Pill,
    ),
    (
        "Live transcription",
        "preview words streaming",
        SettingsTab::Pill,
    ),
    (
        "Position",
        "pill top bottom screen dock taskbar",
        SettingsTab::Pill,
    ),
    ("Preview the pill", "demo try test", SettingsTab::Pill),
    (
        "Insert into the active app",
        "paste type cursor",
        SettingsTab::Typing,
    ),
    ("Restore clipboard", "clipboard copy", SettingsTab::Typing),
    (
        "Add a space after each dictation",
        "spacing append sentence",
        SettingsTab::Typing,
    ),
    (
        "Typing speed",
        "wpm words per minute stats time saved",
        SettingsTab::Typing,
    ),
    (
        "Save dictation history",
        "history privacy log",
        SettingsTab::Typing,
    ),
    (
        "Learn from corrections",
        "vocabulary learn fix words",
        SettingsTab::Typing,
    ),
    (
        "Theme",
        "dark light system appearance mode colour color",
        SettingsTab::Appearance,
    ),
    (
        "Check for updates",
        "version upgrade release new",
        SettingsTab::Updates,
    ),
    (
        "Update automatically",
        "auto update background download",
        SettingsTab::Updates,
    ),
    (
        "Release notes",
        "changelog changes github",
        SettingsTab::Updates,
    ),
    ("Website", "home page site", SettingsTab::About),
    (
        "Source code",
        "github open source license mit",
        SettingsTab::About,
    ),
    (
        "Data folder",
        "files storage location history settings",
        SettingsTab::About,
    ),
];

fn search(query: &str) -> Vec<(&'static str, SettingsTab)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    SEARCH_INDEX
        .iter()
        .filter(|(title, keywords, tab)| {
            let hay = format!("{title} {keywords} {}", tab.label()).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .map(|(title, _, tab)| (*title, *tab))
        .take(8)
        .collect()
}

/// The settings sidebar: back, search, and the sections in their groups.
pub fn sidebar(app: &AppHandle, _snap: &Snapshot, current: SettingsTab) -> Element {
    let t = theme();
    let query = search_query();
    let q = query.get();
    let results = search(&q);
    let searching = !q.trim().is_empty();

    let app_back = app.clone();
    let back = row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(7.0)
        .color(t.sidebar_foreground.fade(0.7))
        .transition(Spring::SNAPPY)
        .hover(move |v| {
            v.bg(t.sidebar_accent.fade(0.65))
                .color(t.sidebar_foreground)
        })
        .cursor(Cursor::Pointer)
        .test_id("settings-back")
        .on_click(move |_| leave_settings(&app_back))
        .child(icon(lucide::arrow_left()).icon_size(15.0))
        .child(text("Back to app").font_size(13.0).weight(460));

    let search_box = row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(7.0)
        .bg(t.sidebar_accent.fade(0.55))
        .hairline(t.sidebar_border.fade(0.6))
        .child(
            icon(lucide::search())
                .icon_size(14.0)
                .color(t.sidebar_foreground.fade(0.5)),
        )
        .child(
            raw_input(query, "Search settings".into())
                .grow(1.0)
                .h_full()
                .font_size(12.5)
                .test_id("settings-search"),
        )
        .when(searching, |r| {
            r.child(
                row()
                    .size(18.0, 18.0)
                    .center()
                    .radius(5.0)
                    .color(t.sidebar_foreground.fade(0.6))
                    .hover(move |v| v.bg(t.sidebar_accent).color(t.sidebar_foreground))
                    .cursor(Cursor::Pointer)
                    .test_id("settings-search-clear")
                    .on_click(move |_| {
                        clear_search();
                    })
                    .child(icon(Icon::X).icon_size(11.0)),
            )
        });

    let mut body = col()
        .w_full()
        .px(8.0)
        .pt(4.0)
        .gap(2.0)
        .child(back)
        .child(div().h(6.0))
        .child(search_box)
        .child(div().h(10.0));

    if searching {
        if results.is_empty() {
            body = body.child(
                row().w_full().py(18.0).justify(Justify::Center).child(
                    text("No settings found")
                        .font_size(12.0)
                        .color(t.sidebar_foreground.fade(0.5)),
                ),
            );
        }
        for (i, (title, tab)) in results.into_iter().enumerate() {
            let app_c = app.clone();
            let hover_bg = t.sidebar_accent.fade(0.65);
            body = body.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .gap(9.0)
                    .items_center()
                    .radius(7.0)
                    .transition(Spring::SNAPPY)
                    .hover(move |v| v.bg(hover_bg))
                    .cursor(Cursor::Pointer)
                    .test_id(format!("settings-result-{i}"))
                    .on_click(move |_| {
                        open_section(&app_c, tab);
                        clear_search();
                    })
                    .child(
                        icon(tab_icon(tab))
                            .icon_size(15.0)
                            .color(t.sidebar_foreground.fade(0.6)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(1.0)
                            .child(text(title).font_size(13.0).weight(500).truncate())
                            .child(
                                text(tab.label())
                                    .font_size(11.0)
                                    .color(t.sidebar_foreground.fade(0.5))
                                    .truncate(),
                            ),
                    ),
            );
        }
    } else {
        for (heading, tabs) in SettingsTab::GROUPS {
            let mut group = col()
                .w_full()
                .gap(1.0)
                .pb(12.0)
                .child(sidebar_heading(heading));
            for &tab in tabs.iter() {
                let app_c = app.clone();
                group = group.child(sidebar_item(
                    tab_icon(tab),
                    tab.label(),
                    tab == current,
                    &format!("settings-nav-{}", tab.slug()),
                    move || open_section(&app_c, tab),
                ));
            }
            body = body.child(group);
        }
    }

    let footer = row()
        .w_full()
        .px(16.0)
        .pt(8.0)
        .pb(12.0)
        .gap(6.0)
        .items_center()
        .child(
            text(format!("Syll {CURRENT_VERSION}"))
                .font_size(11.5)
                .color(t.sidebar_foreground.fade(0.45))
                .tabular(),
        );

    sidebar_frame(body, footer)
}

// ───────────────────────────── Building blocks ─────────────────────────────

/// Page heading: a small "Settings" breadcrumb, the section title and what it covers.
fn page_head(title: &str, description: &str) -> Element {
    let t = theme();
    col()
        .w_full()
        .gap(4.0)
        .px(4.0)
        .child(
            text("Settings")
                .font_size(12.0)
                .weight(500)
                .color(t.muted_foreground.fade(0.85)),
        )
        .child(text(title).font_size(22.0).weight(650).tracking(-0.02))
        .when(!description.is_empty(), |c| {
            c.child(
                text(description)
                    .font_size(13.0)
                    .line_height(1.45)
                    .color(t.muted_foreground),
            )
        })
}

/// A titled section: heading and optional description above its content.
fn section(title: &str, description: &str, body: Element) -> Element {
    let t = theme();
    col()
        .w_full()
        .gap(10.0)
        .child(
            col()
                .w_full()
                .px(4.0)
                .gap(3.0)
                .child(text(title).font_size(14.0).weight(600).tracking(-0.01))
                .when(!description.is_empty(), |c| {
                    c.child(
                        text(description)
                            .font_size(12.5)
                            .line_height(1.4)
                            .color(t.muted_foreground),
                    )
                }),
        )
        .child(body)
}

/// Rows grouped on one rounded surface, divided by hairlines.
fn group(rows: Vec<Element>) -> Element {
    let t = theme();
    let divider = t.border.fade(0.7);
    let mut card = col()
        .w_full()
        .radius(12.0)
        .bg(t.card.fade(if t.dark { 0.55 } else { 0.9 }))
        .hairline(t.border.fade(0.85))
        .shadows([
            Shadow {
                offset: Point::new(0.0, 1.0),
                blur: 2.0,
                spread: 0.0,
                color: Color::rgba(0.0, 0.0, 0.0, if t.dark { 0.18 } else { 0.04 }),
            },
            Shadow {
                offset: Point::ZERO,
                blur: 0.0,
                spread: 0.0,
                color: Color::TRANSPARENT,
            },
        ]);
    for (i, r) in rows.into_iter().enumerate() {
        card = card.child(if i == 0 {
            r
        } else {
            r.border_t(HAIRLINE, divider)
        });
    }
    card
}

/// One setting: title and description on the left, its control on the right.
fn item(title: &str, description: &str, control: Element) -> Element {
    item_with(title, description, control, None)
}

/// Like [`item`], with extra content under the description (a live meter, a note).
fn item_with(title: &str, description: &str, control: Element, extra: Option<Element>) -> Element {
    let t = theme();
    row()
        .w_full()
        .px(16.0)
        .py(13.0)
        .gap(28.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text(title).font_size(13.5).weight(500).color(t.foreground))
                .when(!description.is_empty(), |c| {
                    c.child(
                        text(description)
                            .font_size(12.0)
                            .line_height(1.45)
                            .color(t.muted_foreground),
                    )
                })
                .child_opt(extra),
        )
        .child(row().gap(8.0).items_center().child(control))
}

fn small(b: Element) -> Element {
    b.px(11.0).py(4.0).font_size(12.0)
}

fn synced_bool(value: bool) -> Signal<bool> {
    let sig = use_state(|| value);
    if sig.get() != value {
        sig.set(value);
    }
    sig
}

fn synced_index(value: usize) -> Signal<usize> {
    let sig = use_state(|| value);
    if sig.get() != value {
        sig.set(value);
    }
    sig
}

/// A switch bound to one boolean setting.
fn setting_switch(
    app: &AppHandle,
    value: bool,
    tid: &str,
    apply: impl Fn(&mut syll::data::Settings, bool) + 'static,
) -> Element {
    let sig = synced_bool(value);
    let app_c = app.clone();
    switch(sig).test_id(tid).on_change(move |_| {
        let v = sig.get();
        app_c.update_settings(|cfg| apply(cfg, v));
    })
}

// ───────────────────────────── Pages ─────────────────────────────

pub fn view(app: &AppHandle, snap: &Snapshot, tab: SettingsTab) -> Element {
    // Each section keeps its own control state, independent of the order sections are opened.
    let body = with_key(("settings", tab.slug()), || match tab {
        SettingsTab::General => general(app, snap),
        SettingsTab::Microphone => microphone(app, snap),
        SettingsTab::Pill => pill_page(app, snap),
        SettingsTab::Typing => typing(app, snap),
        SettingsTab::Appearance => appearance(app),
        SettingsTab::Updates => updates(app, snap),
        SettingsTab::About => about(snap),
    });
    body.test_id(format!("settings-page-{}", tab.slug()))
}

fn general(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let s = &snap.settings;
    let capturing = snap.capturing_shortcut || app.capturing_shortcut.get();
    let sc_error = app.shortcut_error.get();

    // Interactive shortcut recorder.
    let app_sc_start = app.clone();
    let app_sc_cancel = app.clone();
    let shortcut_control: Element = if capturing {
        let preview_label = if snap.capture_preview.is_empty() {
            row()
                .gap(8.0)
                .items_center()
                .child(div().size(7.0, 7.0).rounded_full().bg(CRIMSON).pulse())
                .child(
                    text("Press any key…")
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
                    .bg(CRIMSON.with_alpha(0.12))
                    .border(1.2, CRIMSON.with_alpha(0.75))
                    .items_center()
                    .test_id("shortcut-capture-pill")
                    .child(preview_label),
            )
            .child(
                small(button_ghost("Cancel"))
                    .test_id("btn-shortcut-cancel")
                    .on_click(move |_| cancel_shortcut_capture(&app_sc_cancel)),
            )
    } else {
        row()
            .gap(10.0)
            .items_center()
            .child(shortcut_keycaps(&s.shortcut))
            .child(
                small(button("Change"))
                    .test_id("btn-shortcut-change")
                    .on_click(move |_| start_shortcut_capture(&app_sc_start)),
            )
    };
    let shortcut_desc = if let Some(err) = sc_error {
        err
    } else if capturing {
        "Press Right Option, Fn, an F-key or any combination – release to save. Esc cancels.".into()
    } else {
        "Starts dictation from any app. Right Option, Fn, F-keys and combinations all work.".into()
    };

    let style_sig = synced_index(if s.toggle { 1 } else { 0 });
    let app_style = app.clone();
    let style_desc = if s.toggle {
        "Press once to start listening, press again to stop and insert."
    } else {
        "Hold the shortcut while you speak; let go to stop and insert."
    };

    let lang_sig = synced_index(
        LANGUAGES
            .iter()
            .position(|(code, _)| *code == s.language)
            .unwrap_or(0),
    );
    let lang_labels: Vec<&str> = LANGUAGES.iter().map(|(_, name)| *name).collect();
    let app_lang = app.clone();

    let idle_sig = synced_index(
        IDLE_CHOICES
            .iter()
            .position(|(mins, _)| *mins == s.idle_minutes)
            .unwrap_or(0),
    );
    let idle_labels: Vec<&str> = IDLE_CHOICES.iter().map(|(_, lbl)| *lbl).collect();
    let app_idle = app.clone();

    let autostart_sig = synced_bool(os::autostart_enabled());
    let app_auto = app.clone();

    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "General",
            "Your shortcut, how recording works, and how Syll turns speech into text.",
        ))
        .child(section(
            "Shortcut",
            "",
            group(vec![
                item("Dictation shortcut", &shortcut_desc, shortcut_control),
                item(
                    "Recording style",
                    style_desc,
                    segmented(&["Hold", "Toggle"], style_sig)
                        .test_id("segmented-recording-style")
                        .on_change(move |_| {
                            let is_toggle = style_sig.get() == 1;
                            app_style.update_settings(|cfg| cfg.toggle = is_toggle);
                        }),
                ),
            ]),
        ))
        .child(section(
            "Recognition",
            "Speech is recognized on this computer. Nothing is uploaded.",
            group(vec![
                item(
                    "Language",
                    "Auto-detect works for every model; pick one to skip detection.",
                    select(&lang_labels, lang_sig)
                        .w(176.0)
                        .test_id("select-language")
                        .on_change(move |_| {
                            let code = LANGUAGES[lang_sig.get()].0.to_string();
                            app_lang.update_settings(|cfg| cfg.language = code);
                        }),
                ),
                item(
                    if cfg!(target_os = "macos") {
                        "GPU acceleration"
                    } else {
                        "Use the graphics card"
                    },
                    if cfg!(target_os = "macos") {
                        "Runs Whisper models on the Apple Silicon GPU (Metal). Parakeet is fast on the CPU."
                    } else {
                        "Runs Whisper models on the GPU. Parakeet is fast on the CPU."
                    },
                    setting_switch(app, s.gpu, "switch-gpu", |cfg, v| cfg.gpu = v),
                ),
                item(
                    "Keep model loaded",
                    "Unload the voice model after a quiet while to free memory.",
                    segmented(&idle_labels, idle_sig)
                        .test_id("segmented-idle-minutes")
                        .on_change(move |_| {
                            let mins = IDLE_CHOICES[idle_sig.get()].0;
                            app_idle.update_settings(|cfg| cfg.idle_minutes = mins);
                        }),
                ),
            ]),
        ))
        .child(section(
            "System",
            "",
            group(vec![item(
                "Launch at login",
                if cfg!(target_os = "macos") {
                    "Start Syll quietly in the menu bar when you log in."
                } else {
                    "Start Syll quietly in the tray when you sign in."
                },
                switch(autostart_sig)
                    .test_id("switch-autostart")
                    .on_change(move |_| {
                        let v = autostart_sig.get();
                        let _ = os::set_autostart(v);
                        app_auto.update_settings(|cfg| cfg.autostart = v);
                    }),
            )]),
        ))
}

fn microphone(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let s = &snap.settings;

    let mut mic_options: Vec<String> = vec!["System default".into()];
    mic_options.extend(snap.microphones.iter().cloned());
    let mic_sig = synced_index(if s.microphone.is_empty() {
        0
    } else {
        mic_options
            .iter()
            .position(|m| m == &s.microphone)
            .unwrap_or(0)
    });
    let mic_refs: Vec<&str> = mic_options.iter().map(String::as_str).collect();
    let mic_options_cb = mic_options.clone();
    let app_mic = app.clone();
    let app_refresh = app.clone();
    let (hover_bg, hover_fg) = (t.accent, t.accent_foreground);

    let device_control = row()
        .gap(6.0)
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
            row()
                .size(30.0, 30.0)
                .center()
                .radius(7.0)
                .color(t.muted_foreground)
                .transition(Spring::SNAPPY)
                .hover(move |v| v.bg(hover_bg).color(hover_fg))
                .cursor(Cursor::Pointer)
                .tooltip("Look for microphones again")
                .test_id("btn-mic-refresh")
                .on_click(move |_| app_refresh.send(Action::RefreshMicrophones))
                .child(icon(lucide::refresh_cw()).icon_size(14.0)),
        );

    // Live level meter while the test runs (60 fps from the audio thread's level).
    let testing = snap.mic_testing;
    let level = app.audio_level.clone();
    let track = t.secondary;
    let meter = testing.then(|| {
        row()
            .pt(8.0)
            .gap(10.0)
            .items_center()
            .child(
                canvas(move |c| {
                    let lvl = f32::from_bits(level.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                    let r = Rect::new(0.0, 0.0, c.width(), c.height());
                    let rad = c.height() * 0.5;
                    c.fill(r, rad, track);
                    let w = (c.width() * lvl).max(if lvl > 0.01 { c.height() } else { 0.0 });
                    if w > 0.5 {
                        c.fill(
                            Rect::new(0.0, 0.0, w, c.height()),
                            rad,
                            Color::rgb(0.133, 0.773, 0.369),
                        );
                    }
                    c.request_frame();
                })
                .w(220.0)
                .h(6.0),
            )
            .child(text("Speak now…").font_size(11.5).color(t.muted_foreground))
    });
    let app_test = app.clone();
    let test_button = if testing {
        small(button_primary("Stop"))
    } else {
        small(button("Test"))
    }
    .test_id("btn-mic-test")
    .on_click(move |_| app_test.send(Action::TestMicrophone(!testing)));

    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "Microphone",
            "Pick the input Syll listens to and check that it hears you.",
        ))
        .child(section(
            "Input",
            "",
            group(vec![
                item(
                    "Input device",
                    "Audio is converted to 16 kHz mono on this computer and never uploaded.",
                    device_control,
                ),
                item_with(
                    "Test microphone",
                    "Speak for a moment and watch the level move.",
                    test_button,
                    meter,
                ),
            ]),
        ))
        .child(section(
            "Feedback",
            "",
            group(vec![item(
                "Sound cues",
                "A soft click when dictation starts and stops, and a chime when the text is in place.",
                setting_switch(app, s.sounds, "switch-sounds", |cfg, v| cfg.sounds = v),
            )]),
        ))
}

fn pill_page(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let s = &snap.settings;
    let top = s.hud_position == "top";

    // A small "screen" showing the pill where and how it will appear.
    let sample = if snap.pill.mode != PillMode::Hidden {
        snap.pill.clone()
    } else {
        PillState {
            mode: PillMode::Listening,
            live: if s.live_preview {
                "This is how your words appear while you speak".into()
            } else {
                String::new()
            },
            demo: true,
            ..Default::default()
        }
    };
    let screen_bar = |w: f32, h: f32, alpha: f32| {
        div()
            .w(w)
            .h(h)
            .rounded_full()
            .bg(Color::rgba(1.0, 1.0, 1.0, alpha))
    };
    let stage = col()
        .w_full()
        .h(190.0)
        .radius(12.0)
        .gradient(
            160.0,
            Color::rgb(0.105, 0.11, 0.15),
            Color::rgb(0.035, 0.035, 0.05),
        )
        .hairline(if t.dark {
            t.border
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.16)
        })
        .px(18.0)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .justify(Justify::SpaceBetween)
        .when(!s.overlay, |c| c.opacity(0.45))
        .child(
            row()
                .w_full()
                .h(10.0)
                .items_center()
                .gap(6.0)
                .child(screen_bar(28.0, 5.0, 0.10))
                .child(screen_bar(16.0, 5.0, 0.07))
                .child(div().grow(1.0))
                .child(screen_bar(22.0, 5.0, 0.07)),
        )
        .when(!top, |c| c.child(div().grow(1.0)))
        .child(pill::pill_capsule(&sample, app.audio_level.clone(), false))
        .when(top, |c| c.child(div().grow(1.0)))
        .child(screen_bar(150.0, 9.0, if top { 0.0 } else { 0.08 }));

    let app_demo = app.clone();
    let demo_running = snap.pill.demo && snap.pill.mode != PillMode::Hidden;
    let preview_btn = if demo_running {
        small(button("Stop preview")).on_click(move |_| app_demo.send(Action::StopDemoPill))
    } else {
        small(button("Preview on screen")).on_click(move |_| app_demo.send(Action::StartDemoPill))
    }
    .test_id("btn-pill-preview");

    let pos_sig = synced_index(if top { 1 } else { 0 });
    let app_pos = app.clone();

    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "Dictation pill",
            "The floating capsule that shows what Syll hears while you speak into other apps.",
        ))
        .child(
            col().w_full().gap(10.0).child(stage).child(
                row()
                    .w_full()
                    .px(4.0)
                    .items_center()
                    .child(
                        text(if s.overlay {
                            "Preview · it appears on the screen you are working on"
                        } else {
                            "The pill is turned off"
                        })
                        .font_size(12.0)
                        .color(t.muted_foreground)
                        .grow(1.0),
                    )
                    .child(preview_btn),
            ),
        )
        .child(section(
            "Behavior",
            "",
            group(vec![
                item(
                    "Show the pill",
                    "An always-on-top capsule while you dictate into other apps.",
                    setting_switch(app, s.overlay, "switch-overlay", |cfg, v| cfg.overlay = v),
                ),
                item(
                    "Live transcription",
                    "Stream words into the pill as you speak.",
                    setting_switch(app, s.live_preview, "switch-live-preview", |cfg, v| {
                        cfg.live_preview = v
                    }),
                ),
                item(
                    "Position",
                    "Above the Dock or taskbar, or just under the top edge of the screen.",
                    segmented(&["Bottom", "Top"], pos_sig)
                        .test_id("segmented-pill-pos")
                        .on_change(move |_| {
                            let pos = if pos_sig.get() == 1 { "top" } else { "bottom" };
                            app_pos.update_settings(|cfg| cfg.hud_position = pos.into());
                        }),
                ),
            ]),
        ))
}

fn typing(app: &AppHandle, snap: &Snapshot) -> Element {
    let s = &snap.settings;
    let wpm_idx = TYPING_SPEEDS
        .iter()
        .enumerate()
        .min_by_key(|(_, &w)| w.abs_diff(s.typing_wpm))
        .map_or(1, |(i, _)| i);
    let wpm_sig = synced_index(wpm_idx);
    let app_wpm = app.clone();

    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "Typing & privacy",
            "What happens to your words after you speak, and what Syll keeps.",
        ))
        .child(section(
            "Typing",
            "",
            group(vec![
                item(
                    "Insert into the active app",
                    "Paste the text where your cursor was when dictation began.",
                    setting_switch(app, s.paste, "switch-paste", |cfg, v| cfg.paste = v),
                ),
                item(
                    "Restore clipboard",
                    "Put back what was on the clipboard once the text is in place.",
                    setting_switch(
                        app,
                        s.restore_clipboard,
                        "switch-restore-clipboard",
                        |cfg, v| cfg.restore_clipboard = v,
                    ),
                ),
                item(
                    "Add a space after each dictation",
                    "Handy when you dictate sentence by sentence.",
                    setting_switch(app, s.append_space, "switch-append-space", |cfg, v| {
                        cfg.append_space = v
                    }),
                ),
                item(
                    "Typing speed",
                    "Words per minute you type by hand – Stats uses it to show the time saved.",
                    segmented(&["30", "40", "60", "80"], wpm_sig)
                        .test_id("segmented-typing-wpm")
                        .on_change(move |_| {
                            let wpm = TYPING_SPEEDS[wpm_sig.get()];
                            app_wpm.update_settings(|cfg| cfg.typing_wpm = wpm);
                        }),
                ),
            ]),
        ))
        .child(section(
            "Privacy",
            "Audio never leaves this computer. History and corrections stay in your data folder.",
            group(vec![
                item(
                    "Save dictation history",
                    "Keep your last 100 dictations to copy or correct them later.",
                    setting_switch(app, s.history, "switch-history", |cfg, v| cfg.history = v),
                ),
                item(
                    "Learn from corrections",
                    "Remember words you fix in History and prefer them next time.",
                    setting_switch(app, s.learn, "switch-learn", |cfg, v| cfg.learn = v),
                ),
            ]),
        ))
}

fn appearance(app: &AppHandle) -> Element {
    let t = theme();
    let mode = theme_mode();
    let option = |m: ThemeMode, label: &'static str, slug: &str| -> Element {
        let selected = m == mode;
        let app_c = app.clone();
        let ring = if selected { CRIMSON } else { t.border };
        col()
            .grow(1.0)
            .gap(10.0)
            .cursor(Cursor::Pointer)
            .test_id(format!("theme-option-{slug}"))
            .on_click(move |_| apply_theme(&app_c, m))
            .child(
                stack()
                    .w_full()
                    .h(104.0)
                    .radius(11.0)
                    .border(if selected { 2.0 } else { 1.0 }, ring)
                    .p(if selected { 4.0 } else { 5.0 })
                    .child(theme_preview(m)),
            )
            .child(
                row()
                    .gap(7.0)
                    .items_center()
                    .px(2.0)
                    .child(radio_dot(selected))
                    .child(
                        text(label)
                            .font_size(13.0)
                            .weight(if selected { 560 } else { 460 }),
                    ),
            )
    };
    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "Appearance",
            "Choose how Syll looks. The dictation pill always stays dark so it reads on any app.",
        ))
        .child(section(
            "Theme",
            "",
            row()
                .w_full()
                .gap(14.0)
                .test_id("settings-theme-switcher")
                .child(option(ThemeMode::System, "System", "system"))
                .child(option(ThemeMode::Light, "Light", "light"))
                .child(option(ThemeMode::Dark, "Dark", "dark")),
        ))
}

fn radio_dot(selected: bool) -> Element {
    let t = theme();
    stack()
        .size(14.0, 14.0)
        .rounded_full()
        .border(
            if selected { 4.0 } else { 1.0 },
            if selected { CRIMSON } else { t.border },
        )
        .bg(if selected {
            Color::WHITE
        } else {
            Color::TRANSPARENT
        })
}

/// A tiny window drawn in a theme's colours.
fn theme_preview(mode: ThemeMode) -> Element {
    let window = |dark: bool| -> Element {
        let (bg, side, line, strong) = if dark {
            (
                Color::rgb(0.07, 0.07, 0.08),
                Color::rgb(0.11, 0.11, 0.125),
                Color::rgba(1.0, 1.0, 1.0, 0.12),
                Color::rgba(1.0, 1.0, 1.0, 0.55),
            )
        } else {
            (
                Color::rgb(1.0, 1.0, 1.0),
                Color::rgb(0.955, 0.955, 0.96),
                Color::rgba(0.0, 0.0, 0.0, 0.09),
                Color::rgba(0.0, 0.0, 0.0, 0.5),
            )
        };
        let bar = |w: f32, c: Color| div().w(w).h(5.0).rounded_full().bg(c);
        row()
            .grow(1.0)
            .h_full()
            .bg(bg)
            .child(
                col()
                    .w(34.0)
                    .h_full()
                    .bg(side)
                    .px(6.0)
                    .pt(10.0)
                    .gap(5.0)
                    .child(bar(16.0, strong))
                    .child(bar(20.0, line))
                    .child(bar(14.0, line)),
            )
            .child(
                col()
                    .grow(1.0)
                    .px(9.0)
                    .pt(10.0)
                    .gap(6.0)
                    .child(bar(38.0, strong))
                    .child(bar(62.0, line))
                    .child(bar(48.0, line))
                    .child(
                        div()
                            .w(30.0)
                            .h(9.0)
                            .radius(3.0)
                            .bg(CRIMSON.with_alpha(0.85)),
                    ),
            )
    };
    let inner = match mode {
        ThemeMode::Light => row().full().child(window(false)),
        ThemeMode::Dark => row().full().child(window(true)),
        _ => row().full().child(window(false)).child(window(true)),
    };
    inner.radius(7.0).clip()
}

fn updates(app: &AppHandle, snap: &Snapshot) -> Element {
    let t = theme();
    let u = &snap.update;
    let status = match u.status {
        UpdateStatus::Idle => "Syll looks for new versions on GitHub Releases.".to_string(),
        UpdateStatus::Checking => "Checking for updates…".into(),
        UpdateStatus::UpToDate => "You have the latest version.".into(),
        UpdateStatus::Available => format!("Version {} is available.", u.version),
        UpdateStatus::Downloading => {
            if u.progress >= 0.0 {
                format!(
                    "Downloading version {} · {}%",
                    u.version,
                    (u.progress * 100.0).round() as u32
                )
            } else {
                format!("Downloading version {}…", u.version)
            }
        }
        UpdateStatus::Ready => format!("Version {} is ready. Restart Syll to finish.", u.version),
        UpdateStatus::Installing => "Installing the update and restarting Syll…".into(),
        UpdateStatus::Error => {
            if u.error.is_empty() {
                "Could not check for updates. Try again shortly.".into()
            } else {
                u.error.clone()
            }
        }
    };
    let app_btn = app.clone();
    let action: Element = match u.status {
        UpdateStatus::Ready => small(button_primary("Restart to update"))
            .test_id("btn-install-update")
            .on_click(move |_| app_btn.send(Action::InstallUpdate)),
        UpdateStatus::Available => small(button_primary("Download update"))
            .test_id("btn-download-update")
            .on_click(move |_| app_btn.send(Action::DownloadUpdate)),
        UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Installing => {
            small(button("Working…")).disabled(true)
        }
        UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Error => {
            small(button("Check for updates"))
                .test_id("btn-check-updates")
                .on_click(move |_| app_btn.send(Action::CheckForUpdates))
        }
    };
    let status_color = match u.status {
        UpdateStatus::Error => t.destructive,
        UpdateStatus::Ready | UpdateStatus::Available => CRIMSON,
        _ => t.muted_foreground,
    };
    let progress_bar = (u.status == UpdateStatus::Downloading && u.progress >= 0.0)
        .then(|| div().w_full().pt(12.0).child(progress(u.progress)));

    let hero = group(vec![col()
        .w_full()
        .px(16.0)
        .py(16.0)
        .child(
            row()
                .w_full()
                .gap(14.0)
                .items_center()
                .child(brand_tile(44.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .child(
                            text(format!("Syll {CURRENT_VERSION}"))
                                .font_size(15.0)
                                .weight(620)
                                .tabular(),
                        )
                        .child(
                            text(status)
                                .font_size(12.5)
                                .color(status_color)
                                .test_id("update-status"),
                        ),
                )
                .child(action),
        )
        .child_opt(progress_bar)]);

    col()
        .w_full()
        .gap(30.0)
        .child(page_head(
            "Updates",
            "Syll updates itself from GitHub Releases. Nothing restarts until you say so.",
        ))
        .child(hero)
        .child(section(
            "Options",
            "",
            group(vec![
                item(
                    "Update automatically",
                    "Look for new versions every few hours and download them in the background.",
                    setting_switch(
                        app,
                        snap.settings.auto_update,
                        "switch-auto-update",
                        |cfg, v| cfg.auto_update = v,
                    ),
                ),
                item(
                    "Release notes",
                    "See what changed in each version.",
                    small(button("Open"))
                        .test_id("btn-release-notes")
                        .on_click(|_| os::open_path(RELEASES_PAGE)),
                ),
            ]),
        ))
}

fn about(snap: &Snapshot) -> Element {
    let t = theme();
    let data_dir = snap.data_root.clone();
    let hero = col()
        .w_full()
        .items_center()
        .gap(10.0)
        .py(18.0)
        .child(brand_tile(68.0))
        .child(
            col()
                .items_center()
                .gap(3.0)
                .child(text("Syll").font_size(20.0).weight(650).tracking(-0.02))
                .child(
                    text(format!("Version {CURRENT_VERSION}"))
                        .font_size(12.5)
                        .color(t.muted_foreground)
                        .tabular(),
                ),
        )
        .child(
            text("Private voice dictation that runs on your computer.")
                .font_size(13.0)
                .color(t.muted_foreground),
        );

    col()
        .w_full()
        .gap(30.0)
        .child(page_head("About", ""))
        .child(hero)
        .child(section(
            "Links",
            "",
            group(vec![
                item(
                    "Website",
                    "syll.edgarkessler.de",
                    small(button("Open"))
                        .test_id("btn-open-website")
                        .on_click(|_| os::open_path(WEBSITE)),
                ),
                item(
                    "Source code",
                    "github.com/edgar-kessler/syll · MIT License",
                    small(button("Open"))
                        .test_id("btn-open-source")
                        .on_click(|_| os::open_path(SOURCE)),
                ),
                item(
                    "Data folder",
                    &snap.data_root,
                    small(button("Open folder"))
                        .test_id("btn-open-data")
                        .on_click(move |_| os::open_path(&data_dir)),
                ),
            ]),
        ))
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
        assert_eq!(
            key_event_to_accelerator(&alt_space).as_deref(),
            Some("Alt+Space")
        );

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
        assert_eq!(
            key_event_to_accelerator(&mac_opt_d).as_deref(),
            Some("Alt+D")
        );

        let f9 = key_ev(Key::F(9), Modifiers::default());
        assert_eq!(key_event_to_accelerator(&f9).as_deref(), Some("F9"));

        let bare_letter = key_ev(Key::Char("a".into()), Modifiers::default());
        assert_eq!(key_event_to_accelerator(&bare_letter), None);
    }
}
