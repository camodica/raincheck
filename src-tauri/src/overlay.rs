//! The Fn overlay: a small always-on-top, click-through window showing the
//! Fn sheet, toggled by a global shortcut (Ctrl+Alt+/ by default).
//!
//! The overlay loads the UI with `?overlay` in the URL; the UI renders only
//! the Fn sheet in that case.

use raincheck_core::RcError;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const LABEL: &str = "overlay";

/// Turn "Ctrl+Alt+/" into the plugin's accelerator syntax.
pub fn accelerator(s: &str) -> String {
    s.split('+')
        .map(|p| match p.trim() {
            "Ctrl" | "Control" => "Control".to_string(),
            "Win" | "Windows" | "Super" | "Meta" => "Super".to_string(),
            "/" => "Slash".to_string(),
            "\\" => "Backslash".to_string(),
            "." => "Period".to_string(),
            "," => "Comma".to_string(),
            ";" => "Semicolon".to_string(),
            "'" => "Quote".to_string(),
            "`" => "Backquote".to_string(),
            "-" => "Minus".to_string(),
            "=" => "Equal".to_string(),
            "[" => "BracketLeft".to_string(),
            "]" => "BracketRight".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Replace the registered shortcut. `None` turns the overlay off.
pub fn register_shortcut(app: &AppHandle, shortcut: Option<&str>) -> Result<(), RcError> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let Some(s) = shortcut else {
        return Ok(());
    };
    gs.on_shortcut(accelerator(s).as_str(), |app, _, ev| {
        if ev.state == ShortcutState::Pressed {
            toggle(app);
        }
    })
    .map_err(|e| RcError::Io(format!("Couldn't use {s} as a shortcut: {e}")))
}

fn build(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?overlay".into()))
        .title("Raincheck Fn keys")
        .inner_size(760.0, 300.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .shadow(false)
        .build()?;
    // Bottom-centre of the primary monitor.
    if let Ok(Some(m)) = w.primary_monitor() {
        let size = m.size();
        let scale = m.scale_factor();
        let (ww, wh) = (760.0 * scale, 300.0 * scale);
        let x = (size.width as f64 - ww) / 2.0;
        let y = size.height as f64 - wh - 80.0 * scale;
        let _ = w.set_position(tauri::PhysicalPosition::new(x.max(0.0), y.max(0.0)));
    }
    let _ = w.set_ignore_cursor_events(true);
    Ok(w)
}

/// Show or hide the overlay.
pub fn toggle(app: &AppHandle) {
    let w = match app.get_webview_window(LABEL) {
        Some(w) => w,
        None => match build(app) {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!("couldn't open the Fn overlay: {e}");
                return;
            }
        },
    };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
    } else {
        let _ = w.show();
        let _ = w.set_ignore_cursor_events(true);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn accelerator_syntax() {
        assert_eq!(super::accelerator("Ctrl+Alt+/"), "Control+Alt+Slash");
        assert_eq!(super::accelerator("Win+Shift+K"), "Super+Shift+K");
    }
}
