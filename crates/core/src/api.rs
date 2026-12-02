//! Types that cross the IPC boundary between the UI and the backend.
//! Owned by the scaffold: change only with a note in the PR description,
//! because every workstream depends on them.

use crate::fingerprint::DeviceFingerprint;
use crate::keymap::Keymap;
use crate::macros::Macro;
use crate::profile::ProfileMeta;
use crate::queue::QueuedChange;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Connection state shown in the header pill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ConnectionStatus {
    /// Nothing found.
    Disconnected,
    /// Found, handshaking.
    Connecting,
    /// Wired and writable.
    Wired(DeviceFingerprint),
    /// Over the 2.4 GHz dongle: read-only in v1.
    Dongle(DeviceFingerprint),
    /// Something answered on 0xFF60 but it isn't a Rainy75 we trust.
    Unsupported { product: String, reason: String },
}

impl ConnectionStatus {
    pub fn is_connected(&self) -> bool {
        matches!(
            self,
            ConnectionStatus::Wired(_) | ConnectionStatus::Dongle(_)
        )
    }
    pub fn can_write(&self) -> bool {
        matches!(self, ConnectionStatus::Wired(f) if f.is_writable_rainy75())
    }
}

/// Lighting values from four reads on channel 3 (review finding 7).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LightingState {
    pub brightness: u8,
    /// Evision effect number (0..=18).
    pub effect: u8,
    pub speed: u8,
    pub hue: u8,
    pub saturation: u8,
}

/// Everything read from the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub fingerprint: DeviceFingerprint,
    pub keymap: Keymap,
    pub macros: Vec<Macro>,
    pub lighting: Option<LightingState>,
}

/// The pending queue as the UI sees it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QueueView {
    pub changes: Vec<QueuedChange>,
}

/// Result of a write.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WriteReport {
    pub written: usize,
    /// Change ids that did not verify and are still queued.
    pub failed: Vec<u64>,
    /// Path of the backup profile, if one was taken.
    pub backup: Option<String>,
}

/// App settings (stored by the backend).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Read-only mode: never write.
    pub safe_mode: bool,
    pub backup_before_write: bool,
    /// e.g. "Ctrl+Alt+/"; None = overlay off.
    pub overlay_shortcut: Option<String>,
    /// Swap blur for flat fills on slow GPUs.
    pub reduce_transparency: bool,
    pub trace_logging: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            safe_mode: false,
            backup_before_write: true,
            overlay_shortcut: Some("Ctrl+Alt+/".into()),
            reduce_transparency: false,
            trace_logging: false,
        }
    }
}

/// Things the app should warn about after connecting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notices {
    /// The macro buffer's guard byte was left set: a macro write was cut
    /// off and the macros may be corrupt (review finding 2).
    pub macro_write_interrupted: bool,
    /// The board changed since these queued edits were made; they were
    /// re-applied on top of what is on it now. 0 = nothing to say.
    pub reapplied: usize,
    /// File name of the newest backup, if any.
    pub latest_backup: Option<String>,
}

/// Events the backend pushes to the UI. Tauri event name: `raincheck://event`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data")]
pub enum BackendEvent {
    Connection(ConnectionStatus),
    Snapshot(Box<Snapshot>),
    Queue(QueueView),
    WriteProgress { done: usize, total: usize },
}

pub const EVENT_NAME: &str = "raincheck://event";

/// Errors every backend call can return. The UI maps each to Voice copy.
#[derive(Clone, Debug, Error, PartialEq, Serialize, Deserialize)]
pub enum RcError {
    #[error("No keyboard is connected.")]
    NotConnected,
    #[error("The keyboard didn't answer in time.")]
    Timeout,
    #[error("This keyboard isn't a Rainy75 Raincheck can write to: {0}")]
    ProtocolMismatch(String),
    #[error("{} change(s) didn't stick on the keyboard.", .0.len())]
    VerifyFailed(Vec<u64>),
    #[error("Raincheck is busy with another write.")]
    Busy,
    #[error("Writing is turned off (safe mode or 2.4 GHz).")]
    ReadOnly,
    #[error("The keyboard changed since these edits were made.")]
    Conflict,
    #[error("Couldn't save a backup, so nothing was written: {0}")]
    BackupFailed(String),
    #[error("{0}")]
    Profile(String),
    #[error("{0}")]
    Io(String),
    #[error("Not built yet: {0}")]
    NotImplemented(String),
}

pub type RcResult<T> = Result<T, RcError>;

/// The IPC command names. The Tauri backend registers exactly these and
/// the UI's `Backend` calls exactly these. Arguments are camelCase in JS.
pub mod commands {
    pub const STATUS: &str = "status";
    pub const SNAPSHOT: &str = "snapshot";
    pub const QUEUE: &str = "queue";
    pub const QUEUE_SET_KEY: &str = "queue_set_key";
    pub const QUEUE_SET_MACROS: &str = "queue_set_macros";
    pub const QUEUE_UNDO: &str = "queue_undo";
    pub const QUEUE_DISCARD: &str = "queue_discard";
    pub const WRITE: &str = "write";
    pub const RESET_KEYMAP: &str = "reset_keymap";
    pub const RESET_MACROS: &str = "reset_macros";
    pub const PROFILES_LIST: &str = "profiles_list";
    pub const PROFILE_SAVE: &str = "profile_save";
    pub const PROFILE_LOAD: &str = "profile_load";
    pub const PROFILE_DELETE: &str = "profile_delete";
    pub const PROFILE_IMPORT: &str = "profile_import";
    pub const PROFILE_EXPORT: &str = "profile_export";
    pub const LIGHTING: &str = "lighting";
    pub const SETTINGS: &str = "settings";
    pub const SETTINGS_SET: &str = "settings_set";
    pub const SAVE_DIAGNOSTICS: &str = "save_diagnostics";
    pub const NOTICES: &str = "notices";
    pub const RESTORE_LATEST_BACKUP: &str = "restore_latest_backup";
    pub const DISMISS_REAPPLIED: &str = "dismiss_reapplied";
    /// Show or hide the Fn overlay window. No arguments.
    pub const OVERLAY_TOGGLE: &str = "overlay_toggle";
}

/// Convenience: a profile list entry type re-export for the UI.
pub type ProfileList = Vec<ProfileMeta>;
