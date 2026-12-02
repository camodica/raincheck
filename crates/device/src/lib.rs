//! Real USB access via hidapi. Workstream B owns this crate.
//!
//! - `enumerate()` lists candidates on usage page 0xFF60 (by usage page,
//!   not PID, so the dongle is found too).
//! - `HidTransport` implements `raincheck_proto::Transport`, adding the
//!   leading 0x00 report id on write.
//! - `IoThread` owns the device; the rest of the app talks to it over a
//!   channel so calls never overlap.

use raincheck_proto::{Report, Transport, TransportError, REPORT_LEN};

pub const USAGE_PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;

/// A HID interface that might be a Rainy75.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub path: String,
}

/// List raw-HID VIA interfaces. SCAFFOLD.
pub fn enumerate(api: &hidapi::HidApi) -> Vec<Candidate> {
    api.device_list()
        .filter(|d| d.usage_page() == USAGE_PAGE && d.usage() == USAGE)
        .map(|d| Candidate {
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or_default().to_string(),
            path: d.path().to_string_lossy().into_owned(),
        })
        .collect()
}

pub struct HidTransport {
    dev: hidapi::HidDevice,
}

impl HidTransport {
    pub fn open(api: &hidapi::HidApi, c: &Candidate) -> Result<Self, TransportError> {
        let path = std::ffi::CString::new(c.path.clone())
            .map_err(|e| TransportError::Io(e.to_string()))?;
        let dev = api
            .open_path(&path)
            .map_err(|e| TransportError::Io(e.to_string()))?;
        Ok(Self { dev })
    }
}

impl Transport for HidTransport {
    fn send(&mut self, report: &Report) -> Result<(), TransportError> {
        let mut buf = [0u8; REPORT_LEN + 1];
        buf[1..].copy_from_slice(report);
        self.dev
            .write(&buf)
            .map(|_| ())
            .map_err(|e| TransportError::Io(e.to_string()))
    }

    fn recv(&mut self, timeout_ms: u32) -> Result<Report, TransportError> {
        let mut buf = [0u8; REPORT_LEN];
        match self.dev.read_timeout(&mut buf, timeout_ms as i32) {
            Ok(0) => Err(TransportError::Timeout),
            Ok(_) => Ok(buf),
            Err(e) => Err(TransportError::Io(e.to_string())),
        }
    }

    fn drain(&mut self) {
        let mut buf = [0u8; REPORT_LEN];
        while matches!(self.dev.read_timeout(&mut buf, 0), Ok(n) if n > 0) {}
    }
}
