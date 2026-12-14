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

/// Syll's crimson, shared by the pill, status dots and update prompts.
pub const CRIMSON: Color = Color::rgb(0.957, 0.247, 0.369);

/// Width of the app sidebar and the settings sidebar.
pub const SIDEBAR_W: f32 = 232.0;

/// Height of the strip along the top of the window. On macOS the traffic lights sit in it, so
/// the strip is exactly as tall as their title bar and everything in it shares their centre line.
/// Windows and Linux draw a native title bar above the content; there it is a plain toolbar.
pub fn top_band_height() -> f32 {
    let m = window_metrics();
    if m.controls_side == ControlsSide::Left && m.window_controls.w > 0.5 {
        (m.window_controls.y * 2.0 + m.window_controls.h).max(30.0)
    } else {
        44.0
    }
}

/// Root view of the Syll main window: sidebar on the left, the open page on the right.
pub fn root_view(app: AppHandle, allow_overlay_window: bool) -> Element {
    app.sync_from_shared();
    let snap = app.snapshot.get();
    pill::sync_overlay_window(&app, &snap, allow_overlay_window);
    sync_os_hotkey(&app, &snap, allow_overlay_window);

    let t = theme();

    // If first-run onboarding hasn't been completed yet, show the crisp onboarding flow.
    if !snap.settings.onboarded {
        return stack()
            .full()
            .bg(t.background)
            .child(onboarding::view(&app, &snap));
    }

    let page = app.page.get();
    let tab = app.settings_tab.get();
    let in_settings = page == Page::Settings;

    let sidebar = if in_settings {
        settings::sidebar(&app, &snap, tab)
    } else {
        app_sidebar(&app, &snap, page)
    };

    let page_body: Element = match page {
        Page::Dictate => dictate::view(&app, &snap),
        Page::History => history::view(&app, &snap),
        Page::Stats => stats::view(&app, &snap),
        Page::Dictionary => dictionary::view(&app, &snap),
        Page::Ai => ai::view(&app, &snap),
        Page::Models => models::view(&app, &snap),
        Page::Settings => settings::view(&app, &snap, tab),
    };

    // Every page and settings section opens at the top, with a short fade in.
    let view_key = if in_settings {
        100 + tab as usize
    } else {
        page as usize
    };
    let content = scroll().key(("content", view_key)).grow(1.0).w_full().child(
        col().w_full().items_center().child(
            col()
                .w_full()
                .max_w(if in_settings { 760.0 } else { 880.0 })
                .px(36.0)
                .pt(18.0)
                .pb(56.0)
                .gap(24.0)
                .child_opt(warning_banner(&app, &snap))
                .child(
                    page_body
                        .key(("page", view_key))
                        .enter(Enter::slide(0.0, 6.0)),
                ),
        ),
    );

    // Content scrolling up under the top strip fades out softly instead of being cut off.
    let top_fade = div()
        .absolute()
        .top(0.0)
        .left(0.0)
        .right(14.0)
        .h(16.0)
        .gradient(180.0, t.background, t.background.with_alpha(0.0));
    let content_area = col()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(content)
        .child(top_fade);

    let main = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(top_band(&app, &snap))
        .child(content_area);

    let app_key = app.clone();
    row()
        .full()
        .bg(t.background)
        .color(t.foreground)
        .on_key(move |ev| handle_key(&app_key, ev))
        .child(sidebar)
        .child(main)
}

fn handle_key(app: &AppHandle, ev: &KeyEvent) -> bool {
    if settings::handle_shortcut_capture_key(app, ev) {
        return true;
    }
    if ev.key == Key::Escape && app.snapshot.with(|s| s.recording) {
        app.send(Action::CancelDictation);
        return true;
    }
    // ⌘, (Ctrl+, on Windows and Linux) opens Settings, as in every desktop app.
    let primary = if cfg!(target_os = "macos") {
        ev.modifiers.cmd
    } else {
        ev.modifiers.ctrl
    };
    if primary && matches!(&ev.key, Key::Char(c) if c == ",") {
        app.open_settings(app.settings_tab.get());
        return true;
    }
    if ev.key == Key::Escape && app.page.get() == Page::Settings {
        if settings::clear_search() {
            return true;
        }
        leave_settings(app);
        return true;
    }
    false
}

/// Opens `page`, closing Settings cleanly first when it was open.
pub fn go_to(app: &AppHandle, page: Page) {
    if page == Page::Settings {
        app.open_settings(app.settings_tab.get());
        return;
    }
    if app.page.get() == Page::Settings {
        settings::on_leave(app);
    }
    app.page.set(page);
}

/// "Back" out of Settings, to the page it was opened from.
pub fn leave_settings(app: &AppHandle) {
    let back = app.back_page.get();
    go_to(
        app,
        if back == Page::Settings {
            Page::Dictate
        } else {
            back
        },
    );
}

/// The app sidebar: brand next to the traffic lights, the pages, and Settings at the bottom.
fn app_sidebar(app: &AppHandle, snap: &Snapshot, current: Page) -> Element {
    let attention = matches!(snap.phase, Phase::Error | Phase::Setup);
    let item = |page: Page, ic: Icon, label: &str, tid: &str| -> Element {
        let app_c = app.clone();
        let dot = page == Page::Dictate && attention && current != Page::Dictate;
        sidebar_item(ic, label, current == page, tid, move || go_to(&app_c, page)).when(
            dot,
            |r| r.child(div().size(6.0, 6.0).rounded_full().bg(CRIMSON)),
        )
    };

    let body = col()
        .w_full()
        .px(8.0)
        .pt(8.0)
        .gap(18.0)
        .child(
            col()
                .w_full()
                .gap(1.0)
                .child(item(Page::Dictate, lucide::mic(), "Dictate", "nav-dictate"))
                .child(item(Page::History, lucide::history(), "History", "nav-history"))
                .child(item(Page::Stats, lucide::chart_column(), "Stats", "nav-stats")),
        )
        .child(
            col()
                .w_full()
                .gap(1.0)
                .child(sidebar_heading("Personalize"))
                .child(item(
                    Page::Dictionary,
                    lucide::book_a(),
                    "Dictionary",
                    "nav-dictionary",
                ))
                .child(item(Page::Ai, lucide::sparkles(), "AI editing", "nav-ai"))
                .child(item(
                    Page::Models,
                    lucide::audio_lines(),
                    "Voice models",
                    "nav-models",
                )),
        );

    let app_settings = app.clone();
    let footer = col().w_full().px(8.0).pt(6.0).pb(10.0).gap(1.0).child(
        sidebar_item(
            lucide::settings(),
            "Settings",
            false,
            "nav-settings",
            move || go_to(&app_settings, Page::Settings),
        )
        .child(kbd(if cfg!(target_os = "macos") {
            "⌘,"
        } else {
            "Ctrl+,"
        })),
    );

    sidebar_frame(body, footer)
}

/// The sidebar shell shared by the app and Settings: brand row on top, scrolling body, footer.
pub fn sidebar_frame(body: Element, footer: Element) -> Element {
    let t = theme();
    col()
        .w(SIDEBAR_W)
        .h_full()
        .bg(t.sidebar)
        .color(t.sidebar_foreground)
        .border_r(HAIRLINE, t.sidebar_border)
        .child(sidebar_brand())
        .child(scroll().w_full().grow(1.0).min_h(0.0).child(body))
        .child(footer)
}

/// "Syll" next to the traffic lights, on their centre line; drags the window like a title bar.
fn sidebar_brand() -> Element {
    let clearance = window_metrics().controls_clearance_left();
    row()
        .w_full()
        .h(top_band_height())
        .pl(if clearance > 0.0 { clearance } else { 16.0 })
        .pr(12.0)
        .gap(7.0)
        .items_center()
        .drag_window()
        .child(brand_mark(15.0))
        .child(text("Syll").font_size(13.5).weight(650).tracking(-0.01))
}

/// A sidebar entry: icon and label, highlighted while its page is open.
pub fn sidebar_item(
    ic: Icon,
    label: &str,
    active: bool,
    tid: &str,
    on_click: impl Fn() + 'static,
) -> Element {
    let t = theme();
    let fg = if active {
        t.sidebar_accent_foreground
    } else {
        t.sidebar_foreground.fade(0.86)
    };
    let icon_fg = if active {
        t.sidebar_accent_foreground
    } else {
        t.sidebar_foreground.fade(0.6)
    };
    let hover_bg = if active {
        t.sidebar_accent
    } else {
        t.sidebar_accent.fade(0.65)
    };
    row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(9.0)
        .items_center()
        .radius(7.0)
        .bg(if active {
            t.sidebar_accent
        } else {
            Color::TRANSPARENT
        })
        .color(fg)
        .transition(Spring::SNAPPY)
        .hover(move |v| v.bg(hover_bg))
        .cursor(Cursor::Pointer)
        .role(Role::Link)
        .aria_selected(active)
        .test_id(tid)
        .on_click(move |_| on_click())
        .child(icon(ic).icon_size(15.0).color(icon_fg))
        .child(
            text(label)
                .font_size(13.0)
                .weight(if active { 560 } else { 460 })
                .truncate()
                .grow(1.0),
        )
}

/// Small muted heading above a group of sidebar entries.
pub fn sidebar_heading(label: &str) -> Element {
    let t = theme();
    row().w_full().h(26.0).px(8.0).items_center().child(
        text(label)
            .font_size(11.5)
            .weight(500)
            .color(t.sidebar_foreground.fade(0.5))
            .nowrap(),
    )
}

/// The strip above the page: drags the window and holds the update prompt, engine status and
/// the light/dark switch, on the traffic lights' centre line.
fn top_band(app: &AppHandle, snap: &Snapshot) -> Element {
    row()
        .w_full()
        .h(top_band_height())
        .px(12.0)
        .gap(8.0)
        .items_center()
        .drag_window()
        .child(div().grow(1.0).h_full())
        .child_opt(update_chip(app, snap))
        .child(status_chip(snap))
        .child(theme_button(app))
}

fn status_chip(snap: &Snapshot) -> Element {
    let t = theme();
    let (dot_color, status_label) = match snap.phase {
        Phase::Ready if snap.recording => (CRIMSON, "Listening"),
        Phase::Ready => (t.success, "Ready"),
        Phase::Starting => (t.warning, "Loading"),
        Phase::Downloading => (t.info, "Downloading"),
        Phase::Transcribing => (CRIMSON, "Writing"),
        Phase::Sleeping => (t.muted_foreground, "Idle"),
        Phase::Setup => (t.warning, "Setup"),
        Phase::Error => (t.destructive, "Error"),
    };
    let model = syll::data::model(&snap.settings.model).map_or("", |m| m.name);
    row()
        .h(22.0)
        .px(9.0)
        .gap(6.0)
        .rounded_full()
        .bg(t.secondary.fade(0.8))
        .items_center()
        .test_id("engine-status-pill")
        .when(!model.is_empty(), |r| r.tooltip(model))
        .child(div().size(6.5, 6.5).rounded_full().bg(dot_color))
        .child(
            text(status_label)
                .font_size(11.5)
                .weight(500)
                .color(t.muted_foreground)
                .nowrap(),
        )
}

/// Light/dark switch; the choice is remembered for the next launch.
fn theme_button(app: &AppHandle) -> Element {
    let t = theme();
    let dark = is_dark();
    let app_c = app.clone();
    let (hover_bg, hover_fg) = (t.accent, t.accent_foreground);
    row()
        .size(26.0, 26.0)
        .center()
        .radius(7.0)
        .color(t.muted_foreground)
        .transition(Spring::SNAPPY)
        .hover(move |v| v.bg(hover_bg).color(hover_fg))
        .cursor(Cursor::Pointer)
        .tooltip(if dark {
            "Switch to light mode"
        } else {
            "Switch to dark mode"
        })
        .test_id("theme-toggle")
        .on_click(move |_| {
            apply_theme(
                &app_c,
                if dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                },
            )
        })
        .child(
            icon(if dark {
                lucide::sun()
            } else {
                lucide::moon()
            })
            .icon_size(14.5),
        )
}

/// Switches the theme now and keeps the choice in Settings for the next launch.
pub fn apply_theme(app: &AppHandle, mode: ThemeMode) {
    set_theme_mode(mode);
    let name = match mode {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
        _ => "system",
    };
    if app.snapshot.with(|s| s.settings.theme != name) {
        app.update_settings(|cfg| cfg.theme = name.into());
    }
}

/// "Update ready" chip once a new version has been downloaded – one click restarts into it.
/// Shows download progress while a new version is being fetched.
fn update_chip(app: &AppHandle, snap: &Snapshot) -> Option<Element> {
    use crate::updater::UpdateStatus;
    let t = theme();
    match snap.update.status {
        UpdateStatus::Ready => {
            let app_c = app.clone();
            Some(
                row()
                    .h(22.0)
                    .px(10.0)
                    .gap(6.0)
                    .rounded_full()
                    .bg(CRIMSON.with_alpha(0.13))
                    .hover(move |v| v.bg(CRIMSON.with_alpha(0.22)))
                    .cursor(Cursor::Pointer)
                    .items_center()
                    .test_id("header-update-ready")
                    .on_click(move |_| app_c.send(Action::InstallUpdate))
                    .child(icon(lucide::download()).icon_size(12.0).color(CRIMSON))
                    .child(
                        text(format!("Restart to update · v{}", snap.update.version))
                            .font_size(11.5)
                            .weight(600)
                            .color(CRIMSON)
                            .nowrap(),
                    )
                    .enter(Enter::FADE),
            )
        }
        UpdateStatus::Downloading if snap.update.progress >= 0.0 => Some(
            row()
                .h(22.0)
                .px(9.0)
                .gap(6.0)
                .rounded_full()
                .bg(t.secondary.fade(0.8))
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
                    .color(t.muted_foreground)
                    .nowrap(),
                ),
        ),
        UpdateStatus::Installing => Some(
            row()
                .h(22.0)
                .px(9.0)
                .items_center()
                .rounded_full()
                .bg(t.secondary.fade(0.8))
                .child(
                    text("Restarting…")
                        .font_size(11.5)
                        .weight(500)
                        .color(t.muted_foreground)
                        .nowrap(),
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
            .radius(10.0)
            .bg(t.secondary.fade(0.7))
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
