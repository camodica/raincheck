use thiserror::Error;

/// VIA reports are 32 bytes (without the Windows report-id byte, which the
/// hidapi transport adds).
pub const REPORT_LEN: usize = 32;
pub type Report = [u8; REPORT_LEN];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransportError {
    #[error("device disconnected")]
    Disconnected,
    #[error("timed out waiting for a reply")]
    Timeout,
    #[error("i/o error: {0}")]
    Io(String),
}

/// One raw-HID request/response channel. Implementations must be used from
/// a single thread at a time.
pub trait Transport {
    /// Send one report.
    fn send(&mut self, report: &Report) -> Result<(), TransportError>;
    /// Wait up to `timeout_ms` for the next input report.
    fn recv(&mut self, timeout_ms: u32) -> Result<Report, TransportError>;
    /// Throw away any input reports already queued (review finding 4).
    fn drain(&mut self);
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn send(&mut self, report: &Report) -> Result<(), TransportError> {
        (**self).send(report)
    }
    fn recv(&mut self, timeout_ms: u32) -> Result<Report, TransportError> {
        (**self).recv(timeout_ms)
    }
    fn drain(&mut self) {
        (**self).drain()
    }
}

/// A transport that can move to the I/O thread.
pub type BoxTransport = Box<dyn Transport + Send>;
