//! Messages between the app and the voice engine: one JSON object per line, commands on the
//! engine's stdin and events on its stdout.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The engine executable, next to the app's own: Parakeet, and Whisper on the processor.
#[cfg(windows)]
pub const ENGINE_EXE: &str = "syll-engine.exe";
#[cfg(not(windows))]
pub const ENGINE_EXE: &str = "syll-engine";

/// Whisper on the graphics card (Windows Vulkan build).
#[cfg(windows)]
pub const GPU_ENGINE_EXE: &str = "syll-engine-gpu.exe";
#[cfg(not(windows))]
pub const GPU_ENGINE_EXE: &str = "syll-engine-gpu";

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Command {
    Load {
        root: PathBuf,
        model: String,
        #[serde(default = "default_gpu")]
        gpu: bool,
    },
    Transcribe {
        audio: PathBuf,
        language: String,
        /// Words to spell this way, as a hint for Whisper.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        /// The user's terms; Parakeet checks them against the audio.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        terms: Vec<Term>,
    },
    /// A quick look at the recording so far; failures never become errors.
    Preview {
        audio: PathBuf,
        language: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        /// Sent for commits, which are final, and left out of previews, which must be quick.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        terms: Vec<Term>,
    },
    Download {
        root: PathBuf,
        model: String,
    },
}
pub use crate::vocab::Term;

fn default_gpu() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Progress {
        detail: String,
        fraction: f32,
    },
    Ready,
    Downloaded,
    Result {
        text: String,
    },
    /// `ok` is false when recognition failed; the audio was not recognized, not silent.
    Preview {
        text: String,
        ok: bool,
        /// Set when the request asked for detection, so later requests can reuse it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    Error {
        detail: String,
    },
}
