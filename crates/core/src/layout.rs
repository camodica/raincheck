//! Physical layout of the Rainy75 Pro (US ANSI, 81 keys, no knob).
//!
//! Owned by the scaffold. Ported from the design canvas `Keyboard.dc.html`.
//!
//! Matrix positions come from the read-only probe of Corbin's board
//! (`fixtures/keymap.bin`, 2026-12-01, confirmed again 2026-12-03). The
//! matrix has gaps: (3,12) holds ISO `#`, (4,1) ISO `\` and (4,12) `Ro`,
//! none of which have a key on the ANSI board. On connect the app still
//! calibrates them by matching layer-0 keycodes against `default_code`
//! (spec, review change 12) and reports any key that moved. See `calibrate`.
//!
//! Fn labels follow the Wobkey manual (wiki.wobkey.com, Rainy-75 User
//! Manual and Quick Start) checked against the board's real Fn layer.

use crate::keycode::Keycode;

/// One item in a visual row: a key, a spacer, or the printed cloud logo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Key(&'static KeyDef),
    /// Empty space, width in u.
    Gap(f32),
    /// The cloud-and-rain logo printed on the case, width in u.
    Logo(f32),
}

/// Static description of one physical key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyDef {
    /// Stable id used everywhere ("Caps", "D1", "LBr").
    pub id: &'static str,
    /// Width in key units.
    pub w: f32,
    /// Printed legend: one line, or two lines `[shifted, base]`.
    pub legend: &'static [&'static str],
    /// Human name for the side panel and screen readers.
    pub name: &'static str,
    /// Factory base-layer keycode.
    pub default_code: Keycode,
    /// Matrix position `(row, col)`.
    pub matrix: (u8, u8),
    /// Black cap (Esc, Enter, Space).
    pub black: bool,
    /// Legend is centred instead of left-aligned.
    pub centered: bool,
    /// Factory Fn-layer label from the Wobkey manual, if any.
    pub fn_label: Option<&'static str>,
}

impl KeyDef {
    /// Matrix slot index within a layer (`row * 16 + col`).
    pub fn slot(&self) -> usize {
        self.matrix.0 as usize * crate::MATRIX_COLS + self.matrix.1 as usize
    }
}

macro_rules! key {
    ($id:literal, $w:expr, [$($leg:literal),*], $name:literal, $code:expr, ($r:expr, $c:expr) $(, $flag:ident)* $(; fn $fnl:literal)?) => {
        KeyDef {
            id: $id,
            w: $w,
            legend: &[$($leg),*],
            name: $name,
            default_code: Keycode($code),
            matrix: ($r, $c),
            black: key!(@has black $($flag)*),
            centered: key!(@has centered $($flag)*),
            fn_label: key!(@fn $($fnl)?),
        }
    };
    (@has $want:ident) => { false };
    (@has black black $($rest:ident)*) => { true };
    (@has centered centered $($rest:ident)*) => { true };
    (@has $want:ident $other:ident $($rest:ident)*) => { key!(@has $want $($rest)*) };
    (@fn) => { None };
    (@fn $l:literal) => { Some($l) };
}

pub static KEYS: [KeyDef; 81] = [
    // Row 0
    key!("Esc", 1.0, ["Esc"], "Esc", 0x0029, (0, 0), black),
    key!("F1", 1.0, ["F1"], "F1", 0x003A, (0, 1); fn "BT 1"),
    key!("F2", 1.0, ["F2"], "F2", 0x003B, (0, 2); fn "BT 2"),
    key!("F3", 1.0, ["F3"], "F3", 0x003C, (0, 3); fn "BT 3"),
    key!("F4", 1.0, ["F4"], "F4", 0x003D, (0, 4)),
    key!("F5", 1.0, ["F5"], "F5", 0x003E, (0, 5)),
    key!("F6", 1.0, ["F6"], "F6", 0x003F, (0, 6)),
    key!("F7", 1.0, ["F7"], "F7", 0x0040, (0, 7)),
    key!("F8", 1.0, ["F8"], "F8", 0x0041, (0, 8)),
    key!("F9", 1.0, ["F9"], "F9", 0x0042, (0, 9)),
    key!("F10", 1.0, ["F10"], "F10", 0x0043, (0, 10)),
    key!("F11", 1.0, ["F11"], "F11", 0x0044, (0, 11)),
    key!("F12", 1.0, ["F12"], "F12", 0x0045, (0, 12)),
    key!("Del", 1.0, ["Delete"], "Delete", 0x004C, (0, 13), centered),
    key!("Home", 1.0, ["Home"], "Home", 0x004A, (0, 14), centered),
    // Row 1
    key!("Grave", 1.0, ["~", "`"], "Backtick", 0x0035, (1, 0)),
    key!("D1", 1.0, ["!", "1"], "1", 0x001E, (1, 1)),
    key!("D2", 1.0, ["@", "2"], "2", 0x001F, (1, 2)),
    key!("D3", 1.0, ["#", "3"], "3", 0x0020, (1, 3)),
    key!("D4", 1.0, ["$", "4"], "4", 0x0021, (1, 4)),
    key!("D5", 1.0, ["%", "5"], "5", 0x0022, (1, 5)),
    key!("D6", 1.0, ["^", "6"], "6", 0x0023, (1, 6)),
    key!("D7", 1.0, ["&", "7"], "7", 0x0024, (1, 7)),
    key!("D8", 1.0, ["*", "8"], "8", 0x0025, (1, 8)),
    key!("D9", 1.0, ["(", "9"], "9", 0x0026, (1, 9)),
    key!("D0", 1.0, [")", "0"], "0", 0x0027, (1, 10)),
    key!("Minus", 1.0, ["_", "-"], "Minus", 0x002D, (1, 11)),
    key!("Equal", 1.0, ["+", "="], "Equals", 0x002E, (1, 12)),
    key!("Bksp", 2.0, ["Backspace"], "Backspace", 0x002A, (1, 13), centered; fn "Light"),
    key!("End", 1.0, ["End"], "End", 0x004D, (1, 14), centered),
    // Row 2
    key!("Tab", 1.5, ["Tab"], "Tab", 0x002B, (2, 0); fn "Mode"),
    key!("Q", 1.0, ["Q"], "Q", 0x0014, (2, 1)),
    key!("W", 1.0, ["W"], "W", 0x001A, (2, 2)),
    key!("E", 1.0, ["E"], "E", 0x0008, (2, 3)),
    key!("R", 1.0, ["R"], "R", 0x0015, (2, 4)),
    key!("T", 1.0, ["T"], "T", 0x0017, (2, 5)),
    key!("Y", 1.0, ["Y"], "Y", 0x001C, (2, 6)),
    key!("U", 1.0, ["U"], "U", 0x0018, (2, 7)),
    key!("I", 1.0, ["I"], "I", 0x000C, (2, 8)),
    key!("O", 1.0, ["O"], "O", 0x0012, (2, 9)),
    key!("P", 1.0, ["P"], "P", 0x0013, (2, 10)),
    key!("LBr", 1.0, ["{", "["], "Left bracket", 0x002F, (2, 11); fn "Sat −"),
    key!("RBr", 1.0, ["}", "]"], "Right bracket", 0x0030, (2, 12); fn "Sat +"),
    key!("Bslash", 1.5, ["|", "\\"], "Backslash", 0x0031, (2, 13); fn "Effect"),
    key!("PgUp", 1.0, ["PgUp"], "Page Up", 0x004B, (3, 14), centered),
    // Row 3
    key!("Caps", 1.75, ["Caps Lock"], "Caps Lock", 0x0039, (3, 0)),
    key!("A", 1.0, ["A"], "A", 0x0004, (3, 1)),
    key!("S", 1.0, ["S"], "S", 0x0016, (3, 2)),
    key!("D", 1.0, ["D"], "D", 0x0007, (3, 3)),
    key!("F", 1.0, ["F"], "F", 0x0009, (3, 4)),
    key!("G", 1.0, ["G"], "G", 0x000A, (3, 5)),
    key!("H", 1.0, ["H"], "H", 0x000B, (3, 6); fn "Low lag"),
    key!("J", 1.0, ["J"], "J", 0x000D, (3, 7)),
    key!("K", 1.0, ["K"], "K", 0x000E, (3, 8)),
    key!("L", 1.0, ["L"], "L", 0x000F, (3, 9)),
    key!("Semi", 1.0, [":", ";"], "Semicolon", 0x0033, (3, 10)),
    key!("Quote", 1.0, ["\"", "'"], "Quote", 0x0034, (3, 11)),
    key!("Enter", 2.25, ["Enter"], "Enter", 0x0028, (3, 13), black, centered; fn "Color"),
    key!(
        "PgDn",
        1.0,
        ["PgDn"],
        "Page Down",
        0x004E,
        (3, 15),
        centered
    ),
    // Row 4
    key!("LShift", 2.25, ["Shift"], "Left Shift", 0x00E1, (4, 0)),
    key!("Z", 1.0, ["Z"], "Z", 0x001D, (4, 2)),
    key!("X", 1.0, ["X"], "X", 0x001B, (4, 3)),
    key!("C", 1.0, ["C"], "C", 0x0006, (4, 4)),
    key!("V", 1.0, ["V"], "V", 0x0019, (4, 5)),
    key!("B", 1.0, ["B"], "B", 0x0005, (4, 6)),
    key!("N", 1.0, ["N"], "N", 0x0011, (4, 7)),
    key!("M", 1.0, ["M"], "M", 0x0010, (4, 8); fn "Mac/Win"),
    key!("Comma", 1.0, ["<", ","], "Comma", 0x0036, (4, 9)),
    key!("Dot", 1.0, [">", "."], "Period", 0x0037, (4, 10)),
    key!("Slash", 1.0, ["?", "/"], "Slash", 0x0038, (4, 11)),
    key!("RShift", 1.75, ["Shift"], "Right Shift", 0x00E5, (4, 13)),
    key!("Up", 1.0, [""], "Up arrow", 0x0052, (4, 14), centered; fn "Bright +"),
    // Row 5
    key!("LCtrl", 1.25, ["Ctrl"], "Left Ctrl", 0x00E0, (5, 0)),
    key!("Win", 1.25, ["Win"], "Windows", 0x00E3, (5, 1); fn "Win lock"),
    key!("LAlt", 1.25, ["Alt"], "Alt", 0x00E2, (5, 2)),
    key!("Space", 6.25, [""], "Space", 0x002C, (5, 8), black; fn "Battery"),
    key!("Fn", 1.25, ["Fn"], "Fn", 0x5221, (5, 10)),
    key!("RCtrl", 1.25, ["Ctrl"], "Right Ctrl", 0x00E4, (5, 11)),
    key!("Left", 1.0, [""], "Left arrow", 0x0050, (5, 13), centered; fn "Slower"),
    key!("Down", 1.0, [""], "Down arrow", 0x0051, (5, 14), centered; fn "Bright −"),
    key!("Right", 1.0, [""], "Right arrow", 0x004F, (5, 15), centered; fn "Faster"),
];

/// Look a key up by id.
pub fn key(id: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.id == id)
}

fn k(id: &str) -> Item {
    Item::Key(key(id).expect("layout id"))
}

/// The six visual rows, with the case gaps and the logo, exactly as the
/// design draws them.
pub fn rows() -> Vec<Vec<Item>> {
    let ids = |s: &str| s.split_whitespace().map(k).collect::<Vec<_>>();
    let mut r0 = vec![k("Esc"), Item::Gap(0.25)];
    r0.extend(ids("F1 F2 F3 F4"));
    r0.push(Item::Gap(0.25));
    r0.extend(ids("F5 F6 F7 F8"));
    r0.push(Item::Gap(0.25));
    r0.extend(ids("F9 F10 F11 F12"));
    r0.push(Item::Gap(0.25));
    r0.extend(ids("Del Home"));
    let r1 = ids("Grave D1 D2 D3 D4 D5 D6 D7 D8 D9 D0 Minus Equal Bksp End");
    let r2 = ids("Tab Q W E R T Y U I O P LBr RBr Bslash PgUp");
    let r3 = ids("Caps A S D F G H J K L Semi Quote Enter PgDn");
    let mut r4 = ids("LShift Z X C V B N M Comma Dot Slash RShift Up");
    r4.push(Item::Logo(1.0));
    let mut r5 = ids("LCtrl Win LAlt Space Fn RCtrl");
    r5.push(Item::Gap(0.5));
    r5.extend(ids("Left Down Right"));
    vec![r0, r1, r2, r3, r4, r5]
}

/// Result of matching the board's layer 0 against the factory defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calibration {
    /// Key id -> matrix slot, for every key we could place.
    pub slots: Vec<(&'static str, usize)>,
    /// Keys whose default code was not found exactly once on the board.
    pub unmatched: Vec<&'static str>,
}

/// Place each physical key on the matrix by finding its factory keycode in
/// the board's layer 0. Keys whose code appears zero or several times keep
/// their provisional slot and are reported as unmatched.
pub fn calibrate(layer0: &[Keycode]) -> Calibration {
    let mut out = Calibration::default();
    for kd in KEYS.iter() {
        let hits: Vec<usize> = layer0
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == kd.default_code)
            .map(|(i, _)| i)
            .collect();
        if hits.len() == 1 {
            out.slots.push((kd.id, hits[0]));
        } else {
            out.slots.push((kd.id, kd.slot()));
            out.unmatched.push(kd.id);
        }
    }
    out
}

/// Layer 0 as the factory sets it, using the provisional matrix. Used to
/// seed `MockKeyboard` until we have the real probe dump.
pub fn default_layer0() -> Vec<Keycode> {
    let mut v = vec![Keycode::NO; crate::SLOTS];
    for kd in KEYS.iter() {
        v[kd.slot()] = kd.default_code;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ids_and_slots_unique() {
        let mut ids: Vec<_> = KEYS.iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), KEYS.len());
        let mut slots: Vec<_> = KEYS.iter().map(|k| k.slot()).collect();
        slots.sort();
        slots.dedup();
        assert_eq!(slots.len(), KEYS.len());
    }

    #[test]
    fn rows_contain_every_key_once() {
        let n: usize = rows()
            .iter()
            .flatten()
            .filter(|i| matches!(i, Item::Key(_)))
            .count();
        assert_eq!(n, KEYS.len());
    }

    #[test]
    fn calibrate_defaults_matches_everything() {
        let cal = calibrate(&default_layer0());
        assert!(cal.unmatched.is_empty(), "{:?}", cal.unmatched);
    }

    /// Layer 0 of Corbin's board as the probe read it: every key is found
    /// once, at the slot the table says.
    #[test]
    fn real_board_layer0_matches_table() {
        let bytes = include_bytes!("../../../fixtures/keymap.bin");
        let km = crate::Keymap::from_be_bytes(bytes).unwrap();
        let cal = calibrate(&km.layers[0]);
        assert!(cal.unmatched.is_empty(), "{:?}", cal.unmatched);
        for (id, slot) in &cal.slots {
            assert_eq!(key(id).unwrap().slot(), *slot, "{id} moved");
        }
    }

    #[test]
    fn row_widths_line_up() {
        let w = |r: &Vec<Item>| -> f32 {
            r.iter()
                .map(|i| match i {
                    Item::Key(k) => k.w,
                    Item::Gap(g) | Item::Logo(g) => *g,
                })
                .sum()
        };
        let rs = rows();
        for r in &rs[1..] {
            assert!((w(r) - 16.0).abs() < 0.01, "row width {}", w(r));
        }
    }
}
