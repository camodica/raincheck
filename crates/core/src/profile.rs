//! `.rainy75.json` profile files. Workstream A owns this file.

use crate::fingerprint::DeviceFingerprint;
use crate::keymap::Keymap;
use crate::macros::Macro;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const FORMAT: u32 = 1;
pub const EXTENSION: &str = "rainy75.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub format: u32,
    pub name: String,
    pub device: DeviceFingerprint,
    /// RFC 3339 UTC timestamp.
    pub saved: String,
    pub keymap: Keymap,
    pub macros: Vec<Macro>,
}

/// What the Profiles screen lists.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileMeta {
    pub name: String,
    pub saved: String,
    pub macro_count: usize,
    /// Built-in "Wobkey default": cannot be edited or deleted.
    pub builtin: bool,
    /// This profile matches what is on the keyboard right now.
    pub live: bool,
}

#[derive(Debug, Error, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub enum ProfileError {
    #[error("this file isn't a Raincheck profile: {0}")]
    Parse(String),
    #[error("this profile was made for a different keyboard")]
    WrongDevice,
    #[error("this profile is from a newer version of Raincheck")]
    NewerFormat,
    #[error("this profile contains a key that could reset the keyboard")]
    DangerousKey,
}

/// Serialize to the on-disk JSON (keycodes as hex strings).
/// SCAFFOLD: workstream A implements hex keycodes; this is plain serde.
pub fn to_json(p: &Profile) -> String {
    serde_json::to_string_pretty(p).unwrap_or_default()
}

/// Parse and validate a profile file (format, fingerprint, dangerous keys).
/// SCAFFOLD: workstream A implements validation.
pub fn from_json(s: &str) -> Result<Profile, ProfileError> {
    serde_json::from_str(s).map_err(|e| ProfileError::Parse(e.to_string()))
}
