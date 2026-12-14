//! Controller thread: owns `Store`, `Recorder`, `Supervisor`, streaming live preview,
//! AI polishing, vocabulary learning, and the interactive live pill demo.
use crate::{
    ai,
    platform::{self, Cue, TargetApp},
    secret,
    state::{Action, ModelStatus, PillMode, PillState, Snapshot},
    updater::{self, ReleaseInfo, UpdateState, UpdateStatus},
};
use anyhow::Result;
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use syll::{
    audio::{self, Recorder},
    data::{self, Family, SeenApp, Store},
    protocol::{Command, Event},
    supervisor::{Phase, Supervisor},
    vocab,
};

const MAX_RECORDING_SECS: f32 = 120.0;
const PREVIEW_INTERVAL: Duration = Duration::from_millis(380);
const COMMIT_THRESHOLD_SECS: f32 = 9.0;
const FORCE_COMMIT_SECS: f32 = 20.0;

const DEMO_WORDS: &[&str] = &[
    "Okay,",
    "so",
    "I'm",
    "testing",
    "live",
    "local",
    "dictation",
    "with",
    "Syll.",
    "Every",
    "word",
    "stays",
    "private",
    "on",
    "this",
    "device,",
    "streams",
    "straight",
    "into",
    "the",
    "pill",
    "at",
    "120",
    "frames",
    "per",
    "second,",
    "and",
    "lands",
    "wherever",
    "you're",
    "typing.",
];

struct DemoRun {
    started: Instant,
    word_index: usize,
    last_word: Instant,
}

struct ActiveRecording {
    recorder: Recorder,
    started: Instant,
    started_via_hotkey: bool,
    target: TargetApp,
    committed_samples: usize,
    committed_text: String,
    preview_text: String,
    last_preview: Instant,
    preview_in_flight: bool,
    pending_commit: bool,
    detected_language: Option<String>,
    temp_files: Vec<PathBuf>,
}

struct AiResult {
    raw: String,
    edited: Result<String, String>,
    seconds: f32,
    target: TargetApp,
}

/// How often Syll looks for a new release while it runs.
const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Retry delay after a failed check or download (offline, rate limited).
const UPDATE_RETRY_AFTER: Duration = Duration::from_secs(30 * 60);

enum UpdateMsg {
    Checked(Result<Option<ReleaseInfo>, String>),
    Progress(f32),
    Downloaded(Result<PathBuf, String>),
}

pub struct ControllerHandles {
    pub tx: Sender<Action>,
    pub shared: Arc<Mutex<Snapshot>>,
    pub audio_level: Arc<AtomicU32>,
}

/// Starts the background controller thread and returns handles for the Velt UI.
pub fn spawn(headless_demo: bool) -> ControllerHandles {
    let store = Store::open().unwrap_or_else(|_| {
        let root = std::env::temp_dir().join("syll-fallback");
        let _ = fs::create_dir_all(root.join("models"));
        Store {
            root,
            settings: Default::default(),
            history: Vec::new(),
            apps: Vec::new(),
            stats: Default::default(),
            warning: Some("Couldn't open Syll data folder; using a temporary folder.".into()),
            fresh: true,
        }
    });

    let initial = build_snapshot(
        &store,
        Phase::Setup,
        String::new(),
        -1.0,
        None,
        false,
        false,
        false,
        Vec::new(),
        String::new(),
        String::new(),
        String::new(),
        PillState::default(),
        // Listing microphones can wait for macOS's permission prompt – the controller thread
        // fills them in, so the window never waits for it.
        Vec::new(),
        Vec::new(),
        None,
        UpdateState::default(),
    );

    let shared = Arc::new(Mutex::new(initial));
    let audio_level = Arc::new(AtomicU32::new(0.0f32.to_bits()));
    let (tx, rx) = mpsc::channel();

    let shared_bg = shared.clone();
    let level_bg = audio_level.clone();
    std::thread::Builder::new()
        .name("syll-controller".into())
        .spawn(move || {
            let mut ctrl = Controller::new(store, shared_bg, level_bg, headless_demo);
            if headless_demo {
                ctrl.seed_demo_state();
            } else {
                ctrl.ensure_engine_ready();
            }
            ctrl.run(rx);
        })
        .expect("spawn controller thread");

    ControllerHandles {
        tx,
        shared,
        audio_level,
    }
}

struct Controller {
    store: Store,
    supervisor: Supervisor,
    shared: Arc<Mutex<Snapshot>>,
    audio_level: Arc<AtomicU32>,
    recording: Option<ActiveRecording>,
    mic_test: Option<Recorder>,
    capturing_shortcut: bool,
    capture_combo: Vec<String>,
    capture_had_key: bool,
    capture_wait_release: bool,
    polled_hotkey_down: bool,
    pending_final: Option<(TargetApp, f32, String, Vec<PathBuf>)>,
    ai_rx: Option<Receiver<AiResult>>,
    local_scan_rx: Option<Receiver<Vec<(String, String)>>>,
    /// Microphone list being read in the background (macOS may hold it until the permission
    /// prompt is answered – nothing else has to wait for that).
    mic_list_rx: Option<Receiver<Vec<String>>>,
    update_rx: Option<Receiver<UpdateMsg>>,
    update: UpdateState,
    /// When to look for a new release next (`None` in demo mode).
    next_update_check: Option<Instant>,
    demo_mode: bool,
    demo: Option<DemoRun>,
    downloading_model: Option<String>,
    microphones: Vec<String>,
    detected_local_providers: Vec<(String, String)>,
    pill: PillState,
    pill_hide_at: Option<Instant>,
    last_transcript: String,
    last_raw: String,
    last_app: String,
    notice: Option<String>,
    last_activity: Instant,
}

impl Controller {
    fn new(
        store: Store,
        shared: Arc<Mutex<Snapshot>>,
        audio_level: Arc<AtomicU32>,
        demo_mode: bool,
    ) -> Self {
        Self {
            store,
            supervisor: Supervisor::default(),
            shared,
            audio_level,
            recording: None,
            mic_test: None,
            capturing_shortcut: false,
            capture_combo: Vec::new(),
            capture_had_key: false,
            capture_wait_release: false,
            polled_hotkey_down: false,
            pending_final: None,
            ai_rx: None,
            local_scan_rx: None,
            mic_list_rx: Some({
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new()
                    .name("syll-mic-list".into())
                    .spawn(move || {
                        let _ = tx.send(audio::devices());
                    })
                    .ok();
                rx
            }),
            update_rx: None,
            update: UpdateState::default(),
            next_update_check: (!demo_mode).then(|| Instant::now() + Duration::from_secs(8)),
            demo_mode,
            demo: None,
            downloading_model: None,
            microphones: Vec::new(),
            detected_local_providers: Vec::new(),
            pill: PillState::default(),
            pill_hide_at: None,
            last_transcript: String::new(),
            last_raw: String::new(),
            last_app: String::new(),
            notice: None,
            last_activity: Instant::now(),
        }
    }

    /// Populates realistic sample data for `--demo` screenshots & testing without touching disk.
    fn seed_demo_state(&mut self) {
        self.store.settings.onboarded = true;
        self.supervisor.phase = Phase::Ready;
        self.pill = PillState {
            mode: PillMode::Listening,
            label: "T3 Code".into(),
            detail: String::new(),
            live: "Okay, so I'm testing live local dictation with Syll. Every word stays private on this device, and it's so fast.".into(),
            demo: true,
            elapsed_secs: 7,
        };
        self.last_transcript = "Ship the Velt UI rewrite with the live crimson dictation pill and push the new repository.".into();
        self.last_app = "T3 Code".into();
        self.audio_level.store(0.62f32.to_bits(), Ordering::Relaxed);
        if self.store.history.is_empty() {
            self.store.history = vec![
                data::Entry {
                    text: "Ship the Velt UI rewrite with the live crimson dictation pill and push the new repository.".into(),
                    app: "T3 Code".into(),
                    at: "2026-12-14 19:08".into(),
                    seconds: 5.4,
                    raw: String::new(),
                },
                data::Entry {
                    text: "Hi Lena, Thursday at 10 works great for the architecture walkthrough. I will share the updated Rust benchmarks beforehand.".into(),
                    app: "Mail".into(),
                    at: "2026-12-14 17:42".into(),
                    seconds: 7.2,
                    raw: "hi lena um thursday at ten works great for the architecture walkthrough uh i will share the updated rust benchmarks beforehand".into(),
                },
                data::Entry {
                    text: "Can you check why the Metal swapchain resizes twice on window reveal?".into(),
                    app: "Slack".into(),
                    at: "2026-12-14 15:19".into(),
                    seconds: 4.1,
                    raw: String::new(),
                },
            ];
        }
        if self.store.stats.days.is_empty() {
            self.store.stats.since = "2026-12-08".into();
            for (day, dictations, words, secs) in [
                ("2026-12-08", 12, 390, 148.0),
                ("2026-12-09", 18, 610, 232.0),
                ("2026-12-10", 15, 520, 196.0),
                ("2026-12-11", 24, 840, 310.0),
                ("2026-12-12", 19, 680, 255.0),
                ("2026-12-13", 14, 495, 184.0),
                ("2026-12-14", 27, 960, 352.0),
            ] {
                self.store.stats.days.insert(
                    day.into(),
                    data::Tally {
                        dictations,
                        words,
                        seconds: secs,
                    },
                );
            }
            for (app, dictations, words, secs) in [
                ("T3 Code", 48, 1780, 640.0),
                ("Slack", 34, 1120, 420.0),
                ("Mail", 26, 980, 380.0),
                ("Notes", 21, 615, 237.0),
            ] {
                self.store.stats.apps.insert(
                    app.into(),
                    data::Tally {
                        dictations,
                        words,
                        seconds: secs,
                    },
                );
            }
        }
        self.publish();
    }

    fn run(&mut self, rx: Receiver<Action>) {
        self.publish();
        loop {
            let wait = if self.capturing_shortcut {
                Duration::from_millis(16)
            } else if self.recording.is_some()
                || self.demo.is_some()
                || self.mic_test.is_some()
                || platform::is_polled_shortcut(&self.store.settings.shortcut)
            {
                Duration::from_millis(20)
            } else {
                Duration::from_millis(80)
            };

            match rx.recv_timeout(wait) {
                Ok(Action::Quit) => {
                    self.supervisor.stop();
                    break;
                }
                Ok(action) => self.handle(action),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.supervisor.stop();
                    break;
                }
            }

            while let Ok(action) = rx.try_recv() {
                if matches!(action, Action::Quit) {
                    self.supervisor.stop();
                    return;
                }
                self.handle(action);
            }

            self.tick();
        }
    }

    fn handle(&mut self, action: Action) {
        self.last_activity = Instant::now();
        match action {
            Action::ToggleDictation => {
                if self.recording.is_some() {
                    self.stop_recording();
                } else {
                    self.start_recording(false);
                }
            }
            Action::HotkeyTriggered => {
                if self.recording.is_some() {
                    self.stop_recording();
                } else {
                    self.start_recording(true);
                }
            }
            Action::StartDictation => {
                if self.recording.is_none() {
                    self.start_recording(false);
                }
            }
            Action::StopDictation => {
                if self.recording.is_some() {
                    self.stop_recording();
                }
            }
            Action::CancelDictation => {
                self.cancel_all();
            }
            Action::TestMicrophone(on) => {
                if on && self.recording.is_none() {
                    self.mic_test = Recorder::start(&self.store.settings.microphone).ok();
                    if self.mic_test.is_none() {
                        self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
                    }
                } else {
                    self.mic_test = None;
                    if self.recording.is_none() && self.demo.is_none() {
                        self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
                    }
                }
            }
            Action::StartDemoPill => {
                self.start_demo_pill();
            }
            Action::StopDemoPill => {
                self.stop_demo_pill();
            }
            Action::DownloadModel(id) => {
                self.start_download(&id);
            }
            Action::SelectModel(id) => {
                if data::model(&id).is_some() {
                    self.store.settings.model = id;
                    let _ = self.store.save();
                    if data::installed(&self.store.root, &self.store.settings.model) {
                        self.load_active_model();
                    } else {
                        self.supervisor.sleep();
                        self.supervisor.phase = Phase::Setup;
                    }
                }
            }
            Action::DeleteModel(id) => {
                let dir = data::model_dir(&self.store.root, &id);
                if self.store.settings.model == id {
                    self.supervisor.sleep();
                    self.supervisor.phase = Phase::Setup;
                }
                let _ = fs::remove_dir_all(dir);
            }
            Action::UpdateSettings(new_settings) => {
                let mut next = *new_settings;
                next.validate();
                let model_changed = next.model != self.store.settings.model
                    || next.gpu != self.store.settings.gpu;
                self.store.settings = next;
                let _ = self.store.save();
                if model_changed {
                    self.ensure_engine_ready();
                }
            }
            Action::SetShortcut(shortcut) => {
                self.store.settings.shortcut = shortcut;
                self.store.settings.validate();
                self.polled_hotkey_down = false;
                let _ = self.store.save();
            }
            Action::StartShortcutCapture => {
                self.capturing_shortcut = true;
                self.capture_combo.clear();
                self.capture_had_key = false;
                // Wait for any already-held key to clear before capturing the new shortcut.
                self.capture_wait_release = !platform::pressed_physical_keys().is_empty();
                self.notice = None;
            }
            Action::StopShortcutCapture => {
                self.capturing_shortcut = false;
                self.capture_combo.clear();
                self.capture_had_key = false;
                self.capture_wait_release = false;
            }
            Action::RefreshMicrophones => {
                self.microphones = audio::devices();
            }
            Action::AddWord(word) => {
                let w = word.trim();
                if !w.is_empty()
                    && !self
                        .store
                        .settings
                        .vocabulary
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(w))
                {
                    self.store.settings.vocabulary.push(w.into());
                    self.store.settings.validate();
                    let _ = self.store.save();
                }
            }
            Action::RemoveWord(word) => {
                self.store
                    .settings
                    .vocabulary
                    .retain(|x| !x.eq_ignore_ascii_case(&word));
                let _ = self.store.save();
            }
            Action::AddReplacement(rep) => {
                if !rep.from.trim().is_empty() {
                    self.store
                        .settings
                        .replacements
                        .retain(|r| !r.from.eq_ignore_ascii_case(&rep.from));
                    self.store.settings.replacements.push(rep);
                    self.store.settings.validate();
                    let _ = self.store.save();
                }
            }
            Action::RemoveReplacement(from) => {
                self.store
                    .settings
                    .replacements
                    .retain(|r| !r.from.eq_ignore_ascii_case(&from));
                let _ = self.store.save();
            }
            Action::ForgetLearned { from, to } => {
                self.store
                    .settings
                    .learned
                    .retain(|l| !(l.from == from && l.to == to));
                let _ = self.store.save();
            }
            Action::CorrectHistory { at, old, updated } => {
                let updated = updated.trim().to_string();
                if !updated.is_empty() && updated != old {
                    if self.store.settings.learn {
                        let found = vocab::corrections(&old, &updated);
                        if !found.is_empty() {
                            vocab::remember(&mut self.store.settings.learned, found);
                            let _ = self.store.save();
                        }
                    }
                    let _ = self.store.correct(&at, &old, updated);
                }
            }
            Action::DeleteHistory(index) => {
                if index < self.store.history.len() {
                    self.store.history.remove(index);
                    let _ = data::atomic_json(
                        &self.store.root.join("history.json"),
                        &self.store.history,
                    );
                }
            }
            Action::ClearHistory => {
                let _ = self.store.clear();
            }
            Action::ResetStats => {
                let _ = self.store.reset_stats();
            }
            Action::SaveProvider { provider, api_key } => {
                if let Some(key) = api_key {
                    let _ = secret::write(&provider.id, &key);
                }
                if let Some(existing) = self
                    .store
                    .settings
                    .ai
                    .providers
                    .iter_mut()
                    .find(|p| p.id == provider.id)
                {
                    *existing = provider;
                } else {
                    self.store.settings.ai.providers.push(provider);
                }
                self.store.settings.validate();
                let _ = self.store.save();
            }
            Action::DeleteProvider(id) => {
                self.store
                    .settings
                    .ai
                    .providers
                    .retain(|p| p.id != id);
                let _ = secret::delete(&id);
                let _ = self.store.save();
            }
            Action::ScanLocalProviders => {
                let (tx, rx) = mpsc::channel();
                self.local_scan_rx = Some(rx);
                std::thread::spawn(move || {
                    let found: Vec<(String, String)> = ai::find_local()
                        .into_iter()
                        .map(|(provider, _models)| (provider.name, provider.base_url))
                        .collect();
                    let _ = tx.send(found);
                });
            }
            Action::FinishOnboarding => {
                self.store.settings.onboarded = true;
                let _ = self.store.save();
                self.ensure_engine_ready();
            }
            Action::ClearWarning => {
                self.store.warning = None;
                self.notice = None;
            }
            Action::CheckForUpdates => {
                self.start_update_check();
            }
            Action::DownloadUpdate => {
                self.start_update_download();
            }
            Action::InstallUpdate => {
                if let Some(archive) = self.update.staged_archive.clone() {
                    self.update.status = UpdateStatus::Installing;
                    self.publish();
                    match updater::install_and_restart(&archive) {
                        Ok(()) => {
                            self.supervisor.stop();
                            std::process::exit(0);
                        }
                        Err(err) => {
                            self.update.status = UpdateStatus::Error;
                            self.update.error = err;
                        }
                    }
                }
            }
            Action::Quit => {}
        }
        self.publish();
    }

    fn tick(&mut self) {
        let mut dirty = false;

        // 0. Hardware-level shortcut capture (supports single modifiers like Right Option,
        //    Right Cmd, Fn, Caps Lock, F-keys, AND multi-key combinations).
        if self.capturing_shortcut {
            let down = platform::pressed_physical_keys();
            if self.capture_wait_release {
                if down.is_empty() {
                    self.capture_wait_release = false;
                }
            } else if down.iter().any(|k| k == "Escape") && self.capture_combo.is_empty() {
                self.capturing_shortcut = false;
                self.capture_combo.clear();
                self.capture_had_key = false;
                dirty = true;
            } else if !down.is_empty() {
                for key in &down {
                    if key == "Escape" {
                        continue;
                    }
                    if !self.capture_combo.contains(key) && self.capture_combo.len() < 4 {
                        self.capture_combo.push(key.clone());
                        self.capture_had_key = true;
                        dirty = true;
                    }
                }
            } else if self.capture_had_key {
                // All keys released -> finalize captured shortcut!
                if let Some(accel) = finalize_captured_combo(&self.capture_combo) {
                    self.store.settings.shortcut = accel;
                    self.store.settings.validate();
                    let _ = self.store.save();
                    self.polled_hotkey_down = false;
                    self.notice = None;
                } else {
                    self.notice = Some(
                        "Pick a modifier (e.g. Right Option, Fn), a Function key (F1–F20), or a key combination."
                            .into(),
                    );
                }
                self.capturing_shortcut = false;
                self.capture_combo.clear();
                self.capture_had_key = false;
                dirty = true;
            }
        } else if platform::is_polled_shortcut(&self.store.settings.shortcut) {
            // Global hardware watcher for single-modifier / side-specific shortcuts (e.g. RightOption).
            let held = platform::shortcut_keys_held(&self.store.settings.shortcut);
            if held && !self.polled_hotkey_down {
                self.polled_hotkey_down = true;
                if self.recording.is_some() {
                    self.stop_recording();
                } else {
                    self.start_recording(true);
                }
                dirty = true;
            } else if !held && self.polled_hotkey_down {
                self.polled_hotkey_down = false;
                if !self.store.settings.toggle {
                    if let Some(rec) = &self.recording {
                        if rec.started_via_hotkey && rec.started.elapsed() >= Duration::from_millis(200) {
                            self.stop_recording();
                            dirty = true;
                        }
                    }
                }
            }
        }

        // 1. Poll local provider scan.
        if let Some(rx) = &self.mic_list_rx {
            match rx.try_recv() {
                Ok(list) => {
                    self.microphones = list;
                    self.mic_list_rx = None;
                    dirty = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.mic_list_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.local_scan_rx {
            if let Ok(found) = rx.try_recv() {
                self.detected_local_providers = found;
                self.local_scan_rx = None;
                dirty = true;
            }
        }

        // 1b. Background update check: shortly after start, then every few hours.
        if let Some(due) = self.next_update_check {
            if Instant::now() >= due {
                let busy = matches!(
                    self.update.status,
                    UpdateStatus::Checking
                        | UpdateStatus::Downloading
                        | UpdateStatus::Ready
                        | UpdateStatus::Installing
                );
                if self.store.settings.auto_update && !busy && !self.demo_mode {
                    self.start_update_check();
                    dirty = true;
                }
                self.next_update_check = Some(Instant::now() + UPDATE_CHECK_EVERY);
            }
        }

        // 1c. Poll update check / download messages.
        if let Some(rx) = self.update_rx.take() {
            let mut keep = true;
            let mut auto_dl = false;
            while let Ok(msg) = rx.try_recv() {
                dirty = true;
                match msg {
                    UpdateMsg::Checked(Ok(Some(info))) => {
                        self.update.version = info.version;
                        self.update.download_url = info.download_url;
                        self.update.size = info.size;
                        self.update.error.clear();
                        self.update.progress = -1.0;
                        self.update.status = UpdateStatus::Available;
                        keep = false;
                        if self.store.settings.auto_update {
                            auto_dl = true;
                        }
                    }
                    UpdateMsg::Checked(Ok(None)) => {
                        self.update.status = UpdateStatus::UpToDate;
                        self.update.error.clear();
                        keep = false;
                    }
                    UpdateMsg::Checked(Err(err)) => {
                        self.update.status = UpdateStatus::Error;
                        self.update.error = err;
                        keep = false;
                        // Offline or rate limited: try again sooner than the regular interval.
                        if let Some(next) = self.next_update_check.as_mut() {
                            *next = (*next).min(Instant::now() + UPDATE_RETRY_AFTER);
                        }
                    }
                    UpdateMsg::Progress(p) => {
                        self.update.status = UpdateStatus::Downloading;
                        self.update.progress = p;
                    }
                    UpdateMsg::Downloaded(Ok(path)) => {
                        self.update.status = UpdateStatus::Ready;
                        self.update.progress = 1.0;
                        self.update.staged_archive = Some(path);
                        self.update.error.clear();
                        keep = false;
                    }
                    UpdateMsg::Downloaded(Err(err)) => {
                        self.update.status = UpdateStatus::Error;
                        self.update.error = err;
                        keep = false;
                        if let Some(next) = self.next_update_check.as_mut() {
                            *next = (*next).min(Instant::now() + UPDATE_RETRY_AFTER);
                        }
                    }
                }
            }
            if keep {
                self.update_rx = Some(rx);
            }
            if auto_dl {
                self.start_update_download();
            }
        }

        // 2. Poll interactive demo pill animation.
        if let Some(demo) = self.demo.as_mut() {
            let elapsed = demo.started.elapsed().as_secs_f32();
            // Smooth voice-like waveform envelope.
            let wave = (elapsed * 6.5).sin().abs() * 0.45
                + (elapsed * 14.3).sin().abs() * 0.35
                + 0.14;
            self.audio_level
                .store(wave.clamp(0.08, 0.96).to_bits(), Ordering::Relaxed);

            if demo.word_index == 0 && demo.started.elapsed() >= Duration::from_millis(900) {
                demo.word_index = 1;
                demo.last_word = Instant::now();
                self.pill.live = DEMO_WORDS[0].to_string();
                self.pill.elapsed_secs = demo.started.elapsed().as_secs() as u32;
                dirty = true;
            } else if demo.word_index > 0
                && demo.word_index < DEMO_WORDS.len()
                && demo.last_word.elapsed() >= Duration::from_millis(240)
            {
                let next_word = DEMO_WORDS[demo.word_index];
                if !self.pill.live.is_empty() {
                    self.pill.live.push(' ');
                }
                self.pill.live.push_str(next_word);
                demo.word_index += 1;
                demo.last_word = Instant::now();
                self.pill.elapsed_secs = demo.started.elapsed().as_secs() as u32;
                dirty = true;
            } else if demo.word_index >= DEMO_WORDS.len()
                && demo.last_word.elapsed() >= Duration::from_millis(1200)
            {
                let final_text = self.pill.live.clone();
                self.demo = None;
                self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
                self.last_transcript = final_text;
                self.last_app = "Demo Preview".into();
                self.pill = PillState {
                    mode: PillMode::Done,
                    label: "Inserted".into(),
                    detail: "Preview".into(),
                    live: String::new(),
                    demo: false,
                    elapsed_secs: 0,
                };
                self.pill_hide_at = Some(Instant::now() + Duration::from_millis(1500));
                dirty = true;
            }
        }

        // 2b. Poll live microphone test meter in Settings.
        if let Some(test_rec) = &self.mic_test {
            let norm = (test_rec.level() * 9.0).clamp(0.0, 1.0);
            self.audio_level.store(norm.to_bits(), Ordering::Relaxed);
        }

        // 3. Poll active microphone recording.
        if let Some(rec) = self.recording.as_mut() {
            let raw_level = rec.recorder.level();
            let norm = (raw_level * 8.5).clamp(0.0, 1.0);
            self.audio_level.store(norm.to_bits(), Ordering::Relaxed);

            // Hold-to-talk release detection: when Recording Style is Hold (`!toggle`) and
            // recording began via global hotkey, releasing the shortcut stops and inserts.
            if !self.store.settings.toggle
                && rec.started_via_hotkey
                && rec.started.elapsed() >= Duration::from_millis(260)
                && !platform::shortcut_keys_held(&self.store.settings.shortcut)
            {
                self.stop_recording();
                self.publish();
                return;
            }

            let secs = rec.started.elapsed().as_secs() as u32;
            if secs != self.pill.elapsed_secs {
                self.pill.elapsed_secs = secs;
                dirty = true;
            }

            if let Some(err) = rec.recorder.error() {
                self.cancel_all();
                self.show_pill_error(err);
                self.publish();
                return;
            }

            if rec.recorder.seconds() >= MAX_RECORDING_SECS {
                self.stop_recording();
                self.publish();
                return;
            }

            // Streaming live preview & silence-cut commits.
            if self.supervisor.phase == Phase::Ready
                && !rec.preview_in_flight
                && rec.last_preview.elapsed() >= PREVIEW_INTERVAL
            {
                let tap = rec.recorder.tap();
                let total_samples = tap.len();
                let waiting_secs =
                    total_samples.saturating_sub(rec.committed_samples) as f32 / tap.rate() as f32;
                let can_preview = self.store.settings.live_preview
                    && data::model(&self.store.settings.model)
                        .is_some_and(|m| m.family == Family::Parakeet || self.store.settings.gpu);

                if waiting_secs >= COMMIT_THRESHOLD_SECS {
                    let from = rec.committed_samples;
                    let pause = if waiting_secs >= FORCE_COMMIT_SECS {
                        Some(tap.quietest(from, total_samples))
                    } else {
                        tap.find_pause(from, total_samples)
                    };
                    if let Some(cut) = pause.filter(|&c| c > from) {
                        if let Ok(samples) = tap.segment(from, cut) {
                            if let Ok(wav) = write_temp_wav(&samples) {
                                rec.committed_samples = cut;
                                rec.pending_commit = true;
                                rec.preview_in_flight = true;
                                rec.last_preview = Instant::now();
                                rec.temp_files.push(wav.clone());
                                let terms =
                                    vocab::terms(&self.store.settings.vocabulary, &self.store.settings.learned);
                                let prompt = vocab::whisper_prompt(&self.store.settings.vocabulary);
                                let lang = rec
                                    .detected_language
                                    .clone()
                                    .unwrap_or_else(|| self.store.settings.language.clone());
                                let _ = self.supervisor.send(
                                    Command::Preview {
                                        audio: wav,
                                        language: lang,
                                        prompt,
                                        terms,
                                    },
                                    Phase::Ready,
                                );
                            }
                        }
                    }
                } else if can_preview && waiting_secs >= 0.45 {
                    if let Ok(samples) = tap.segment(rec.committed_samples, total_samples) {
                        if has_speech(&samples) {
                            if let Ok(wav) = write_temp_wav(&samples) {
                                rec.pending_commit = false;
                                rec.preview_in_flight = true;
                                rec.last_preview = Instant::now();
                                rec.temp_files.push(wav.clone());
                                let prompt = vocab::whisper_prompt(&self.store.settings.vocabulary);
                                let lang = rec
                                    .detected_language
                                    .clone()
                                    .unwrap_or_else(|| self.store.settings.language.clone());
                                let _ = self.supervisor.send(
                                    Command::Preview {
                                        audio: wav,
                                        language: lang,
                                        prompt,
                                        terms: Vec::new(),
                                    },
                                    Phase::Ready,
                                );
                            }
                        }
                    }
                }
            }
        }

        // 4. Poll engine events.
        let events = self.supervisor.poll();
        if !events.is_empty() {
            dirty = true;
        }
        for event in events {
            match event {
                Event::Progress { .. } => {}
                Event::Ready => {
                    self.notice = None;
                }
                Event::Downloaded => {
                    if let Some(id) = self.downloading_model.take() {
                        self.store.settings.model = id;
                        let _ = self.store.save();
                        self.load_active_model();
                    }
                }
                Event::Preview {
                    text,
                    ok,
                    language,
                } => {
                    if let Some(rec) = self.recording.as_mut() {
                        rec.preview_in_flight = false;
                        if let Some(lang) = language {
                            rec.detected_language = Some(lang);
                        }
                        if ok {
                            let clean = text.trim();
                            if rec.pending_commit {
                                if !clean.is_empty() {
                                    if !rec.committed_text.is_empty() {
                                        rec.committed_text.push(' ');
                                    }
                                    rec.committed_text.push_str(clean);
                                }
                                rec.preview_text.clear();
                            } else {
                                rec.preview_text = clean.to_string();
                            }
                            let combined = join_transcript(&rec.committed_text, &rec.preview_text);
                            if combined != self.pill.live {
                                self.pill.live = combined;
                                dirty = true;
                            }
                        }
                        rec.pending_commit = false;
                    }
                }
                Event::Result { text } => {
                    if let Some((target, seconds, prefix, temps)) = self.pending_final.take() {
                        cleanup_files(temps);
                        let combined = join_transcript(&prefix, text.trim());
                        self.finish_transcription(combined, target, seconds);
                    }
                }
                Event::Error { detail } => {
                    self.downloading_model = None;
                    if let Some((_, _, _, temps)) = self.pending_final.take() {
                        cleanup_files(temps);
                        self.show_pill_error(detail);
                    }
                }
            }
        }

        // 5. Poll AI editing result.
        if let Some(rx) = &self.ai_rx {
            if let Ok(res) = rx.try_recv() {
                self.ai_rx = None;
                match res.edited {
                    Ok(edited) if !edited.trim().is_empty() => {
                        self.deliver_text(edited.trim().to_string(), res.raw, res.target, res.seconds);
                    }
                    Ok(_) | Err(_) => {
                        self.deliver_text(res.raw.clone(), String::new(), res.target, res.seconds);
                    }
                }
                dirty = true;
            }
        }

        // 6. Auto-hide completed pill.
        if let Some(at) = self.pill_hide_at {
            if Instant::now() >= at {
                self.pill_hide_at = None;
                self.pill = PillState::default();
                dirty = true;
            }
        }

        // 7. Engine idle sleep timeout.
        let idle = self.store.settings.idle_minutes;
        if idle > 0
            && self.supervisor.phase == Phase::Ready
            && self.recording.is_none()
            && self.last_activity.elapsed() > Duration::from_secs(idle * 60)
        {
            self.supervisor.sleep();
            dirty = true;
        }

        if dirty {
            self.publish();
        }
    }

    fn start_update_check(&mut self) {
        if matches!(
            self.update.status,
            UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Installing
        ) {
            return;
        }
        self.update.status = UpdateStatus::Checking;
        self.update.error.clear();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(UpdateMsg::Checked(updater::check_latest()));
        });
    }

    fn start_update_download(&mut self) {
        if self.update.download_url.is_empty()
            || matches!(
                self.update.status,
                UpdateStatus::Downloading | UpdateStatus::Installing
            )
        {
            return;
        }
        let url = self.update.download_url.clone();
        let ver = self.update.version.clone();
        let size = self.update.size;
        self.update.status = UpdateStatus::Downloading;
        self.update.progress = 0.0;
        self.update.error.clear();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let tx_p = tx.clone();
            let res = updater::download_release(&url, &ver, size, move |p| {
                let _ = tx_p.send(UpdateMsg::Progress(p));
            });
            let _ = tx.send(UpdateMsg::Downloaded(res));
        });
    }

    fn ensure_engine_ready(&mut self) {
        if self.downloading_model.is_some() {
            return;
        }
        if !data::installed(&self.store.root, &self.store.settings.model) {
            self.supervisor.phase = Phase::Setup;
            self.supervisor.detail.clear();
            return;
        }
        if matches!(self.supervisor.phase, Phase::Setup | Phase::Sleeping | Phase::Error) {
            self.load_active_model();
        }
    }

    fn load_active_model(&mut self) {
        let model_id = self.store.settings.model.clone();
        let entry = data::model(&model_id);
        let use_gpu = self.store.settings.gpu
            && entry.is_some_and(|m| m.family == Family::Whisper)
            && syll::supervisor::gpu_engine_available();
        if let Err(err) = self.supervisor.launch(&self.store.root, use_gpu) {
            self.supervisor.fail(&format!("{err:#}"));
            return;
        }
        if let Err(err) = self.supervisor.send(
            Command::Load {
                root: self.store.root.clone(),
                model: model_id,
                gpu: self.store.settings.gpu,
            },
            Phase::Starting,
        ) {
            self.supervisor.fail(&format!("{err:#}"));
        }
    }

    fn start_download(&mut self, id: &str) {
        if data::model(id).is_none() {
            return;
        }
        if let Err(err) = self.supervisor.launch(&self.store.root, false) {
            self.supervisor.fail(&format!("{err:#}"));
            return;
        }
        self.downloading_model = Some(id.to_string());
        if let Err(err) = self.supervisor.send(
            Command::Download {
                root: self.store.root.clone(),
                model: id.to_string(),
            },
            Phase::Downloading,
        ) {
            self.downloading_model = None;
            self.supervisor.fail(&format!("{err:#}"));
        }
    }

    fn start_demo_pill(&mut self) {
        if self.recording.is_some() {
            return;
        }
        self.pill_hide_at = None;
        self.demo = Some(DemoRun {
            started: Instant::now(),
            word_index: 0,
            last_word: Instant::now(),
        });
        self.pill = PillState {
            mode: PillMode::Listening,
            label: "Live Preview".into(),
            detail: String::new(),
            live: String::new(),
            demo: true,
            elapsed_secs: 0,
        };
        platform::play_cue(Cue::Start, self.store.settings.sounds);
    }

    fn stop_demo_pill(&mut self) {
        self.demo = None;
        self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.pill = PillState::default();
        self.pill_hide_at = None;
    }

    fn start_recording(&mut self, started_via_hotkey: bool) {
        self.demo = None;
        self.mic_test = None;
        self.pill_hide_at = None;

        if !data::installed(&self.store.root, &self.store.settings.model) {
            self.show_pill_error("Download a voice model in Models first.".into());
            return;
        }
        if self.supervisor.phase == Phase::Sleeping {
            self.load_active_model();
        }
        if !matches!(self.supervisor.phase, Phase::Ready | Phase::Starting) {
            self.show_pill_error("Voice model isn't ready yet.".into());
            return;
        }

        let target = platform::frontmost_app();
        match Recorder::start(&self.store.settings.microphone) {
            Ok(recorder) => {
                platform::play_cue(Cue::Start, self.store.settings.sounds);
                self.pill = PillState {
                    mode: PillMode::Listening,
                    label: target.name.clone(),
                    detail: String::new(),
                    live: String::new(),
                    demo: false,
                    elapsed_secs: 0,
                };
                self.recording = Some(ActiveRecording {
                    recorder,
                    started: Instant::now(),
                    started_via_hotkey,
                    target,
                    committed_samples: 0,
                    committed_text: String::new(),
                    preview_text: String::new(),
                    last_preview: Instant::now(),
                    preview_in_flight: false,
                    pending_commit: false,
                    detected_language: None,
                    temp_files: Vec::new(),
                });
            }
            Err(err) => {
                self.show_pill_error(format!("{err:#}"));
            }
        }
    }

    fn stop_recording(&mut self) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
        platform::play_cue(Cue::Stop, self.store.settings.sounds);

        let seconds = rec.started.elapsed().as_secs_f32();
        let tap = rec.recorder.tap();
        let tail_samples = tap
            .segment(rec.committed_samples, tap.len())
            .or_else(|_| rec.recorder.stop());

        let samples = match tail_samples {
            Ok(s) => s,
            Err(err) => {
                cleanup_files(rec.temp_files);
                self.show_pill_error(format!("{err:#}"));
                return;
            }
        };

        if samples.len() < 2400 && rec.committed_text.is_empty() {
            cleanup_files(rec.temp_files);
            self.pill = PillState {
                mode: PillMode::Notice,
                label: "Too short".into(),
                detail: String::new(),
                live: String::new(),
                demo: false,
                elapsed_secs: 0,
            };
            self.pill_hide_at = Some(Instant::now() + Duration::from_millis(1200));
            return;
        }

        let wav = match write_temp_wav(&samples) {
            Ok(p) => p,
            Err(err) => {
                cleanup_files(rec.temp_files);
                self.show_pill_error(format!("{err:#}"));
                return;
            }
        };

        let mut temps = rec.temp_files;
        temps.push(wav.clone());

        self.pill.mode = PillMode::Writing;
        let terms = vocab::terms(&self.store.settings.vocabulary, &self.store.settings.learned);
        let prompt = vocab::whisper_prompt(&self.store.settings.vocabulary);
        let lang = rec
            .detected_language
            .unwrap_or_else(|| self.store.settings.language.clone());

        if let Err(err) = self.supervisor.send(
            Command::Transcribe {
                audio: wav,
                language: lang,
                prompt,
                terms,
            },
            Phase::Transcribing,
        ) {
            cleanup_files(temps);
            self.show_pill_error(format!("{err:#}"));
            return;
        }

        self.pending_final = Some((rec.target, seconds, rec.committed_text, temps));
    }

    fn cancel_all(&mut self) {
        if let Some(rec) = self.recording.take() {
            cleanup_files(rec.temp_files);
        }
        if let Some((_, _, _, temps)) = self.pending_final.take() {
            cleanup_files(temps);
        }
        self.demo = None;
        self.ai_rx = None;
        self.audio_level.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.pill = PillState::default();
        self.pill_hide_at = None;
    }

    fn finish_transcription(&mut self, text: String, target: TargetApp, seconds: f32) {
        let mut text = vocab::replace(&text, &self.store.settings.replacements);
        if data::model(&self.store.settings.model)
            .is_some_and(|m| m.family == Family::Whisper)
        {
            text = vocab::apply_learned(&text, &self.store.settings.learned);
        }
        let text = text.trim().to_string();
        if text.is_empty() {
            self.pill = PillState {
                mode: PillMode::Notice,
                label: "No speech heard".into(),
                detail: String::new(),
                live: String::new(),
                demo: false,
                elapsed_secs: 0,
            };
            self.pill_hide_at = Some(Instant::now() + Duration::from_millis(1200));
            return;
        }

        // Optional AI editing pass.
        if self.store.settings.ai_ready() {
            if let Some(profile) = self
                .store
                .settings
                .ai
                .profile_for(&target.exe, &target.title)
                .cloned()
            {
                if let Some(provider) = self
                    .store
                    .settings
                    .ai
                    .provider(&profile.provider)
                    .cloned()
                {
                    let job = ai::Job::new(
                        &provider,
                        &profile,
                        &self.store.settings.vocabulary,
                        text.clone(),
                        Duration::from_secs(self.store.settings.ai.timeout_secs),
                    );
                    self.pill = PillState {
                        mode: PillMode::Polishing,
                        label: "Polishing".into(),
                        detail: profile.name.clone(),
                        live: text.clone(),
                        demo: false,
                        elapsed_secs: 0,
                    };
                    let (tx, rx) = mpsc::channel();
                    self.ai_rx = Some(rx);
                    std::thread::spawn(move || {
                        let edited = ai::edit(&job).map_err(|e| format!("{e:#}"));
                        let _ = tx.send(AiResult {
                            raw: text,
                            edited,
                            seconds,
                            target,
                        });
                    });
                    return;
                }
            }
        }

        self.deliver_text(text, String::new(), target, seconds);
    }

    fn deliver_text(&mut self, mut text: String, raw: String, target: TargetApp, seconds: f32) {
        if self.store.settings.append_space && !text.ends_with(' ') {
            text.push(' ');
        }
        let trimmed = text.trim().to_string();
        self.last_transcript = trimmed.clone();
        self.last_raw = raw.clone();
        self.last_app = target.name.clone();

        if !target.exe.is_empty() {
            let _ = self.store.remember_app(SeenApp {
                exe: target.exe.clone(),
                name: target.name.clone(),
                path: String::new(),
            });
        }

        let _ = self
            .store
            .add_edited(trimmed.clone(), raw, seconds, target.name.clone());
        let _ = self.store.count(&target.name, &trimmed, seconds);

        if self.store.settings.paste && !target.name.is_empty() {
            match platform::insert_text(&text, self.store.settings.restore_clipboard, &target) {
                Ok(()) => {
                    platform::play_cue(Cue::Done, self.store.settings.sounds);
                    self.pill = PillState {
                        mode: PillMode::Done,
                        label: "Inserted".into(),
                        detail: target.name.clone(),
                        live: String::new(),
                        demo: false,
                        elapsed_secs: 0,
                    };
                }
                Err(msg) => {
                    self.notice = Some(msg);
                    self.pill = PillState {
                        mode: PillMode::Notice,
                        label: "Copied".into(),
                        detail: platform::PASTE_HINT.into(),
                        live: String::new(),
                        demo: false,
                        elapsed_secs: 0,
                    };
                }
            }
        } else {
            let _ = platform::write_clipboard_text(&trimmed);
            platform::play_cue(Cue::Done, self.store.settings.sounds);
            self.pill = PillState {
                mode: PillMode::Done,
                label: "Copied".into(),
                detail: "Clipboard".into(),
                live: String::new(),
                demo: false,
                elapsed_secs: 0,
            };
        }

        self.pill_hide_at = Some(Instant::now() + Duration::from_millis(1500));
    }

    fn show_pill_error(&mut self, message: String) {
        self.pill = PillState {
            mode: PillMode::Error,
            label: message,
            detail: String::new(),
            live: String::new(),
            demo: false,
            elapsed_secs: 0,
        };
        self.pill_hide_at = Some(Instant::now() + Duration::from_millis(3200));
    }

    fn publish(&self) {
        let mut snap = build_snapshot(
            &self.store,
            self.supervisor.phase,
            self.supervisor.detail.clone(),
            self.supervisor.progress,
            self.downloading_model.clone(),
            self.recording.is_some(),
            self.mic_test.is_some(),
            self.capturing_shortcut,
            self.capture_combo.clone(),
            self.last_transcript.clone(),
            self.last_raw.clone(),
            self.last_app.clone(),
            self.pill.clone(),
            self.microphones.clone(),
            self.detected_local_providers.clone(),
            self.notice.clone(),
            self.update.clone(),
        );
        if let Ok(mut guard) = self.shared.lock() {
            snap.revision = guard.revision.wrapping_add(1);
            *guard = snap;
        }
        velt::prelude::wake_ui();
    }
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    store: &Store,
    phase: Phase,
    phase_detail: String,
    download_progress: f32,
    downloading_model: Option<String>,
    recording: bool,
    mic_testing: bool,
    capturing_shortcut: bool,
    capture_preview: Vec<String>,
    last_transcript: String,
    last_raw: String,
    last_app: String,
    pill: PillState,
    microphones: Vec<String>,
    detected_local_providers: Vec<(String, String)>,
    notice: Option<String>,
    update: UpdateState,
) -> Snapshot {
    let models = data::MODELS
        .iter()
        .map(|m| ModelStatus {
            id: m.id.into(),
            installed: data::installed(&store.root, m.id),
            active: store.settings.model == m.id,
            downloading: downloading_model.as_deref() == Some(m.id),
        })
        .collect();

    let provider_has_key = store
        .settings
        .ai
        .providers
        .iter()
        .map(|p| (p.id.clone(), secret::exists(&p.id)))
        .collect();

    Snapshot {
        revision: 0,
        data_root: store.root.display().to_string(),
        phase,
        phase_detail,
        download_progress,
        downloading_model,
        recording,
        mic_testing,
        capturing_shortcut,
        capture_preview,
        last_transcript,
        last_raw,
        last_app,
        pill,
        settings: store.settings.clone(),
        history: store.history.clone(),
        stats: store.stats.clone(),
        apps: store.apps.clone(),
        microphones,
        models,
        provider_has_key,
        warning: store.warning.clone(),
        notice,
        detected_local_providers,
        update,
    }
}

fn has_speech(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return false;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    rms > 0.008
}

fn join_transcript(prefix: &str, suffix: &str) -> String {
    match (prefix.trim(), suffix.trim()) {
        ("", b) => b.to_string(),
        (a, "") => a.to_string(),
        (a, b) => format!("{a} {b}"),
    }
}

fn write_temp_wav(samples: &[f32]) -> Result<PathBuf> {
    let file = tempfile::Builder::new()
        .prefix("syll-")
        .suffix(".wav")
        .tempfile()?;
    let (_, path) = file.keep()?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&path, spec)?;
    for &s in samples {
        writer.write_sample(s)?;
    }
    writer.finalize()?;
    Ok(path)
}

fn cleanup_files(paths: Vec<PathBuf>) {
    for p in paths {
        let _ = fs::remove_file(p);
    }
}

/// Converts a captured sequence of physical keys (e.g. `["RightOption"]` or
/// `["LeftOption", "Space"]`) into a canonical Syll shortcut string.
/// - Single modifier / special key (e.g. `RightOption`, `Fn`, `CapsLock`, `F9`) -> kept as-is!
/// - Modifier(s) + main key -> canonicalized so standard combos use `Alt`/`Ctrl`/`Shift`/`Cmd`
///   unless `Fn`/`CapsLock` is involved.
/// - Bare single letter/digit without modifiers -> rejected (`None`) so typing isn't hijacked.
fn finalize_captured_combo(keys: &[String]) -> Option<String> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 {
        let k = &keys[0];
        let is_fn_key = k.starts_with('F')
            && k.len() >= 2
            && k[1..].chars().all(|c| c.is_ascii_digit());
        if platform::is_modifier_or_special_token(k) || is_fn_key {
            return Some(k.clone());
        }
        return None;
    }

    let mut mods: Vec<String> = Vec::new();
    let mut mains: Vec<String> = Vec::new();
    for k in keys {
        if platform::is_modifier_or_special_token(k) {
            let norm = match k.as_str() {
                "LeftCtrl" | "RightCtrl" => "Ctrl",
                "LeftOption" | "RightOption" | "LeftAlt" | "RightAlt" => "Alt",
                "LeftShift" | "RightShift" => "Shift",
                "LeftCmd" | "RightCmd" => "Cmd",
                other => other,
            };
            if !mods.iter().any(|m| m == norm) {
                mods.push(norm.to_string());
            }
        } else {
            mains.push(k.clone());
        }
    }

    if mains.len() == 1 && !mods.is_empty() {
        mods.push(mains.remove(0));
        Some(mods.join("+"))
    } else if mains.is_empty() && !keys.is_empty() {
        // Multi-modifier combo (e.g. RightOption+RightCmd) -> keep exact side-specific tokens!
        Some(keys.join("+"))
    } else {
        None
    }
}
