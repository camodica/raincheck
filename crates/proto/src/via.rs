//! VIA protocol-11 command codec. Workstream B owns this file.
//!
//! Every exchange is one 32-byte request and one 32-byte reply. Replies are
//! validated per command (review finding 5): the reply must echo the
//! command byte AND the request's arguments (layer/row/col, channel/value
//! id, buffer offset and size). A reply that doesn't match is treated as
//! stale and dropped, never as a success (review finding 4). A reply whose
//! first byte is 0xFF is "unhandled".

use crate::transport::{Report, Transport, TransportError, REPORT_LEN};
use raincheck_core::{Keycode, LightingState, RcError, MATRIX_COLS, SLOTS};

/// Command bytes used by Raincheck.
pub mod cmd {
    pub const GET_PROTOCOL_VERSION: u8 = 0x01;
    /// Not supported by the Rainy75 firmware: never relied on.
    pub const GET_KEYBOARD_VALUE: u8 = 0x02;
    /// Broken on the Rainy75 firmware: it answers `01 00 09 ...` without
    /// echoing the request. Use `Via::read_keycode` (0x12) instead.
    pub const DYNAMIC_KEYMAP_GET_KEYCODE: u8 = 0x04;
    pub const DYNAMIC_KEYMAP_SET_KEYCODE: u8 = 0x05;
    pub const DYNAMIC_KEYMAP_RESET: u8 = 0x06;
    pub const CUSTOM_SET_VALUE: u8 = 0x07;
    pub const CUSTOM_GET_VALUE: u8 = 0x08;
    pub const CUSTOM_SAVE: u8 = 0x09;
    pub const MACRO_GET_COUNT: u8 = 0x0C;
    pub const MACRO_GET_BUFFER_SIZE: u8 = 0x0D;
    pub const MACRO_GET_BUFFER: u8 = 0x0E;
    pub const MACRO_SET_BUFFER: u8 = 0x0F;
    pub const MACRO_RESET: u8 = 0x10;
    pub const DYNAMIC_KEYMAP_GET_LAYER_COUNT: u8 = 0x11;
    pub const DYNAMIC_KEYMAP_GET_BUFFER: u8 = 0x12;
    pub const UNHANDLED: u8 = 0xFF;
}

/// VIA custom-value channel for the RGB matrix (`id_qmk_rgb_matrix_channel`).
pub const CHANNEL_RGB_MATRIX: u8 = 3;

/// Value ids on the RGB matrix channel.
pub mod rgb {
    pub const BRIGHTNESS: u8 = 1;
    pub const EFFECT: u8 = 2;
    pub const EFFECT_SPEED: u8 = 3;
    /// Two bytes: hue, saturation.
    pub const COLOR: u8 = 4;
}

/// Bytes of payload per buffer chunk (32 - cmd - 2 offset - 1 size).
pub const CHUNK: usize = 28;

/// Most stale reports we will discard while waiting for one reply.
const MAX_STALE: usize = 8;

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ViaError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("command 0x{0:02X} is not supported by this keyboard")]
    Unsupported(u8),
    #[error("unexpected reply to 0x{cmd:02X}")]
    BadReply { cmd: u8 },
    #[error("bad argument: {0}")]
    BadArgument(String),
}

impl From<ViaError> for RcError {
    fn from(e: ViaError) -> Self {
        match e {
            ViaError::Transport(TransportError::Disconnected) => RcError::NotConnected,
            ViaError::Transport(TransportError::Timeout) => RcError::Timeout,
            ViaError::Transport(TransportError::Io(s)) => RcError::Io(s),
            ViaError::Unsupported(c) => {
                RcError::ProtocolMismatch(format!("command 0x{c:02X} is not supported"))
            }
            ViaError::BadReply { cmd } => {
                RcError::ProtocolMismatch(format!("unexpected reply to command 0x{cmd:02X}"))
            }
            ViaError::BadArgument(s) => RcError::Io(s),
        }
    }
}

/// Trace hook: `(sent, report)`.
pub type TraceFn = Box<dyn FnMut(bool, &Report) + Send>;

/// Thin typed wrapper over a transport.
pub struct Via<T: Transport> {
    pub t: T,
    pub timeout_ms: u32,
    pub retries: u32,
    /// Called with every request and reply (for trace logging). `true` = sent.
    pub trace: Option<TraceFn>,
}

impl<T: Transport> Via<T> {
    pub fn new(t: T) -> Self {
        Self {
            t,
            timeout_ms: 500,
            retries: 2,
            trace: None,
        }
    }

    /// Send `req` and return the reply whose first `echo_len` bytes echo the
    /// request. Stale input is drained before each send; mismatched replies
    /// are dropped. Retries on timeout. Every command Raincheck sends is
    /// idempotent, so a resend after a lost reply is safe.
    pub fn exchange(&mut self, req: &[u8], echo_len: usize) -> Result<Report, ViaError> {
        if req.is_empty() || req.len() > REPORT_LEN || echo_len > req.len() {
            return Err(ViaError::BadArgument("request length".into()));
        }
        let mut out = [0u8; REPORT_LEN];
        out[..req.len()].copy_from_slice(req);
        let mut last = ViaError::Transport(TransportError::Timeout);
        for _ in 0..=self.retries {
            self.t.drain();
            if let Some(tr) = self.trace.as_mut() {
                tr(true, &out);
            }
            self.t.send(&out)?;
            for _ in 0..=MAX_STALE {
                match self.t.recv(self.timeout_ms) {
                    Ok(r) => {
                        if let Some(tr) = self.trace.as_mut() {
                            tr(false, &r);
                        }
                        if r[..echo_len.max(1)] == out[..echo_len.max(1)] {
                            return Ok(r);
                        }
                        if r[0] == cmd::UNHANDLED && out[0] != cmd::UNHANDLED {
                            return Err(ViaError::Unsupported(out[0]));
                        }
                        // Stale or mismatched: drop it and keep waiting.
                        last = ViaError::BadReply { cmd: out[0] };
                    }
                    Err(TransportError::Timeout) => {
                        last = ViaError::Transport(TransportError::Timeout);
                        break;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Err(last)
    }

    /// 0x01. The Rainy75 answers 11.
    pub fn protocol_version(&mut self) -> Result<u16, ViaError> {
        let r = self.exchange(&[cmd::GET_PROTOCOL_VERSION], 1)?;
        Ok(u16::from_be_bytes([r[1], r[2]]))
    }

    /// 0x11.
    pub fn layer_count(&mut self) -> Result<u8, ViaError> {
        let r = self.exchange(&[cmd::DYNAMIC_KEYMAP_GET_LAYER_COUNT], 1)?;
        Ok(r[1])
    }

    /// 0x0C.
    pub fn macro_count(&mut self) -> Result<u8, ViaError> {
        let r = self.exchange(&[cmd::MACRO_GET_COUNT], 1)?;
        Ok(r[1])
    }

    /// 0x0D.
    pub fn macro_buffer_size(&mut self) -> Result<u16, ViaError> {
        let r = self.exchange(&[cmd::MACRO_GET_BUFFER_SIZE], 1)?;
        Ok(u16::from_be_bytes([r[1], r[2]]))
    }

    /// 0x04: read one keycode. The Rainy75 doesn't answer this properly
    /// (see `cmd::DYNAMIC_KEYMAP_GET_KEYCODE`); kept for other boards.
    pub fn get_keycode(&mut self, layer: u8, row: u8, col: u8) -> Result<Keycode, ViaError> {
        let r = self.exchange(&[cmd::DYNAMIC_KEYMAP_GET_KEYCODE, layer, row, col], 4)?;
        Ok(Keycode(u16::from_be_bytes([r[4], r[5]])))
    }

    /// Read one keycode with a 2-byte 0x12 buffer read. Works on the
    /// Rainy75, where 0x04 doesn't.
    pub fn read_keycode(&mut self, layer: u8, row: u8, col: u8) -> Result<Keycode, ViaError> {
        let (l, r, c) = (layer as usize, row as usize, col as usize);
        if c >= MATRIX_COLS || r * MATRIX_COLS + c >= SLOTS {
            return Err(ViaError::BadArgument("key position".into()));
        }
        let off = (l * SLOTS + r * MATRIX_COLS + c) * 2;
        let off = u16::try_from(off).map_err(|_| ViaError::BadArgument("layer".into()))?;
        let [oh, ol] = off.to_be_bytes();
        let reply = self.exchange(&[cmd::DYNAMIC_KEYMAP_GET_BUFFER, oh, ol, 2], 4)?;
        Ok(Keycode(u16::from_be_bytes([reply[4], reply[5]])))
    }

    /// 0x05: write one keycode. The reply must echo all six bytes.
    pub fn set_keycode(
        &mut self,
        layer: u8,
        row: u8,
        col: u8,
        code: Keycode,
    ) -> Result<(), ViaError> {
        let [hi, lo] = code.0.to_be_bytes();
        self.exchange(
            &[cmd::DYNAMIC_KEYMAP_SET_KEYCODE, layer, row, col, hi, lo],
            6,
        )?;
        Ok(())
    }

    /// 0x06: reset the dynamic keymap to the firmware defaults.
    pub fn keymap_reset(&mut self) -> Result<(), ViaError> {
        self.exchange(&[cmd::DYNAMIC_KEYMAP_RESET], 1)?;
        Ok(())
    }

    /// 0x10: clear all macros.
    pub fn macro_reset(&mut self) -> Result<(), ViaError> {
        self.exchange(&[cmd::MACRO_RESET], 1)?;
        Ok(())
    }

    /// Read `len` bytes with a chunked buffer command (0x12 or 0x0E).
    fn read_buffer(&mut self, command: u8, len: usize) -> Result<Vec<u8>, ViaError> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let offset = out.len();
            let size = CHUNK.min(len - offset);
            let [oh, ol] = (offset as u16).to_be_bytes();
            let r = self.exchange(&[command, oh, ol, size as u8], 4)?;
            out.extend_from_slice(&r[4..4 + size]);
        }
        Ok(out)
    }

    /// 0x12: the whole dynamic keymap, `bytes` long (layers * 128 * 2).
    pub fn keymap_buffer(&mut self, bytes: usize) -> Result<Vec<u8>, ViaError> {
        self.read_buffer(cmd::DYNAMIC_KEYMAP_GET_BUFFER, bytes)
    }

    /// 0x0E: `len` bytes of the macro buffer.
    pub fn macro_buffer(&mut self, len: usize) -> Result<Vec<u8>, ViaError> {
        self.read_buffer(cmd::MACRO_GET_BUFFER, len)
    }

    /// 0x0F: write `data` at `offset`, in chunks. The reply must echo the
    /// offset, size and data.
    pub fn set_macro_bytes(&mut self, offset: usize, data: &[u8]) -> Result<(), ViaError> {
        for (i, chunk) in data.chunks(CHUNK).enumerate() {
            let off = offset + i * CHUNK;
            if off + chunk.len() > u16::MAX as usize {
                return Err(ViaError::BadArgument("macro offset".into()));
            }
            let [oh, ol] = (off as u16).to_be_bytes();
            let mut req = vec![cmd::MACRO_SET_BUFFER, oh, ol, chunk.len() as u8];
            req.extend_from_slice(chunk);
            self.exchange(&req, 4)?;
        }
        Ok(())
    }

    /// 0x08: read a custom value. Returns the reply's payload (bytes 3..).
    pub fn custom_get(&mut self, channel: u8, value_id: u8) -> Result<Report, ViaError> {
        self.exchange(&[cmd::CUSTOM_GET_VALUE, channel, value_id], 3)
    }

    /// 0x07: set a custom value. Not used in v1 (the firmware ACKs and
    /// discards lighting writes); kept for the driver spike.
    pub fn custom_set(&mut self, channel: u8, value_id: u8, data: &[u8]) -> Result<(), ViaError> {
        let mut req = vec![cmd::CUSTOM_SET_VALUE, channel, value_id];
        req.extend_from_slice(data);
        self.exchange(&req, 3)?;
        Ok(())
    }

    /// 0x09: persist a channel's custom values.
    pub fn custom_save(&mut self, channel: u8) -> Result<(), ViaError> {
        self.exchange(&[cmd::CUSTOM_SAVE, channel], 2)?;
        Ok(())
    }

    /// Lighting: four reads on channel 3 (review finding 7).
    pub fn lighting(&mut self) -> Result<LightingState, ViaError> {
        let b = self.custom_get(CHANNEL_RGB_MATRIX, rgb::BRIGHTNESS)?;
        let e = self.custom_get(CHANNEL_RGB_MATRIX, rgb::EFFECT)?;
        let s = self.custom_get(CHANNEL_RGB_MATRIX, rgb::EFFECT_SPEED)?;
        let c = self.custom_get(CHANNEL_RGB_MATRIX, rgb::COLOR)?;
        Ok(LightingState {
            brightness: b[3],
            effect: e[3],
            speed: s[3],
            hue: c[3],
            saturation: c[4],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{Faults, MockKeyboard};

    fn via() -> Via<MockKeyboard> {
        Via::new(MockKeyboard::default())
    }

    #[test]
    fn handshake_values() {
        let mut v = via();
        assert_eq!(v.protocol_version().unwrap(), 11);
        assert_eq!(v.layer_count().unwrap(), 4);
        assert_eq!(v.macro_count().unwrap(), 16);
        assert_eq!(v.macro_buffer_size().unwrap(), 512);
    }

    #[test]
    fn unhandled_command_is_unsupported() {
        let mut v = via();
        assert_eq!(
            v.exchange(&[cmd::GET_KEYBOARD_VALUE, 1], 2),
            Err(ViaError::Unsupported(cmd::GET_KEYBOARD_VALUE))
        );
    }

    #[test]
    fn keymap_buffer_matches_mock() {
        let mut v = via();
        let bytes = v.keymap_buffer(raincheck_core::LAYERS * 128 * 2).unwrap();
        assert_eq!(bytes, v.t.keymap.to_be_bytes());
    }

    #[test]
    fn set_and_get_keycode() {
        let mut v = via();
        v.set_keycode(2, 3, 0, Keycode(0x0029)).unwrap();
        assert_eq!(v.read_keycode(2, 3, 0).unwrap(), Keycode(0x0029));
    }

    #[test]
    fn stale_reply_is_dropped() {
        let mut v = via();
        v.t.faults.stale_replies = 3;
        assert_eq!(v.read_keycode(0, 3, 0).unwrap(), Keycode(0x0039));
    }

    /// Like the real board: 0x04 gets a reply that doesn't echo, so it
    /// times out, and `read_keycode` is what works.
    #[test]
    fn get_keycode_is_broken_like_the_real_board() {
        let mut v = via();
        v.retries = 0;
        assert!(v.get_keycode(0, 3, 0).is_err());
        assert_eq!(v.read_keycode(3, 5, 10).unwrap(), Keycode(0x5221));
    }

    #[test]
    fn timeout_then_retry_succeeds() {
        let mut v = via();
        v.t.faults.drop_replies = 2;
        assert_eq!(v.protocol_version().unwrap(), 11);
        v.t.faults.drop_replies = 3;
        assert_eq!(
            v.protocol_version(),
            Err(ViaError::Transport(TransportError::Timeout))
        );
    }

    #[test]
    fn disconnect_is_reported() {
        let mut v = via();
        v.t.connected = false;
        assert_eq!(
            v.protocol_version(),
            Err(ViaError::Transport(TransportError::Disconnected))
        );
    }

    #[test]
    fn lighting_reads_four_values() {
        let mut v = via();
        let l = v.lighting().unwrap();
        assert_eq!(l, v.t.lighting);
        // Sets are ACKed and discarded, like the real firmware.
        v.custom_set(CHANNEL_RGB_MATRIX, rgb::BRIGHTNESS, &[1])
            .unwrap();
        v.custom_save(CHANNEL_RGB_MATRIX).unwrap();
        assert_eq!(v.lighting().unwrap(), l);
    }

    #[test]
    fn macro_buffer_round_trip() {
        let mut v = via();
        let data: Vec<u8> = (0..100u8).collect();
        v.set_macro_bytes(40, &data).unwrap();
        assert_eq!(v.macro_buffer(512).unwrap()[40..140], data[..]);
        let _ = Faults::default();
    }
}
