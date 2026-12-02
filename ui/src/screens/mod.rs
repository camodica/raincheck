//! One module per screen. Keymap (+ its modals) is workstream C; every
//! other screen is workstream D.

pub mod connect;
pub mod fnsheet;
pub mod keymap;
pub mod lighting;
pub mod macros;
pub mod profiles;
pub mod settings;

use crate::backend::Backend;
use crate::state::AppState;
use leptos::prelude::*;
use raincheck_core::{layout, Keycode, Macro, PendingChange, MACRO_COUNT};

/// The keycode a key will have once the pending queue is written: the last
/// queued change for it, or what the board has now.
pub(crate) fn working_code(app: &AppState, layer: u8, key_id: &str) -> Option<Keycode> {
    let queued = app.queue.with(|q| {
        q.changes.iter().rev().find_map(|c| match &c.change {
            PendingChange::SetKey {
                layer: l,
                key_id: k,
                to,
                ..
            } if *l == layer && k == key_id => Some(*to),
            _ => None,
        })
    });
    queued.or_else(|| {
        app.snapshot.with(|s| {
            s.as_ref()
                .and_then(|s| s.keymap.get_key(layer as usize, key_id))
        })
    })
}

/// Macros as they will be once the queue is written, always 16 slots.
pub(crate) fn working_macros(app: &AppState) -> Vec<Macro> {
    let queued = app.queue.with(|q| {
        q.changes.iter().rev().find_map(|c| match &c.change {
            PendingChange::SetMacros { to, .. } => Some(to.clone()),
            _ => None,
        })
    });
    let mut m = queued.unwrap_or_else(|| {
        app.snapshot
            .with(|s| s.as_ref().map(|s| s.macros.clone()).unwrap_or_default())
    });
    m.resize(MACRO_COUNT, Macro::default());
    m
}

/// "Fn + 1", "Caps Lock", "Layer 3: Q": where a key sits, in words.
pub(crate) fn key_place(layer: u8, key_id: &str) -> String {
    let k = layout::key(key_id);
    let short = k
        .map(|k| match k.legend {
            [_, base] => base.to_string(),
            [one] if !one.is_empty() => one.to_string(),
            _ => k.name.to_string(),
        })
        .unwrap_or_else(|| key_id.to_string());
    match layer {
        0 => k.map(|k| k.name.to_string()).unwrap_or(short),
        1 => format!("Fn + {short}"),
        l => format!("Layer {}: {short}", l + 1),
    }
}

/// Find every key (on any layer) whose working code is `code`.
pub(crate) fn keys_with_code(app: &AppState, code: Keycode) -> Vec<(u8, &'static str)> {
    let mut out = Vec::new();
    for layer in 0..raincheck_core::LAYERS as u8 {
        for k in layout::KEYS.iter() {
            if working_code(app, layer, k.id) == Some(code) {
                out.push((layer, k.id));
            }
        }
    }
    out
}

/// Friendly names for the lighting keycodes (v11 0x7820..=0x782A).
pub(crate) fn rgb_label(code: Keycode) -> Option<&'static str> {
    Some(match code.0 {
        0x7820 => "On / off",
        0x7821 => "Effect",
        0x7822 => "Effect back",
        0x7823 => "Hue",
        0x7824 => "Hue −",
        0x7825 => "Sat",
        0x7826 => "Sat −",
        0x7827 => "Brighter",
        0x7828 => "Dimmer",
        0x7829 => "Faster",
        0x782A => "Slower",
        _ => return None,
    })
}

/// DOM `KeyboardEvent.code` to HID usage, for "press a key" and Record.
pub(crate) fn hid_from_code(code: &str) -> Option<u8> {
    if let Some(c) = code.strip_prefix("Key") {
        let b = c.as_bytes();
        if b.len() == 1 && b[0].is_ascii_uppercase() {
            return Some(0x04 + (b[0] - b'A'));
        }
    }
    if let Some(d) = code.strip_prefix("Digit") {
        let n: u8 = d.parse().ok()?;
        return Some(if n == 0 { 0x27 } else { 0x1D + n });
    }
    if let Some(f) = code.strip_prefix('F') {
        if let Ok(n) = f.parse::<u8>() {
            if (1..=12).contains(&n) {
                return Some(0x39 + n);
            }
        }
    }
    Some(match code {
        "Enter" | "NumpadEnter" => 0x28,
        "Escape" => 0x29,
        "Backspace" => 0x2A,
        "Tab" => 0x2B,
        "Space" => 0x2C,
        "Minus" => 0x2D,
        "Equal" => 0x2E,
        "BracketLeft" => 0x2F,
        "BracketRight" => 0x30,
        "Backslash" => 0x31,
        "Semicolon" => 0x33,
        "Quote" => 0x34,
        "Backquote" => 0x35,
        "Comma" => 0x36,
        "Period" => 0x37,
        "Slash" => 0x38,
        "CapsLock" => 0x39,
        "PrintScreen" => 0x46,
        "ScrollLock" => 0x47,
        "Pause" => 0x48,
        "Insert" => 0x49,
        "Home" => 0x4A,
        "PageUp" => 0x4B,
        "Delete" => 0x4C,
        "End" => 0x4D,
        "PageDown" => 0x4E,
        "ArrowRight" => 0x4F,
        "ArrowLeft" => 0x50,
        "ArrowDown" => 0x51,
        "ArrowUp" => 0x52,
        "ControlLeft" => 0xE0,
        "ShiftLeft" => 0xE1,
        "AltLeft" => 0xE2,
        "MetaLeft" | "OSLeft" => 0xE3,
        "ControlRight" => 0xE4,
        "ShiftRight" => 0xE5,
        "AltRight" => 0xE6,
        "MetaRight" | "OSRight" => 0xE7,
        _ => return None,
    })
}

/// Short name for a HID usage, as macro steps show it.
pub(crate) fn hid_name(u: u8) -> String {
    let s = match u {
        0x04..=0x1D => return ((b'A' + (u - 0x04)) as char).to_string(),
        0x1E..=0x26 => return ((b'1' + (u - 0x1E)) as char).to_string(),
        0x27 => "0",
        0x28 => "Enter",
        0x29 => "Esc",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space",
        0x2D => "-",
        0x2E => "=",
        0x2F => "[",
        0x30 => "]",
        0x31 => "\\",
        0x33 => ";",
        0x34 => "'",
        0x35 => "`",
        0x36 => ",",
        0x37 => ".",
        0x38 => "/",
        0x39 => "Caps Lock",
        0x3A..=0x45 => return format!("F{}", u - 0x39),
        0x46 => "Print Screen",
        0x47 => "Scroll Lock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "Page Up",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "Page Down",
        0x4F => "→",
        0x50 => "←",
        0x51 => "↓",
        0x52 => "↑",
        0xE0 | 0xE4 => "Ctrl",
        0xE1 | 0xE5 => "Shift",
        0xE2 | 0xE6 => "Alt",
        0xE3 | 0xE7 => "Win",
        _ => return Keycode(u as u16).short_label(),
    };
    s.to_string()
}

/// Demo only: Ctrl+Shift+U unplugs / replugs the pretend keyboard, and
/// `?unplugged` in the URL starts with it unplugged.
pub fn install_demo_shortcuts(app: AppState) {
    let Backend::Demo(demo) = app.backend() else {
        return;
    };
    let start_unplugged = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.contains("unplugged"));
    if start_unplugged {
        demo.set_connected(false);
        app.screen.set(crate::state::Screen::Connect);
    }
    let handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.ctrl_key() && ev.shift_key() && ev.code() == "KeyU" {
            ev.prevent_default();
            let on = app.status.get_untracked().is_connected();
            demo.set_connected(!on);
            app.toast(if on {
                "Demo: keyboard unplugged"
            } else {
                "Demo: keyboard plugged back in"
            });
        }
    });
    // Lives for the whole app.
    std::mem::forget(handle);
}

/// "1 macro" / "3 macros".
pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_codes() {
        assert_eq!(hid_from_code("KeyA"), Some(0x04));
        assert_eq!(hid_from_code("KeyZ"), Some(0x1D));
        assert_eq!(hid_from_code("Digit1"), Some(0x1E));
        assert_eq!(hid_from_code("Digit0"), Some(0x27));
        assert_eq!(hid_from_code("F1"), Some(0x3A));
        assert_eq!(hid_from_code("F12"), Some(0x45));
        assert_eq!(hid_from_code("Escape"), Some(0x29));
        assert_eq!(hid_name(0x04), "A");
        assert_eq!(hid_name(0x1E), "1");
        assert_eq!(hid_name(0x45), "F12");
    }
}
