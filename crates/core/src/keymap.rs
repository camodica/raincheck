//! The four-layer dynamic keymap. Workstream A owns this file.

use crate::keycode::Keycode;
use crate::{LAYERS, SLOTS};
use serde::{Deserialize, Serialize};

/// `layers[layer][row * 16 + col]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    pub layers: Vec<Vec<Keycode>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            layers: vec![vec![Keycode::NO; SLOTS]; LAYERS],
        }
    }
}

impl Keymap {
    pub fn get(&self, layer: usize, slot: usize) -> Keycode {
        self.layers[layer][slot]
    }

    pub fn set(&mut self, layer: usize, slot: usize, code: Keycode) {
        self.layers[layer][slot] = code;
    }

    /// Keycode for a physical key id on a layer, using the layout table.
    pub fn get_key(&self, layer: usize, key_id: &str) -> Option<Keycode> {
        crate::layout::key(key_id).map(|k| self.get(layer, k.slot()))
    }

    /// Parse the raw big-endian buffer returned by VIA 0x12
    /// (layers * rows * cols * 2 bytes).
    pub fn from_be_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != LAYERS * SLOTS * 2 {
            return None;
        }
        let codes: Vec<Keycode> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| Keycode(u16::from_be_bytes([b[0], b[1]])))
            .collect();
        Some(Self {
            layers: codes.chunks(SLOTS).map(|c| c.to_vec()).collect(),
        })
    }

    pub fn to_be_bytes(&self) -> Vec<u8> {
        self.layers
            .iter()
            .flatten()
            .flat_map(|c| c.0.to_be_bytes())
            .collect()
    }
}
