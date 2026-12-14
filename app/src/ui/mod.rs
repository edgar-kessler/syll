//! Syll's GPU-native Velt user interface.
pub mod ai;
pub mod dictate;
pub mod dictionary;
pub mod history;
pub mod models;
pub mod onboarding;
pub mod settings;
pub mod stats;

use crate::{
    pill,
    state::{Action, AppHandle, Page, Snapshot},
};
use syll::supervisor::Phase;
use velt::prelude::*;

/// The Syll "twin pills" mark – two slanted capsules, like two lines of text sliding in.
const MARK_SVG: &str = include_str!("../../../assets/brand/mark-square.svg");
/// The full app tile (dark squircle with the white mark), as on the Dock / taskbar.
const APP_TILE_SVG: &str = include_str!("../../../assets/brand/icon.svg");

/// The twin-pills mark in the theme's text colour (header, compact spots).
pub fn brand_mark(size: f32) -> Element {
    svg(MARK_SVG).size(size, size).tint(theme().foreground)
}

/// The app tile – same picture as the app icon (welcome screen, about).
pub fn brand_tile(size: f32) -> Element {
    svg(APP_TILE_SVG).size(size, size)
}

/// Renders a shortcut string like `"Alt+Space"` or `"Cmd+Shift+D"` as tactile keycap badges,
/// matching the OS convention (e.g. `⌥ Option` / `⌘ Cmd` on macOS, `Alt` / `Ctrl` on Windows).
pub fn shortcut_keycaps(shortcut: &str) -> Element {
    let mut keys_row = row().gap(4.0).items_center();
    let parts: Vec<&str> = shortcut
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            keys_row = keys_row.child(
                text("+")
                    .font_size(11.0)
                    .color(theme().muted_foreground),
            );
        }
        keys_row = keys_row.child(kbd(&format_keycap_label(part)));
    }
    keys_row
}

fn format_keycap_label(token: &str) -> String {
    let mac = cfg!(target_os = "macos");
    match token.to_ascii_lowercase().as_str() {
        "cmdorctrl" => if mac { "⌘ Cmd" } else { "Ctrl" }.into(),
        "leftcmd" | "leftmeta" | "leftsuper" => if mac { "⌘ Left Cmd" } else { "Left Win" }.into(),
        "rightcmd" | "rightmeta" | "rightsuper" => if mac { "⌘ Right Cmd" } else { "Right Win" }.into(),
        "cmd" | "super" | "meta" | "command" => if mac { "⌘ Cmd" } else { "Win" }.into(),
        "leftctrl" | "leftcontrol" => if mac { "⌃ Left Ctrl" } else { "Left Ctrl" }.into(),
        "rightctrl" | "rightcontrol" => if mac { "⌃ Right Ctrl" } else { "Right Ctrl" }.into(),
        "ctrl" | "control" => if mac { "⌃ Ctrl" } else { "Ctrl" }.into(),
        "leftoption" | "leftalt" => if mac { "⌥ Left Option" } else { "Left Alt" }.into(),
        "rightoption" | "rightalt" => if mac { "⌥ Right Option" } else { "Right Alt" }.into(),
        "alt" | "option" => if mac { "⌥ Option" } else { "Alt" }.into(),
        "leftshift" => if mac { "⇧ Left Shift" } else { "Left Shift" }.into(),
        "rightshift" => if mac { "⇧ Right Shift" } else { "Right Shift" }.into(),
        "shift" => if mac { "⇧ Shift" } else { "Shift" }.into(),
        "fn" | "globe" => "🌐 Fn".into(),
        "capslock" => "⇪ Caps Lock".into(),
        "space" => "Space".into(),
        "enter" | "return" => if mac { "↩ Return" } else { "Enter" }.into(),
        "backspace" => if mac { "⌫ Delete" } else { "Backspace" }.into(),
        "delete" => "Del".into(),
        "tab" => "Tab".into(),
        "up" | "arrowup" => "↑".into(),
        "down" | "arrowdown" => "↓".into(),
        "left" | "arrowleft" => "←".into(),
        "right" | "arrowright" => "→".into(),
        other => other.to_uppercase(),
    }
}

/// Keeps the OS-level `RegisterEventHotKey` / `RegisterHotKey` registration synchronized with
/// `snap.settings.shortcut` and `snap.capturing_shortcut`. Polled single-modifier shortcuts
/// (like `RightOption`, `Fn`) are handled directly by the controller hardware watcher.
fn sync_os_hotkey(app: &AppHandle, snap: &Snapshot, allow_os_hotkey: bool) {
    if !allow_os_hotkey {
        return;
    }
    let desired: Option<String> = if snap.capturing_shortcut
        || crate::platform::is_polled_shortcut(&snap.settings.shortcut)
    {
        None
    } else {
        Some(snap.settings.shortcut.clone())
    };

    let current = app.registered_shortcut.get();
    if current == desired {
        return;
    }
    if let Some(old) = current {
        let _ = os::remove_global_shortcut(&old);
    }
    if let Some(next) = desired {
        let app_cb = app.clone();
        match os::global_shortcut(&next, move || {
            app_cb.send(Action::HotkeyTriggered);
        }) {
            Ok(()) => {
                app.registered_shortcut.set(Some(next));
                app.shortcut_error.set(None);
            }
            Err(err) => {
                app.registered_shortcut.set(None);
                app.shortcut_error.set(Some(format!("Could not register {next}: {err}")));
            }
        }
    } else {
        app.registered_shortcut.set(None);
    }
}

/// Root view of the Syll main window.
pub fn root_view(app: AppHandle, allow_overlay_window: bool) -> Element {
    app.sync_from_shared();
    let snap = app.snapshot.get();
    pill::sync_overlay_window(&app, &snap, allow_overlay_window);
    sync_os_hotkey(&app, &snap, allow_overlay_window);

    let t = theme();
    let current_page = app.page.get();

    // If first-run onboarding hasn't been completed yet, show the crisp onboarding flow.
    if !snap.settings.onboarded {
        return stack()
            .full()
            .bg(t.background)
            .child(onboarding::view(&app, &snap));
    }

    let attention = snap.phase == Phase::Error || snap.phase == Phase::Setup;

    let top_bar = header_bar(&app, &snap, current_page, attention);

    let page_body: Element = match current_page {
        Page::Dictate => dictate::view(&app, &snap),
        Page::History => history::view(&app, &snap),
        Page::Stats => stats::view(&app, &snap),
        Page::Dictionary => dictionary::view(&app, &snap),
        Page::Ai => ai::view(&app, &snap),
        Page::Models => models::view(&app, &snap),
        Page::Settings => settings::view(&app, &snap),
    };

    let banner = warning_banner(&app, &snap);

    let content = scroll()
        .grow(1.0)
        .w_full()
        .child(
            col()
                .w_full()
                .items_center()
                .child(
                    col()
                        .w_full()
                        .max_w(880.0)
                        .px(36.0)
                        .pt(28.0)
                        .pb(56.0)
                        .gap(24.0)
                        .child_opt(banner)
                        .child(page_body),
                ),
        );

    let app_key = app.clone();
    col()
        .full()
        .bg(t.background)
        .color(t.foreground)
        .on_key(move |ev| {
            if settings::handle_shortcut_capture_key(&app_key, ev) {
                return true;
            }
            if ev.key == Key::Escape && app_key.snapshot.with(|s| s.recording) {
                app_key.send(Action::CancelDictation);
                return true;
            }
            false
        })
        .child(top_bar)
        .child(content)
}

fn header_bar(
    app: &AppHandle,
    snap: &Snapshot,
    current: Page,
    attention: bool,
) -> Element {
    let t = theme();
    let mut nav_row = row().gap(4.0).items_center();
    for &(page, label, tid) in Page::ALL {
        let active = current == page;
        let show_dot = page == Page::Dictate && attention && current != Page::Dictate;
        let app_c = app.clone();
        let tab = row()
            .px(10.0)
            .py(6.0)
            .gap(6.0)
            .radius(6.0)
            .items_center()
            .bg(if active { t.secondary } else { Color::TRANSPARENT })
            .color(if active {
                t.foreground
            } else {
                t.muted_foreground
            })
            .hover(move |v| {
                v.bg(t.secondary).color(t.foreground)
            })
            .cursor(Cursor::Pointer)
            .test_id(tid)
            .on_click(move |_| {
                if page != Page::Settings {
                    if app_c.capturing_shortcut.get()
                        || app_c.snapshot.with(|s| s.capturing_shortcut)
                    {
                        settings::cancel_shortcut_capture(&app_c);
                    }
                    if app_c.snapshot.with(|s| s.mic_testing) {
                        app_c.send(Action::TestMicrophone(false));
                    }
                }
                app_c.page.set(page);
            })
            .child(text(label).font_size(13.0).weight(if active { 600 } else { 500 }))
            .when(show_dot, |r| {
                r.child(
                    div()
                        .size(6.0, 6.0)
                        .rounded_full()
                        .bg(Color::rgb(0.957, 0.247, 0.369)),
                )
            });
        nav_row = nav_row.child(tab);
    }

    let (dot_color, status_label) = match snap.phase {
        Phase::Ready if snap.recording => (Color::rgb(0.957, 0.247, 0.369), "Listening"),
        Phase::Ready => (t.success, "Ready"),
        Phase::Starting => (t.warning, "Loading"),
        Phase::Downloading => (t.info, "Downloading"),
        Phase::Transcribing => (Color::rgb(0.957, 0.247, 0.369), "Writing"),
        Phase::Sleeping => (t.muted_foreground, "Idle"),
        Phase::Setup => (t.warning, "Setup"),
        Phase::Error => (t.destructive, "Error"),
    };

    let status_chip = row()
        .px(9.0)
        .py(4.0)
        .gap(6.0)
        .rounded_full()
        .bg(t.secondary)
        .items_center()
        .test_id("engine-status-pill")
        .child(div().size(6.5, 6.5).rounded_full().bg(dot_color))
        .child(text(status_label).font_size(11.5).weight(500).color(t.muted_foreground));

    let update_chip = update_chip(app, snap);

    let bar_h = if cfg!(target_os = "macos") { 48.0 } else { 44.0 };

    row()
        .w_full()
        .h(bar_h)
        .px(16.0)
        .gap(16.0)
        .items_center()
        .bg(t.background)
        .border_b(HAIRLINE, t.border)
        .on_drag(|ev| {
            if ev.phase == DragPhase::Start {
                window_action(WindowAction::Drag);
            }
        })
        .child(controls_spacer())
        .child(
            row()
                .gap(8.0)
                .items_center()
                .pr(6.0)
                .child(brand_mark(18.0))
                .child(text("Syll").font_size(14.5).weight(650).tracking(-0.02)),
        )
        .child(nav_row)
        .child(spacer())
        .when(update_chip.is_some(), |r| r.child(update_chip.unwrap_or_else(div)))
        .child(status_chip)
        .child(theme_toggle().test_id("theme-toggle"))
}

/// "Update ready" chip in the header once a new version has been downloaded – one click
/// restarts into it. Shows download progress while a new version is being fetched.
fn update_chip(app: &AppHandle, snap: &Snapshot) -> Option<Element> {
    use crate::updater::UpdateStatus;
    let t = theme();
    let crimson = Color::rgb(0.957, 0.247, 0.369);
    match snap.update.status {
        UpdateStatus::Ready => {
            let app_c = app.clone();
            Some(
                row()
                    .px(10.0)
                    .py(4.0)
                    .gap(6.0)
                    .rounded_full()
                    .bg(crimson.with_alpha(0.12))
                    .hover(move |v| v.bg(crimson.with_alpha(0.2)))
                    .cursor(Cursor::Pointer)
                    .items_center()
                    .test_id("header-update-ready")
                    .on_click(move |_| app_c.send(Action::InstallUpdate))
                    .child(icon(lucide::download()).icon_size(12.0).color(crimson))
                    .child(
                        text(format!("Restart to update · v{}", snap.update.version))
                            .font_size(11.5)
                            .weight(600)
                            .color(crimson),
                    )
                    .enter(Enter::FADE),
            )
        }
        UpdateStatus::Downloading if snap.update.progress >= 0.0 => Some(
            row()
                .px(9.0)
                .py(4.0)
                .gap(6.0)
                .rounded_full()
                .bg(t.secondary)
                .items_center()
                .child(icon(lucide::download()).icon_size(12.0).color(t.muted_foreground))
                .child(
                    text(format!(
                        "Updating {}%",
                        (snap.update.progress * 100.0).round() as u32
                    ))
                    .font_size(11.5)
                    .weight(500)
                    .tabular()
                    .color(t.muted_foreground),
                ),
        ),
        UpdateStatus::Installing => Some(
            row()
                .px(9.0)
                .py(4.0)
                .rounded_full()
                .bg(t.secondary)
                .child(
                    text("Restarting…")
                        .font_size(11.5)
                        .weight(500)
                        .color(t.muted_foreground),
                ),
        ),
        _ => None,
    }
}

fn warning_banner(app: &AppHandle, snap: &Snapshot) -> Option<Element> {
    let msg = snap.warning.as_ref().or(snap.notice.as_ref())?;
    let t = theme();
    let app_c = app.clone();
    Some(
        row()
            .w_full()
            .px(14.0)
            .py(10.0)
            .gap(10.0)
            .radius(8.0)
            .bg(t.secondary)
            .hairline(t.border)
            .items_center()
            .child(icon(Icon::Info).icon_size(15.0).color(t.muted_foreground))
            .child(text(msg.clone()).font_size(12.5).color(t.foreground).grow(1.0))
            .when(cfg!(target_os = "macos") && msg.contains("Accessibility"), |r| {
                r.child(
                    button_secondary("Open Settings")
                        .px(10.0)
                        .py(4.0)
                        .font_size(12.0)
                        .test_id("btn-open-accessibility")
                        .on_click(|_| crate::platform::open_paste_permission_settings()),
                )
            })
            .child(
                button_ghost("Dismiss")
                    .px(10.0)
                    .py(4.0)
                    .font_size(12.0)
                    .on_click(move |_| app_c.send(Action::ClearWarning)),
            ),
    )
}

/// Shared clean section header.
pub fn section_header(heading_text: &str, subtitle: &str) -> Element {
    let t = theme();
    col()
        .gap(3.0)
        .child(text(heading_text).font_size(15.0).weight(600).tracking(-0.015))
        .when(!subtitle.is_empty(), |c| {
            c.child(text(subtitle).font_size(12.5).color(t.muted_foreground))
        })
}

/// Shared clean settings-style row with title + muted description left, control right.
pub fn setting_row(title_text: &str, desc: &str, control: Element) -> Element {
    let t = theme();
    row()
        .w_full()
        .py(12.0)
        .gap(16.0)
        .items_center()
        .border_b(HAIRLINE, t.border)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text(title_text).font_size(13.5).weight(500).color(t.foreground))
                .when(!desc.is_empty(), |c| {
                    c.child(text(desc).font_size(12.0).color(t.muted_foreground))
                }),
        )
        .child(control)
}
