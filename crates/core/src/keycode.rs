//! Keycodes, decoded against VIA's protocol-11 keycode table
//! (`the-via/app/src/utils/key-to-byte/v11.ts`), NOT current QMK.
//!
//! Workstream A owns this file. The public API below is fixed by the
//! scaffold; bodies marked `SCAFFOLD` are placeholders to replace.

use serde::{Deserialize, Serialize};

/// A raw 16-bit keycode as stored in the board's dynamic keymap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keycode(pub u16);

impl Keycode {
    pub const NO: Keycode = Keycode(0x0000);
    pub const TRANSPARENT: Keycode = Keycode(0x0001);
    /// Unmapped / firmware-handled slot seen on the Fn F-row in the probe.
    pub const FIRMWARE: Keycode = Keycode(0xFFFF);
    /// v11 `QK_MACRO` + 2: M0. M0..M15 are 0x7702..=0x7711 (review finding 1).
    pub const MACRO_0: u16 = 0x7702;
    /// v11 `MO(layer)` base.
    pub const MO_BASE: u16 = 0x5220;

    /// `MO(layer)` for the given layer.
    pub const fn mo(layer: u8) -> Keycode {
        Keycode(Self::MO_BASE | layer as u16)
    }

    /// Macro key `M<n>`.
    pub const fn macro_key(n: u8) -> Keycode {
        Keycode(Self::MACRO_0 + n as u16)
    }
}

/// Kinds of layer keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerKind {
    Momentary,
    Toggle,
    To,
    OneShot,
    TapToggle,
    Default,
}

/// Lighting actions (v11 0x7820..=0x782A range).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RgbAction {
    Toggle,
    NextEffect,
    PrevEffect,
    HueUp,
    HueDown,
    SatUp,
    SatDown,
    BrightUp,
    BrightDown,
    SpeedUp,
    SpeedDown,
}

/// Keycodes that must never be picked or imported (review finding 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DangerKind {
    Bootloader,
    EepromClear,
    Reboot,
}

/// A decoded keycode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyAction {
    /// Plain HID usage 0x04..=0xFF (letters, numbers, F-keys, mods...).
    Basic(u8),
    /// Modifier bits (QMK `MOD_*` 5-bit form) applied to a basic key.
    Modded {
        mods: u8,
        key: u8,
    },
    Layer {
        kind: LayerKind,
        layer: u8,
    },
    Rgb(RgbAction),
    /// Media / system keys (volume, play, mute...), by HID consumer usage name.
    Media(u16),
    /// Evision vendor codes 0x7F01..=0x7F0A (BT/2.4G/Win-lock...).
    Vendor(u16),
    Macro(u8),
    Transparent,
    NoOp,
    /// 0xFFFF: handled inside the firmware, not remappable from here.
    Firmware,
    Dangerous(DangerKind),
    Unknown(u16),
}

impl Keycode {
    /// Decode to an action. SCAFFOLD: replace with the full v11 table.
    pub fn decode(self) -> KeyAction {
        match self.0 {
            0x0000 => KeyAction::NoOp,
            0x0001 => KeyAction::Transparent,
            0xFFFF => KeyAction::Firmware,
            c @ 0x0004..=0x00FF => KeyAction::Basic(c as u8),
            c if (Self::MACRO_0..Self::MACRO_0 + 16).contains(&c) => {
                KeyAction::Macro((c - Self::MACRO_0) as u8)
            }
            c if c & 0xFFE0 == Self::MO_BASE => KeyAction::Layer {
                kind: LayerKind::Momentary,
                layer: (c & 0x1F) as u8,
            },
            c @ 0x7F01..=0x7F0A => KeyAction::Vendor(c),
            c => KeyAction::Unknown(c),
        }
    }

    /// Short label for a keycap ("Esc", "F5", "M3", "Hue"). SCAFFOLD.
    pub fn short_label(self) -> String {
        match self.decode() {
            KeyAction::NoOp => String::new(),
            KeyAction::Transparent => "▽".into(),
            KeyAction::Macro(n) => format!("M{n}"),
            KeyAction::Layer { layer, .. } => format!("L{layer}"),
            KeyAction::Firmware => String::new(),
            _ => format!("{:04X}", self.0),
        }
    }

    /// Plain-language description for the side panel ("Caps Lock",
    /// "Hold for the Fn layer", "Run macro 3"). SCAFFOLD.
    pub fn long_label(self) -> String {
        match self.decode() {
            KeyAction::NoOp => "Nothing".into(),
            KeyAction::Transparent => "Same as the layer below".into(),
            KeyAction::Firmware => "Handled by the keyboard".into(),
            KeyAction::Macro(n) => format!("Run macro {}", n + 1),
            KeyAction::Layer { layer, .. } => format!("Hold for layer {layer}"),
            _ => format!("Keycode 0x{:04X}", self.0),
        }
    }

    /// True for bootloader / EEPROM-clear / reboot codes.
    pub fn is_dangerous(self) -> bool {
        matches!(self.decode(), KeyAction::Dangerous(_))
    }
}

/// Key picker categories, in the order the picker shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PickerCategory {
    Basic,
    Modifiers,
    Navigation,
    Media,
    Function,
    Macros,
    Layers,
    Lighting,
}

impl PickerCategory {
    pub const ALL: [PickerCategory; 8] = [
        PickerCategory::Basic,
        PickerCategory::Modifiers,
        PickerCategory::Navigation,
        PickerCategory::Media,
        PickerCategory::Function,
        PickerCategory::Macros,
        PickerCategory::Layers,
        PickerCategory::Lighting,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PickerCategory::Basic => "Basic",
            PickerCategory::Modifiers => "Modifiers",
            PickerCategory::Navigation => "Navigation",
            PickerCategory::Media => "Media",
            PickerCategory::Function => "Function",
            PickerCategory::Macros => "Macros",
            PickerCategory::Layers => "Layers",
            PickerCategory::Lighting => "Lighting",
        }
    }
}

/// One entry in the key picker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerEntry {
    pub code: Keycode,
    /// Big label on the picker tile ("Esc").
    pub label: String,
    /// Small line under it ("Escape").
    pub desc: String,
    pub category: PickerCategory,
}

/// Every key the picker offers. Never includes dangerous codes.
/// SCAFFOLD: a handful of entries so the UI has something to show.
pub fn picker_catalog() -> Vec<PickerEntry> {
    let e = |code: u16, label: &str, desc: &str| PickerEntry {
        code: Keycode(code),
        label: label.into(),
        desc: desc.into(),
        category: PickerCategory::Basic,
    };
    vec![
        e(0x0029, "Esc", "Escape"),
        e(0x002B, "Tab", "Tab"),
        e(0x0028, "Enter", "Enter"),
        e(0x002C, "Space", "Space"),
        e(0x002A, "Bksp", "Backspace"),
        e(0x004C, "Delete", "Delete"),
        e(0x0039, "Caps", "Caps Lock"),
    ]
}
