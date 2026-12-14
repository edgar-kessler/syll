//! Headless GPU/UI tests for Syll powered by `velt::testing::TestApp`.
use std::sync::{
    atomic::AtomicU32,
    mpsc, Arc, Mutex,
};
use syll_app::{
    pill::{self, PILL_COMPACT_W, PILL_MAX_W},
    state::{AppHandle, Page, PillMode, PillState, SettingsTab, Snapshot},
    theme_recipe, ui,
};
use velt::prelude::*;
use velt::testing::TestApp;

fn demo_snapshot() -> Snapshot {
    let mut snap = Snapshot::default();
    snap.settings.onboarded = true;
    snap.phase = syll::supervisor::Phase::Ready;
    snap.pill = PillState {
        mode: PillMode::Listening,
        label: "T3 Code".into(),
        detail: String::new(),
        live: "Okay, so I'm testing live local dictation with Syll. Every word stays private on this device.".into(),
        demo: true,
        elapsed_secs: 6,
    };
    snap.last_transcript = "Ship the Velt UI rewrite with the live crimson dictation pill.".into();
    snap.last_app = "T3 Code".into();
    snap.history.push(syll::data::Entry {
        text: "Ship the Velt UI rewrite with the live crimson dictation pill.".into(),
        app: "T3 Code".into(),
        at: "2026-12-14 19:08".into(),
        seconds: 4.8,
        raw: String::new(),
    });
    snap.stats.record("T3 Code", 140, 52.0);
    snap.stats.record("Slack", 85, 31.0);
    snap
}

fn test_handle(initial: Snapshot) -> (AppHandle, mpsc::Receiver<syll_app::state::Action>) {
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Mutex::new(initial.clone()));
    let audio_level = Arc::new(AtomicU32::new(0.6f32.to_bits()));
    let handle = AppHandle {
        tx,
        shared,
        audio_level,
        snapshot: Signal::new(initial),
        page: Signal::new(Page::Dictate),
        pill_window: Signal::new(None),
        capturing_shortcut: Signal::new(false),
        registered_shortcut: Signal::new(None),
        shortcut_error: Signal::new(None),
        settings_tab: Signal::new(SettingsTab::General),
        back_page: Signal::new(Page::Dictate),
    };
    (handle, rx)
}

#[test]
fn unchanged_snapshot_does_not_rebuild_the_window() {
    let (handle, _rx) = test_handle(demo_snapshot());
    let before = velt::core::dirty_epoch();
    handle.sync_from_shared();
    assert_eq!(
        velt::core::dirty_epoch(),
        before,
        "taking over an unchanged snapshot must not schedule another build"
    );
    handle.shared.lock().unwrap().revision += 1;
    handle.sync_from_shared();
    assert_ne!(velt::core::dirty_epoch(), before, "a new snapshot must reach the UI");
}

#[test]
fn pill_width_expands_from_compact_to_streaming_cap() {
    let compact = PillState {
        mode: PillMode::Listening,
        live: String::new(),
        ..Default::default()
    };
    assert_eq!(pill::pill_width(&compact), PILL_COMPACT_W);

    let short = PillState {
        mode: PillMode::Listening,
        live: "Hello world".into(),
        ..Default::default()
    };
    let sw = pill::pill_width(&short);
    assert!(sw > PILL_COMPACT_W && sw < PILL_MAX_W);

    let long = PillState {
        mode: PillMode::Listening,
        live: "This is a much longer live dictation sentence that keeps streaming smoothly across the horizontal capsule without wrapping onto a second line.".into(),
        ..Default::default()
    };
    assert_eq!(pill::pill_width(&long), PILL_MAX_W);

    let (tail, overflowed) = pill::visible_live_tail(&long.live, PILL_MAX_W);
    assert!(overflowed);
    assert!(tail.ends_with("second line."));
}

#[test]
fn navigates_all_seven_pages_without_errors() {
    let (handle, _rx) = test_handle(demo_snapshot());
    let h = handle.clone();
    let mut app = TestApp::new(move |_cx| ui::root_view(h.clone(), false))
        .title("Syll")
        .size(980.0, 680.0)
        .dark();

    app.settle();
    app.assert_no_errors();
    app.assert_visible("#dictation-pill");
    app.assert_visible("#pill-live-text");

    for (tid, expected_heading) in [
        ("#nav-history", "History"),
        ("#nav-stats", "Stats"),
        ("#nav-dictionary", "Dictionary"),
        ("#nav-ai", "AI editing"),
        ("#nav-models", "Voice models"),
        ("#nav-settings", "Settings"),
        ("#settings-back", "Voice models"),
        ("#nav-dictate", "Dictate"),
    ] {
        app.click(tid);
        app.settle();
        app.assert_no_errors();
        assert!(
            app.tree_text().contains(expected_heading),
            "expected '{expected_heading}' after clicking {tid}"
        );
    }
    // Back from Settings returns to the page it was opened from.
    assert_eq!(handle.page.get(), Page::Dictate);
}

#[test]
fn settings_sections_search_and_back_work() {
    let (handle, rx) = test_handle(demo_snapshot());
    let h = handle.clone();
    let mut app = TestApp::new(move |_cx| ui::root_view(h.clone(), false))
        .title("Syll")
        .size(980.0, 680.0)
        .dark();

    app.settle();
    app.click("#nav-history");
    app.settle();
    app.press("CmdOrCtrl+,");
    app.settle();
    assert_eq!(handle.page.get(), Page::Settings);
    app.assert_visible("#settings-page-general");

    for slug in [
        "microphone",
        "pill",
        "typing",
        "appearance",
        "updates",
        "about",
        "general",
    ] {
        app.click(&format!("#settings-nav-{slug}"));
        app.settle();
        app.assert_no_errors();
        app.assert_visible(&format!("#settings-page-{slug}"));
    }

    // Search finds a setting on another page and opens it.
    app.fill("#settings-search", "clipboard");
    app.settle();
    app.assert_visible("#settings-result-0");
    app.click("#settings-result-0");
    app.settle();
    app.assert_visible("#settings-page-typing");
    app.assert_visible("#switch-restore-clipboard");

    // Changing a setting sends the whole updated settings to the controller.
    while rx.try_recv().is_ok() {}
    app.click("#switch-append-space");
    app.settle();
    let mut saw_update = false;
    while let Ok(act) = rx.try_recv() {
        if let syll_app::state::Action::UpdateSettings(s) = act {
            saw_update |= s.append_space;
        }
    }
    assert!(saw_update, "expected UpdateSettings with append_space on");

    // Theme cards switch the theme.
    app.click("#settings-nav-appearance");
    app.settle();
    app.click("#theme-option-light");
    app.settle();
    assert_eq!(theme_mode(), ThemeMode::Light);

    // Back returns to History; Escape also leaves Settings.
    app.click("#settings-back");
    app.settle();
    assert_eq!(handle.page.get(), Page::History);
    app.press("CmdOrCtrl+,");
    app.settle();
    app.assert_visible("#settings-page-appearance");
    app.press("Escape");
    app.settle();
    assert_eq!(handle.page.get(), Page::History);
    app.assert_no_errors();
}

#[test]
fn theme_toggle_and_dictionary_actions_emit_commands() {
    let (handle, rx) = test_handle(demo_snapshot());
    let h = handle.clone();
    let mut app = TestApp::new(move |_cx| ui::root_view(h.clone(), false))
        .title("Syll")
        .size(980.0, 680.0)
        .light();

    set_theme_recipe(theme_recipe);
    app.settle();
    app.click("#nav-dictionary");
    app.settle();
    app.fill("#vocab-word-input", "Kubernetes");
    app.click("#btn-add-word");
    app.settle();

    let mut saw_add = false;
    while let Ok(act) = rx.try_recv() {
        if let syll_app::state::Action::AddWord(w) = act {
            if w == "Kubernetes" {
                saw_add = true;
            }
        }
    }
    assert!(saw_add, "expected AddWord(\"Kubernetes\") action");
    app.assert_no_errors();
}

#[test]
fn onboarding_flow_steps_and_skip_work() {
    let mut snap = Snapshot::default();
    snap.settings.onboarded = false;
    let (handle, rx) = test_handle(snap);
    let h = handle.clone();
    let mut app = TestApp::new(move |_cx| ui::root_view(h.clone(), false))
        .title("Syll")
        .size(980.0, 680.0)
        .dark();

    app.settle();
    assert!(app.tree_text().contains("Welcome to Syll"));
    app.click("#btn-onboarding-next");
    app.settle();
    assert!(app.tree_text().contains("Pick a voice model"));
    app.click("#btn-onboarding-skip");
    app.settle();

    let mut finished = false;
    while let Ok(act) = rx.try_recv() {
        if matches!(act, syll_app::state::Action::FinishOnboarding) {
            finished = true;
        }
    }
    assert!(finished, "expected FinishOnboarding action");
    app.assert_no_errors();
}

#[test]
fn settings_shortcut_recorder_and_mic_test_work() {
    let (handle, rx) = test_handle(demo_snapshot());
    let h = handle.clone();
    let mut app = TestApp::new(move |_cx| ui::root_view(h.clone(), false))
        .title("Syll")
        .size(980.0, 680.0)
        .dark();

    app.settle();
    app.click("#nav-settings");
    app.settle();
    app.assert_visible("#btn-shortcut-change");
    app.assert_visible("#segmented-recording-style");

    app.click("#btn-shortcut-change");
    app.settle();
    app.assert_visible("#shortcut-capture-pill");
    app.click("#btn-shortcut-cancel");
    app.settle();
    app.assert_visible("#btn-shortcut-change");

    app.click("#settings-nav-microphone");
    app.settle();
    app.assert_visible("#btn-mic-test");
    app.click("#btn-mic-test");
    app.settle();
    let mut saw_mic_test = false;
    while let Ok(act) = rx.try_recv() {
        if matches!(act, syll_app::state::Action::TestMicrophone(true)) {
            saw_mic_test = true;
        }
    }
    assert!(saw_mic_test, "expected TestMicrophone(true) action");
    app.assert_no_errors();
}

fn gallery_state(mode: PillMode, label: &str, detail: &str, live: &str) -> PillState {
    PillState {
        mode,
        label: label.into(),
        detail: detail.into(),
        live: live.into(),
        demo: true,
        elapsed_secs: 3,
    }
}

/// Renders every pill state (floating overlay look) into one image for design review:
/// `SYLL_GALLERY=/path/out.png cargo test -p syll-app --test ui pill_gallery -- --ignored`
#[test]
#[ignore]
fn pill_gallery() {
    let states = vec![
        gallery_state(PillMode::Listening, "", "", ""),
        gallery_state(PillMode::Listening, "", "", "Okay so the new pill"),
        gallery_state(
            PillMode::Listening,
            "",
            "",
            "Okay, so I'm testing live local dictation with Syll. Every word stays private on this device and lands right where I am typing.",
        ),
        gallery_state(PillMode::Writing, "", "", ""),
        gallery_state(PillMode::Polishing, "Polishing", "Formal", ""),
        gallery_state(PillMode::Done, "Inserted", "Notes", ""),
        gallery_state(PillMode::Done, "Copied", "Clipboard", ""),
        gallery_state(PillMode::Notice, "No speech heard", "", ""),
        gallery_state(PillMode::Notice, "Copied", syll_app::platform::PASTE_HINT, ""),
        gallery_state(PillMode::Error, "Microphone access is blocked", "", ""),
        gallery_state(PillMode::Error, "Transcription failed: the speech engine stopped responding while loading the model file from disk", "", ""),
    ];
    let level = Arc::new(AtomicU32::new(0.55f32.to_bits()));
    let mut app = TestApp::new(move |_cx| {
        let mut list = col().gap(18.0).p(28.0).items_center();
        for s in &states {
            let w = pill::pill_width(s);
            list = list.child(
                div()
                    .w(w)
                    .h(pill::PILL_HEIGHT)
                    .child(pill::pill_capsule(s, level.clone(), true)),
            );
        }
        col()
            .full()
            .bg(Color::rgb(0.16, 0.17, 0.2))
            .items_center()
            .justify(Justify::Center)
            .child(list)
    })
    .size(640.0, 750.0)
    .scale(2.0)
    .dark();
    app.wait_ms(900);
    app.assert_no_errors();
    let out = std::env::var("SYLL_GALLERY").unwrap_or_else(|_| "target/pill-gallery.png".into());
    app.screenshot().save_png(&out).unwrap();
}
