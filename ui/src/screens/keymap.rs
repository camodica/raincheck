//! Keymap screen, key picker, write and reset modals. Workstream C owns
//! this file. Design: `Keymap.dc.html`, `KeyPicker.dc.html`,
//! `WriteConfirm.dc.html`, `ResetConfirm.dc.html`.

use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Button, ModalShell, Segmented, Variant};
use crate::state::use_app;
use leptos::prelude::*;

#[component]
pub fn KeymapScreen() -> impl IntoView {
    let app = use_app();
    let tab = RwSignal::new(app.layer.get_untracked() as usize);
    Effect::new(move |_| app.layer.set(tab.get() as u8));
    let mode = Signal::derive(move || {
        if app.layer.get() == 1 {
            KbMode::Fn
        } else {
            KbMode::Both
        }
    });
    let changed = Signal::derive(move || {
        let l = app.layer.get();
        app.queue
            .get()
            .changes
            .iter()
            .filter_map(|c| match &c.change {
                raincheck_core::PendingChange::SetKey { layer, key_id, .. } if *layer == l => {
                    Some(key_id.clone())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    view! {
        <main class="glass-1 panel-main">
            <div class="screen-head">
                <div>
                    <h1 class="t-display">"Base layer"</h1>
                    <p class="t-body">"What each key types normally. Keys with blue labels also do something with Fn."</p>
                </div>
                <Segmented options=vec!["Base", "Fn layer", "Layer 3", "Layer 4"] value=tab label="Layer"/>
            </div>
            <div class="grow row" style="justify-content:center">
                <Keyboard mode=mode u=46.0 selected=app.selected_key changed=changed
                    on_pick=Callback::new(move |id| app.selected_key.set(Some(id)))/>
            </div>
        </main>
        <aside class="glass-2 panel-side">
            <div class="t-label">"Selected key"</div>
            <div class="t-title">{move || app.selected_key.get().and_then(raincheck_core::layout::key).map(|k| k.name).unwrap_or("None")}</div>
        </aside>
    }
}

#[component]
pub fn KeyPicker(layer: u8, key_id: &'static str) -> impl IntoView {
    let app = use_app();
    let _ = layer;
    view! {
        <ModalShell title=format!("Change {key_id}") on_close=Callback::new(move |_| app.modal.set(None))>
            <p class="t-body">"The key picker is being built."</p>
        </ModalShell>
    }
}

#[component]
pub fn WriteConfirm() -> impl IntoView {
    let app = use_app();
    view! {
        <ModalShell title="Write changes to your keyboard?" on_close=Callback::new(move |_| app.modal.set(None))>
            <div class="modal__foot">
                <Button variant=Variant::Secondary on_click=Callback::new(move |_| app.modal.set(None))>"Not yet"</Button>
            </div>
        </ModalShell>
    }
}

#[component]
pub fn ResetConfirm(macros: bool) -> impl IntoView {
    let app = use_app();
    let title = if macros {
        "Reset all macros?"
    } else {
        "Reset the keymap to Wobkey's default?"
    };
    view! {
        <ModalShell title=title on_close=Callback::new(move |_| app.modal.set(None))>
            <div class="modal__foot">
                <Button variant=Variant::Secondary on_click=Callback::new(move |_| app.modal.set(None))>"Cancel"</Button>
            </div>
        </ModalShell>
    }
}
