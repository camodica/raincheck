//! A byte-level fake of the Rainy75 firmware. Workstream B owns this file.
//!
//! Behaviour to model (spec "Testing"): protocol 11, 4 layers, 8x16
//! matrix, 16 macros / 512 bytes; 0x02 replies 0xFF; lighting set is
//! ACKed but discarded; injectable timeouts, disconnects and corrupt
//! readbacks.

use crate::transport::{Report, Transport, TransportError, REPORT_LEN};
use crate::via::cmd;
use raincheck_core::{Keymap, LAYERS, MACRO_BYTES, SLOTS};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct MockKeyboard {
    pub keymap: Keymap,
    pub macro_buf: Vec<u8>,
    pub connected: bool,
    pending: VecDeque<Report>,
}

impl Default for MockKeyboard {
    fn default() -> Self {
        let mut keymap = Keymap::default();
        let l0 = raincheck_core::layout::default_layer0();
        for (l, layer) in keymap.layers.iter_mut().enumerate().take(LAYERS) {
            *layer = if l == 1 {
                vec![raincheck_core::Keycode::TRANSPARENT; SLOTS]
            } else {
                l0.clone()
            };
        }
        Self {
            keymap,
            macro_buf: vec![0; MACRO_BYTES],
            connected: true,
            pending: VecDeque::new(),
        }
    }
}

impl MockKeyboard {
    fn reply(&mut self, req: &Report) -> Report {
        let mut r = *req;
        match req[0] {
            cmd::GET_PROTOCOL_VERSION => {
                r[1] = 0;
                r[2] = 11;
            }
            cmd::DYNAMIC_KEYMAP_GET_LAYER_COUNT => r[1] = LAYERS as u8,
            cmd::MACRO_GET_COUNT => r[1] = 16,
            cmd::MACRO_GET_BUFFER_SIZE => {
                r[1..3].copy_from_slice(&(MACRO_BYTES as u16).to_be_bytes());
            }
            _ => {
                r = [0u8; REPORT_LEN];
                r[0] = cmd::UNHANDLED;
            }
        }
        r
    }
}

impl Transport for MockKeyboard {
    fn send(&mut self, report: &Report) -> Result<(), TransportError> {
        if !self.connected {
            return Err(TransportError::Disconnected);
        }
        let r = self.reply(report);
        self.pending.push_back(r);
        Ok(())
    }

    fn recv(&mut self, _timeout_ms: u32) -> Result<Report, TransportError> {
        if !self.connected {
            return Err(TransportError::Disconnected);
        }
        self.pending.pop_front().ok_or(TransportError::Timeout)
    }

    fn drain(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::via::Via;

    #[test]
    fn handshake() {
        let mut v = Via::new(MockKeyboard::default());
        assert_eq!(v.protocol_version().unwrap(), 11);
    }
}
