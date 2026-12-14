pub mod ai;
pub mod controller;
pub mod pill;
pub mod platform;
pub mod secret;
pub mod state;
pub mod ui;
pub mod updater;

use state::{AppHandle, Page};
use velt::prelude::*;

/// Builds Syll's neutral zinc + crimson theme recipe for Light and Dark modes.
pub fn theme_recipe(dark: bool) -> Theme {
    Theme::zinc(dark).with_primary("rose").with_radius(8.0)
}

/// Constructs an `AppHandle` wired to the background controller thread.
pub fn init_handle(demo_mode: bool, initial_page: Page) -> AppHandle {
    let handles = controller::spawn(demo_mode);
    let initial_snap = handles
        .shared
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    AppHandle {
        tx: handles.tx,
        shared: handles.shared,
        audio_level: handles.audio_level,
        snapshot: Signal::new(initial_snap),
        page: Signal::new(initial_page),
        pill_window: Signal::new(None),
        capturing_shortcut: Signal::new(false),
        registered_shortcut: Signal::new(None),
        shortcut_error: Signal::new(None),
    }
}

/// Parses an optional initial page name (for `--page <name>` or `SYLL_PAGE`).
pub fn parse_page(name: &str) -> Page {
    match name.trim().to_ascii_lowercase().as_str() {
        "history" => Page::History,
        "stats" => Page::Stats,
        "dictionary" | "dict" => Page::Dictionary,
        "ai" => Page::Ai,
        "models" => Page::Models,
        "settings" => Page::Settings,
        _ => Page::Dictate,
    }
}
