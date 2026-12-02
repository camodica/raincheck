use serde::{Deserialize, Serialize};

/// Everything we check before trusting a device enough to write to it.
///
/// 320F:5055 and the "RDR" vendor string are shared by several Evision
/// boards, so the VID/PID alone is not enough (review finding 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceFingerprint {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub protocol: u16,
    pub layers: u8,
    pub macro_count: u8,
    pub macro_bytes: u16,
    pub link: Link,
}

/// How the board is attached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Link {
    Wired,
    /// 2.4 GHz dongle (320F:5088). Read-only in v1.
    Dongle,
}

impl DeviceFingerprint {
    pub const VID: u16 = 0x320F;
    pub const PID_WIRED: u16 = 0x5055;
    pub const PID_DONGLE: u16 = 0x5088;
    pub const PRODUCT: &'static str = "Rainy 75";

    /// The fingerprint we expect from Corbin's Rainy75 Pro over the cable.
    pub fn expected_wired() -> Self {
        Self {
            vid: Self::VID,
            pid: Self::PID_WIRED,
            product: Self::PRODUCT.into(),
            protocol: 11,
            layers: crate::LAYERS as u8,
            macro_count: crate::MACRO_COUNT as u8,
            macro_bytes: crate::MACRO_BYTES as u16,
            link: Link::Wired,
        }
    }

    /// True when this device is one we are willing to write to.
    pub fn is_writable_rainy75(&self) -> bool {
        let e = Self::expected_wired();
        self.vid == e.vid
            && self.pid == e.pid
            && self.product == e.product
            && self.protocol == e.protocol
            && self.layers == e.layers
            && self.macro_count == e.macro_count
            && self.macro_bytes == e.macro_bytes
            && self.link == Link::Wired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_is_writable() {
        assert!(DeviceFingerprint::expected_wired().is_writable_rainy75());
    }

    #[test]
    fn dongle_is_not_writable() {
        let mut f = DeviceFingerprint::expected_wired();
        f.link = Link::Dongle;
        f.pid = DeviceFingerprint::PID_DONGLE;
        assert!(!f.is_writable_rainy75());
    }
}
