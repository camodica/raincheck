//! Keycodes, decoded against VIA's protocol-11 keycode table
//! (`the-via/app/src/utils/key-to-byte/v11.ts`), NOT current QMK.
//!
//! Workstream A owns this file.
//!
//! Ranges (v11):
//!
//! | Range           | Meaning                                   |
//! | --------------- | ----------------------------------------- |
//! | 0x0000          | `KC_NO`                                   |
//! | 0x0001          | `KC_TRNS`                                 |
//! | 0x0004..=0x00FF | basic HID usages (media at 0xA5..=0xC2)   |
//! | 0x0100..=0x1FFF | modifiers + basic key (`LCTL(kc)`...)      |
//! | 0x2000..=0x3FFF | mod-tap                                   |
//! | 0x4000..=0x4FFF | layer-tap                                 |
//! | 0x5000..=0x51FF | layer-mod                                 |
//! | 0x5200..=0x52DF | TO / MO / DF / TG / OSL / OSM / TT        |
//! | 0x7000..=0x7C57 | magic, MIDI, audio, backlight, RGB, misc  |
//! | 0x7702..=0x7711 | macros M0..M15                            |
//! | 0x7820..=0x782A | RGB actions                               |
//! | 0x7C00 / 0x7C01 / 0x7C03 | bootloader / reboot / EEPROM clear |
//! | 0x7F00..=0x7FFF | keyboard-specific (Evision vendor codes)  |
//! | 0xFFFF          | firmware-handled slot (seen on the Fn row) |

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

    /// `TG(layer)`.
    pub const fn tg(layer: u8) -> Keycode {
        Keycode(QK_TOGGLE_LAYER | (layer as u16 & 0x1F))
    }

    /// Four-digit uppercase hex, e.g. `"0x0029"` (profile files).
    pub fn to_hex(self) -> String {
        format!("0x{:04X}", self.0)
    }

    /// Parse `"0x0029"`, `"0029"` or `"29"` (case-insensitive).
    pub fn from_hex(s: &str) -> Option<Keycode> {
        let t = s.trim();
        let t = t
            .strip_prefix("0x")
            .or_else(|| t.strip_prefix("0X"))
            .unwrap_or(t);
        if t.is_empty() || t.len() > 4 {
            return None;
        }
        u16::from_str_radix(t, 16).ok().map(Keycode)
    }
}

// v11 range bases.
const QK_MODS: u16 = 0x0100;
const QK_MODS_MAX: u16 = 0x1FFF;
const QK_MOD_TAP: u16 = 0x2000;
const QK_MOD_TAP_MAX: u16 = 0x3FFF;
const QK_LAYER_TAP: u16 = 0x4000;
const QK_LAYER_TAP_MAX: u16 = 0x4FFF;
const QK_LAYER_MOD: u16 = 0x5000;
const QK_LAYER_MOD_MAX: u16 = 0x51FF;
const QK_TO: u16 = 0x5200;
const QK_MOMENTARY: u16 = 0x5220;
const QK_DEF_LAYER: u16 = 0x5240;
const QK_TOGGLE_LAYER: u16 = 0x5260;
const QK_ONE_SHOT_LAYER: u16 = 0x5280;
const QK_ONE_SHOT_MOD: u16 = 0x52A0;
const QK_LAYER_TAP_TOGGLE: u16 = 0x52C0;
const QK_LAYER_TAP_TOGGLE_MAX: u16 = 0x52DF;
const QK_MACRO_MAX: u16 = 0x7711;
const QK_RGB: u16 = 0x7820;
const QK_RGB_MAX: u16 = 0x782A;
const QK_BOOT: u16 = 0x7C00;
const QK_REBOOT: u16 = 0x7C01;
const QK_CLEAR_EEPROM: u16 = 0x7C03;
const QK_KB: u16 = 0x7F00;
const QK_KB_MAX: u16 = 0x7FFF;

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

impl LayerKind {
    fn base(self) -> u16 {
        match self {
            LayerKind::To => QK_TO,
            LayerKind::Momentary => QK_MOMENTARY,
            LayerKind::Default => QK_DEF_LAYER,
            LayerKind::Toggle => QK_TOGGLE_LAYER,
            LayerKind::OneShot => QK_ONE_SHOT_LAYER,
            LayerKind::TapToggle => QK_LAYER_TAP_TOGGLE,
        }
    }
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

impl RgbAction {
    /// In v11 order, starting at 0x7820.
    pub const ALL: [RgbAction; 11] = [
        RgbAction::Toggle,
        RgbAction::NextEffect,
        RgbAction::PrevEffect,
        RgbAction::HueUp,
        RgbAction::HueDown,
        RgbAction::SatUp,
        RgbAction::SatDown,
        RgbAction::BrightUp,
        RgbAction::BrightDown,
        RgbAction::SpeedUp,
        RgbAction::SpeedDown,
    ];

    pub fn code(self) -> Keycode {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Keycode(QK_RGB + i as u16)
    }

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            RgbAction::Toggle => ("Light", "Lighting on/off"),
            RgbAction::NextEffect => ("Effect", "Next lighting effect"),
            RgbAction::PrevEffect => ("Effect −", "Previous lighting effect"),
            RgbAction::HueUp => ("Hue", "Change hue"),
            RgbAction::HueDown => ("Hue −", "Change hue backwards"),
            RgbAction::SatUp => ("Sat", "Change saturation"),
            RgbAction::SatDown => ("Sat −", "Less saturation"),
            RgbAction::BrightUp => ("Bright +", "Brighter"),
            RgbAction::BrightDown => ("Bright −", "Dimmer"),
            RgbAction::SpeedUp => ("Faster", "Faster effect"),
            RgbAction::SpeedDown => ("Slower", "Slower effect"),
        }
    }
}

/// Keycodes that must never be picked or imported (review finding 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DangerKind {
    Bootloader,
    EepromClear,
    Reboot,
}

impl DangerKind {
    fn code(self) -> u16 {
        match self {
            DangerKind::Bootloader => QK_BOOT,
            DangerKind::Reboot => QK_REBOOT,
            DangerKind::EepromClear => QK_CLEAR_EEPROM,
        }
    }
}

/// A decoded keycode. `KeyAction::encode` is the exact inverse of
/// `Keycode::decode` for every 16-bit value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyAction {
    /// Plain HID usage 0x04..=0xFF (letters, numbers, F-keys, mods...),
    /// except the media/system usages, which decode as `Media`.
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
    /// Media / system keys (volume, play, mute...): the raw keycode,
    /// 0xA5..=0xC2.
    Media(u16),
    /// Keyboard-specific range 0x7F00..=0x7FFF. The Rainy75's Fn layer uses
    /// 0x7F01 and 0x7F05..=0x7F0A (see `vendor_name`).
    Vendor(u16),
    Macro(u8),
    Transparent,
    NoOp,
    /// 0xFFFF: handled inside the firmware, not remappable from here.
    Firmware,
    Dangerous(DangerKind),
    /// Tap for `key`, hold for `mods`.
    ModTap {
        mods: u8,
        key: u8,
    },
    /// Tap for `key`, hold for `layer`.
    LayerTap {
        layer: u8,
        key: u8,
    },
    /// Hold for `layer` with `mods` held too.
    LayerMod {
        layer: u8,
        mods: u8,
    },
    /// The next key press gets these modifiers.
    OneShotMod(u8),
    /// A named QMK feature code from the v11 table (Grave Escape, magic,
    /// backlight, audio...): the raw keycode.
    Special(u16),
    Unknown(u16),
}

fn is_media(c: u16) -> bool {
    matches!(c, 0x00A5..=0x00BE | 0x00C1 | 0x00C2)
}

impl Keycode {
    /// Decode to an action using the v11 table.
    pub fn decode(self) -> KeyAction {
        let c = self.0;
        match c {
            0x0000 => KeyAction::NoOp,
            0x0001 => KeyAction::Transparent,
            0xFFFF => KeyAction::Firmware,
            c if is_media(c) => KeyAction::Media(c),
            0x0004..=0x00FF => KeyAction::Basic(c as u8),
            QK_MODS..=QK_MODS_MAX => KeyAction::Modded {
                mods: ((c >> 8) & 0x1F) as u8,
                key: (c & 0xFF) as u8,
            },
            QK_MOD_TAP..=QK_MOD_TAP_MAX => KeyAction::ModTap {
                mods: ((c >> 8) & 0x1F) as u8,
                key: (c & 0xFF) as u8,
            },
            QK_LAYER_TAP..=QK_LAYER_TAP_MAX => KeyAction::LayerTap {
                layer: ((c >> 8) & 0x0F) as u8,
                key: (c & 0xFF) as u8,
            },
            QK_LAYER_MOD..=QK_LAYER_MOD_MAX => KeyAction::LayerMod {
                layer: ((c >> 5) & 0x0F) as u8,
                mods: (c & 0x1F) as u8,
            },
            QK_ONE_SHOT_MOD..=0x52BF => KeyAction::OneShotMod((c & 0x1F) as u8),
            QK_TO..=QK_LAYER_TAP_TOGGLE_MAX => {
                let kind = match c & 0xFFE0 {
                    QK_TO => LayerKind::To,
                    QK_MOMENTARY => LayerKind::Momentary,
                    QK_DEF_LAYER => LayerKind::Default,
                    QK_TOGGLE_LAYER => LayerKind::Toggle,
                    QK_ONE_SHOT_LAYER => LayerKind::OneShot,
                    _ => LayerKind::TapToggle,
                };
                KeyAction::Layer {
                    kind,
                    layer: (c & 0x1F) as u8,
                }
            }
            Self::MACRO_0..=QK_MACRO_MAX => KeyAction::Macro((c - Self::MACRO_0) as u8),
            QK_RGB..=QK_RGB_MAX => KeyAction::Rgb(RgbAction::ALL[(c - QK_RGB) as usize]),
            QK_BOOT => KeyAction::Dangerous(DangerKind::Bootloader),
            QK_REBOOT => KeyAction::Dangerous(DangerKind::Reboot),
            QK_CLEAR_EEPROM => KeyAction::Dangerous(DangerKind::EepromClear),
            QK_KB..=QK_KB_MAX => KeyAction::Vendor(c),
            c if special_name(c).is_some() => KeyAction::Special(c),
            c => KeyAction::Unknown(c),
        }
    }

    /// Short label for a keycap ("Esc", "F5", "M1", "Hue"). Empty for
    /// `KC_NO` and firmware-handled slots.
    pub fn short_label(self) -> String {
        match self.decode() {
            KeyAction::NoOp | KeyAction::Firmware => String::new(),
            KeyAction::Transparent => "▽".into(),
            KeyAction::Basic(k) => basic_short(k),
            KeyAction::Media(c) => media_name(c).map_or_else(|| hex(c), |n| n.0.into()),
            KeyAction::Modded { mods, key } => modded_short(mods, key),
            KeyAction::ModTap { mods, key } => {
                format!("{}/{}", basic_short(key), mods_short(mods))
            }
            KeyAction::LayerTap { layer, key } => {
                format!("{}/{}", basic_short(key), layer_short(layer))
            }
            KeyAction::LayerMod { layer, mods } => {
                format!("{}+{}", layer_short(layer), mods_short(mods))
            }
            KeyAction::OneShotMod(m) => format!("1×{}", mods_short(m)),
            KeyAction::Layer { kind, layer } => match kind {
                LayerKind::Momentary => layer_short(layer),
                LayerKind::Toggle => format!("Tog {}", layer + 1),
                LayerKind::To => format!("To {}", layer + 1),
                LayerKind::OneShot => format!("1×{}", layer_short(layer)),
                LayerKind::TapToggle => format!("TT {}", layer + 1),
                LayerKind::Default => format!("Def {}", layer + 1),
            },
            KeyAction::Rgb(a) => a.labels().0.into(),
            KeyAction::Macro(n) => format!("M{}", n + 1),
            KeyAction::Vendor(c) => vendor_name(c).map_or_else(|| hex(c), |n| n.0.into()),
            KeyAction::Special(c) => special_name(c).map_or_else(|| hex(c), |n| n.0.into()),
            KeyAction::Dangerous(d) => match d {
                DangerKind::Bootloader => "Boot".into(),
                DangerKind::Reboot => "Reboot".into(),
                DangerKind::EepromClear => "Clear".into(),
            },
            KeyAction::Unknown(c) => hex(c),
        }
    }

    /// Plain-language description for the side panel ("Caps Lock",
    /// "Hold for the Fn layer", "Run macro 3").
    pub fn long_label(self) -> String {
        match self.decode() {
            KeyAction::NoOp => "Nothing".into(),
            KeyAction::Transparent => "Same as the layer below".into(),
            KeyAction::Firmware => "Handled by the keyboard".into(),
            KeyAction::Basic(k) => basic_long(k),
            KeyAction::Media(c) => media_name(c).map_or_else(|| hex(c), |n| n.1.into()),
            KeyAction::Modded { mods, key } => modded_long(mods, key),
            KeyAction::ModTap { mods, key } => {
                format!("Tap for {}, hold for {}", basic_long(key), mods_long(mods))
            }
            KeyAction::LayerTap { layer, key } => {
                format!(
                    "Tap for {}, hold for {}",
                    basic_long(key),
                    layer_long(layer)
                )
            }
            KeyAction::LayerMod { layer, mods } => {
                format!("Hold for {} with {}", layer_long(layer), mods_long(mods))
            }
            KeyAction::OneShotMod(m) => format!("Next key gets {}", mods_long(m)),
            KeyAction::Layer { kind, layer } => {
                let name = layer_long(layer);
                match kind {
                    LayerKind::Momentary => format!("Hold for {name}"),
                    LayerKind::Toggle => format!("Tap to switch {name} on or off"),
                    LayerKind::To => format!("Switch to {name}"),
                    LayerKind::OneShot => format!("Next key uses {name}"),
                    LayerKind::TapToggle => format!("Hold for {name}, tap to switch"),
                    LayerKind::Default => format!("Make {name} the default"),
                }
            }
            KeyAction::Rgb(a) => a.labels().1.into(),
            KeyAction::Macro(n) => format!("Run macro {}", n + 1),
            KeyAction::Vendor(c) => {
                vendor_name(c).map_or_else(|| format!("Wobkey function {}", hex(c)), |n| n.1.into())
            }
            KeyAction::Special(c) => special_name(c).map_or_else(|| hex(c), |n| n.1.into()),
            KeyAction::Dangerous(d) => match d {
                DangerKind::Bootloader => "Restart into firmware-update mode".into(),
                DangerKind::Reboot => "Restart the keyboard".into(),
                DangerKind::EepromClear => "Erase the keyboard's settings".into(),
            },
            KeyAction::Unknown(c) => format!("Unknown keycode {}", hex(c)),
        }
    }

    /// True for bootloader / EEPROM-clear / reboot codes.
    pub fn is_dangerous(self) -> bool {
        matches!(self.decode(), KeyAction::Dangerous(_))
    }
}

impl KeyAction {
    /// The keycode for this action. Exact inverse of `Keycode::decode`.
    pub fn encode(&self) -> Keycode {
        let c = match *self {
            KeyAction::NoOp => 0x0000,
            KeyAction::Transparent => 0x0001,
            KeyAction::Firmware => 0xFFFF,
            KeyAction::Basic(k) => k as u16,
            KeyAction::Media(c)
            | KeyAction::Vendor(c)
            | KeyAction::Special(c)
            | KeyAction::Unknown(c) => c,
            KeyAction::Modded { mods, key } => ((mods as u16 & 0x1F) << 8) | key as u16,
            KeyAction::ModTap { mods, key } => {
                QK_MOD_TAP | ((mods as u16 & 0x1F) << 8) | key as u16
            }
            KeyAction::LayerTap { layer, key } => {
                QK_LAYER_TAP | ((layer as u16 & 0x0F) << 8) | key as u16
            }
            KeyAction::LayerMod { layer, mods } => {
                QK_LAYER_MOD | ((layer as u16 & 0x0F) << 5) | (mods as u16 & 0x1F)
            }
            KeyAction::OneShotMod(m) => QK_ONE_SHOT_MOD | (m as u16 & 0x1F),
            KeyAction::Layer { kind, layer } => kind.base() | (layer as u16 & 0x1F),
            KeyAction::Rgb(a) => a.code().0,
            KeyAction::Macro(n) => Keycode::MACRO_0 + (n as u16 & 0x0F),
            KeyAction::Dangerous(d) => d.code(),
        };
        Keycode(c)
    }
}

fn hex(c: u16) -> String {
    format!("{c:04X}")
}

/// Layer names as the UI shows them (tabs: Base, Fn layer, Layer 3, Layer 4).
pub fn layer_name(layer: u8) -> String {
    match layer {
        0 => "Base".into(),
        1 => "Fn".into(),
        n => format!("Layer {}", n + 1),
    }
}

fn layer_short(layer: u8) -> String {
    match layer {
        0 => "Base".into(),
        1 => "Fn".into(),
        n => format!("L{}", n + 1),
    }
}

fn layer_long(layer: u8) -> String {
    match layer {
        0 => "the base layer".into(),
        1 => "the Fn layer".into(),
        n => format!("layer {}", n + 1),
    }
}

/// QMK 5-bit mods: bit0 Ctrl, bit1 Shift, bit2 Alt, bit3 Win, bit4 = right hand.
fn mod_names(mods: u8) -> Vec<&'static str> {
    let mut v = Vec::new();
    for (bit, name) in [
        (0x01, "Ctrl"),
        (0x02, "Shift"),
        (0x04, "Alt"),
        (0x08, "Win"),
    ] {
        if mods & bit != 0 {
            v.push(name);
        }
    }
    v
}

fn mods_short(mods: u8) -> String {
    let n = mod_names(mods);
    if n.is_empty() {
        return "Mod".into();
    }
    n.join("+")
}

fn mods_long(mods: u8) -> String {
    let n = mod_names(mods);
    if n.is_empty() {
        return "no modifier".into();
    }
    let side = if mods & 0x10 != 0 { "Right " } else { "" };
    format!("{side}{}", n.join(" + "))
}

fn modded_short(mods: u8, key: u8) -> String {
    if mods & 0x0F == 0x02 {
        if let Some(s) = shifted(key) {
            return s.into();
        }
    }
    format!("{}+{}", mods_short(mods), basic_short(key))
}

fn modded_long(mods: u8, key: u8) -> String {
    let combo = format!("{} + {}", mods_long(mods), basic_short(key));
    if mods & 0x0F == 0x02 {
        if let Some(s) = shifted(key) {
            return format!("Types {s} ({combo})");
        }
    }
    combo
}

/// US-layout shifted symbol for a basic key.
fn shifted(key: u8) -> Option<&'static str> {
    Some(match key {
        0x1E => "!",
        0x1F => "@",
        0x20 => "#",
        0x21 => "$",
        0x22 => "%",
        0x23 => "^",
        0x24 => "&",
        0x25 => "*",
        0x26 => "(",
        0x27 => ")",
        0x2D => "_",
        0x2E => "+",
        0x2F => "{",
        0x30 => "}",
        0x31 => "|",
        0x33 => ":",
        0x34 => "\"",
        0x35 => "~",
        0x36 => "<",
        0x37 => ">",
        0x38 => "?",
        _ => return None,
    })
}

fn basic_short(k: u8) -> String {
    match basic_name(k) {
        Some((s, _)) => s.into(),
        None => match k {
            0x04..=0x1D => ((b'A' + (k - 0x04)) as char).to_string(),
            0x1E..=0x26 => ((b'1' + (k - 0x1E)) as char).to_string(),
            0x27 => "0".into(),
            0x3A..=0x45 => format!("F{}", k - 0x3A + 1),
            0x68..=0x73 => format!("F{}", k - 0x68 + 13),
            0x59..=0x61 => format!("Num {}", k - 0x59 + 1),
            _ => media_name(k as u16).map_or_else(|| hex(k as u16), |n| n.0.into()),
        },
    }
}

fn basic_long(k: u8) -> String {
    match basic_name(k) {
        Some((_, l)) => l.into(),
        None => match k {
            0x04..=0x1D => format!("Letter {}", (b'A' + (k - 0x04)) as char),
            0x1E..=0x27 => format!("Number {}", basic_short(k)),
            0x3A..=0x45 | 0x68..=0x73 => basic_short(k),
            0x59..=0x61 => format!("Numpad {}", k - 0x59 + 1),
            _ => media_name(k as u16)
                .map_or_else(|| format!("Key {}", hex(k as u16)), |n| n.1.into()),
        },
    }
}

/// Named basic keys that aren't letters, digits or F-keys: (short, long).
fn basic_name(k: u8) -> Option<(&'static str, &'static str)> {
    Some(match k {
        0x28 => ("Enter", "Enter"),
        0x29 => ("Esc", "Escape"),
        0x2A => ("Bksp", "Backspace"),
        0x2B => ("Tab", "Tab"),
        0x2C => ("Space", "Space"),
        0x2D => ("-", "Minus"),
        0x2E => ("=", "Equals"),
        0x2F => ("[", "Left bracket"),
        0x30 => ("]", "Right bracket"),
        0x31 => ("\\", "Backslash"),
        0x32 => ("#", "Non-US hash"),
        0x33 => (";", "Semicolon"),
        0x34 => ("'", "Quote"),
        0x35 => ("`", "Backtick"),
        0x36 => (",", "Comma"),
        0x37 => (".", "Period"),
        0x38 => ("/", "Slash"),
        0x39 => ("Caps", "Caps Lock"),
        0x46 => ("PrtSc", "Print Screen"),
        0x47 => ("ScrLk", "Scroll Lock"),
        0x48 => ("Pause", "Pause"),
        0x49 => ("Insert", "Insert"),
        0x4A => ("Home", "Home"),
        0x4B => ("PgUp", "Page Up"),
        0x4C => ("Delete", "Delete"),
        0x4D => ("End", "End"),
        0x4E => ("PgDn", "Page Down"),
        0x4F => ("→", "Right arrow"),
        0x50 => ("←", "Left arrow"),
        0x51 => ("↓", "Down arrow"),
        0x52 => ("↑", "Up arrow"),
        0x53 => ("NumLk", "Num Lock"),
        0x54 => ("Num /", "Numpad divide"),
        0x55 => ("Num *", "Numpad multiply"),
        0x56 => ("Num −", "Numpad minus"),
        0x57 => ("Num +", "Numpad plus"),
        0x58 => ("Num ⏎", "Numpad Enter"),
        0x62 => ("Num 0", "Numpad 0"),
        0x63 => ("Num .", "Numpad period"),
        0x64 => ("\\", "Non-US backslash"),
        0x65 => ("Menu", "Context menu"),
        0x66 => ("Power", "Power (keyboard)"),
        0x67 => ("Num =", "Numpad equals"),
        0x74 => ("Exec", "Execute"),
        0x75 => ("Help", "Help"),
        0x76 => ("Menu", "Menu"),
        0x77 => ("Select", "Select"),
        0x78 => ("Stop", "Stop"),
        0x79 => ("Again", "Again"),
        0x7A => ("Undo", "Undo"),
        0x7B => ("Cut", "Cut"),
        0x7C => ("Copy", "Copy"),
        0x7D => ("Paste", "Paste"),
        0x7E => ("Find", "Find"),
        0x82 => ("Caps", "Locking Caps Lock"),
        0x83 => ("NumLk", "Locking Num Lock"),
        0x84 => ("ScrLk", "Locking Scroll Lock"),
        0x85 => ("Num ,", "Numpad comma"),
        0x86 => ("Num =", "Numpad equals (AS/400)"),
        0x87 => ("Ro", "International 1 (Ro)"),
        0x88 => ("Kana", "International 2 (Kana)"),
        0x89 => ("¥", "International 3 (Yen)"),
        0x8A => ("Henk", "International 4 (Henkan)"),
        0x8B => ("MHen", "International 5 (Muhenkan)"),
        0x8C => ("Int6", "International 6"),
        0x8D => ("Int7", "International 7"),
        0x8E => ("Int8", "International 8"),
        0x8F => ("Int9", "International 9"),
        0x90 => ("Han/Yeong", "Language 1 (Hangul/English)"),
        0x91 => ("Hanja", "Language 2 (Hanja)"),
        0x92 => ("Lang3", "Language 3"),
        0x93 => ("Lang4", "Language 4"),
        0x94 => ("Lang5", "Language 5"),
        0x95 => ("Lang6", "Language 6"),
        0x96 => ("Lang7", "Language 7"),
        0x97 => ("Lang8", "Language 8"),
        0x98 => ("Lang9", "Language 9"),
        0x99 => ("Erase", "Alternate erase"),
        0x9A => ("SysRq", "SysReq"),
        0x9B => ("Cancel", "Cancel"),
        0x9C => ("Clear", "Clear"),
        0x9D => ("Prior", "Prior"),
        0xA0 => ("Out", "Out"),
        0xA1 => ("Oper", "Oper"),
        0xA2 => ("Clr Ag", "Clear/Again"),
        0xA3 => ("CrSel", "CrSel"),
        0xA4 => ("ExSel", "ExSel"),
        0xCD => ("Ms ↑", "Mouse up"),
        0xCE => ("Ms ↓", "Mouse down"),
        0xCF => ("Ms ←", "Mouse left"),
        0xD0 => ("Ms →", "Mouse right"),
        0xD1 => ("Click", "Left click"),
        0xD2 => ("R-Click", "Right click"),
        0xD3 => ("M-Click", "Middle click"),
        0xD4 => ("Btn 4", "Mouse button 4"),
        0xD5 => ("Btn 5", "Mouse button 5"),
        0xD6 => ("Btn 6", "Mouse button 6"),
        0xD7 => ("Btn 7", "Mouse button 7"),
        0xD8 => ("Btn 8", "Mouse button 8"),
        0xD9 => ("Wh ↑", "Scroll up"),
        0xDA => ("Wh ↓", "Scroll down"),
        0xDB => ("Wh ←", "Scroll left"),
        0xDC => ("Wh →", "Scroll right"),
        0xDD => ("Acc 0", "Mouse speed 0"),
        0xDE => ("Acc 1", "Mouse speed 1"),
        0xDF => ("Acc 2", "Mouse speed 2"),
        0xE0 => ("Ctrl", "Left Ctrl"),
        0xE1 => ("Shift", "Left Shift"),
        0xE2 => ("Alt", "Left Alt"),
        0xE3 => ("Win", "Windows key"),
        0xE4 => ("Ctrl", "Right Ctrl"),
        0xE5 => ("Shift", "Right Shift"),
        0xE6 => ("Alt", "Right Alt"),
        0xE7 => ("Win", "Right Windows key"),
        _ => return None,
    })
}

/// Media and system keys (v11 0xA5..=0xC2): (short, long).
fn media_name(c: u16) -> Option<(&'static str, &'static str)> {
    Some(match c {
        0xA5 => ("Power", "System power"),
        0xA6 => ("Sleep", "System sleep"),
        0xA7 => ("Wake", "System wake"),
        0xA8 => ("Mute", "Mute"),
        0xA9 => ("Vol +", "Louder"),
        0xAA => ("Vol −", "Quieter"),
        0xAB => ("Next", "Next track"),
        0xAC => ("Prev", "Previous track"),
        0xAD => ("Stop", "Stop playback"),
        0xAE => ("Play", "Play / pause"),
        0xAF => ("Media", "Media player"),
        0xB0 => ("Eject", "Eject"),
        0xB1 => ("Mail", "Mail app"),
        0xB2 => ("Calc", "Calculator"),
        0xB3 => ("My PC", "This PC"),
        0xB4 => ("Search", "Web search"),
        0xB5 => ("Home", "Browser home"),
        0xB6 => ("Back", "Browser back"),
        0xB7 => ("Fwd", "Browser forward"),
        0xB8 => ("Stop", "Browser stop"),
        0xB9 => ("Reload", "Browser refresh"),
        0xBA => ("Favs", "Browser favorites"),
        0xBB => ("FFwd", "Fast forward"),
        0xBC => ("Rwd", "Rewind"),
        0xBD => ("Scr +", "Screen brighter"),
        0xBE => ("Scr −", "Screen dimmer"),
        0xC1 => ("MCtl", "Mission Control (Mac)"),
        0xC2 => ("LPad", "Launchpad (Mac)"),
        _ => return None,
    })
}

/// Evision vendor codes on the Rainy75 Fn layer: (short, long).
///
/// Mapped by where each code sits on Corbin's board (fixtures/keymap.bin,
/// layer 1) against the Wobkey manual's Fn list. 0x7F01, 0x7F05, 0x7F06,
/// 0x7F07 and 0x7F09 match a documented Fn combo; 0x7F08 (Fn + Right Shift)
/// and 0x7F0A (Fn + L) aren't in the manual, so they keep neutral labels.
/// 0x7F02..=0x7F04 aren't on the board at all (BT 1-3 and 2.4 GHz live
/// on the 0xFFFF F-row slots).
fn vendor_name(c: u16) -> Option<(&'static str, &'static str)> {
    Some(match c {
        0x7F01 => ("Mode", "Cycle wired / 2.4 GHz / Bluetooth"),
        0x7F05 => ("Win lock", "Lock the Windows key"),
        0x7F06 => ("Mac/Win", "Switch Mac / Windows layout (hold 3 s)"),
        0x7F07 => ("Low lag", "Ultra-low latency on/off"),
        0x7F08 => ("Fn·RShift", "Wobkey function (not in the manual)"),
        0x7F09 => ("Battery", "Show battery level (hold)"),
        0x7F0A => ("Fn·L", "Wobkey function (not in the manual)"),
        _ => return None,
    })
}

/// Named v11 feature codes outside the ranges above: (short, long).
fn special_name(c: u16) -> Option<(&'static str, &'static str)> {
    Some(match c {
        0x7C16 => ("Esc ~", "Esc, or ~ with Shift or Win"),
        0x7C02 => ("Debug", "Debug mode"),
        0x7013 => ("NKRO", "Toggle N-key rollover"),
        0x7C1A => ("LSft (", "Left Shift, tap for ("),
        0x7C1B => ("RSft )", "Right Shift, tap for )"),
        0x7C1E => ("Sft ⏎", "Right Shift, tap for Enter"),
        0x7C18 => ("LCtl (", "Left Ctrl, tap for ("),
        0x7C19 => ("RCtl )", "Right Ctrl, tap for )"),
        0x7C1C => ("LAlt (", "Left Alt, tap for ("),
        0x7C1D => ("RAlt )", "Right Alt, tap for )"),
        0x7C10..=0x7C15 => ("AutoSft", "Auto Shift setting"),
        0x7C17 => ("VLK", "Velocikey toggle"),
        0x7C20 => ("Out auto", "Output: automatic"),
        0x7C21 => ("Out USB", "Output: USB"),
        0x7C40..=0x7C4C => ("Haptic", "Haptic feedback setting"),
        0x7C50..=0x7C52 => ("Combo", "Combo setting"),
        0x7C53 | 0x7C54 => ("Rec", "Record dynamic macro"),
        0x7C55 => ("Rec stop", "Stop recording"),
        0x7C56 | 0x7C57 => ("Play", "Play dynamic macro"),
        0x7700 => ("Fn 1+3", "Hold for layer 2, or 4 with Fn 2"),
        0x7701 => ("Fn 2+3", "Hold for layer 3, or 4 with Fn 1"),
        0x7800 => ("BL on", "Backlight on"),
        0x7801 => ("BL off", "Backlight off"),
        0x7802 => ("BL", "Backlight on/off"),
        0x7803 => ("BL −", "Backlight dimmer"),
        0x7804 => ("BL +", "Backlight brighter"),
        0x7805 => ("BL step", "Backlight step"),
        0x7806 => ("Breathe", "Backlight breathing"),
        0x782B => ("Solid", "Lighting: solid"),
        0x782C => ("Breathe", "Lighting: breathing"),
        0x782D => ("Rainbow", "Lighting: rainbow"),
        0x782E => ("Swirl", "Lighting: swirl"),
        0x782F => ("Snake", "Lighting: snake"),
        0x7830 => ("Knight", "Lighting: knight rider"),
        0x7831 => ("Xmas", "Lighting: Christmas"),
        0x7832 => ("Gradient", "Lighting: gradient"),
        0x7833 => ("RGB test", "Lighting: test pattern"),
        0x7005..=0x700B | 0x7014..=0x701F => ("Magic", "Modifier swap setting"),
        0x7100..=0x7102 | 0x7110..=0x71CA => ("MIDI", "MIDI"),
        0x7480..=0x7482 | 0x748A..=0x7493 => ("Audio", "Audio setting"),
        _ => return None,
    })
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

/// Every key the picker offers, grouped by category in `PickerCategory::ALL`
/// order. Never includes dangerous codes, vendor codes or `0xFFFF`.
///
/// Labels follow the KeyPicker canvas copy. Macro descriptions are generic
/// ("Run macro 1"); the UI swaps in the macro's name when it has one.
pub fn picker_catalog() -> Vec<PickerEntry> {
    use PickerCategory as P;
    let mut out = Vec::new();
    let mut add = |cat: PickerCategory, code: u16, label: &str, desc: &str| {
        out.push(PickerEntry {
            code: Keycode(code),
            label: label.into(),
            desc: desc.into(),
            category: cat,
        });
    };

    // Basic
    for (c, l, d) in [
        (0x29, "Esc", "Escape"),
        (0x2B, "Tab", "Tab"),
        (0x28, "Enter", "Enter"),
        (0x2C, "Space", "Space"),
        (0x2A, "Bksp", "Backspace"),
        (0x4C, "Delete", "Delete"),
        (0x39, "Caps", "Caps Lock"),
    ] {
        add(P::Basic, c, l, d);
    }
    for i in 0..26u8 {
        let ch = (b'A' + i) as char;
        add(
            P::Basic,
            0x04 + i as u16,
            &ch.to_string(),
            &format!("Letter {ch}"),
        );
    }
    for i in 0..10u16 {
        let digit = (i + 1) % 10;
        add(
            P::Basic,
            0x1E + i,
            &digit.to_string(),
            &format!("Number {digit}"),
        );
    }
    for (c, l, d) in [
        (0x35, "`", "Backtick"),
        (0x2D, "-", "Minus"),
        (0x2E, "=", "Equals"),
        (0x2F, "[", "Left bracket"),
        (0x30, "]", "Right bracket"),
        (0x31, "\\", "Backslash"),
        (0x33, ";", "Semicolon"),
        (0x34, "'", "Quote"),
        (0x36, ",", "Comma"),
        (0x37, ".", "Period"),
        (0x38, "/", "Slash"),
    ] {
        add(P::Basic, c, l, d);
    }

    // Modifiers
    for (c, l, d) in [
        (0xE0, "Ctrl", "Left"),
        (0xE1, "Shift", "Left"),
        (0xE2, "Alt", "Left"),
        (0xE3, "Win", "Left"),
        (0xE4, "Ctrl", "Right"),
        (0xE5, "Shift", "Right"),
        (0xE6, "Alt", "Right"),
        (0xE7, "Win", "Right"),
    ] {
        add(P::Modifiers, c, l, d);
    }

    // Navigation
    for (c, l, d) in [
        (0x52, "↑", "Up"),
        (0x51, "↓", "Down"),
        (0x50, "←", "Left"),
        (0x4F, "→", "Right"),
        (0x4A, "Home", "Line start"),
        (0x4D, "End", "Line end"),
        (0x4B, "PgUp", "Page up"),
        (0x4E, "PgDn", "Page down"),
        (0x49, "Insert", "Insert"),
        (0x46, "PrtSc", "Screenshot"),
        (0x47, "ScrLk", "Scroll Lock"),
        (0x48, "Pause", "Pause"),
        (0x65, "Menu", "Context menu"),
    ] {
        add(P::Navigation, c, l, d);
    }

    // Media
    for (c, l, d) in [
        (0xAE, "Play", "Play / pause"),
        (0xAB, "Next", "Next track"),
        (0xAC, "Prev", "Previous"),
        (0xA8, "Mute", "Mute"),
        (0xA9, "Vol +", "Louder"),
        (0xAA, "Vol −", "Quieter"),
        (0xB2, "Calc", "Calculator"),
        (0xB1, "Mail", "Mail app"),
        (0xAD, "Stop", "Stop playback"),
        (0xB3, "My PC", "This PC"),
        (0xB4, "Search", "Web search"),
        (0xB5, "Browser", "Browser home"),
    ] {
        add(P::Media, c, l, d);
    }

    // Function
    for i in 0..12u16 {
        let n = format!("F{}", i + 1);
        add(P::Function, 0x3A + i, &n, &n);
    }
    for i in 0..12u16 {
        let n = format!("F{}", i + 13);
        add(P::Function, 0x68 + i, &n, &n);
    }

    // Macros
    for n in 0..crate::MACRO_COUNT as u8 {
        add(
            P::Macros,
            Keycode::macro_key(n).0,
            &format!("Macro {}", n + 1),
            &format!("Run macro {}", n + 1),
        );
    }

    // Layers
    add(P::Layers, Keycode::mo(1).0, "Fn", "Hold for Fn layer");
    add(P::Layers, Keycode::mo(2).0, "Layer 3", "Hold");
    add(P::Layers, Keycode::mo(3).0, "Layer 4", "Hold");
    add(P::Layers, Keycode::tg(2).0, "Toggle 3", "Tap to switch");
    add(P::Layers, Keycode::tg(3).0, "Toggle 4", "Tap to switch");
    add(P::Layers, 0x0001, "Same", "Use layer below");
    add(P::Layers, 0x0000, "None", "Do nothing");

    // Lighting
    for a in RgbAction::ALL {
        let (l, d) = a.labels();
        add(P::Lighting, a.code().0, l, d);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_encode_round_trips_every_code() {
        for c in 0..=u16::MAX {
            let k = Keycode(c);
            assert_eq!(k.decode().encode(), k, "code {c:04X}");
        }
    }

    #[test]
    fn known_codes() {
        assert_eq!(Keycode(0x0029).decode(), KeyAction::Basic(0x29));
        assert_eq!(Keycode(0x7702).decode(), KeyAction::Macro(0));
        assert_eq!(Keycode(0x7711).decode(), KeyAction::Macro(15));
        assert_eq!(Keycode(0x7712).decode(), KeyAction::Unknown(0x7712));
        assert_eq!(
            Keycode(0x5221).decode(),
            KeyAction::Layer {
                kind: LayerKind::Momentary,
                layer: 1
            }
        );
        assert_eq!(
            Keycode(0x5262).decode(),
            KeyAction::Layer {
                kind: LayerKind::Toggle,
                layer: 2
            }
        );
        assert_eq!(Keycode(0x7820).decode(), KeyAction::Rgb(RgbAction::Toggle));
        assert_eq!(
            Keycode(0x782A).decode(),
            KeyAction::Rgb(RgbAction::SpeedDown)
        );
        assert_eq!(Keycode(0x00A9).decode(), KeyAction::Media(0xA9));
        assert_eq!(Keycode(0x7F01).decode(), KeyAction::Vendor(0x7F01));
        assert_eq!(Keycode(0xFFFF).decode(), KeyAction::Firmware);
        assert_eq!(
            Keycode(0x021E).decode(),
            KeyAction::Modded {
                mods: 0x02,
                key: 0x1E
            }
        );
        assert_eq!(
            Keycode(0x2129).decode(),
            KeyAction::ModTap {
                mods: 0x01,
                key: 0x29
            }
        );
        assert_eq!(
            Keycode(0x412C).decode(),
            KeyAction::LayerTap {
                layer: 1,
                key: 0x2C
            }
        );
    }

    #[test]
    fn dangerous_codes() {
        assert!(Keycode(0x7C00).is_dangerous());
        assert!(Keycode(0x7C01).is_dangerous());
        assert!(Keycode(0x7C03).is_dangerous());
        assert!(!Keycode(0x7C02).is_dangerous());
        assert!(!Keycode(0x0029).is_dangerous());
    }

    #[test]
    fn labels() {
        assert_eq!(Keycode(0x0029).short_label(), "Esc");
        assert_eq!(Keycode(0x0039).long_label(), "Caps Lock");
        assert_eq!(Keycode(0x0004).short_label(), "A");
        assert_eq!(Keycode(0x0027).short_label(), "0");
        assert_eq!(Keycode(0x0045).short_label(), "F12");
        assert_eq!(Keycode(0x0073).short_label(), "F24");
        assert_eq!(Keycode::mo(1).short_label(), "Fn");
        assert_eq!(Keycode::mo(1).long_label(), "Hold for the Fn layer");
        assert_eq!(Keycode::macro_key(2).short_label(), "M3");
        assert_eq!(Keycode::macro_key(2).long_label(), "Run macro 3");
        assert_eq!(Keycode(0x7823).short_label(), "Hue");
        assert_eq!(Keycode(0x7F01).short_label(), "Mode");
        assert_eq!(Keycode(0x021E).short_label(), "!");
        assert_eq!(Keycode(0x0106).short_label(), "Ctrl+C");
        assert_eq!(Keycode(0x00A9).short_label(), "Vol +");
        assert_eq!(Keycode::NO.short_label(), "");
        assert_eq!(Keycode::FIRMWARE.short_label(), "");
        assert_eq!(Keycode(0x7C16).short_label(), "Esc ~");
    }

    #[test]
    fn every_basic_code_has_a_label() {
        for c in 0x04u16..=0xFF {
            assert!(!Keycode(c).short_label().is_empty(), "{c:04X}");
            assert!(!Keycode(c).long_label().is_empty(), "{c:04X}");
        }
    }

    #[test]
    fn layout_factory_codes_have_real_labels() {
        for k in crate::layout::KEYS.iter() {
            let label = k.default_code.short_label();
            assert!(!label.is_empty(), "{}", k.id);
            assert_ne!(label, hex(k.default_code.0), "{}", k.id);
        }
    }

    #[test]
    fn catalog_is_safe_and_complete() {
        let cat = picker_catalog();
        for e in &cat {
            assert!(!e.code.is_dangerous(), "{:?}", e);
            assert!(!matches!(
                e.code.decode(),
                KeyAction::Vendor(_) | KeyAction::Firmware | KeyAction::Unknown(_)
            ));
            assert!(!e.label.is_empty());
        }
        for c in PickerCategory::ALL {
            assert!(cat.iter().any(|e| e.category == c), "{c:?} empty");
        }
        // Grouped in ALL order.
        let order: Vec<usize> = cat
            .iter()
            .map(|e| {
                PickerCategory::ALL
                    .iter()
                    .position(|c| *c == e.category)
                    .unwrap()
            })
            .collect();
        assert!(order.windows(2).all(|w| w[0] <= w[1]));
        // No duplicate codes.
        let mut codes: Vec<u16> = cat.iter().map(|e| e.code.0).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), cat.len());
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(Keycode(0x7702).to_hex(), "0x7702");
        assert_eq!(Keycode::from_hex("0x7702"), Some(Keycode(0x7702)));
        assert_eq!(Keycode::from_hex("29"), Some(Keycode(0x29)));
        assert_eq!(Keycode::from_hex("0xffff"), Some(Keycode(0xFFFF)));
        assert_eq!(Keycode::from_hex("0x10000"), None);
        assert_eq!(Keycode::from_hex("zz"), None);
        assert_eq!(Keycode::from_hex(""), None);
    }
}
