//! Syll — GPU-native local voice dictation powered by Velt.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use syll_app::{
    init_handle, parse_page, parse_settings_tab,
    state::{Action, Page, SettingsTab},
    theme_recipe, ui,
};
use velt::prelude::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_headless = args
        .iter()
        .any(|a| matches!(a.as_str(), "--screenshot" | "--script" | "--dump-tree"));
    let demo_mode = args.iter().any(|a| a == "--demo")
        || std::env::var("SYLL_DEMO").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let start_hidden = args.iter().any(|a| matches!(a.as_str(), "--hidden" | "--background"))
        || os::autostarted();
    let page_arg = arg_value(&args, "--page").or_else(|| std::env::var("SYLL_PAGE").ok());
    let initial_page = page_arg.as_deref().map(parse_page).unwrap_or(Page::Dictate);

    forget_stale_pill_position();
    let handle = init_handle(demo_mode, initial_page);
    if let Some(tab) = page_arg.as_deref().and_then(parse_settings_tab) {
        handle.settings_tab.set(tab);
    }
    if args.iter().any(|a| a == "--preview-pill") {
        handle.send(Action::StartDemoPill);
    }
    let initial_shortcut = handle.snapshot.with(|s| s.settings.shortcut.clone());
    let initial_theme = arg_value(&args, "--theme")
        .or_else(|| std::env::var("SYLL_THEME").ok())
        .unwrap_or_else(|| handle.snapshot.with(|s| s.settings.theme.clone()));

    match initial_theme.as_str() {
        "dark" => set_theme_mode(ThemeMode::Dark),
        "light" => set_theme_mode(ThemeMode::Light),
        _ => set_theme_mode(ThemeMode::System),
    }

    let h_view = handle.clone();
    let h_shortcut = handle.clone();
    let h_tray_dictate = handle.clone();
    let h_tray_demo = handle.clone();
    let h_tray_quit = handle.clone();
    let h_tray_update = handle.clone();
    let h_single = handle.clone();

    let tray_menu = os::TrayMenu::new()
        .label(concat!("Syll ", env!("CARGO_PKG_VERSION")))
        .item("Show Syll", os::show_window)
        .item("Start / Stop Dictation", move || {
            h_tray_dictate.send(Action::ToggleDictation);
        })
        .item("Preview Live Pill", move || {
            h_tray_demo.send(Action::StartDemoPill);
        })
        .separator()
        .item("Check for Updates…", move || {
            h_tray_update.send(Action::CheckForUpdates);
            h_tray_update.open_settings(SettingsTab::Updates);
            os::show_window();
        })
        .separator()
        .item("Quit Syll", move || {
            h_tray_quit.send(Action::Quit);
            os::quit();
        });

    let allow_overlay = !is_headless;
    // `syll --quit` normally reaches the running Syll and ends there. If no Syll was running,
    // this process became the app itself – quit right away instead of staying open.
    let quit_on_start = args.iter().any(|a| a == "--quit");

    let mut app_builder = App::new(move |_cx| {
        if quit_on_start {
            os::quit();
        }
        ui::root_view(h_view.clone(), allow_overlay)
    })
        .title("Syll")
        .app_id(syll::data::APP_ID)
        .size(980.0, 680.0)
        .min_size(760.0, 520.0)
        .theme_recipe(theme_recipe)
        .remember_window_state()
        .hide_on_close(true)
        .start_hidden(start_hidden && !is_headless)
        .tray(
            os::Tray::new()
                .icon(include_bytes!("../../assets/brand/tray.svg"))
                .template(true)
                .tooltip("Syll — Local voice dictation")
                .menu(tray_menu),
        )
        .single_instance(move |args| {
            if args.iter().any(|a| a == "--quit") {
                h_single.send(Action::Quit);
                os::quit();
            } else if args.iter().any(|a| a == "--toggle") {
                h_single.send(Action::ToggleDictation);
            } else if args.iter().any(|a| a == "--preview-pill") {
                h_single.send(Action::StartDemoPill);
            } else {
                os::show_window();
            }
        });

    // macOS takes the Dock icon from the app bundle; elsewhere the window needs it.
    if !cfg!(target_os = "macos") {
        app_builder = app_builder.icon(include_bytes!("../icons/128x128@2x.png"));
    }

    if !syll_app::platform::is_polled_shortcut(&initial_shortcut) {
        handle.registered_shortcut.set(Some(initial_shortcut.clone()));
        app_builder = app_builder.global_shortcut(&initial_shortcut, move || {
            h_shortcut.send(Action::HotkeyTriggered);
        });
    }

    app_builder.run();
}

/// Syll 2.0 let the window system remember where the floating pill was last shown, which pinned
/// it off-centre after display changes. The pill now centres itself every time – drop the file.
fn forget_stale_pill_position() {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
    };
    if let Some(base) = base {
        let _ = std::fs::remove_file(
            base.join(syll::data::APP_ID).join("window-state-syll-pill.json"),
        );
    }
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}
