//! Shared model for Raincheck.
//!
//! This crate has no I/O and no platform dependencies so that the Tauri
//! backend (native) and the Leptos UI (wasm32) use one definition of every
//! type that crosses the IPC boundary.
//!
//! Ownership (see the tech spec): `layout` and `api` are owned by the
//! scaffold; everything else is workstream A.

pub mod api;
pub mod fingerprint;
pub mod keycode;
pub mod keymap;
pub mod layout;
pub mod macros;
pub mod profile;
pub mod queue;

pub use api::*;
pub use fingerprint::DeviceFingerprint;
pub use keycode::{KeyAction, Keycode};
pub use keymap::Keymap;
pub use macros::{Macro, MacroStep};
pub use queue::{ChangeQueue, PendingChange, QueuedChange};

/// Number of dynamic keymap layers on the Rainy75.
pub const LAYERS: usize = 4;
/// Matrix rows reported by the firmware.
pub const MATRIX_ROWS: usize = 8;
/// Matrix columns reported by the firmware.
pub const MATRIX_COLS: usize = 16;
/// Keycode slots per layer (`MATRIX_ROWS * MATRIX_COLS`).
pub const SLOTS: usize = MATRIX_ROWS * MATRIX_COLS;
/// Number of macro slots.
pub const MACRO_COUNT: usize = 16;
/// Macro buffer size in bytes.
pub const MACRO_BYTES: usize = 512;
