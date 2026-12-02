//! VIA protocol-11 command codec. Workstream B owns this file.

use crate::transport::{Report, Transport, TransportError, REPORT_LEN};

/// Command bytes used by Raincheck.
pub mod cmd {
    pub const GET_PROTOCOL_VERSION: u8 = 0x01;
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

/// Bytes of payload per buffer chunk (32 - cmd - 2 offset - 1 size).
pub const CHUNK: usize = 28;

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ViaError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("command 0x{0:02X} is not supported by this keyboard")]
    Unsupported(u8),
    #[error("unexpected reply to 0x{cmd:02X}")]
    BadReply { cmd: u8 },
}

/// Thin typed wrapper over a transport.
pub struct Via<T: Transport> {
    pub t: T,
    pub timeout_ms: u32,
    pub retries: u32,
}

impl<T: Transport> Via<T> {
    pub fn new(t: T) -> Self {
        Self {
            t,
            timeout_ms: 500,
            retries: 2,
        }
    }

    /// Send `req` and return the reply whose leading bytes echo `echo_len`
    /// bytes of the request. Drains stale reports first and discards
    /// mismatched replies (review finding 4). SCAFFOLD: workstream B
    /// hardens retries and per-command validation.
    pub fn exchange(&mut self, req: &[u8], echo_len: usize) -> Result<Report, ViaError> {
        let mut out = [0u8; REPORT_LEN];
        out[..req.len()].copy_from_slice(req);
        let mut last = ViaError::Transport(TransportError::Timeout);
        for _ in 0..=self.retries {
            self.t.drain();
            self.t.send(&out)?;
            match self.t.recv(self.timeout_ms) {
                Ok(r) if r[..echo_len] == out[..echo_len] => return Ok(r),
                Ok(r) if r[0] == cmd::UNHANDLED => return Err(ViaError::Unsupported(out[0])),
                Ok(_) => last = ViaError::BadReply { cmd: out[0] },
                Err(e) => last = e.into(),
            }
        }
        Err(last)
    }

    pub fn protocol_version(&mut self) -> Result<u16, ViaError> {
        let r = self.exchange(&[cmd::GET_PROTOCOL_VERSION], 1)?;
        Ok(u16::from_be_bytes([r[1], r[2]]))
    }
}
