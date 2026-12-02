//! Real USB access via hidapi. Workstream B owns this crate.
//!
//! - [`enumerate`] lists candidates on usage page 0xFF60 (by usage page,
//!   not PID, so the dongle is found too).
//! - [`HidTransport`] implements `raincheck_proto::Transport`, adding the
//!   leading 0x00 report id on write.
//! - [`IoThread`] owns the device; the rest of the app talks to it over a
//!   channel so calls never overlap. It also polls for hotplug: every 1 s
//!   while disconnected and every 3 s while connected.

mod io;

pub use io::{DeviceEvent, DeviceSource, HidSource, IoCtx, IoThread};

use raincheck_core::DeviceFingerprint;
use raincheck_proto::{Report, Transport, TransportError, REPORT_LEN};

pub const USAGE_PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;

/// A HID interface that might be a Rainy75.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub path: String,
}

impl Candidate {
    /// Lower is better: the wired Rainy75, then the dongle, then other
    /// boards from the same vendor, then anything else.
    pub fn rank(&self) -> u8 {
        match (self.vid, self.pid) {
            (DeviceFingerprint::VID, DeviceFingerprint::PID_WIRED) => 0,
            (DeviceFingerprint::VID, DeviceFingerprint::PID_DONGLE) => 1,
            (DeviceFingerprint::VID, _) => 2,
            _ => 3,
        }
    }

    /// True for devices we are willing to open and talk to at all.
    pub fn is_rainy_vendor(&self) -> bool {
        self.vid == DeviceFingerprint::VID
    }

    /// The fingerprint fields the USB descriptor provides. The protocol
    /// version and geometry are filled in by `Session::open`.
    pub fn usb_fingerprint(&self) -> DeviceFingerprint {
        DeviceFingerprint {
            vid: self.vid,
            pid: self.pid,
            product: self.product.clone(),
            protocol: 0,
            layers: 0,
            macro_count: 0,
            macro_bytes: 0,
            link: if self.pid == DeviceFingerprint::PID_DONGLE {
                raincheck_core::fingerprint::Link::Dongle
            } else {
                raincheck_core::fingerprint::Link::Wired
            },
        }
    }
}

/// List raw-HID VIA interfaces, best first.
pub fn enumerate(api: &hidapi::HidApi) -> Vec<Candidate> {
    let mut v: Vec<Candidate> = api
        .device_list()
        .filter(|d| d.usage_page() == USAGE_PAGE && d.usage() == USAGE)
        .map(|d| Candidate {
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or_default().to_string(),
            path: d.path().to_string_lossy().into_owned(),
        })
        .collect();
    v.sort_by_key(|c| c.rank());
    v.dedup_by(|a, b| a.path == b.path);
    v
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

/// hidapi reports a pulled cable as a generic error; treat any error from
/// an open handle as a disconnect so the I/O thread rescans.
fn io_err(e: hidapi::HidError) -> TransportError {
    tracing::debug!("hid error: {e}");
    TransportError::Disconnected
}

impl Transport for HidTransport {
    fn send(&mut self, report: &Report) -> Result<(), TransportError> {
        let mut buf = [0u8; REPORT_LEN + 1];
        buf[1..].copy_from_slice(report);
        self.dev.write(&buf).map(|_| ()).map_err(io_err)
    }

    fn recv(&mut self, timeout_ms: u32) -> Result<Report, TransportError> {
        let mut buf = [0u8; REPORT_LEN];
        match self.dev.read_timeout(&mut buf, timeout_ms as i32) {
            Ok(0) => Err(TransportError::Timeout),
            Ok(_) => Ok(buf),
            Err(e) => Err(io_err(e)),
        }
    }

    fn drain(&mut self) {
        let mut buf = [0u8; REPORT_LEN];
        while matches!(self.dev.read_timeout(&mut buf, 0), Ok(n) if n > 0) {}
    }
}
