//! Macros and the VIA protocol-11 macro buffer codec.
//! Workstream A owns this file.
//!
//! Format (review finding 10): macros are NUL-separated. Inside a macro,
//! `0x01` starts an action: `0x01 0x01 kc` tap, `0x01 0x02 kc` down,
//! `0x01 0x03 kc` up (kc is ONE basic keycode byte), `0x01 0x04 <ascii
//! digits> '|'` delay in ms. Any other byte is printable ASCII text.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroStep {
    /// Press and release a basic key (HID usage 0x04..=0xFF).
    Tap(u8),
    Down(u8),
    Up(u8),
    /// Printable ASCII only.
    Text(String),
    Delay(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    /// App-side name; the board does not store names.
    pub name: String,
    pub steps: Vec<MacroStep>,
}

#[derive(Debug, Error, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub enum MacroError {
    #[error("macros need {needed} bytes but the keyboard only has {available}")]
    TooLarge { needed: usize, available: usize },
    #[error("macro text must be plain printable ASCII")]
    NonAscii,
    #[error("too many macros: {0}, the keyboard has 16 slots")]
    TooMany(usize),
    #[error("the macro buffer could not be read: {0}")]
    Malformed(String),
}

/// Encode 16 macros into exactly `MACRO_BYTES` bytes, zero-padded.
/// SCAFFOLD: workstream A implements.
pub fn encode(macros: &[Macro]) -> Result<Vec<u8>, MacroError> {
    if macros.len() > crate::MACRO_COUNT {
        return Err(MacroError::TooMany(macros.len()));
    }
    Ok(vec![0; crate::MACRO_BYTES])
}

/// Decode the macro buffer into 16 macros (names left empty).
/// SCAFFOLD: workstream A implements.
pub fn decode(_buf: &[u8]) -> Result<Vec<Macro>, MacroError> {
    Ok(vec![Macro::default(); crate::MACRO_COUNT])
}

/// Bytes the given macros take once encoded (for the memory meter).
pub fn encoded_len(macros: &[Macro]) -> usize {
    encode(macros)
        .map(|b| b.iter().rposition(|x| *x != 0).map_or(0, |p| p + 1))
        .unwrap_or(crate::MACRO_BYTES + 1)
}
