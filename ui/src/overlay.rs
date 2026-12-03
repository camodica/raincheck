//! The Fn overlay window (`index.html?overlay`): only the keyboard with
//! its Fn-layer actions, on a transparent background. Click-through, so it
//! has no controls.

use crate::backend::Backend;
use crate::components::keyboard::{KbMode, Keyboard};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{layout, BackendEvent, KeyAction, Snapshot};

/// True when this page is the overlay window.
pub fn is_overlay() -> bool {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.contains("overlay"))
}

/// Fn labels from the board's Fn layer, falling back to the layout's
/// factory labels for firmware-handled and transparent slots.
fn fn_labels(snap: &Snapshot) -> Vec<(&'static str, String)> {
    let Some(fn_layer) = snap.keymap.layers.get(1) else {
        return Vec::new();
    };
    layout::KEYS
        .iter()
        .filter_map(|k| {
            let code = *fn_layer.get(k.slot())?;
            match code.decode() {
                KeyAction::Transparent | KeyAction::NoOp | KeyAction::Firmware => None,
                // The Fn layer repeats most base keys: no label for those.
                _ if code == k.default_code || snap.keymap.get(0, k.slot()) == code => None,
                _ => Some((k.id, code.short_label())),
            }
        })
        .collect()
}

#[component]
pub fn Overlay() -> impl IntoView {
    if let Some(body) = document().body() {
        let _ = body.set_attribute("class", "overlay");
    }
    let labels = RwSignal::new(Vec::<(&'static str, String)>::new());
    let backend = Backend::detect();
    let load = {
        let backend = backend.clone();
        move || {
            let backend = backend.clone();
            spawn_local(async move {
                if let Ok(s) = backend.snapshot().await {
                    labels.set(fn_labels(&s));
                }
            });
        }
    };
    load();
    backend.subscribe(move |ev| {
        if let BackendEvent::Snapshot(s) = ev {
            labels.set(fn_labels(&s));
        }
    });
    view! {
        <div class="overlay__frame">
            <Keyboard mode=KbMode::Fn u=40.0 fn_labels=labels/>
        </div>
    }
}
