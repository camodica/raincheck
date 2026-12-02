//! A byte-level fake of the Rainy75 firmware. Workstream B owns this file.
//!
//! Models what the read-only probe saw on Corbin's board: protocol 11,
//! 4 layers, 8x16 matrix, 16 macros / 512 bytes, VOLD/VOLU in the unused
//! knob slots 112-113, a Fn layer with RGB (0x7820..) and Evision vendor
//! (0x7F01..) codes, 0x02 unsupported, and lighting sets ACKed but
//! discarded. Faults can be injected through [`Faults`] for tests and for
//! the demo: dropped replies (timeouts), a disconnect after N requests,
//! corrupt readbacks, stale replies and writes that silently don't stick.
//!
//! Pure Rust with no clocks or threads, so it runs in the wasm32 demo.

use crate::transport::{Report, Transport, TransportError, REPORT_LEN};
use crate::via::{cmd, rgb, CHANNEL_RGB_MATRIX};
use raincheck_core::{
    layout, DeviceFingerprint, Keycode, Keymap, LightingState, LAYERS, MACRO_BYTES, MACRO_COUNT,
    MATRIX_COLS, SLOTS,
};
use std::collections::VecDeque;

/// Faults to inject. Counters count down as they fire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// The next N requests get no reply (the host sees a timeout).
    pub drop_replies: u32,
    /// Disconnect after this many more requests have been answered.
    pub disconnect_after: Option<u32>,
    /// Put N stale reports in front of the next reply.
    pub stale_replies: u32,
    /// The next N key reads (0x04) return the wrong keycode.
    pub corrupt_readbacks: u32,
    /// The next N macro buffer reads (0x0E) return a wrong first byte.
    pub corrupt_macro_readbacks: u32,
    /// Key writes (0x05) are ACKed but not stored.
    pub ignore_key_writes: bool,
    /// Macro writes (0x0F) are ACKed but not stored.
    pub ignore_macro_writes: bool,
}

#[derive(Clone, Debug)]
pub struct MockKeyboard {
    pub keymap: Keymap,
    pub macro_buf: Vec<u8>,
    pub lighting: LightingState,
    pub connected: bool,
    pub faults: Faults,
    /// What 0x06 restores.
    pub factory: Keymap,
    /// The command byte of every request received, in order.
    pub history: Vec<u8>,
    /// Product string the board reports over USB (used by fingerprint tests).
    pub product: String,
    pending: VecDeque<Report>,
    last_reply: Option<Report>,
}

/// The factory Fn layer, from the probe summary and the Wobkey manual.
pub fn factory_fn_layer() -> Vec<Keycode> {
    let mut v = vec![Keycode::TRANSPARENT; SLOTS];
    let put = |v: &mut Vec<Keycode>, id: &str, code: u16| {
        if let Some(k) = layout::key(id) {
            v[k.slot()] = Keycode(code);
        }
    };
    // F-row is firmware-handled (0xFFFF) except the connection keys.
    for f in 4..=12 {
        put(&mut v, &format!("F{f}"), 0xFFFF);
    }
    put(&mut v, "F1", 0x7F01);
    put(&mut v, "F2", 0x7F02);
    put(&mut v, "F3", 0x7F03);
    put(&mut v, "F4", 0x7F04);
    put(&mut v, "Tab", 0x7F05);
    put(&mut v, "Win", 0x7F06);
    put(&mut v, "Esc", 0x7F07);
    put(&mut v, "H", 0x7F08);
    put(&mut v, "L", 0x7F09);
    put(&mut v, "Space", 0x7F0A);
    // Lighting (VIA v11 RGB codes).
    put(&mut v, "Bksp", 0x7820);
    put(&mut v, "Enter", 0x7821);
    put(&mut v, "LBr", 0x7823);
    put(&mut v, "RBr", 0x7825);
    put(&mut v, "Up", 0x7827);
    put(&mut v, "Down", 0x7828);
    put(&mut v, "Right", 0x7829);
    put(&mut v, "Left", 0x782A);
    v
}

/// The factory keymap: layer 0 and 2 are the base layout, 1 and 3 the Fn
/// layer. Slots 112-113 hold VOLD/VOLU on the base layers (no knob).
pub fn factory_keymap() -> Keymap {
    let mut base = layout::default_layer0();
    base[7 * MATRIX_COLS] = Keycode(0x00AA);
    base[7 * MATRIX_COLS + 1] = Keycode(0x00A9);
    let fnl = factory_fn_layer();
    let mut km = Keymap::default();
    for (l, layer) in km.layers.iter_mut().enumerate() {
        *layer = if l % 2 == 1 {
            fnl.clone()
        } else {
            base.clone()
        };
    }
    km
}

impl Default for MockKeyboard {
    fn default() -> Self {
        let factory = factory_keymap();
        Self {
            keymap: factory.clone(),
            macro_buf: vec![0; MACRO_BYTES],
            lighting: LightingState {
                brightness: 255,
                effect: 7,
                speed: 128,
                hue: 200,
                saturation: 74,
            },
            connected: true,
            faults: Faults::default(),
            factory,
            history: Vec::new(),
            product: DeviceFingerprint::PRODUCT.into(),
            pending: VecDeque::new(),
            last_reply: None,
        }
    }
}

impl MockKeyboard {
    /// The fingerprint the device layer would build for this mock.
    pub fn usb_fingerprint(&self) -> DeviceFingerprint {
        DeviceFingerprint {
            product: self.product.clone(),
            ..DeviceFingerprint::expected_wired()
        }
    }

    fn slot(layer: u8, row: u8, col: u8) -> Option<(usize, usize)> {
        let (l, r, c) = (layer as usize, row as usize, col as usize);
        if l < LAYERS && r * MATRIX_COLS + c < SLOTS && c < MATRIX_COLS {
            Some((l, r * MATRIX_COLS + c))
        } else {
            None
        }
    }

    fn take(n: &mut u32) -> bool {
        if *n > 0 {
            *n -= 1;
            true
        } else {
            false
        }
    }

    fn reply(&mut self, req: &Report) -> Report {
        let mut r = *req;
        match req[0] {
            cmd::GET_PROTOCOL_VERSION => {
                r[1] = 0;
                r[2] = 11;
            }
            cmd::DYNAMIC_KEYMAP_GET_LAYER_COUNT => r[1] = LAYERS as u8,
            cmd::MACRO_GET_COUNT => r[1] = MACRO_COUNT as u8,
            cmd::MACRO_GET_BUFFER_SIZE => {
                r[1..3].copy_from_slice(&(MACRO_BYTES as u16).to_be_bytes());
            }
            cmd::DYNAMIC_KEYMAP_GET_KEYCODE => {
                if let Some((l, s)) = Self::slot(req[1], req[2], req[3]) {
                    let mut code = self.keymap.layers[l][s].0;
                    if Self::take(&mut self.faults.corrupt_readbacks) {
                        code ^= 0x0101;
                    }
                    r[4..6].copy_from_slice(&code.to_be_bytes());
                }
            }
            cmd::DYNAMIC_KEYMAP_SET_KEYCODE => {
                if let Some((l, s)) = Self::slot(req[1], req[2], req[3]) {
                    if !self.faults.ignore_key_writes {
                        self.keymap.layers[l][s] = Keycode(u16::from_be_bytes([req[4], req[5]]));
                    }
                }
            }
            cmd::DYNAMIC_KEYMAP_RESET => self.keymap = self.factory.clone(),
            cmd::DYNAMIC_KEYMAP_GET_BUFFER => {
                let bytes = self.keymap.to_be_bytes();
                let off = u16::from_be_bytes([req[1], req[2]]) as usize;
                let size = (req[3] as usize).min(REPORT_LEN - 4);
                if off + size <= bytes.len() {
                    r[4..4 + size].copy_from_slice(&bytes[off..off + size]);
                }
            }
            cmd::MACRO_GET_BUFFER => {
                let off = u16::from_be_bytes([req[1], req[2]]) as usize;
                let size = (req[3] as usize).min(REPORT_LEN - 4);
                if off + size <= self.macro_buf.len() {
                    r[4..4 + size].copy_from_slice(&self.macro_buf[off..off + size]);
                    if size > 0 && Self::take(&mut self.faults.corrupt_macro_readbacks) {
                        r[4] ^= 0x55;
                    }
                }
            }
            cmd::MACRO_SET_BUFFER => {
                let off = u16::from_be_bytes([req[1], req[2]]) as usize;
                let size = (req[3] as usize).min(REPORT_LEN - 4);
                if off + size <= self.macro_buf.len() && !self.faults.ignore_macro_writes {
                    self.macro_buf[off..off + size].copy_from_slice(&req[4..4 + size]);
                }
            }
            cmd::MACRO_RESET => self.macro_buf = vec![0; MACRO_BYTES],
            cmd::CUSTOM_GET_VALUE if req[1] == CHANNEL_RGB_MATRIX => match req[2] {
                rgb::BRIGHTNESS => r[3] = self.lighting.brightness,
                rgb::EFFECT => r[3] = self.lighting.effect,
                rgb::EFFECT_SPEED => r[3] = self.lighting.speed,
                rgb::COLOR => {
                    r[3] = self.lighting.hue;
                    r[4] = self.lighting.saturation;
                }
                _ => {}
            },
            // ACKed, then discarded: the real firmware does the same.
            cmd::CUSTOM_SET_VALUE | cmd::CUSTOM_SAVE if req[1] == CHANNEL_RGB_MATRIX => {}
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
        self.history.push(report[0]);
        let reply = self.reply(report);
        if let Some(n) = self.faults.disconnect_after.as_mut() {
            if *n == 0 {
                self.connected = false;
                self.pending.clear();
                return Err(TransportError::Disconnected);
            }
            *n -= 1;
        }
        if self.faults.drop_replies > 0 {
            self.faults.drop_replies -= 1;
            return Ok(());
        }
        while self.faults.stale_replies > 0 {
            self.faults.stale_replies -= 1;
            let stale = match self.last_reply {
                Some(prev) if prev[..4] != report[..4] => prev,
                _ => [0xAB; REPORT_LEN],
            };
            self.pending.push_back(stale);
        }
        self.pending.push_back(reply);
        self.last_reply = Some(reply);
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

    #[test]
    fn factory_layer0_calibrates_cleanly() {
        let km = factory_keymap();
        let cal = layout::calibrate(&km.layers[0]);
        assert!(cal.unmatched.is_empty(), "{:?}", cal.unmatched);
    }

    #[test]
    fn reset_restores_factory() {
        let mut v = Via::new(MockKeyboard::default());
        v.set_keycode(0, 0, 0, Keycode(0x0004)).unwrap();
        v.keymap_reset().unwrap();
        assert_eq!(v.t.keymap, factory_keymap());
    }

    #[test]
    fn disconnect_after_n() {
        let mut v = Via::new(MockKeyboard::default());
        v.t.faults.disconnect_after = Some(1);
        v.protocol_version().unwrap();
        assert!(v.protocol_version().is_err());
        assert!(!v.t.connected);
    }
}
