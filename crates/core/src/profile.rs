//! `.rainy75.json` profile files. Workstream A owns this file.
//!
//! On disk, keycodes are hex strings (`"0x0029"`) so files stay readable
//! and diffable:
//!
//! ```json
//! {
//!   "format": 1,
//!   "name": "Work",
//!   "device": { "vid": 12815, "pid": 20565, "product": "Rainy 75", ... },
//!   "saved": "2026-12-02T09:00:00Z",
//!   "keymap": [["0x0029", "0x003A", ...128 per layer], ...4 layers],
//!   "macros": [{ "name": "Task Manager", "steps": [{ "Down": 224 }, ...] }, ...]
//! }
//! ```
//!
//! `from_json` validates the format version, the device fingerprint, the
//! keymap shape, the macros (they must encode) and rejects dangerous keys.

use crate::api::Snapshot;
use crate::fingerprint::DeviceFingerprint;
use crate::keycode::Keycode;
use crate::keymap::Keymap;
use crate::macros::Macro;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const FORMAT: u32 = 1;
pub const EXTENSION: &str = "rainy75.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub format: u32,
    pub name: String,
    pub device: DeviceFingerprint,
    /// RFC 3339 UTC timestamp.
    pub saved: String,
    pub keymap: Keymap,
    pub macros: Vec<Macro>,
}

/// What the Profiles screen lists.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileMeta {
    pub name: String,
    pub saved: String,
    pub macro_count: usize,
    /// Built-in "Wobkey default": cannot be edited or deleted.
    pub builtin: bool,
    /// This profile matches what is on the keyboard right now.
    pub live: bool,
}

#[derive(Debug, Error, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub enum ProfileError {
    #[error("this file isn't a Raincheck profile: {0}")]
    Parse(String),
    #[error("this profile was made for a different keyboard")]
    WrongDevice,
    #[error("this profile is from a newer version of Raincheck")]
    NewerFormat,
    #[error("this profile contains a key that could reset the keyboard")]
    DangerousKey,
}

impl Profile {
    /// A profile of what a snapshot holds. Macros are padded to 16 slots.
    pub fn from_snapshot(name: &str, snap: &Snapshot, saved: &str) -> Self {
        let mut macros = snap.macros.clone();
        macros.resize(crate::MACRO_COUNT.max(macros.len()), Macro::default());
        Self {
            format: FORMAT,
            name: name.to_string(),
            device: snap.fingerprint.clone(),
            saved: saved.to_string(),
            keymap: snap.keymap.clone(),
            macros,
        }
    }

    /// Non-empty macro slots.
    pub fn macro_count(&self) -> usize {
        self.macros.iter().filter(|m| !m.is_empty()).count()
    }

    /// The Profiles-screen entry. `live` is true when the keymap and
    /// macro contents equal the snapshot's (names are ignored).
    pub fn meta(&self, builtin: bool, current: Option<&Snapshot>) -> ProfileMeta {
        ProfileMeta {
            name: self.name.clone(),
            saved: self.saved.clone(),
            macro_count: self.macro_count(),
            builtin,
            live: current.is_some_and(|s| self.matches(s)),
        }
    }

    /// Same keymap and macro steps as the snapshot.
    pub fn matches(&self, snap: &Snapshot) -> bool {
        let steps = |ms: &[Macro]| {
            let mut v: Vec<_> = ms.iter().map(|m| m.steps.clone()).collect();
            v.resize(crate::MACRO_COUNT.max(v.len()), Vec::new());
            v
        };
        self.keymap == snap.keymap && steps(&self.macros) == steps(&snap.macros)
    }

    /// True when the profile was saved from a board with the same model
    /// identity. The link (cable or 2.4 GHz dongle) and its PID don't
    /// matter: a profile read over the dongle loads over the cable.
    pub fn fits(&self, device: &DeviceFingerprint) -> bool {
        same_model(&self.device, device)
    }
}

fn same_model(a: &DeviceFingerprint, b: &DeviceFingerprint) -> bool {
    a.vid == b.vid
        && a.product == b.product
        && a.protocol == b.protocol
        && a.layers == b.layers
        && a.macro_count == b.macro_count
        && a.macro_bytes == b.macro_bytes
}

/// The on-disk shape.
#[derive(Serialize, Deserialize)]
struct ProfileFile {
    format: u32,
    name: String,
    device: DeviceFingerprint,
    saved: String,
    keymap: Vec<Vec<String>>,
    #[serde(default)]
    macros: Vec<Macro>,
}

/// Serialize to the on-disk JSON (keycodes as hex strings).
pub fn to_json(p: &Profile) -> String {
    let file = ProfileFile {
        format: p.format,
        name: p.name.clone(),
        device: p.device.clone(),
        saved: p.saved.clone(),
        keymap: p
            .keymap
            .layers
            .iter()
            .map(|l| l.iter().map(|c| c.to_hex()).collect())
            .collect(),
        macros: p.macros.clone(),
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Parse and validate a profile file against the Rainy75 we support
/// (format, fingerprint, shape, macros, dangerous keys).
pub fn from_json(s: &str) -> Result<Profile, ProfileError> {
    from_json_for(s, &DeviceFingerprint::expected_wired())
}

/// `from_json`, checking the fingerprint against a specific device.
pub fn from_json_for(s: &str, device: &DeviceFingerprint) -> Result<Profile, ProfileError> {
    let parse = |e: String| ProfileError::Parse(e);
    let value: serde_json::Value = serde_json::from_str(s).map_err(|e| parse(e.to_string()))?;
    // Check the version before the shape, so a newer file says so instead
    // of failing on a field we don't know.
    let format = value
        .get("format")
        .and_then(|f| f.as_u64())
        .ok_or_else(|| parse("no format version".into()))?;
    if format > FORMAT as u64 {
        return Err(ProfileError::NewerFormat);
    }
    if format == 0 {
        return Err(parse("format version 0".into()));
    }
    let file: ProfileFile = serde_json::from_value(value).map_err(|e| parse(e.to_string()))?;

    if !same_model(&file.device, device) {
        return Err(ProfileError::WrongDevice);
    }

    if file.keymap.len() != crate::LAYERS {
        return Err(parse(format!(
            "expected {} layers, found {}",
            crate::LAYERS,
            file.keymap.len()
        )));
    }
    let mut layers = Vec::with_capacity(crate::LAYERS);
    for (li, layer) in file.keymap.iter().enumerate() {
        if layer.len() != crate::SLOTS {
            return Err(parse(format!(
                "layer {li} has {} keys, expected {}",
                layer.len(),
                crate::SLOTS
            )));
        }
        let mut codes = Vec::with_capacity(crate::SLOTS);
        for (si, h) in layer.iter().enumerate() {
            let code = Keycode::from_hex(h)
                .ok_or_else(|| parse(format!("layer {li} key {si}: bad keycode {h:?}")))?;
            if code.is_dangerous() {
                return Err(ProfileError::DangerousKey);
            }
            codes.push(code);
        }
        layers.push(codes);
    }

    let mut macros = file.macros;
    if macros.len() > crate::MACRO_COUNT {
        return Err(parse(format!(
            "{} macros, the keyboard has 16",
            macros.len()
        )));
    }
    crate::macros::encode(&macros).map_err(|e| parse(e.to_string()))?;
    macros.resize(crate::MACRO_COUNT, Macro::default());

    Ok(Profile {
        format: FORMAT,
        name: file.name,
        device: file.device,
        saved: file.saved,
        keymap: Keymap { layers },
        macros,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::Link;
    use crate::macros::MacroStep;

    fn sample() -> Profile {
        let mut keymap = Keymap::default();
        keymap.layers[0] = crate::layout::default_layer0();
        keymap.set(1, 0, Keycode(0x7F01));
        keymap.set(1, 1, Keycode(0x7820));
        keymap.set(2, 5, Keycode::macro_key(0));
        keymap.set(3, 7, Keycode::FIRMWARE);
        let mut macros = vec![Macro::default(); crate::MACRO_COUNT];
        macros[0] = Macro {
            name: "Task Manager".into(),
            steps: vec![
                MacroStep::Down(0xE0),
                MacroStep::Down(0xE1),
                MacroStep::Tap(0x29),
                MacroStep::Up(0xE1),
                MacroStep::Up(0xE0),
            ],
        };
        macros[3] = Macro {
            name: "Sig".into(),
            steps: vec![MacroStep::Text("Thanks,".into()), MacroStep::Delay(20)],
        };
        Profile {
            format: FORMAT,
            name: "Work".into(),
            device: DeviceFingerprint::expected_wired(),
            saved: "2026-12-02T09:00:00Z".into(),
            keymap,
            macros,
        }
    }

    #[test]
    fn round_trip() {
        let p = sample();
        let s = to_json(&p);
        assert!(s.contains("\"0x0029\""), "keycodes are hex strings");
        assert!(s.contains("\"0x7F01\""));
        assert_eq!(from_json(&s).unwrap(), p);
    }

    #[test]
    fn short_macro_list_is_padded() {
        let mut p = sample();
        p.macros.truncate(4);
        let back = from_json(&to_json(&p)).unwrap();
        assert_eq!(back.macros.len(), crate::MACRO_COUNT);
        assert_eq!(back.macros[3], p.macros[3]);
    }

    #[test]
    fn rejects_newer_format() {
        let s = to_json(&sample()).replacen("\"format\": 1", "\"format\": 2", 1);
        assert_eq!(from_json(&s), Err(ProfileError::NewerFormat));
        // Even with fields we don't understand.
        assert_eq!(
            from_json(r#"{"format": 9, "whatever": true}"#),
            Err(ProfileError::NewerFormat)
        );
    }

    #[test]
    fn rejects_other_device() {
        let mut p = sample();
        p.device.product = "Other 98".into();
        assert_eq!(from_json(&to_json(&p)), Err(ProfileError::WrongDevice));
        let mut p = sample();
        p.device.layers = 3;
        assert_eq!(from_json(&to_json(&p)), Err(ProfileError::WrongDevice));
    }

    #[test]
    fn dongle_profile_loads_on_cable() {
        let mut p = sample();
        p.device.link = Link::Dongle;
        p.device.pid = DeviceFingerprint::PID_DONGLE;
        assert!(from_json(&to_json(&p)).is_ok());
    }

    #[test]
    fn rejects_dangerous_keys() {
        for code in [0x7C00, 0x7C01, 0x7C03] {
            let mut p = sample();
            p.keymap.set(2, 10, Keycode(code));
            assert_eq!(from_json(&to_json(&p)), Err(ProfileError::DangerousKey));
        }
    }

    #[test]
    fn rejects_bad_shape_and_values() {
        assert!(matches!(from_json("not json"), Err(ProfileError::Parse(_))));
        assert!(matches!(from_json("{}"), Err(ProfileError::Parse(_))));
        let mut p = sample();
        p.keymap.layers.pop();
        assert!(matches!(
            from_json(&to_json(&p)),
            Err(ProfileError::Parse(_))
        ));
        let mut p = sample();
        p.keymap.layers[1].pop();
        assert!(matches!(
            from_json(&to_json(&p)),
            Err(ProfileError::Parse(_))
        ));
        let s = to_json(&sample()).replacen("\"0x0029\"", "\"0xZZ\"", 1);
        assert!(matches!(from_json(&s), Err(ProfileError::Parse(_))));
        let mut p = sample();
        p.macros[1].steps = vec![MacroStep::Text("é".into())];
        assert!(matches!(
            from_json(&to_json(&p)),
            Err(ProfileError::Parse(_))
        ));
    }

    #[test]
    fn meta_and_live() {
        let p = sample();
        let snap = Snapshot {
            fingerprint: DeviceFingerprint::expected_wired(),
            keymap: p.keymap.clone(),
            macros: p
                .macros
                .iter()
                .map(|m| Macro {
                    name: String::new(),
                    steps: m.steps.clone(),
                })
                .take(4)
                .collect(),
            lighting: None,
        };
        let m = p.meta(false, Some(&snap));
        assert!(m.live);
        assert_eq!(m.macro_count, 2);
        assert!(!p.meta(false, None).live);
        let mut other = snap.clone();
        other.keymap.set(0, 0, Keycode(0x0004));
        assert!(!p.meta(false, Some(&other)).live);

        let q = Profile::from_snapshot("Now", &snap, "2026-12-02T10:00:00Z");
        assert_eq!(q.macros.len(), crate::MACRO_COUNT);
        assert!(q.matches(&snap));
    }
}
