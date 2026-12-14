//! Reactive UI state and controller command bridge.
//! All signals live on the Velt UI thread; the controller thread publishes snapshots via an
//! `Arc<Mutex<Snapshot>>` and calls `velt::prelude::wake_ui()` whenever state changes.
use crate::updater::UpdateState;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    mpsc::Sender,
    Arc, Mutex,
};
use syll::data::{AiProvider, Entry, Replacement, SeenApp, Settings, Stats};
use syll::supervisor::Phase;
use velt::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Dictate,
    History,
    Stats,
    Dictionary,
    Ai,
    Models,
    Settings,
}

impl Page {
    pub const ALL: &'static [(Page, &'static str, &'static str)] = &[
        (Page::Dictate, "Dictate", "nav-dictate"),
        (Page::History, "History", "nav-history"),
        (Page::Stats, "Stats", "nav-stats"),
        (Page::Dictionary, "Dictionary", "nav-dictionary"),
        (Page::Ai, "AI editing", "nav-ai"),
        (Page::Models, "Voice models", "nav-models"),
        (Page::Settings, "Settings", "nav-settings"),
    ];
}

/// The sub-pages of Settings, each with its own entry in the settings sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Microphone,
    Pill,
    Typing,
    Appearance,
    Updates,
    About,
}

impl SettingsTab {
    /// Sidebar groups, in order: heading and the pages under it.
    pub const GROUPS: &'static [(&'static str, &'static [SettingsTab])] = &[
        (
            "Dictation",
            &[SettingsTab::General, SettingsTab::Microphone, SettingsTab::Pill],
        ),
        ("Output", &[SettingsTab::Typing]),
        (
            "Syll",
            &[SettingsTab::Appearance, SettingsTab::Updates, SettingsTab::About],
        ),
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::General => "General",
            SettingsTab::Microphone => "Microphone",
            SettingsTab::Pill => "Dictation pill",
            SettingsTab::Typing => "Typing & privacy",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Updates => "Updates",
            SettingsTab::About => "About",
        }
    }

    /// Stable name for test ids and `--page settings/<slug>`.
    pub fn slug(self) -> &'static str {
        match self {
            SettingsTab::General => "general",
            SettingsTab::Microphone => "microphone",
            SettingsTab::Pill => "pill",
            SettingsTab::Typing => "typing",
            SettingsTab::Appearance => "appearance",
            SettingsTab::Updates => "updates",
            SettingsTab::About => "about",
        }
    }

    pub fn from_slug(slug: &str) -> Option<SettingsTab> {
        Self::GROUPS
            .iter()
            .flat_map(|(_, tabs)| tabs.iter().copied())
            .find(|tab| tab.slug() == slug)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PillMode {
    Hidden,
    Listening,
    Writing,
    Polishing,
    Done,
    Notice,
    Error,
}

#[derive(Clone, Debug)]
pub struct PillState {
    pub mode: PillMode,
    /// Status text (e.g. target app name, "Inserted", error reason).
    pub label: String,
    /// Secondary, muted status text (e.g. the app the text went to, the AI preset in use).
    pub detail: String,
    /// Live streaming transcript shown inside the pill while speaking.
    pub live: String,
    /// Whether the pill is driven by the interactive live demo preview.
    pub demo: bool,
    /// Seconds elapsed since recording started.
    pub elapsed_secs: u32,
}

impl Default for PillState {
    fn default() -> Self {
        Self {
            mode: PillMode::Hidden,
            label: String::new(),
            detail: String::new(),
            live: String::new(),
            demo: false,
            elapsed_secs: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModelStatus {
    pub id: String,
    pub installed: bool,
    pub active: bool,
    pub downloading: bool,
}

/// Complete UI snapshot pushed from the controller thread.
#[derive(Clone)]
pub struct Snapshot {
    /// Counts the controller's publishes; the UI takes a snapshot over only when this moves.
    pub revision: u64,
    pub data_root: String,
    pub phase: Phase,
    pub phase_detail: String,
    pub download_progress: f32,
    pub downloading_model: Option<String>,
    pub recording: bool,
    pub mic_testing: bool,
    pub capturing_shortcut: bool,
    pub capture_preview: Vec<String>,
    pub last_transcript: String,
    pub last_raw: String,
    pub last_app: String,
    pub pill: PillState,
    pub settings: Settings,
    pub history: Vec<Entry>,
    pub stats: Stats,
    pub apps: Vec<SeenApp>,
    pub microphones: Vec<String>,
    pub models: Vec<ModelStatus>,
    pub provider_has_key: Vec<(String, bool)>,
    pub warning: Option<String>,
    pub notice: Option<String>,
    pub detected_local_providers: Vec<(String, String)>,
    pub update: UpdateState,
}

impl Default for Snapshot {
    fn default() -> Self {
        let settings = Settings::default();
        let models = syll::data::MODELS
            .iter()
            .map(|m| ModelStatus {
                id: m.id.into(),
                installed: false,
                active: m.id == settings.model,
                downloading: false,
            })
            .collect();
        Self {
            revision: 0,
            data_root: syll::data::default_data_dir().display().to_string(),
            phase: Phase::Setup,
            phase_detail: String::new(),
            download_progress: -1.0,
            downloading_model: None,
            recording: false,
            mic_testing: false,
            capturing_shortcut: false,
            capture_preview: Vec::new(),
            last_transcript: String::new(),
            last_raw: String::new(),
            last_app: String::new(),
            pill: PillState::default(),
            settings,
            history: Vec::new(),
            stats: Stats::default(),
            apps: Vec::new(),
            microphones: Vec::new(),
            models,
            provider_has_key: Vec::new(),
            warning: None,
            notice: None,
            detected_local_providers: Vec::new(),
            update: UpdateState::default(),
        }
    }
}

/// Actions sent from the Velt UI / tray / global shortcut to the controller thread.
pub enum Action {
    ToggleDictation,
    /// Global hotkey was pressed: toggles in Toggle mode, starts hold-to-talk in Hold mode.
    HotkeyTriggered,
    StartDictation,
    StopDictation,
    CancelDictation,
    /// Live microphone level test inside Settings.
    TestMicrophone(bool),
    /// Runs an interactive live-transcription preview in the pill (so users can see the
    /// streaming crimson pill immediately, even before downloading a voice model).
    StartDemoPill,
    StopDemoPill,
    /// Download and activate a voice model.
    DownloadModel(String),
    SelectModel(String),
    DeleteModel(String),
    /// Settings mutations.
    UpdateSettings(Box<Settings>),
    SetShortcut(String),
    StartShortcutCapture,
    StopShortcutCapture,
    RefreshMicrophones,
    /// Dictionary / Vocabulary.
    AddWord(String),
    RemoveWord(String),
    AddReplacement(Replacement),
    RemoveReplacement(String),
    ForgetLearned { from: String, to: String },
    /// History.
    CorrectHistory { at: String, old: String, updated: String },
    DeleteHistory(usize),
    ClearHistory,
    ResetStats,
    /// AI editing providers & keys.
    SaveProvider { provider: AiProvider, api_key: Option<String> },
    DeleteProvider(String),
    ScanLocalProviders,
    /// Onboarding.
    FinishOnboarding,
    /// Dismiss top banner.
    ClearWarning,
    /// App auto-updater (GitHub Releases).
    CheckForUpdates,
    DownloadUpdate,
    InstallUpdate,
    /// Clean shutdown.
    Quit,
}

/// Shared handle cloned into views and handlers.
#[derive(Clone)]
pub struct AppHandle {
    pub tx: Sender<Action>,
    pub shared: Arc<Mutex<Snapshot>>,
    pub audio_level: Arc<AtomicU32>,
    pub snapshot: Signal<Snapshot>,
    pub page: Signal<Page>,
    pub pill_window: Signal<Option<WindowHandle>>,
    pub capturing_shortcut: Signal<bool>,
    pub registered_shortcut: Signal<Option<String>>,
    pub shortcut_error: Signal<Option<String>>,
    /// The open Settings sub-page.
    pub settings_tab: Signal<SettingsTab>,
    /// Where "Back" in Settings returns to.
    pub back_page: Signal<Page>,
}

impl AppHandle {
    pub fn send(&self, action: Action) {
        let _ = self.tx.send(action);
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.audio_level.load(Ordering::Relaxed))
    }

    /// Takes over the latest snapshot the controller published – only when it is new. Writing the
    /// signal marks the UI for another build, so copying it on every build would rebuild the
    /// window every frame (a full CPU core, and scrolling that stutters).
    pub fn sync_from_shared(&self) {
        let Ok(latest) = self.shared.lock() else {
            return;
        };
        if latest.revision == self.snapshot.with(|s| s.revision) {
            return;
        }
        let prev_capturing = self.snapshot.with(|s| s.capturing_shortcut);
        if prev_capturing && !latest.capturing_shortcut {
            self.capturing_shortcut.set(false);
        }
        self.snapshot.set(latest.clone());
    }

    /// Opens Settings on `tab`, remembering the page to return to.
    pub fn open_settings(&self, tab: SettingsTab) {
        let current = self.page.get();
        if current != Page::Settings {
            self.back_page.set(current);
        }
        self.settings_tab.set(tab);
        self.page.set(Page::Settings);
    }

    /// Mutates a copy of current settings and sends `Action::UpdateSettings`.
    pub fn update_settings(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.snapshot.with(|snap| snap.settings.clone());
        f(&mut s);
        self.send(Action::UpdateSettings(Box::new(s)));
    }
}
