//! Syll core: recording, settings and history, the voice model catalog, vocabulary learning,
//! and the supervisor that runs the recognition engine (`syll-engine`) as a separate, killable process.
pub mod audio;
pub mod data;
pub mod protocol;
pub mod provider;
pub mod supervisor;
pub mod vocab;
